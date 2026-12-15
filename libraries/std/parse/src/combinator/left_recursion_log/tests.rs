//! Original left-recursion logging implementation and public memo alias contracts.
use super::super::*;
use std::sync::atomic::AtomicUsize;
fn before_left_recursion_log_enabled(cache: &OnceLock<bool>) -> bool {
    *cache.get_or_init(|| {
        let value = env::var("REML_LEFT_RECURSION_LOG").unwrap_or_default();
        matches!(
            value.as_str(),
            "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
        )
    })
}
fn before_left_recursion_log_with<F>(message: F)
where
    F: FnOnce() -> String,
{
    if left_recursion_log_enabled() {
        eprintln!("{}", message());
    }
}
fn before_left_recursion_meta_label(state: &ParseState, id: ParserId) -> String {
    state
        .meta_registry()
        .get(id)
        .map(|meta| format!(" name={} kind={:?}", meta.name, meta.kind))
        .unwrap_or_default()
}
use super::{emit, enabled, meta_label};
fn expectation() -> bool {
    matches!(
        env::var("REML_LEFT_RECURSION_LOG")
            .unwrap_or_default()
            .as_str(),
        "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
    )
}
#[test]
fn readonly_log_cache_preserves_environment_selection_fixed_values_and_sharing() {
    let old = OnceLock::new();
    let current = OnceLock::new();
    assert_eq!(before_left_recursion_log_enabled(&old), enabled(&current));
    assert_eq!(current.get(), Some(&expectation()));
    for fixed in [false, true] {
        let old = OnceLock::from(fixed);
        let current = OnceLock::from(fixed);
        assert_eq!(before_left_recursion_log_enabled(&old), enabled(&current));
        assert_eq!(enabled(&current), fixed);
    }
    let cache = Arc::new(OnceLock::new());
    let expected = expectation();
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let cache = cache.clone();
            std::thread::spawn(move || assert_eq!(enabled(&cache), expected))
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(cache.get(), Some(&expected));
    assert_eq!(Arc::strong_count(&cache), 1);
}
struct CountDrop(Arc<AtomicUsize>);
impl Drop for CountDrop {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
#[test]
fn log_message_evaluates_once_when_enabled_and_releases_captures_on_every_path() {
    for active in [false, true] {
        for panics in [false, true] {
            let calls = Arc::new(AtomicUsize::new(0));
            let drops = Arc::new(AtomicUsize::new(0));
            let marker = CountDrop(drops.clone());
            let counted = calls.clone();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                emit(active, move || {
                    let _ = &marker;
                    counted.fetch_add(1, Ordering::SeqCst);
                    assert!(!panics, "logger fixture panic");
                    "遅延β\0".into()
                })
            }));
            assert_eq!(outcome.is_err(), active && panics);
            assert_eq!(calls.load(Ordering::SeqCst), usize::from(active));
            assert_eq!(drops.load(Ordering::SeqCst), 1);
        }
    }
}
#[test]
fn parser_log_label_borrows_only_metadata_and_preserves_names_kinds_and_unknown_ids() {
    let mut state = ParseState::new("β", RunConfig::default());
    for (id, name, kind) in [
        (0, "", ParserMetaKind::Rule),
        (17, "β\0", ParserMetaKind::Token),
        (u32::MAX, " a ", ParserMetaKind::Symbol),
    ] {
        state.register_meta(ParserId::from_raw(id), kind, name.into(), None);
    }
    let snapshot = format!("{state:?}");
    for id in [0, 1, 17, u32::MAX] {
        let id = ParserId::from_raw(id);
        assert_eq!(
            before_left_recursion_meta_label(&state, id),
            meta_label(state.meta_registry(), id)
        );
        assert_eq!(
            left_recursion_meta_label(&state, id),
            meta_label(state.meta_registry(), id)
        );
    }
    assert_eq!(meta_label(state.meta_registry(), ParserId::from_raw(1)), "");
    assert_eq!(
        meta_label(state.meta_registry(), ParserId::from_raw(17)),
        " name=β\0 kind=Token"
    );
    assert_eq!(format!("{state:?}"), snapshot);
}
struct MemoValue {
    serial: usize,
    drops: Arc<AtomicUsize>,
}
impl Drop for MemoValue {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}
#[test]
fn public_memo_aliases_preserve_id_offset_keys_type_erased_owners_and_single_release() {
    assert_eq!(LEFT_RECURSION_MESSAGE, "left recursion");
    let drops = Arc::new(AtomicUsize::new(0));
    let mut table = MemoTable::new();
    for (serial, (id, offset)) in [(0, 0), (0, 1), (u32::MAX, usize::MAX)]
        .into_iter()
        .enumerate()
    {
        let key: MemoKey = (ParserId::from_raw(id), offset);
        let value: MemoEntry = Box::new(MemoValue {
            serial,
            drops: drops.clone(),
        });
        assert!(table.insert(key, value).is_none());
    }
    assert_eq!(table.len(), 3);
    let value = table.remove(&(ParserId::from_raw(0), 1)).unwrap();
    assert!(value.downcast_ref::<String>().is_none());
    let value = value.downcast::<MemoValue>().ok().unwrap();
    assert_eq!(value.serial, 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(value);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    drop(table);
    assert_eq!(drops.load(Ordering::SeqCst), 3);
}
#[test]
fn fresh_process_left_recursion_cache_and_lazy_logging_preserve_boolean_rules() {
    let expected = expectation();
    assert_eq!(left_recursion_log_enabled(), expected);
    assert_eq!(LEFT_RECURSION_LOG_ENABLED.get(), Some(&expected));
    let calls = AtomicUsize::new(0);
    before_left_recursion_log_with(|| {
        calls.fetch_add(1, Ordering::SeqCst);
        "cmr-lr-before".into()
    });
    left_recursion_log_with(|| {
        calls.fetch_add(1, Ordering::SeqCst);
        "cmr-lr-current".into()
    });
    assert_eq!(calls.load(Ordering::SeqCst), if expected { 2 } else { 0 });
    assert_eq!(left_recursion_log_enabled(), expected);
}
