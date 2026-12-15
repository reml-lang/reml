//! Writes the complete JSON decision to stdout while the entry point retains ownership.
use reml_contracts::promotion::PromotionDecisionDocument;

pub(super) fn emit(decision: &PromotionDecisionDocument) {
    println!(
        "{}",
        serde_json::to_string_pretty(decision).expect("promotion decision must serialize")
    );
}
