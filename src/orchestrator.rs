use anyhow::Result;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::thread;

use crate::batch_summary::BatchSummary;
use crate::config::{AppConfig, OperationMode};
use crate::csv_loader::load_batch_job;
use crate::dev_browser::DevBrowserAdapter;
use crate::ixbrowser::{IxBrowserAdapter, IxBrowserSession};
use crate::job::{BatchJob, JobStatus};
use crate::page_schema::PageSchema;
use crate::plan::ExecutionPlan;
use crate::profile_queue::ProfileQueue;
use crate::random_data::build_preview_row;
use crate::result::{BatchRunReport, RowExecutionResult};
use crate::resume::apply_resume_filter;
use crate::site_profile::SiteProfile;
use crate::worker_pool::{bucketize_assignments, AssignedRow};

pub struct Orchestrator {
    config: AppConfig,
    ix_adapter: IxBrowserAdapter,
    dev_browser_adapter: DevBrowserAdapter,
    batch_job: BatchJob,
    run_job_id: String,
    site_profile: Option<SiteProfile>,
}

#[derive(Debug, Clone)]
struct WorkerOutcome {
    rows: Vec<RowExecutionResult>,
    sessions: Vec<IxBrowserSession>,
    first_session: Option<IxBrowserSession>,
    first_schema: Option<PageSchema>,
    first_plan: Option<ExecutionPlan>,
}

impl Orchestrator {
    pub fn from_config(config: AppConfig) -> Result<Self> {
        let site_profile = if let Some(path) = &config.site_profile_path {
            Some(SiteProfile::load_from_path(path)?)
        } else {
            None
        };
        let mut batch_job = match config.mode {
            OperationMode::AnalyzeOnly | OperationMode::FillPreviewNoSubmit => BatchJob::single_target(
                format!("job_{}", mode_slug(config.mode)),
                config.require_target_url()?.to_string(),
                config.profile_id.clone(),
            ),
            _ => {
                let mut batch_job =
                    load_batch_job(config.require_csv_path()?, config.profile_id.clone())?;
                if let Some(report_path) = &config.resume_from_report {
                    apply_resume_filter(&mut batch_job, report_path)?;
                }
                batch_job
            }
        };
        if batch_job.target_url.is_none() {
            batch_job.target_url = site_profile.as_ref().and_then(|profile| profile.target_url.clone());
        }

        let live_mode = matches!(
            config.mode,
            OperationMode::LiveOnce | OperationMode::AnalyzeOnly | OperationMode::FillPreviewNoSubmit
        );

        let ix_adapter = IxBrowserAdapter::new(
            config.ixbrowser_api_base.clone(),
            config.ixbrowser_api_token.clone(),
            if live_mode { false } else { config.dry_run },
        );
        let dev_browser_adapter = DevBrowserAdapter::new(
            config.dev_browser_adapter_base.clone(),
            if live_mode { false } else { config.dry_run },
        );
        let run_job_id = if config.resume_from_report.is_some() {
            format!("{}_resume", batch_job.job_id)
        } else {
            batch_job.job_id.clone()
        };

        Ok(Self {
            config,
            ix_adapter,
            dev_browser_adapter,
            batch_job,
            run_job_id,
            site_profile,
        })
    }

    pub fn run(&self) -> Result<BatchRunReport> {
        match self.config.mode {
            OperationMode::AnalyzeOnly => return self.run_analyze_only(),
            OperationMode::FillPreviewNoSubmit => return self.run_fill_preview_no_submit(),
            _ => {}
        }

        let mut assigned_rows = self.resolve_assigned_rows();
        if assigned_rows.is_empty() {
            return Ok(self.empty_report());
        }

        if matches!(self.config.mode, OperationMode::LiveOnce) {
            assigned_rows.truncate(1);
        }

        let distinct_profiles = assigned_rows
            .iter()
            .map(|assignment| assignment.profile_key.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            .max(1);
        let worker_count = self.config.workers.max(1).min(distinct_profiles);

        let worker_outcomes = if worker_count <= 1 {
            vec![process_assigned_rows(
                self.ix_adapter.clone(),
                self.dev_browser_adapter.clone(),
                assigned_rows,
                self.batch_job.target_url.clone(),
                self.site_profile.clone(),
            )]
        } else {
            let buckets = bucketize_assignments(assigned_rows, worker_count);
            thread::scope(|scope| {
                let mut handles = Vec::new();
                for bucket in buckets.into_iter().filter(|bucket| !bucket.is_empty()) {
                    let ix_adapter = self.ix_adapter.clone();
                    let dev_browser_adapter = self.dev_browser_adapter.clone();
                    let batch_target_url = self.batch_job.target_url.clone();
                    let site_profile = self.site_profile.clone();
                    handles.push(scope.spawn(move || {
                        let flat_rows = bucket
                            .into_iter()
                            .flat_map(|(_profile_key, rows)| rows.into_iter())
                            .collect::<Vec<_>>();
                        process_assigned_rows(
                            ix_adapter,
                            dev_browser_adapter,
                            flat_rows,
                            batch_target_url,
                            site_profile,
                        )
                    }));
                }

                handles
                    .into_iter()
                    .map(|handle| handle.join().expect("worker thread panicked"))
                    .collect::<Vec<_>>()
            })
        };

        let mut rows = Vec::new();
        let mut sessions_by_profile = BTreeMap::new();
        let mut first_session = None;
        let mut first_schema = None;
        let mut first_plan = None;

        for outcome in worker_outcomes {
            if first_session.is_none() {
                first_session = outcome.first_session.clone();
            }
            if first_schema.is_none() {
                first_schema = outcome.first_schema.clone();
            }
            if first_plan.is_none() {
                first_plan = outcome.first_plan.clone();
            }
            for session in outcome.sessions {
                sessions_by_profile
                    .entry(session.profile_id.clone())
                    .or_insert(session);
            }
            rows.extend(outcome.rows);
        }

        rows.sort_by(|left, right| left.row_id.cmp(&right.row_id));

        let overall_status = derive_batch_status(&rows);
        let close_profile_errors = if self.config.close_profile_after_run {
            sessions_by_profile
                .values()
                .filter_map(|session| {
                    let parsed_profile_id = match session.profile_id.parse::<i64>() {
                        Ok(value) => value,
                        Err(error) => {
                            return Some(format!("profile {}: {}", session.profile_id, error));
                        }
                    };

                    self.ix_adapter
                        .close_profile(parsed_profile_id)
                        .map(|_| ())
                        .map_err(|error| format!("profile {}: {}", session.profile_id, error))
                        .err()
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let primary_session = first_session.or_else(|| sessions_by_profile.values().next().cloned());
        let rows_per_profile = rows.iter().fold(BTreeMap::new(), |mut acc, row| {
            if let Some(profile_id) = &row.used_profile_id {
                *acc.entry(profile_id.clone()).or_insert(0) += 1;
            }
            acc
        });

        let batch_summary = BatchSummary {
            total_rows: rows.len(),
            succeeded_rows: rows
                .iter()
                .filter(|row| matches!(row.status, JobStatus::Succeeded))
                .count(),
            failed_rows: rows
                .iter()
                .filter(|row| matches!(row.status, JobStatus::Failed))
                .count(),
            partial_rows: rows
                .iter()
                .filter(|row| matches!(row.status, JobStatus::Partial))
                .count(),
            used_profile_id: primary_session.as_ref().map(|session| session.profile_id.clone()),
            debugger_endpoint: primary_session
                .as_ref()
                .map(|session| session.debugger_endpoint.clone()),
            rows_per_profile,
            closed_profile_after_run: self.config.close_profile_after_run,
            close_profile_error: if close_profile_errors.is_empty() {
                None
            } else {
                Some(close_profile_errors.join(" | "))
            },
        };

        let report_path = build_report_path(&self.config.output_dir, &self.run_job_id);

        Ok(BatchRunReport {
            job_id: self.run_job_id.clone(),
            status: overall_status,
            used_profile_id: primary_session.as_ref().map(|session| session.profile_id.clone()),
            site_profile_name: self.site_profile.as_ref().and_then(|profile| profile.name.clone()),
            resumed_from_report: self
                .config
                .resume_from_report
                .as_ref()
                .map(|path| path.display().to_string()),
            preview_input: None,
            page_schema: first_schema,
            execution_plan: first_plan,
            batch_summary: Some(batch_summary),
            rows,
            report_path,
        })
    }

    fn resolve_assigned_rows(&self) -> Vec<AssignedRow> {
        let mut profile_queue = ProfileQueue::new(
            self.config.profile_strategy,
            self.config.profile_ids.clone(),
            self.config
                .profile_id
                .clone()
                .or_else(|| self.batch_job.requested_profile_id.clone()),
        );

        self.batch_job
            .rows
            .iter()
            .cloned()
            .map(|row| {
                let resolved_profile_id = profile_queue.resolve_for_row(&row);
                let profile_key = resolved_profile_id
                    .clone()
                    .unwrap_or_else(|| "auto".to_string());
                AssignedRow {
                    profile_key,
                    resolved_profile_id,
                    row,
                }
            })
            .collect()
    }

    fn empty_report(&self) -> BatchRunReport {
        let report_path = build_report_path(&self.config.output_dir, &self.run_job_id);
        BatchRunReport {
            job_id: self.run_job_id.clone(),
            status: JobStatus::Succeeded,
            used_profile_id: None,
            site_profile_name: self.site_profile.as_ref().and_then(|profile| profile.name.clone()),
            resumed_from_report: self
                .config
                .resume_from_report
                .as_ref()
                .map(|path| path.display().to_string()),
            preview_input: None,
            page_schema: None,
            execution_plan: None,
            batch_summary: Some(BatchSummary {
                total_rows: 0,
                succeeded_rows: 0,
                failed_rows: 0,
                partial_rows: 0,
                used_profile_id: None,
                debugger_endpoint: None,
                rows_per_profile: BTreeMap::new(),
                closed_profile_after_run: false,
                close_profile_error: None,
            }),
            rows: Vec::new(),
            report_path,
        }
    }

    fn run_analyze_only(&self) -> Result<BatchRunReport> {
        let Some(assigned) = self.resolve_assigned_rows().into_iter().next() else {
            return Ok(self.empty_report());
        };
        let session = self
            .ix_adapter
            .bootstrap_session(assigned.resolved_profile_id.as_deref())?;
        let target_url = resolve_target_url(
            &assigned,
            self.batch_job.target_url.clone(),
            self.site_profile.as_ref(),
        );
        let schema = self
            .dev_browser_adapter
            .analyze_page(&target_url, &assigned.row, &session)?;
        let plan = self
            .dev_browser_adapter
            .generate_plan(&schema, self.site_profile.as_ref())?;
        let report_path = build_report_path(&self.config.output_dir, &self.run_job_id);

        Ok(BatchRunReport {
            job_id: self.run_job_id.clone(),
            status: JobStatus::Succeeded,
            used_profile_id: Some(session.profile_id.clone()),
            site_profile_name: self.site_profile.as_ref().and_then(|profile| profile.name.clone()),
            resumed_from_report: None,
            preview_input: None,
            page_schema: Some(schema),
            execution_plan: Some(plan),
            batch_summary: Some(BatchSummary {
                total_rows: 0,
                succeeded_rows: 0,
                failed_rows: 0,
                partial_rows: 0,
                used_profile_id: Some(session.profile_id.clone()),
                debugger_endpoint: Some(session.debugger_endpoint.clone()),
                rows_per_profile: BTreeMap::from([(session.profile_id.clone(), 1usize)]),
                closed_profile_after_run: false,
                close_profile_error: None,
            }),
            rows: Vec::new(),
            report_path,
        })
    }

    fn run_fill_preview_no_submit(&self) -> Result<BatchRunReport> {
        let Some(assigned) = self.resolve_assigned_rows().into_iter().next() else {
            return Ok(self.empty_report());
        };
        let session = self
            .ix_adapter
            .bootstrap_session(assigned.resolved_profile_id.as_deref())?;
        let target_url = resolve_target_url(
            &assigned,
            self.batch_job.target_url.clone(),
            self.site_profile.as_ref(),
        );
        let schema = self
            .dev_browser_adapter
            .analyze_page(&target_url, &assigned.row, &session)?;
        let plan = self
            .dev_browser_adapter
            .generate_plan(&schema, self.site_profile.as_ref())?;
        let preview_input = build_preview_row(&schema);
        let preview_plan = build_preview_plan(&plan);
        let mut result = self
            .dev_browser_adapter
            .execute_row(&preview_input, &preview_plan, &session)?;
        result.used_profile_id = Some(session.profile_id.clone());
        let report_path = build_report_path(&self.config.output_dir, &self.run_job_id);

        Ok(BatchRunReport {
            job_id: self.run_job_id.clone(),
            status: result.status.clone(),
            used_profile_id: Some(session.profile_id.clone()),
            site_profile_name: self.site_profile.as_ref().and_then(|profile| profile.name.clone()),
            resumed_from_report: None,
            preview_input: Some(preview_input),
            page_schema: Some(schema),
            execution_plan: Some(preview_plan),
            batch_summary: Some(BatchSummary {
                total_rows: 1,
                succeeded_rows: usize::from(matches!(result.status, JobStatus::Succeeded)),
                failed_rows: usize::from(matches!(result.status, JobStatus::Failed)),
                partial_rows: usize::from(matches!(result.status, JobStatus::Partial)),
                used_profile_id: Some(session.profile_id.clone()),
                debugger_endpoint: Some(session.debugger_endpoint.clone()),
                rows_per_profile: BTreeMap::from([(session.profile_id.clone(), 1usize)]),
                closed_profile_after_run: false,
                close_profile_error: None,
            }),
            rows: vec![result],
            report_path,
        })
    }
}

fn process_assigned_rows(
    ix_adapter: IxBrowserAdapter,
    dev_browser_adapter: DevBrowserAdapter,
    assigned_rows: Vec<AssignedRow>,
    batch_target_url: Option<String>,
    site_profile: Option<SiteProfile>,
) -> WorkerOutcome {
    let mut session_cache: HashMap<String, IxBrowserSession> = HashMap::new();
    let mut plan_cache: HashMap<String, (PageSchema, ExecutionPlan)> = HashMap::new();
    let mut rows = Vec::new();
    let mut first_session = None;
    let mut first_schema = None;
    let mut first_plan = None;

    for assigned in assigned_rows {
        if !session_cache.contains_key(&assigned.profile_key) {
            match ix_adapter.bootstrap_session(assigned.resolved_profile_id.as_deref()) {
                Ok(session) => {
                    if first_session.is_none() {
                        first_session = Some(session.clone());
                    }
                    session_cache.insert(assigned.profile_key.clone(), session);
                }
                Err(error) => {
                    rows.push(RowExecutionResult {
                        row_id: assigned.row.row_id.clone(),
                        status: JobStatus::Failed,
                        used_profile_id: assigned.resolved_profile_id.clone(),
                        step_attempts: Vec::new(),
                        final_error: Some(error.to_string()),
                        dom_snapshot_path: None,
                        html_snapshot_path: None,
                    });
                    continue;
                }
            }
        }

        let Some(session) = session_cache.get(&assigned.profile_key).cloned() else {
            rows.push(RowExecutionResult {
                row_id: assigned.row.row_id.clone(),
                status: JobStatus::Failed,
                used_profile_id: assigned.resolved_profile_id.clone(),
                step_attempts: Vec::new(),
                final_error: Some("session cache lookup failed".to_string()),
                dom_snapshot_path: None,
                html_snapshot_path: None,
            });
            continue;
        };

        let target_url = assigned
            .row
            .values
            .get("target_url")
            .filter(|value| !value.trim().is_empty())
            .cloned()
            .or_else(|| {
                assigned
                    .row
                    .values
                    .get("url")
                    .filter(|value| !value.trim().is_empty())
                    .cloned()
            })
            .or_else(|| site_profile.as_ref().and_then(|profile| profile.target_url.clone()))
            .or(batch_target_url.clone())
            .unwrap_or_else(|| "https://example.com/form".to_string());

        let plan_key = format!("{}::{}", assigned.profile_key, target_url);
        if !plan_cache.contains_key(&plan_key) {
            match dev_browser_adapter.analyze_page(&target_url, &assigned.row, &session) {
                Ok(schema) => match dev_browser_adapter.generate_plan(&schema, site_profile.as_ref()) {
                    Ok(plan) => {
                        if first_schema.is_none() {
                            first_schema = Some(schema.clone());
                        }
                        if first_plan.is_none() {
                            first_plan = Some(plan.clone());
                        }
                        plan_cache.insert(plan_key.clone(), (schema, plan));
                    }
                    Err(error) => {
                        rows.push(RowExecutionResult {
                            row_id: assigned.row.row_id.clone(),
                            status: JobStatus::Failed,
                            used_profile_id: Some(session.profile_id.clone()),
                            step_attempts: Vec::new(),
                            final_error: Some(error.to_string()),
                            dom_snapshot_path: None,
                            html_snapshot_path: None,
                        });
                        continue;
                    }
                },
                Err(error) => {
                    rows.push(RowExecutionResult {
                        row_id: assigned.row.row_id.clone(),
                        status: JobStatus::Failed,
                        used_profile_id: Some(session.profile_id.clone()),
                        step_attempts: Vec::new(),
                        final_error: Some(error.to_string()),
                        dom_snapshot_path: None,
                        html_snapshot_path: None,
                    });
                    continue;
                }
            }
        }

        let Some((_schema, plan)) = plan_cache.get(&plan_key) else {
            rows.push(RowExecutionResult {
                row_id: assigned.row.row_id.clone(),
                status: JobStatus::Failed,
                used_profile_id: Some(session.profile_id.clone()),
                step_attempts: Vec::new(),
                final_error: Some("execution plan missing from cache".to_string()),
                dom_snapshot_path: None,
                html_snapshot_path: None,
            });
            continue;
        };

        match dev_browser_adapter.execute_row(&assigned.row, plan, &session) {
            Ok(mut result) => {
                result.used_profile_id = Some(session.profile_id.clone());
                rows.push(result);
            }
            Err(error) => rows.push(RowExecutionResult {
                row_id: assigned.row.row_id.clone(),
                status: JobStatus::Failed,
                used_profile_id: Some(session.profile_id.clone()),
                step_attempts: Vec::new(),
                final_error: Some(error.to_string()),
                dom_snapshot_path: None,
                html_snapshot_path: None,
            }),
        }
    }

    WorkerOutcome {
        rows,
        sessions: session_cache.into_values().collect(),
        first_session,
        first_schema,
        first_plan,
    }
}

fn derive_batch_status(rows: &[RowExecutionResult]) -> JobStatus {
    let success_count = rows
        .iter()
        .filter(|row| matches!(row.status, JobStatus::Succeeded))
        .count();

    if success_count == rows.len() {
        JobStatus::Succeeded
    } else if success_count == 0 {
        JobStatus::Failed
    } else {
        JobStatus::Partial
    }
}

fn build_report_path(output_dir: &PathBuf, job_id: &str) -> PathBuf {
    output_dir.join(job_id).join("report.json")
}

fn build_preview_plan(plan: &ExecutionPlan) -> ExecutionPlan {
    let mut preview_plan = plan.clone();
    preview_plan.steps = preview_plan
        .steps
        .into_iter()
        .filter(|step| {
            !matches!(
                step.action,
                crate::plan::ActionType::Submit
                    | crate::plan::ActionType::Validate
                    | crate::plan::ActionType::Click
            )
        })
        .collect();
    preview_plan.plan_id = format!("{}_preview", plan.plan_id);
    preview_plan
}

fn resolve_target_url(
    row: &AssignedRow,
    batch_target_url: Option<String>,
    site_profile: Option<&SiteProfile>,
) -> String {
    row.row
        .values
        .get("target_url")
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .or_else(|| {
            row.row
                .values
                .get("url")
                .filter(|value| !value.trim().is_empty())
                .cloned()
        })
        .or_else(|| site_profile.and_then(|profile| profile.target_url.clone()))
        .or(batch_target_url)
        .unwrap_or_else(|| "https://example.com/form".to_string())
}

fn mode_slug(mode: OperationMode) -> &'static str {
    match mode {
        OperationMode::Run => "run",
        OperationMode::ProbeIx => "probe_ix",
        OperationMode::LiveOnce => "live_once",
        OperationMode::AnalyzeOnly => "analyze_only",
        OperationMode::FillPreviewNoSubmit => "fill_preview_no_submit",
    }
}
