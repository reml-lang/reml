use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use reml_runtime::io::{
    close, watch, watch_with_limits, IoErrorKind, WatchEvent, WatchLimits, WatcherAuditSnapshot,
};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn watch_reports_create_and_delete_events() {
    let prev_backend = std::env::var("REML_WATCHER_BACKEND").ok();
    std::env::set_var("REML_WATCHER_BACKEND", "poll");
    let temp_dir = tempdir().expect("tempdir should create directory");
    let watch_path = temp_dir.path().to_path_buf();
    let file_path = watch_path.join("sample.txt");

    let (tx_raw, rx) = mpsc::channel();
    let tx = Arc::new(Mutex::new(tx_raw));
    let callback_tx = Arc::clone(&tx);
    let watcher = watch(vec![watch_path.clone()], move |event| {
        if let Ok(sender) = callback_tx.lock() {
            sender.send(event).ok();
        }
    })
    .expect("watch should initialize");
    let handle = watcher.handle();
    // Give the backend watcher time to start before we trigger filesystem events.
    thread::sleep(Duration::from_millis(200));

    fs::copy(simple_case_fixture("initial.txt"), &file_path).expect("copy fixture file");
    thread::sleep(Duration::from_millis(100));
    fs::write(&file_path, "updated text").expect("update sample file");
    thread::sleep(Duration::from_millis(50));
    fs::remove_file(&file_path).expect("remove sample file");

    let mut collected: Vec<WatchEvent> = Vec::new();
    let mut seen_created = false;
    let mut seen_deleted = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) && (!seen_created || !seen_deleted) {
        if let Ok(event) = rx.recv_timeout(Duration::from_millis(200)) {
            if matches!(
                event,
                WatchEvent::Created(ref path)
                    if path.file_name().is_some_and(|name| name == "sample.txt")
            ) {
                seen_created = true;
            }
            if matches!(
                event,
                WatchEvent::Deleted(ref path)
                    if path.file_name().is_some_and(|name| name == "sample.txt")
            ) {
                seen_deleted = true;
            }
            collected.push(event);
        }
    }

    assert!(seen_created, "expected created event, got {collected:?}");
    assert!(seen_deleted, "expected deleted event, got {collected:?}");

    close(watcher).expect("watcher should close");
    let snapshot = handle.audit_snapshot();
    assert!(
        snapshot.total_events >= 2,
        "audit snapshot should contain at least 2 events"
    );
    persist_watcher_audit_report("simple_case", &snapshot);
    if let Some(prev_backend) = prev_backend {
        std::env::set_var("REML_WATCHER_BACKEND", prev_backend);
    } else {
        std::env::remove_var("REML_WATCHER_BACKEND");
    }
}

#[test]
fn watch_with_limits_rejects_invalid_path() {
    let invalid_path = PathBuf::from("/non-existent/watch/path");
    let limits = WatchLimits::default();

    let error = watch_with_limits(vec![invalid_path.clone()], limits, |_| {})
        .expect_err("watch should fail");
    assert_eq!(error.kind(), IoErrorKind::InvalidInput);
}

#[test]
fn concurrent_closes_wait_for_the_running_callback_and_discard_waiting_events() {
    let directory = tempdir().unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let release_rx = Mutex::new(release_rx);
    let watcher = watch_with_limits(
        [directory.path()],
        WatchLimits {
            event_queue_capacity: 1,
            max_events_per_second: Some(1),
            ..WatchLimits::default()
        },
        move |_| {
            entered_tx.send(()).unwrap();
            let _ = release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5));
        },
    )
    .unwrap();
    fs::write(directory.path().join("start"), "first").unwrap();
    entered_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    for index in 0..8 {
        fs::write(directory.path().join(index.to_string()), "waiting").unwrap();
    }
    let handle = watcher.handle();
    handle.request_stop();

    let (started_tx, started_rx) = mpsc::channel();
    let (closed_tx, closed_rx) = mpsc::channel();
    let closers: Vec<_> = (0..2)
        .map(|_| {
            let handle = handle.clone();
            let started = started_tx.clone();
            let closed = closed_tx.clone();
            thread::spawn(move || {
                started.send(()).unwrap();
                closed.send(handle.close()).unwrap();
            })
        })
        .collect();
    for _ in 0..2 {
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    }
    assert!(closed_rx.recv_timeout(Duration::from_millis(100)).is_err());
    release_tx.send(()).unwrap();
    for closer in closers {
        closed_rx
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap();
        closer.join().unwrap();
    }
    assert!(entered_rx.try_recv().is_err());
}

fn simple_case_fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/watcher/simple_case")
        .join(relative)
}

fn persist_watcher_audit_report(case: &str, snapshot: &WatcherAuditSnapshot) {
    if snapshot.is_empty() {
        return;
    }
    let metadata = snapshot.clone().into_metadata();
    let entry = json!({
        "case": case,
        "metadata": metadata,
    });
    let output_path = repo_root().join("reports/spec-audit/ch3/io_watcher-simple_case.jsonl");
    if let Some(parent) = output_path.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            eprintln!("failed to create audit directory: {err}");
            return;
        }
    }
    if let Err(err) = fs::write(&output_path, format!("{}\n", entry)) {
        eprintln!("failed to persist watcher audit report at {output_path:?}: {err}");
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(1)
        .map(Path::to_path_buf)
        .expect("ランタイムの親ディレクトリが見つかりません")
}
