use std::collections::BTreeMap;

use crate::job::JobStatus;
use crate::result::{BatchRunReport, RowExecutionResult};

pub fn merge_reports(previous: &BatchRunReport, current: &BatchRunReport) -> BatchRunReport {
    let mut rows_by_id: BTreeMap<String, RowExecutionResult> = previous
        .rows
        .iter()
        .cloned()
        .map(|row| (row.row_id.clone(), row))
        .collect();

    for row in &current.rows {
        rows_by_id.insert(row.row_id.clone(), row.clone());
    }

    let rows = rows_by_id.into_values().collect::<Vec<_>>();
    let succeeded_rows = rows
        .iter()
        .filter(|row| matches!(row.status, JobStatus::Succeeded))
        .count();
    let failed_rows = rows
        .iter()
        .filter(|row| matches!(row.status, JobStatus::Failed))
        .count();
    let partial_rows = rows
        .iter()
        .filter(|row| matches!(row.status, JobStatus::Partial))
        .count();

    let status = if rows.is_empty() || succeeded_rows == rows.len() {
        JobStatus::Succeeded
    } else if succeeded_rows == 0 {
        JobStatus::Failed
    } else {
        JobStatus::Partial
    };

    let mut merged = current.clone();
    merged.status = status;
    merged.rows = rows;
    if let Some(summary) = &mut merged.batch_summary {
        summary.total_rows = merged.rows.len();
        summary.succeeded_rows = succeeded_rows;
        summary.failed_rows = failed_rows;
        summary.partial_rows = partial_rows;
    }
    merged
}
