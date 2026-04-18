use anyhow::{anyhow, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ix_models::{ApiEnvelope, OpenProfileData, OpenedProfile, ProfileListData};

#[derive(Debug, Clone)]
pub struct IxBrowserAdapter {
    base_url: String,
    api_token: Option<String>,
    dry_run: bool,
    client: Client,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IxBrowserSession {
    pub profile_id: String,
    pub debugger_endpoint: String,
    pub webdriver_path: Option<String>,
    pub ws_endpoint: Option<String>,
    pub pid: Option<i64>,
}

impl IxBrowserAdapter {
    pub fn new(api_base: impl Into<String>, api_token: Option<String>, dry_run: bool) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("failed to build iXBrowser HTTP client");

        Self {
            base_url: normalize_api_base(&api_base.into()),
            api_token,
            dry_run,
            client,
        }
    }

    pub fn api_base(&self) -> &str {
        &self.base_url
    }

    pub fn raw_action(&self, action: &str, payload: Value) -> Result<Value> {
        if self.dry_run {
            return Ok(json!({
                "error": { "code": 0, "message": "success" },
                "data": { "dry_run": true, "action": action, "payload": payload }
            }));
        }

        let response = self
            .client
            .post(format!("{}{}", self.base_url, action))
            .headers(self.headers()?)
            .json(&payload)
            .send()
            .with_context(|| format!("failed to call iXBrowser action '{action}'"))?
            .error_for_status()
            .with_context(|| format!("iXBrowser action '{action}' returned error status"))?;

        response
            .json::<Value>()
            .with_context(|| format!("failed to parse iXBrowser JSON response for '{action}'"))
    }

    pub fn get_profile_list(&self, page: usize, limit: usize) -> Result<ProfileListData> {
        let raw = self.raw_action("profile-list", json!({ "page": page, "limit": limit }))?;
        let parsed = serde_json::from_value::<ApiEnvelope<ProfileListData>>(raw)
            .context("failed to parse profile-list envelope")?;
        ensure_success(&parsed.error)?;
        Ok(parsed.data)
    }

    pub fn get_opened_profile_list(&self) -> Result<Vec<OpenedProfile>> {
        let raw = self.raw_action("profile-opened-list", json!({}))?;
        let parsed = serde_json::from_value::<ApiEnvelope<Vec<OpenedProfile>>>(raw)
            .context("failed to parse profile-opened-list envelope")?;
        ensure_success(&parsed.error)?;
        Ok(parsed.data)
    }

    pub fn get_native_opened_profile_list(&self) -> Result<Value> {
        let raw = self.raw_action("native-client-profile-opened-list", json!({}))?;
        let parsed = serde_json::from_value::<ApiEnvelope<Value>>(raw)
            .context("failed to parse native-client-profile-opened-list envelope")?;
        ensure_success(&parsed.error)?;
        Ok(parsed.data)
    }

    pub fn open_profile(&self, profile_id: i64) -> Result<IxBrowserSession> {
        if self.dry_run {
            return Ok(IxBrowserSession {
                profile_id: profile_id.to_string(),
                debugger_endpoint: "http://127.0.0.1:9222".to_string(),
                webdriver_path: Some("chromedriver.exe".to_string()),
                ws_endpoint: Some("ws://127.0.0.1:9222/devtools/browser/dry-run".to_string()),
                pid: Some(0),
            });
        }

        let raw = self.raw_action(
            "profile-open",
            json!({
                "profile_id": profile_id,
                "load_extensions": false,
                "load_profile_info_page": false,
                "cookies_backup": false,
                "args": ["--disable-extension-welcome-page"]
            }),
        )?;

        let parsed = serde_json::from_value::<ApiEnvelope<OpenProfileData>>(raw)
            .context("failed to parse profile-open envelope")?;
        ensure_success(&parsed.error)?;

        Ok(IxBrowserSession {
            profile_id: parsed.data.profile_id.to_string(),
            debugger_endpoint: normalize_debugger_address(&parsed.data.debugging_address),
            webdriver_path: parsed.data.webdriver,
            ws_endpoint: parsed.data.ws,
            pid: parsed.data.pid,
        })
    }

    #[allow(dead_code)]
    pub fn close_profile(&self, profile_id: i64) -> Result<Value> {
        self.raw_action("profile-close", json!({ "profile_id": profile_id }))
    }

    pub fn bootstrap_session(&self, requested_profile_id: Option<&str>) -> Result<IxBrowserSession> {
        if self.dry_run {
            return Ok(IxBrowserSession {
                profile_id: requested_profile_id
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| "ix-default-profile".to_string()),
                debugger_endpoint: "http://127.0.0.1:9222".to_string(),
                webdriver_path: Some("chromedriver.exe".to_string()),
                ws_endpoint: Some("ws://127.0.0.1:9222/devtools/browser/dry-run".to_string()),
                pid: Some(0),
            });
        }

        let resolved_profile_id = if let Some(profile_id) = requested_profile_id {
            profile_id
                .trim()
                .parse::<i64>()
                .with_context(|| format!("invalid numeric profile_id: {profile_id}"))?
        } else if let Some(opened) = self.get_opened_profile_list()?.first() {
            opened.profile_id
        } else if let Some(profile) = self.get_profile_list(1, 1)?.data.first() {
            profile.profile_id
        } else {
            return Err(anyhow!("no iXBrowser profile available to open"));
        };

        self.open_profile(resolved_profile_id)
    }
}

fn normalize_api_base(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.ends_with("/api/v2") {
        format!("{trimmed}/")
    } else {
        format!("{trimmed}/api/v2/")
    }
}

fn normalize_debugger_address(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("ws://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

fn ensure_success(error: &crate::ix_models::ApiError) -> Result<()> {
    if error.code == 0 {
        Ok(())
    } else {
        Err(anyhow!("iXBrowser API error {}: {}", error.code, error.message))
    }
}

impl IxBrowserAdapter {
    fn headers(&self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        if let Some(token) = &self.api_token {
            let value = format!("Bearer {}", token.trim());
            headers.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&value).context("invalid iXBrowser token header")?,
            );
        }

        Ok(headers)
    }
}
