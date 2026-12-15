//! Collects the JSON fields of parser compatibility diagnostics.
use reml_syntax::parser::CompatibilitySyntaxOccurrence;
use serde_json::Value;

pub(super) fn collect(compatibility_syntax: &[CompatibilitySyntaxOccurrence]) -> Vec<Value> {
    compatibility_syntax
        .iter()
        .map(|occurrence| {
            serde_json::json!({
                "compatibilityEntryId": occurrence.compatibility_entry_id,
                "canonicalEntryId": occurrence.canonical_entry_id,
                "role": format!("{:?}", occurrence.role),
                "spelling": occurrence.spelling,
                "span": {"start": occurrence.span.start, "end": occurrence.span.end},
                "canonicalReplacement": occurrence.canonical_replacement,
                "fixitSafe": occurrence.fixit_safe,
            })
        })
        .collect::<Vec<_>>()
}
