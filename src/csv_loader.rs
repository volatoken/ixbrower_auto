use anyhow::{anyhow, Context, Result};
use csv::StringRecord;
use std::collections::BTreeMap;
use std::path::Path;

use crate::job::{BatchJob, RowInput};

pub fn load_batch_job(csv_path: &Path, requested_profile_id: Option<String>) -> Result<BatchJob> {
    let mut reader = csv::Reader::from_path(csv_path)
        .with_context(|| format!("failed to open CSV file: {}", csv_path.display()))?;

    let headers = reader
        .headers()
        .context("failed to read CSV headers")?
        .clone();

    if headers.is_empty() {
        return Err(anyhow!("CSV file does not contain any headers"));
    }

    let mut rows = Vec::new();
    let mut target_url = None;

    for (index, record) in reader.records().enumerate() {
        let record = record.with_context(|| format!("failed to read CSV row {}", index + 1))?;
        let values = record_to_map(&headers, &record);

        if target_url.is_none() {
            target_url = values
                .get("target_url")
                .cloned()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    values
                        .get("url")
                        .cloned()
                        .filter(|value| !value.trim().is_empty())
                });
        }

        rows.push(RowInput {
            row_id: format!("row_{:04}", index + 1),
            values,
        });
    }

    if rows.is_empty() {
        return Err(anyhow!("CSV file does not contain any data rows"));
    }

    let file_stem = csv_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("batch");

    Ok(BatchJob {
        job_id: format!("job_{file_stem}"),
        rows,
        target_url,
        requested_profile_id,
    })
}

fn record_to_map(headers: &StringRecord, record: &StringRecord) -> BTreeMap<String, String> {
    headers
        .iter()
        .zip(record.iter())
        .map(|(header, value)| (header.trim().to_string(), value.to_string()))
        .collect()
}
