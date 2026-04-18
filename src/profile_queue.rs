use std::collections::BTreeMap;

use crate::config::ProfileStrategy;
use crate::job::RowInput;

#[derive(Debug, Clone)]
pub struct ProfileQueue {
    strategy: ProfileStrategy,
    configured_profiles: Vec<String>,
    fallback_profile_id: Option<String>,
    round_robin_index: usize,
}

impl ProfileQueue {
    pub fn new(
        strategy: ProfileStrategy,
        configured_profiles: Vec<String>,
        fallback_profile_id: Option<String>,
    ) -> Self {
        let mut seen = BTreeMap::new();
        for profile_id in configured_profiles
            .into_iter()
            .filter(|value| !value.trim().is_empty())
        {
            seen.entry(profile_id.clone()).or_insert(profile_id);
        }

        Self {
            strategy,
            configured_profiles: seen.into_values().collect(),
            fallback_profile_id: fallback_profile_id.filter(|value| !value.trim().is_empty()),
            round_robin_index: 0,
        }
    }

    pub fn resolve_for_row(&mut self, row: &RowInput) -> Option<String> {
        let row_profile_id = row
            .values
            .get("profile_id")
            .filter(|value| !value.trim().is_empty())
            .cloned();

        match self.strategy {
            ProfileStrategy::Auto => row_profile_id.or_else(|| self.next_default_profile()),
            ProfileStrategy::Fixed => self.first_default_profile().or(row_profile_id),
            ProfileStrategy::RoundRobin => row_profile_id.or_else(|| self.next_default_profile()),
            ProfileStrategy::RowValue => row_profile_id.or_else(|| self.first_default_profile()),
        }
    }
    fn first_default_profile(&self) -> Option<String> {
        self.configured_profiles
            .first()
            .cloned()
            .or_else(|| self.fallback_profile_id.clone())
    }

    fn next_default_profile(&mut self) -> Option<String> {
        if self.configured_profiles.is_empty() {
            return self.fallback_profile_id.clone();
        }

        let index = self.round_robin_index % self.configured_profiles.len();
        self.round_robin_index = (self.round_robin_index + 1) % self.configured_profiles.len();
        self.configured_profiles.get(index).cloned()
    }
}
