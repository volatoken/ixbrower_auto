use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::ixbrowser::IxBrowserSession;
use crate::ix_models::{OpenedProfile, ProfileSummary};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeReport {
    pub api_base: String,
    pub profile_total: usize,
    pub profiles: Vec<ProfileSummary>,
    pub opened_profiles: Vec<OpenedProfile>,
    pub native_opened_profiles: serde_json::Value,
    pub requested_profile_open: Option<IxProbeOpenResult>,
    #[serde(skip)]
    pub report_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IxProbeOpenResult {
    pub requested_profile_id: String,
    pub session: IxBrowserSession,
}
