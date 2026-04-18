use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

use crate::result::BatchRunReport;

pub fn write_batch_artifacts(report: &BatchRunReport) -> Result<()> {
    let job_dir = report
        .report_path
        .parent()
        .context("report path does not have a parent directory")?;

    if let Some(schema) = &report.page_schema {
        let path = job_dir.join("schema.json");
        fs::write(&path, serde_json::to_string_pretty(schema)?)
            .with_context(|| format!("failed to write {}", path.display()))?;

        if !schema.analysis_notes.is_empty()
            || schema.current_step_title.is_some()
            || !schema.next_step_hints.is_empty()
        {
            let analysis_path = job_dir.join("analysis_notes.json");
            let analysis_payload = serde_json::json!({
                "page_heading": schema.page_heading,
                "current_step_title": schema.current_step_title,
                "next_step_hints": schema.next_step_hints,
                "analysis_notes": schema.analysis_notes,
            });
            fs::write(&analysis_path, serde_json::to_string_pretty(&analysis_payload)?)
                .with_context(|| format!("failed to write {}", analysis_path.display()))?;
        }
    }

    if let Some(plan) = &report.execution_plan {
        let path = job_dir.join("execution_plan.json");
        fs::write(&path, serde_json::to_string_pretty(plan)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
    }

    if let Some(summary) = &report.batch_summary {
        let path = job_dir.join("batch_summary.json");
        fs::write(&path, serde_json::to_string_pretty(summary)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
    }

    let rows_dir = job_dir.join("rows");
    fs::create_dir_all(&rows_dir)
        .with_context(|| format!("failed to create row artifact dir: {}", rows_dir.display()))?;

    for row in &report.rows {
        let row_dir = rows_dir.join(&row.row_id);
        fs::create_dir_all(&row_dir)
            .with_context(|| format!("failed to create row dir: {}", row_dir.display()))?;

        let row_result_path = row_dir.join("result.json");
        fs::write(&row_result_path, serde_json::to_string_pretty(row)?)
            .with_context(|| format!("failed to write {}", row_result_path.display()))?;

        let step_attempts_path = row_dir.join("step_attempts.json");
        fs::write(&step_attempts_path, serde_json::to_string_pretty(&row.step_attempts)?)
            .with_context(|| format!("failed to write {}", step_attempts_path.display()))?;

        if let Some(error) = &row.final_error {
            let failure_path = row_dir.join("failure.txt");
            fs::write(&failure_path, error)
                .with_context(|| format!("failed to write {}", failure_path.display()))?;
        }

        if let Some(path) = &row.dom_snapshot_path {
            copy_if_exists(path, &row_dir.join("dom_snapshot.txt"))?;
        }

        if let Some(path) = &row.html_snapshot_path {
            copy_if_exists(path, &row_dir.join("page_html.html"))?;
        }

        for attempt in &row.step_attempts {
            if let Some(path) = &attempt.screenshot_path {
                let filename = Path::new(path)
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("failure.png");
                copy_if_exists(path, &row_dir.join(filename))?;
            }
        }
    }

    Ok(())
}

fn copy_if_exists(source: &str, destination: &Path) -> Result<()> {
    let source_path = Path::new(source);
    if source_path.exists() {
        fs::copy(source_path, destination).with_context(|| {
            format!(
                "failed to copy artifact from {} to {}",
                source_path.display(),
                destination.display()
            )
        })?;
    }
    Ok(())
}
