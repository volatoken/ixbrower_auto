use serde::{Deserialize, Serialize};

use crate::page_schema::{Locator, LocatorStrategy};
use crate::retry::RetryPolicy;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPlan {
    pub plan_id: String,
    pub page_signature: Option<String>,
    #[serde(default)]
    pub stable_wait_selectors: Vec<String>,
    #[serde(default)]
    pub success_selectors: Vec<String>,
    #[serde(default)]
    pub error_selectors: Vec<String>,
    pub steps: Vec<PlanStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    pub step_id: String,
    pub action: ActionType,
    pub target_name: String,
    pub primary_locator: Locator,
    pub fallback_locators: Vec<Locator>,
    pub locator_strategy: LocatorStrategy,
    pub retry_policy: RetryPolicy,
    pub healing_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ActionType {
    OpenPage,
    WaitStable,
    FillField { source_column: String },
    SelectOption { source_column: String },
    ToggleCheck { source_column: String },
    Click,
    Submit,
    Validate,
}
