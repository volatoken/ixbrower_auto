use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchJob {
    pub job_id: String,
    pub rows: Vec<RowInput>,
    pub target_url: Option<String>,
    pub requested_profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RowInput {
    pub row_id: String,
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum JobStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Partial,
}

impl RowInput {
    pub fn new(row_id: impl Into<String>, values: BTreeMap<String, String>) -> Self {
        Self {
            row_id: row_id.into(),
            values,
        }
    }
}

impl BatchJob {
    pub fn single_target(
        job_id: impl Into<String>,
        target_url: impl Into<String>,
        requested_profile_id: Option<String>,
    ) -> Self {
        let target_url = target_url.into();
        let mut values = BTreeMap::new();
        values.insert("target_url".to_string(), target_url.clone());

        Self {
            job_id: job_id.into(),
            rows: vec![RowInput::new("row_0001", values)],
            target_url: Some(target_url),
            requested_profile_id,
        }
    }
}
