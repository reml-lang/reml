//! Original left-recursion logging implementation and public memo alias contracts.
use super::super::*;
use super::{emit, enabled, meta_label};
use std::sync::atomic::AtomicUsize;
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
