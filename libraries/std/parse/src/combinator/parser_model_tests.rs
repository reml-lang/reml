//! Parser construction, cloning, Debug, and callback lifetimes.
use super::*;
use std::sync::atomic::AtomicUsize;
#[test]
fn parser_clone_preserves_identity_and_fresh_ids_are_unique() {
    let parser = ok(1_i64);
    let cloned = parser.clone();
    assert_eq!(parser.id(), cloned.id());
    assert_ne!(ParserId::fresh(), ParserId::fresh());
}
