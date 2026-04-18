use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSchema {
    pub page_signature: String,
    pub url: String,
    #[serde(default)]
    pub page_heading: Option<String>,
    #[serde(default)]
    pub current_step_title: Option<String>,
    #[serde(default)]
    pub next_step_hints: Vec<String>,
    #[serde(default)]
    pub analysis_notes: Vec<String>,
    pub forms: Vec<FormSchema>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormSchema {
    pub form_id: String,
    pub name: Option<String>,
    pub fields: Vec<FieldDescriptor>,
    pub submit_buttons: Vec<ActionableElement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldDescriptor {
    pub field_id: String,
    pub semantic_name: Option<String>,
    pub label: Option<String>,
    pub placeholder: Option<String>,
    #[serde(default)]
    pub inference_reason: Option<String>,
    pub input_kind: InputKind,
    pub primary_locator: Locator,
    pub fallback_locators: Vec<Locator>,
    pub confidence_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionableElement {
    pub element_id: String,
    pub text: Option<String>,
    pub role: Option<String>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub candidate_score: Option<f32>,
    pub primary_locator: Locator,
    pub fallback_locators: Vec<Locator>,
    pub confidence_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Locator {
    pub strategy: LocatorStrategy,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LocatorStrategy {
    DataTestId,
    Id,
    Name,
    Label,
    Placeholder,
    Css,
    XPath,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InputKind {
    Text,
    TextArea,
    Select,
    Checkbox,
    Radio,
    Unknown,
}
