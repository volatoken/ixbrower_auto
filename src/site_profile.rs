use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SiteProfile {
    pub name: Option<String>,
    pub target_url: Option<String>,
    #[serde(default)]
    pub stable_wait_selectors: Vec<String>,
    #[serde(default)]
    pub success_selectors: Vec<String>,
    #[serde(default)]
    pub error_selectors: Vec<String>,
}

impl SiteProfile {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("failed to read site profile: {}", path.display()))?;
        serde_json::from_str(&content)
            .with_context(|| format!("failed to parse site profile JSON: {}", path.display()))
    }
}
