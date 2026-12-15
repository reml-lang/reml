//! Local state and finalization for proof witnesses.
mod sealing;
mod traits;
pub(super) use sealing::seal_match_coverage_witnesses;
pub(super) use traits::{trait_witness_for_call, trait_witness_from_proof};
