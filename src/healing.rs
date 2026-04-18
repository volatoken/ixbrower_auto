use crate::page_schema::{Locator, LocatorStrategy};
use crate::result::FailureKind;

pub fn classify_failure(message: &str) -> FailureKind {
    let lower = message.to_lowercase();
    if lower.contains("not found") {
        FailureKind::ElementNotFound
    } else if lower.contains("detached") {
        FailureKind::ElementDetached
    } else if lower.contains("clickable") || lower.contains("covered") {
        FailureKind::NotClickable
    } else if lower.contains("validation") {
        FailureKind::ValidationError
    } else if lower.contains("timeout") {
        FailureKind::NavigationTimeout
    } else if lower.contains("dom changed") {
        FailureKind::DomChanged
    } else {
        FailureKind::Unknown
    }
}

pub fn next_locator_candidate(primary: &Locator, fallbacks: &[Locator]) -> Vec<Locator> {
    let mut ordered = vec![primary.clone()];
    ordered.extend_from_slice(fallbacks);
    ordered.sort_by_key(locator_rank);
    ordered
}

fn locator_rank(locator: &Locator) -> usize {
    match locator.strategy {
        LocatorStrategy::DataTestId => 0,
        LocatorStrategy::Id => 1,
        LocatorStrategy::Name => 2,
        LocatorStrategy::Label => 3,
        LocatorStrategy::Placeholder => 4,
        LocatorStrategy::Css => 5,
        LocatorStrategy::XPath => 6,
        LocatorStrategy::Text => 7,
    }
}
