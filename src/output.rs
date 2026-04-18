use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

use crate::artifacts::write_batch_artifacts;
use crate::probe::ProbeReport;
use crate::report_merge::merge_reports;
use crate::resume_manifest::ResumeManifest;
use crate::result::BatchRunReport;

pub fn write_report(report: &BatchRunReport) -> Result<()> {
    if let Some(parent) = report.report_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create output directory: {}", parent.display()))?;
    }

    let content = serde_json::to_string_pretty(report).context("failed to serialize report")?;
    fs::write(&report.report_path, content)
        .with_context(|| format!("failed to write report: {}", report.report_path.display()))?;

    write_batch_artifacts(report)?;
    write_resume_outputs(report)?;

    Ok(())
}

pub fn write_probe_report(report: &ProbeReport) -> Result<()> {
    write_json_file(&report.report_path, report).map(|_| ())
}

pub fn write_json_file<T: serde::Serialize>(path: &Path, value: &T) -> Result<PathBuf> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create output directory: {}", parent.display()))?;
    }

    let content = serde_json::to_string_pretty(value).context("failed to serialize JSON output")?;
    fs::write(path, content)
        .with_context(|| format!("failed to write JSON output: {}", path.display()))?;

    Ok(path.to_path_buf())
}

fn write_resume_outputs(report: &BatchRunReport) -> Result<()> {
    let Some(source_report) = &report.resumed_from_report else {
        return Ok(());
    };

    let previous_content = fs::read_to_string(source_report)
        .with_context(|| format!("failed to read source resume report: {source_report}"))?;
    let previous = serde_json::from_str::<BatchRunReport>(&previous_content)
        .with_context(|| format!("failed to parse source resume report: {source_report}"))?;

    let merged = merge_reports(&previous, report);
    let parent_dir = report
        .report_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("report path has no parent directory"))?;
    let merged_report_path = parent_dir.join("merged_report.json");
    write_json_file(&merged_report_path, &merged)?;

    let inherited_success_rows = previous
        .rows
        .iter()
        .filter(|row| matches!(row.status, crate::job::JobStatus::Succeeded))
        .count();
    let manifest = ResumeManifest {
        source_report: source_report.clone(),
        resumed_report: report.report_path.display().to_string(),
        merged_report: merged_report_path.display().to_string(),
        inherited_success_rows,
        retried_rows: report.rows.len(),
    };

    write_json_file(&parent_dir.join("resume_manifest.json"), &manifest)?;
    Ok(())
}
