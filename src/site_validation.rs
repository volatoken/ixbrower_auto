use crate::site_profile::SiteProfile;

pub fn resolve_stable_wait_selectors(site_profile: Option<&SiteProfile>) -> Vec<String> {
    if let Some(profile) = site_profile {
        if !profile.stable_wait_selectors.is_empty() {
            return profile.stable_wait_selectors.clone();
        }
    }

    vec!["form".to_string(), "body".to_string()]
}

pub fn resolve_success_selectors(site_profile: Option<&SiteProfile>) -> Vec<String> {
    if let Some(profile) = site_profile {
        if !profile.success_selectors.is_empty() {
            return profile.success_selectors.clone();
        }
    }

    vec![".success".to_string(), "[role='status']".to_string()]
}

pub fn resolve_error_selectors(site_profile: Option<&SiteProfile>) -> Vec<String> {
    if let Some(profile) = site_profile {
        if !profile.error_selectors.is_empty() {
            return profile.error_selectors.clone();
        }
    }

    vec![
        ".error".to_string(),
        ".field-error".to_string(),
        "[aria-invalid='true']".to_string(),
        "[role='alert']".to_string(),
    ]
}
