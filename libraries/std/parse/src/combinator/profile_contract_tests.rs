//! Groups the preserved contract tests by the behavior they cover and retains their bodies, expectations, and shared helpers.

use super::*;

#[test]
fn parser_profile_counters_saturate_on_overflow() {
    let mut observer = ParseObserver::new(true, None);
    observer.profile.packrat_hits = u64::MAX;
    observer.profile.packrat_misses = u64::MAX;
    observer.profile.backtracks = u64::MAX;
    observer.profile.recoveries = u64::MAX;
    observer.profile.left_recursion_guard_hits = u64::MAX;
    observer.record_packrat_hit();
    observer.record_packrat_miss();
    observer.record_backtrack();
    observer.record_recovery();
    observer.record_left_recursion_guard();
    let (profile, _) = observer.finalize(usize::MAX).expect("enabled profile");
    assert_eq!(profile.packrat_hits, u64::MAX);
    assert_eq!(profile.packrat_misses, u64::MAX);
    assert_eq!(profile.backtracks, u64::MAX);
    assert_eq!(profile.recoveries, u64::MAX);
    assert_eq!(profile.left_recursion_guard_hits, u64::MAX);
    assert_eq!(profile.memo_entries, usize::MAX);
}
