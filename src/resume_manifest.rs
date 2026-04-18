use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeManifest {
    pub source_report: String,
    pub resumed_report: String,
    pub merged_report: String,
    pub inherited_success_rows: usize,
    pub retried_rows: usize,
}
