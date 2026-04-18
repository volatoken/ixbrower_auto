use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

use crate::healing::{classify_failure, next_locator_candidate};
use crate::ixbrowser::IxBrowserSession;
use crate::job::{JobStatus, RowInput};
use crate::page_schema::{
    ActionableElement, FieldDescriptor, FormSchema, InputKind, Locator, LocatorStrategy, PageSchema,
};
use crate::plan::{ActionType, ExecutionPlan, PlanStep};
use crate::result::{FailureKind, RowExecutionResult, StepAttempt};
use crate::retry::RetryPolicy;
use crate::site_profile::SiteProfile;
use crate::site_validation::{
    resolve_error_selectors, resolve_stable_wait_selectors, resolve_success_selectors,
};

#[derive(Debug, Clone)]
pub struct DevBrowserAdapter {
    base_url: String,
    dry_run: bool,
    client: Client,
}

#[derive(Debug, Serialize)]
struct ConnectRequest<'a> {
    #[serde(rename = "profileId")]
    profile_id: &'a str,
    #[serde(rename = "debuggerEndpoint")]
    debugger_endpoint: &'a str,
    #[serde(rename = "targetUrl")]
    target_url: &'a str,
}

#[derive(Debug, Deserialize)]
struct ConnectResponse {
    #[serde(rename = "sessionId")]
    session_id: String,
}

#[derive(Debug, Serialize)]
struct AnalyzeRequest<'a> {
    #[serde(rename = "sessionId")]
    session_id: &'a str,
    #[serde(rename = "targetUrl")]
    target_url: &'a str,
    #[serde(rename = "rowHints")]
    row_hints: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AnalyzeResponse {
    schema: PageSchema,
}

#[derive(Debug, Serialize)]
struct ExecuteRequest<'a> {
    #[serde(rename = "sessionId")]
    session_id: &'a str,
    #[serde(rename = "targetUrl")]
    target_url: &'a str,
    row: &'a RowInput,
    plan: &'a ExecutionPlan,
}

#[derive(Debug, Deserialize)]
struct ExecuteResponse {
    result: RowExecutionResult,
}

impl DevBrowserAdapter {
    pub fn new(base_url: impl Into<String>, dry_run: bool) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(180))
            .build()
            .expect("failed to build dev-browser adapter HTTP client");

        Self {
            base_url: base_url.into(),
            dry_run,
            client,
        }
    }

    pub fn analyze_page(
        &self,
        target_url: &str,
        row: &RowInput,
        session: &IxBrowserSession,
    ) -> Result<PageSchema> {
        if self.dry_run {
            return Ok(self.analyze_page_dry_run(target_url, row, session));
        }

        let session_id = self.ensure_live_session(target_url, session)?;
        let response = self
            .client
            .post(self.url("/analyze_page"))
            .json(&AnalyzeRequest {
                session_id: &session_id,
                target_url,
                row_hints: row
                    .values
                    .keys()
                    .filter(|key| !is_meta_column(key))
                    .cloned()
                    .collect(),
            })
            .send()
            .context("failed to call dev-browser adapter /analyze_page")?
            .error_for_status()
            .context("dev-browser adapter /analyze_page returned error status")?
            .json::<AnalyzeResponse>()
            .context("failed to parse /analyze_page response")?;

        Ok(response.schema)
    }

    pub fn generate_plan(
        &self,
        schema: &PageSchema,
        site_profile: Option<&SiteProfile>,
    ) -> Result<ExecutionPlan> {
        let mut steps = vec![
            PlanStep {
                step_id: "open_page".to_string(),
                action: ActionType::OpenPage,
                target_name: schema.url.clone(),
                primary_locator: Locator {
                    strategy: LocatorStrategy::Css,
                    value: "body".to_string(),
                },
                fallback_locators: Vec::new(),
                locator_strategy: LocatorStrategy::Css,
                retry_policy: RetryPolicy::default(),
                healing_enabled: false,
            },
            PlanStep {
                step_id: "wait_stable".to_string(),
                action: ActionType::WaitStable,
                target_name: "document_ready".to_string(),
                primary_locator: Locator {
                    strategy: LocatorStrategy::Css,
                    value: "body".to_string(),
                },
                fallback_locators: Vec::new(),
                locator_strategy: LocatorStrategy::Css,
                retry_policy: RetryPolicy::default(),
                healing_enabled: false,
            },
        ];

        if let Some(form) = schema.forms.first() {
            for field in &form.fields {
                let semantic_name = field
                    .semantic_name
                    .clone()
                    .unwrap_or_else(|| field.field_id.clone());
                steps.push(PlanStep {
                    step_id: format!("fill_{}", semantic_name),
                    action: ActionType::FillField {
                        source_column: semantic_name.clone(),
                    },
                    target_name: semantic_name,
                    primary_locator: field.primary_locator.clone(),
                    fallback_locators: field.fallback_locators.clone(),
                    locator_strategy: field.primary_locator.strategy.clone(),
                    retry_policy: RetryPolicy::default(),
                    healing_enabled: true,
                });
            }

            if let Some(submit) = form.submit_buttons.first() {
                steps.push(PlanStep {
                    step_id: "submit_form".to_string(),
                    action: ActionType::Submit,
                    target_name: submit
                        .text
                        .clone()
                        .unwrap_or_else(|| "submit".to_string()),
                    primary_locator: submit.primary_locator.clone(),
                    fallback_locators: submit.fallback_locators.clone(),
                    locator_strategy: submit.primary_locator.strategy.clone(),
                    retry_policy: RetryPolicy::default(),
                    healing_enabled: true,
                });
            }
        }

        steps.push(PlanStep {
            step_id: "validate_result".to_string(),
            action: ActionType::Validate,
            target_name: "submission_result".to_string(),
            primary_locator: Locator {
                strategy: LocatorStrategy::Css,
                value: ".success,.error,[role='alert']".to_string(),
            },
            fallback_locators: Vec::new(),
            locator_strategy: LocatorStrategy::Css,
            retry_policy: RetryPolicy::default(),
            healing_enabled: false,
        });

        Ok(ExecutionPlan {
            plan_id: format!("plan_{}", schema.page_signature),
            page_signature: Some(schema.page_signature.clone()),
            stable_wait_selectors: resolve_stable_wait_selectors(site_profile),
            success_selectors: resolve_success_selectors(site_profile),
            error_selectors: resolve_error_selectors(site_profile),
            steps,
        })
    }

    pub fn execute_row(
        &self,
        row: &RowInput,
        plan: &ExecutionPlan,
        session: &IxBrowserSession,
    ) -> Result<RowExecutionResult> {
        if self.dry_run {
            return Ok(self.execute_row_dry_run(row, plan, session));
        }

        let target_url = plan
            .steps
            .iter()
            .find(|step| matches!(step.action, ActionType::OpenPage))
            .map(|step| step.target_name.as_str())
            .unwrap_or("about:blank");

        let session_id = self.ensure_live_session(target_url, session)?;
        let response = self
            .client
            .post(self.url("/execute_row"))
            .json(&ExecuteRequest {
                session_id: &session_id,
                target_url,
                row,
                plan,
            })
            .send()
            .context("failed to call dev-browser adapter /execute_row")?
            .error_for_status()
            .context("dev-browser adapter /execute_row returned error status")?
            .json::<ExecuteResponse>()
            .context("failed to parse /execute_row response")?;

        Ok(response.result)
    }

    fn ensure_live_session(&self, target_url: &str, session: &IxBrowserSession) -> Result<String> {
        let response = self
            .client
            .post(self.url("/connect"))
            .json(&ConnectRequest {
                profile_id: &session.profile_id,
                debugger_endpoint: &session.debugger_endpoint,
                target_url,
            })
            .send()
            .context("failed to call dev-browser adapter /connect")?
            .error_for_status()
            .context("dev-browser adapter /connect returned error status")?
            .json::<ConnectResponse>()
            .context("failed to parse /connect response")?;

        Ok(response.session_id)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url.trim_end_matches('/'), path)
    }

    fn analyze_page_dry_run(
        &self,
        target_url: &str,
        row: &RowInput,
        session: &IxBrowserSession,
    ) -> PageSchema {
        let fields = row
            .values
            .keys()
            .filter(|key| !is_meta_column(key))
            .map(|key| FieldDescriptor {
                field_id: format!("field_{key}"),
                semantic_name: Some(key.to_string()),
                label: Some(title_case(key)),
                placeholder: Some(format!("Enter {}", key.replace('_', " "))),
                inference_reason: Some("derived from CSV header in dry-run mode".to_string()),
                input_kind: InputKind::Text,
                primary_locator: Locator {
                    strategy: LocatorStrategy::Name,
                    value: key.to_string(),
                },
                fallback_locators: vec![
                    Locator {
                        strategy: LocatorStrategy::Id,
                        value: key.to_string(),
                    },
                    Locator {
                        strategy: LocatorStrategy::Css,
                        value: format!("[name=\"{key}\"]"),
                    },
                    Locator {
                        strategy: LocatorStrategy::XPath,
                        value: format!("//*[@name='{key}']"),
                    },
                ],
                confidence_score: 0.92,
            })
            .collect::<Vec<_>>();

        let submit_buttons = vec![ActionableElement {
            element_id: "submit_primary".to_string(),
            text: Some("Submit".to_string()),
            role: Some("button".to_string()),
            visible: Some(true),
            enabled: Some(true),
            candidate_score: Some(0.88),
            primary_locator: Locator {
                strategy: LocatorStrategy::Css,
                value: "button[type='submit']".to_string(),
            },
            fallback_locators: vec![
                Locator {
                    strategy: LocatorStrategy::Text,
                    value: "Submit".to_string(),
                },
                Locator {
                    strategy: LocatorStrategy::XPath,
                    value: "//button[@type='submit' or normalize-space()='Submit']".to_string(),
                },
            ],
            confidence_score: 0.88,
        }];

        PageSchema {
            page_signature: format!(
                "sig:{}:{}:{}",
                sanitize_url(target_url),
                row.values.len(),
                sanitize_url(&session.debugger_endpoint)
            ),
            url: target_url.to_string(),
            page_heading: Some("Auto-detected dry-run page".to_string()),
            current_step_title: Some("Primary form step".to_string()),
            next_step_hints: Vec::new(),
            analysis_notes: vec![
                "dry-run mode generated schema from CSV headers".to_string(),
                format!("detected {} fillable fields", row.values.len().saturating_sub(1)),
            ],
            forms: vec![FormSchema {
                form_id: "primary_form".to_string(),
                name: Some("Auto-detected primary form".to_string()),
                fields,
                submit_buttons,
            }],
        }
    }

    fn execute_row_dry_run(
        &self,
        row: &RowInput,
        plan: &ExecutionPlan,
        session: &IxBrowserSession,
    ) -> RowExecutionResult {
        let mut attempts = Vec::new();
        let mut final_status = JobStatus::Succeeded;
        let mut final_error = None;

        for step in &plan.steps {
            if final_error.is_some() {
                break;
            }

            let simulation = simulate_step(step, row);
            match simulation {
                StepSimulation::Success(note) => {
                    attempts.push(StepAttempt {
                        step_id: step.step_id.clone(),
                        status: JobStatus::Succeeded,
                        attempt_no: 1,
                        locator_used: Some(step.primary_locator.clone()),
                        failure_kind: None,
                        notes: Some(note),
                        screenshot_path: None,
                    });
                }
                StepSimulation::Failure(message) => {
                    let failure_kind = classify_failure(&message);
                    attempts.push(StepAttempt {
                        step_id: step.step_id.clone(),
                        status: JobStatus::Failed,
                        attempt_no: 1,
                        locator_used: Some(step.primary_locator.clone()),
                        failure_kind: Some(failure_kind.clone()),
                        notes: Some(format!("primary locator failed: {message}")),
                        screenshot_path: None,
                    });

                    let healed = if step.healing_enabled {
                        self.retry_with_healing(row, step, &failure_kind, &mut attempts)
                    } else {
                        None
                    };

                    match healed {
                        Some(Ok(())) => {}
                        Some(Err(err_message)) => {
                            final_status = JobStatus::Failed;
                            final_error = Some(err_message);
                        }
                        None => {
                            final_status = JobStatus::Failed;
                            final_error = Some(message);
                        }
                    }
                }
            }
        }

        RowExecutionResult {
            row_id: row.row_id.clone(),
            status: final_status,
            used_profile_id: Some(session.profile_id.clone()),
            step_attempts: attempts,
            final_error,
            dom_snapshot_path: None,
            html_snapshot_path: None,
        }
    }

    fn retry_with_healing(
        &self,
        row: &RowInput,
        step: &PlanStep,
        failure_kind: &FailureKind,
        attempts: &mut Vec<StepAttempt>,
    ) -> Option<std::result::Result<(), String>> {
        let primary = &step.primary_locator;
        let fallbacks = next_locator_candidate(primary, &step.fallback_locators);

        for (index, locator) in fallbacks.into_iter().enumerate() {
            let attempt_no = index + 2;
            let notes = format!(
                "healing retry via {:?} after {:?} using adapter {}",
                locator.strategy, failure_kind, self.base_url
            );

            if should_heal_successfully(row, step, &locator) {
                attempts.push(StepAttempt {
                    step_id: step.step_id.clone(),
                    status: JobStatus::Succeeded,
                    attempt_no,
                    locator_used: Some(locator),
                    failure_kind: None,
                    notes: Some(notes),
                    screenshot_path: None,
                });
                return Some(Ok(()));
            }

            attempts.push(StepAttempt {
                step_id: step.step_id.clone(),
                status: JobStatus::Failed,
                attempt_no,
                locator_used: Some(locator.clone()),
                failure_kind: Some(failure_kind.clone()),
                notes: Some(format!("{notes}; retry did not recover")),
                screenshot_path: None,
            });
        }

        Some(Err(format!(
            "step {} failed after healing attempts",
            step.step_id
        )))
    }
}

enum StepSimulation {
    Success(String),
    Failure(String),
}

fn simulate_step(step: &PlanStep, row: &RowInput) -> StepSimulation {
    match &step.action {
        ActionType::FillField { source_column } => {
            let value = row
                .values
                .get(source_column)
                .map(|value| value.as_str())
                .unwrap_or_default();

            if value.eq_ignore_ascii_case("__FAIL_LOCATOR__") {
                return StepSimulation::Failure("element not found for primary locator".to_string());
            }

            if value.eq_ignore_ascii_case("__DOM_CHANGED__") {
                return StepSimulation::Failure("dom changed after previous action".to_string());
            }

            StepSimulation::Success(format!("filled column {source_column}"))
        }
        ActionType::Submit => {
            if row
                .values
                .values()
                .any(|value| value.eq_ignore_ascii_case("__SUBMIT_TIMEOUT__"))
            {
                return StepSimulation::Failure("navigation timeout after submit".to_string());
            }

            StepSimulation::Success("submit action dispatched".to_string())
        }
        ActionType::Validate => {
            if row
                .values
                .values()
                .any(|value| value.eq_ignore_ascii_case("__VALIDATION_ERROR__"))
            {
                return StepSimulation::Failure("validation error detected on form".to_string());
            }

            StepSimulation::Success("validation checkpoint passed".to_string())
        }
        _ => StepSimulation::Success("pre/post action completed".to_string()),
    }
}

fn should_heal_successfully(row: &RowInput, step: &PlanStep, locator: &Locator) -> bool {
    match &step.action {
        ActionType::FillField { source_column } => {
            let value = row
                .values
                .get(source_column)
                .map(|value| value.as_str())
                .unwrap_or_default();

            if value.eq_ignore_ascii_case("__FAIL_LOCATOR__") {
                return matches!(locator.strategy, LocatorStrategy::Css | LocatorStrategy::XPath);
            }

            if value.eq_ignore_ascii_case("__DOM_CHANGED__") {
                return matches!(locator.strategy, LocatorStrategy::XPath);
            }

            true
        }
        ActionType::Submit => matches!(locator.strategy, LocatorStrategy::Text | LocatorStrategy::XPath),
        _ => true,
    }
}

fn is_meta_column(key: &str) -> bool {
    matches!(key, "target_url" | "url" | "profile_id")
}

fn sanitize_url(url: &str) -> String {
    url.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect()
}

fn title_case(value: &str) -> String {
    value
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
