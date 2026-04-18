mod artifacts;
mod batch_summary;
mod config;
mod csv_loader;
mod dev_browser;
mod healing;
mod ixbrowser;
mod ix_models;
mod job;
mod orchestrator;
mod output;
mod page_schema;
mod plan;
mod profile_queue;
mod probe;
mod random_data;
mod report_merge;
mod result;
mod resume;
mod resume_manifest;
mod retry;
mod site_profile;
mod site_validation;
mod worker_pool;

use anyhow::Result;
use clap::Parser;

use config::{CliArgs, OperationMode};
use ixbrowser::IxBrowserAdapter;
use orchestrator::Orchestrator;
use probe::{IxProbeOpenResult, ProbeReport};

fn main() -> Result<()> {
    let cli = CliArgs::parse();
    let app_config = cli.into_app_config();

    match app_config.mode {
        OperationMode::ProbeIx => {
            println!("[1/3] Initializing official iXBrowser API client...");
            let adapter = IxBrowserAdapter::new(
                app_config.ixbrowser_api_base.clone(),
                app_config.ixbrowser_api_token.clone(),
                false,
            );

            println!("[2/3] Probing profile-list / profile-opened-list / native-client-profile-opened-list...");
            let profiles = adapter.get_profile_list(1, 10)?;
            let opened_profiles = adapter.get_opened_profile_list()?;
            let native_opened_profiles = adapter.get_native_opened_profile_list()?;
            let requested_profile_open = if let Some(profile_id) = &app_config.profile_id {
                Some(IxProbeOpenResult {
                    requested_profile_id: profile_id.clone(),
                    session: adapter.open_profile(profile_id.parse::<i64>()?)?,
                })
            } else {
                None
            };

            let report = ProbeReport {
                api_base: adapter.api_base().to_string(),
                profile_total: profiles.total,
                profiles: profiles.data,
                opened_profiles,
                native_opened_profiles,
                requested_profile_open,
                report_path: app_config.output_dir.join("ix_probe").join("ix_probe_report.json"),
            };

            println!("[3/3] Writing probe report...");
            output::write_probe_report(&report)?;
            println!("Done. Probe report file: {}", report.report_path.display());
        }
        OperationMode::Run
        | OperationMode::LiveOnce
        | OperationMode::AnalyzeOnly
        | OperationMode::FillPreviewNoSubmit => {
            println!("[1/4] Loading orchestrator configuration...");
            println!("[2/4] Initializing adapters and batch job...");

            let orchestrator = Orchestrator::from_config(app_config)?;

            println!("[3/4] Running orchestration flow...");
            let report = orchestrator.run()?;

            println!("[4/4] Writing output report...");
            output::write_report(&report)?;

            println!("Done. Report file: {}", report.report_path.display());
        }
    }
    Ok(())
}
