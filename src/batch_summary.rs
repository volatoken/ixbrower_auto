use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchSummary {
    pub total_rows: usize,
    pub succeeded_rows: usize,
    pub failed_rows: usize,
    pub partial_rows: usize,
    pub used_profile_id: Option<String>,
    pub debugger_endpoint: Option<String>,
    #[serde(default)]
    pub rows_per_profile: BTreeMap<String, usize>,
    pub closed_profile_after_run: bool,
    pub close_profile_error: Option<String>,
}
