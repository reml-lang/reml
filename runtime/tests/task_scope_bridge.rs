use std::sync::{Mutex, OnceLock};

use reml_runtime::runtime::task_scope;

fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .expect("task scope test lock")
}

#[test]
fn task_scope_bridge_reports_empty_snapshot_and_stats() {
    let _guard = test_lock();
    let scope_id = task_scope::begin(Some("tests.runtime.task_scope_bridge"));
    assert_ne!(scope_id, 0, "scope id should be non-zero");

    task_scope::enter(scope_id);
    let snapshot = task_scope::snapshot(scope_id).expect("snapshot should exist");
    assert_eq!(snapshot.total, 0, "empty scope should have no tasks");
    assert_eq!(
        snapshot.completed, 0,
        "empty scope should have no completed tasks"
    );
    assert_eq!(
        snapshot.pending, 0,
        "empty scope should have no pending tasks"
    );
    task_scope::leave(scope_id);

    let stats = task_scope::cleanup_stats(scope_id).expect("cleanup stats should exist");
    assert_eq!(stats.joined, 0, "empty scope should have no joined tasks");
    assert_eq!(
        stats.cancelled, 0,
        "empty scope should have no cancelled tasks"
    );
    assert_eq!(stats.leaked, 0, "empty scope should have no leaked tasks");

    task_scope::end(scope_id);
}
