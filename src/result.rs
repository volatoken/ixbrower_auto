use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::batch_summary::BatchSummary;
use crate::job::{JobStatus, RowInput};
use crate::page_schema::{Locator, PageSchema};
use crate::plan::ExecutionPlan;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRunReport {
    pub job_id: String,
    pub status: JobStatus,
    pub used_profile_id: Option<String>,
    #[serde(default)]
    pub site_profile_name: Option<String>,
    #[serde(default)]
    pub resumed_from_report: Option<String>,
    #[serde(default)]
    pub preview_input: Option<RowInput>,
    pub page_schema: Option<PageSchema>,
    pub execution_plan: Option<ExecutionPlan>,
    pub batch_summary: Option<BatchSummary>,
    pub rows: Vec<RowExecutionResult>,
    #[serde(skip)]
    pub report_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RowExecutionResult {
    pub row_id: String,
    pub status: JobStatus,
    pub used_profile_id: Option<String>,
    pub step_attempts: Vec<StepAttempt>,
    pub final_error: Option<String>,
    pub dom_snapshot_path: Option<String>,
    pub html_snapshot_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepAttempt {
    pub step_id: String,
    pub status: JobStatus,
    pub attempt_no: usize,
    pub locator_used: Option<Locator>,
    pub failure_kind: Option<FailureKind>,
    pub notes: Option<String>,
    pub screenshot_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FailureKind {
    ElementNotFound,
    ElementDetached,
    NotClickable,
    ValidationError,
    NavigationTimeout,
    WrongElementMatched,
    DomChanged,
    Unknown,
}
