use anyhow::{anyhow, Result};
use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationMode {
    Run,
    ProbeIx,
    LiveOnce,
    AnalyzeOnly,
    FillPreviewNoSubmit,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileStrategy {
    Auto,
    Fixed,
    RoundRobin,
    RowValue,
}

#[derive(Parser, Debug, Clone)]
#[command(name = "ixbrower_auto")]
pub struct CliArgs {
    #[arg(long)]
    pub csv: Option<PathBuf>,

    #[arg(long)]
    pub target_url: Option<String>,

    #[arg(long, value_enum, default_value_t = OperationMode::Run)]
    pub mode: OperationMode,

    #[arg(long, default_value = "http://127.0.0.1:53200")]
    pub ixbrowser_api_base: String,

    #[arg(long, env = "IXBROWSER_API_TOKEN")]
    pub ixbrowser_api_token: Option<String>,

    #[arg(long, default_value = "http://127.0.0.1:8787")]
    pub dev_browser_adapter_base: String,

    #[arg(long, default_value = "./runs")]
    pub output_dir: PathBuf,

    #[arg(long, default_value_t = 1)]
    pub workers: usize,

    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    pub dry_run: bool,

    #[arg(long)]
    pub profile_id: Option<String>,

    #[arg(long, value_delimiter = ',')]
    pub profile_ids: Vec<String>,

    #[arg(long, value_enum, default_value_t = ProfileStrategy::Auto)]
    pub profile_strategy: ProfileStrategy,

    #[arg(long)]
    pub site_profile: Option<PathBuf>,

    #[arg(long)]
    pub resume_from_report: Option<PathBuf>,

    #[arg(long, default_value_t = false)]
    pub close_profile_after_run: bool,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub csv_path: Option<PathBuf>,
    pub target_url: Option<String>,
    pub mode: OperationMode,
    pub ixbrowser_api_base: String,
    pub ixbrowser_api_token: Option<String>,
    pub dev_browser_adapter_base: String,
    pub output_dir: PathBuf,
    pub workers: usize,
    pub dry_run: bool,
    pub profile_id: Option<String>,
    pub profile_ids: Vec<String>,
    pub profile_strategy: ProfileStrategy,
    pub site_profile_path: Option<PathBuf>,
    pub resume_from_report: Option<PathBuf>,
    pub close_profile_after_run: bool,
}

impl CliArgs {
    pub fn into_app_config(self) -> AppConfig {
        AppConfig {
            csv_path: self.csv,
            target_url: self.target_url,
            mode: self.mode,
            ixbrowser_api_base: self.ixbrowser_api_base,
            ixbrowser_api_token: self.ixbrowser_api_token,
            dev_browser_adapter_base: self.dev_browser_adapter_base,
            output_dir: self.output_dir,
            workers: self.workers.max(1),
            dry_run: self.dry_run,
            profile_id: self.profile_id,
            profile_ids: self
                .profile_ids
                .into_iter()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .collect(),
            profile_strategy: self.profile_strategy,
            site_profile_path: self.site_profile,
            resume_from_report: self.resume_from_report,
            close_profile_after_run: self.close_profile_after_run,
        }
    }
}

impl AppConfig {
    pub fn require_csv_path(&self) -> Result<&PathBuf> {
        self.csv_path.as_ref().ok_or_else(|| {
            anyhow!("--csv is required for mode {:?}", self.mode)
        })
    }

    pub fn require_target_url(&self) -> Result<&str> {
        self.target_url
            .as_deref()
            .ok_or_else(|| anyhow!("--target-url is required for mode {:?}", self.mode))
    }
}
