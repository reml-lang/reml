//! Preserves span start and entry order, deduplication by entry and span, and fixitSafe counts.
use serde_json::Value;

pub(super) fn sort_and_dedup(occurrences: &mut Vec<Value>) {
    occurrences.sort_by_key(|occurrence| {
        (
            occurrence
                .pointer("/span/start")
                .and_then(serde_json::Value::as_u64),
            occurrence
                .get("compatibilityEntryId")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned),
        )
    });
    occurrences.dedup_by(|left, right| {
        left.get("compatibilityEntryId") == right.get("compatibilityEntryId")
            && left.get("span") == right.get("span")
    });
}

pub(super) fn fixit_safe(occurrences: &[Value]) -> usize {
    occurrences
        .iter()
        .filter(|occurrence| {
            occurrence
                .get("fixitSafe")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        })
        .count()
}
