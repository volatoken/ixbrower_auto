use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiEnvelope<T> {
    pub error: ApiError,
    pub data: T,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: i32,
    pub message: String,
    pub time: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileListData {
    pub total: usize,
    pub data: Vec<ProfileSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub profile_id: i64,
    pub site_url: Option<String>,
    pub name: Option<String>,
    pub note: Option<String>,
    pub color: Option<String>,
    pub group_id: Option<i64>,
    pub group_name: Option<String>,
    #[serde(flatten)]
    pub extra: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenedProfile {
    pub profile_id: i64,
    pub last_opened_user: Option<String>,
    pub last_opened_time: Option<String>,
    #[serde(flatten)]
    pub extra: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenProfileData {
    pub debugging_address: String,
    pub debugging_port: i64,
    pub profile_id: i64,
    pub pid: Option<i64>,
    pub ws: Option<String>,
    pub webdriver: Option<String>,
    pub gateway: Option<String>,
    #[serde(flatten)]
    pub extra: Value,
}
