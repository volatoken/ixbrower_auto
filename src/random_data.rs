use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::job::RowInput;
use crate::page_schema::{FieldDescriptor, InputKind, PageSchema};

pub fn build_preview_row(schema: &PageSchema) -> RowInput {
    let mut values = BTreeMap::new();
    values.insert("target_url".to_string(), schema.url.clone());

    for field in schema.forms.iter().flat_map(|form| form.fields.iter()) {
        let key = field
            .semantic_name
            .clone()
            .unwrap_or_else(|| field.field_id.clone());
        values.insert(key, preview_value_for_field(field));
    }

    RowInput::new("row_preview_0001", values)
}

fn preview_value_for_field(field: &FieldDescriptor) -> String {
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0);
    let semantic = field
        .semantic_name
        .as_deref()
        .unwrap_or(field.field_id.as_str())
        .to_ascii_lowercase();

    if semantic.contains("email") {
        return format!("preview{}@example.test", seed % 10_000);
    }
    if semantic.contains("password") || semantic.contains("pass") {
        return format!("T3st!{}Aa", seed % 10_000);
    }
    if semantic.contains("first") && semantic.contains("name") {
        return "PreviewFirst".to_string();
    }
    if semantic.contains("last") && semantic.contains("name") {
        return "PreviewLast".to_string();
    }
    if semantic.contains("name") {
        return "PreviewUser".to_string();
    }
    if semantic.contains("phone") || semantic.contains("mobile") {
        return format!("555{:07}", seed % 10_000_000);
    }
    if semantic.contains("day") {
        return "12".to_string();
    }
    if semantic.contains("month") {
        return "5".to_string();
    }
    if semantic.contains("year") {
        return "1998".to_string();
    }
    if semantic.contains("birth") || semantic.contains("dob") {
        return "1998-05-12".to_string();
    }
    if semantic.contains("country") {
        return "United States".to_string();
    }
    if semantic.contains("user") {
        return format!("previewuser{}", seed % 10_000);
    }

    match field.input_kind {
        InputKind::Checkbox => "true".to_string(),
        InputKind::Radio => "true".to_string(),
        InputKind::Select => "1".to_string(),
        _ => format!("preview{}", seed % 10_000),
    }
}
