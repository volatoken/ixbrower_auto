use anyhow::{Context, Result};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::job::BatchJob;
use crate::job::JobStatus;
use crate::result::BatchRunReport;

pub fn apply_resume_filter(batch_job: &mut BatchJob, report_path: &Path) -> Result<()> {
    let content = fs::read_to_string(report_path)
        .with_context(|| format!("failed to read resume report: {}", report_path.display()))?;
    let previous = serde_json::from_str::<BatchRunReport>(&content)
        .with_context(|| format!("failed to parse resume report: {}", report_path.display()))?;

    let failed_rows = previous
        .rows
        .iter()
        .filter(|row| !matches!(row.status, JobStatus::Succeeded))
        .map(|row| row.row_id.clone())
        .collect::<HashSet<_>>();

    batch_job
        .rows
        .retain(|row| failed_rows.contains(&row.row_id));

    Ok(())
}
