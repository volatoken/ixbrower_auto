use std::collections::BTreeMap;

use crate::job::RowInput;

#[derive(Debug, Clone)]
pub struct AssignedRow {
    pub profile_key: String,
    pub resolved_profile_id: Option<String>,
    pub row: RowInput,
}

pub fn bucketize_assignments(
    assignments: Vec<AssignedRow>,
    worker_count: usize,
) -> Vec<Vec<(String, Vec<AssignedRow>)>> {
    let mut grouped: BTreeMap<String, Vec<AssignedRow>> = BTreeMap::new();
    for assignment in assignments {
        grouped
            .entry(assignment.profile_key.clone())
            .or_default()
            .push(assignment);
    }

    let worker_count = worker_count.max(1);
    let mut buckets = vec![Vec::new(); worker_count];
    for (index, (profile_key, rows)) in grouped.into_iter().enumerate() {
        buckets[index % worker_count].push((profile_key, rows));
    }
    buckets
}
