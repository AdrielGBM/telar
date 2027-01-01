//! What the actions panel lists of the calls the mounted preview's callbacks received.

use telar::preview::ActionCall;

/// The calls whose name or arguments contain `filter`, ignoring case, newest first. A blank filter keeps every call.
pub(super) fn matching(calls: &[ActionCall], filter: &str) -> Vec<ActionCall> {
    let filter = filter.trim().to_lowercase();
    calls
        .iter()
        .rev()
        .filter(|call| {
            filter.is_empty()
                || call.name.to_lowercase().contains(&filter)
                || call
                    .args
                    .iter()
                    .any(|arg| arg.to_lowercase().contains(&filter))
        })
        .cloned()
        .collect()
}
