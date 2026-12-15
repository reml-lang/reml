//! Parser construction, cloning, Debug, and callback lifetimes.
use super::*;
use std::sync::atomic::AtomicUsize;
impl<T> Parser<T> {
    fn before_clone(&self) -> Self {
        Self {
            id: self.id,
            f: Arc::clone(&self.f),
        }
    }
}
impl<T> Parser<T> {
    fn before_fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parser").field("id", &self.id).finish()
    }
}
impl<T: Clone + Send + Sync + 'static> Parser<T> {
    fn before_new<F>(f: F) -> Self
    where
        F: Fn(&mut ParseState) -> Reply<T> + Send + Sync + 'static,
    {
        Self {
            id: ParserId::fresh(),
            f: Arc::new(f),
        }
    }
    fn before_with_id<F>(id: ParserId, f: F) -> Self
    where
        F: Fn(&mut ParseState) -> Reply<T> + Send + Sync + 'static,
    {
        Self { id, f: Arc::new(f) }
    }
    fn before_id(&self) -> ParserId {
        self.id
    }
}
#[test]
fn parser_clone_preserves_identity_and_fresh_ids_are_unique() {
    let parser = ok(1_i64);
    let cloned = parser.clone();
    assert_eq!(parser.id(), cloned.id());
    assert_ne!(ParserId::fresh(), ParserId::fresh());
}
struct BeforeDebug<'a, T>(&'a Parser<T>);
impl<T> fmt::Debug for BeforeDebug<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.before_fmt(f)
    }
}
struct CountDrop(Arc<AtomicUsize>);
impl Drop for CountDrop {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
fn callback(
    calls: Arc<AtomicUsize>,
    drops: Arc<AtomicUsize>,
    case: usize,
) -> impl Fn(&mut ParseState) -> Reply<String> + Send + Sync {
    let marker = CountDrop(drops);
    move |state| {
        let _ = &marker;
        calls.fetch_add(1, Ordering::SeqCst);
        let start = state.input().clone();
        if case & 1 == 0 {
            let rest = start.advance(2);
            state.set_input(rest.clone());
            Reply::Ok {
                value: "β\0".into(),
                span: start.span_to(&rest),
                consumed: true,
                committed: case & 2 != 0,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("拒否", start.position()).with_code("parser-model.fixture"),
                consumed: case & 2 != 0,
                committed: true,
            }
        }
    }
}
#[test]
fn parser_construction_clone_and_debug_preserve_id_callback_sharing_and_release() {
    for raw in [0, 1, 17, u32::MAX] {
        for case in 0..4 {
            let id = ParserId::from_raw(raw);
            let old_calls = Arc::new(AtomicUsize::new(0));
            let new_calls = Arc::new(AtomicUsize::new(0));
            let old_drops = Arc::new(AtomicUsize::new(0));
            let new_drops = Arc::new(AtomicUsize::new(0));
            let old =
                Parser::before_with_id(id, callback(old_calls.clone(), old_drops.clone(), case));
            let new = Parser::with_id(id, callback(new_calls.clone(), new_drops.clone(), case));
            assert_eq!(old.before_id(), new.id());
            assert_eq!(new.id(), id);
            assert_eq!(format!("{:?}", BeforeDebug(&old)), format!("{new:?}"));
            assert_eq!(
                format!("{new:?}"),
                format!("Parser {{ id: ParserId({raw}) }}")
            );
            assert_eq!(old_calls.load(Ordering::SeqCst), 0);
            assert_eq!(new_calls.load(Ordering::SeqCst), 0);
            let old_weak = Arc::downgrade(&old.f);
            let new_weak = Arc::downgrade(&new.f);
            assert_eq!(new_weak.strong_count(), 1);
            let old_clone = old.before_clone();
            let new_clone = new.clone();
            assert!(Arc::ptr_eq(&new.f, &new_clone.f));
            assert_eq!(new.id(), new_clone.id());
            assert_eq!((old_weak.strong_count(), new_weak.strong_count()), (2, 2));
            drop(old);
            drop(new);
            assert_eq!(
                (
                    old_drops.load(Ordering::SeqCst),
                    new_drops.load(Ordering::SeqCst)
                ),
                (0, 0)
            );
            for _ in 0..2 {
                let mut old_state = ParseState::new("β\n", RunConfig::default());
                let mut new_state = ParseState::new("β\n", RunConfig::default());
                let old_reply = old_clone.parse(&mut old_state);
                let new_reply = new_clone.parse(&mut new_state);
                assert_eq!(format!("{old_reply:?}"), format!("{new_reply:?}"));
                assert_eq!(format!("{old_state:?}"), format!("{new_state:?}"));
            }
            assert_eq!(
                (
                    old_calls.load(Ordering::SeqCst),
                    new_calls.load(Ordering::SeqCst)
                ),
                (2, 2)
            );
            drop(old_clone);
            drop(new_clone);
            assert_eq!((old_weak.strong_count(), new_weak.strong_count()), (0, 0));
            assert_eq!(
                (
                    old_drops.load(Ordering::SeqCst),
                    new_drops.load(Ordering::SeqCst)
                ),
                (1, 1)
            );
        }
    }
}
#[derive(Debug)]
struct ValueClone(Arc<AtomicUsize>);
impl Clone for ValueClone {
    fn clone(&self) -> Self {
        self.0.fetch_add(1, Ordering::SeqCst);
        Self(self.0.clone())
    }
}
#[test]
fn fresh_parsers_share_callback_without_running_it_or_cloning_values() {
    let calls = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let clones = Arc::new(AtomicUsize::new(0));
    let marker = CountDrop(drops.clone());
    let count = calls.clone();
    let values = clones.clone();
    let parser = Parser::new(move |state| {
        let _ = &marker;
        count.fetch_add(1, Ordering::SeqCst);
        Reply::Ok {
            value: ValueClone(values.clone()),
            span: empty_span(state.input()),
            consumed: false,
            committed: false,
            rest: state.input().clone(),
        }
    });
    let old_calls = Arc::new(AtomicUsize::new(0));
    let old_drops = Arc::new(AtomicUsize::new(0));
    let old = Parser::before_new(callback(old_calls.clone(), old_drops.clone(), 0));
    assert_ne!(parser.id(), old.id());
    assert_eq!(old_calls.load(Ordering::SeqCst), 0);
    drop(old);
    assert_eq!(old_drops.load(Ordering::SeqCst), 1);
    let weak = Arc::downgrade(&parser.f);
    let id = parser.id();
    let workers: Vec<_> = (0..8).map(|_| parser.clone()).collect();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(clones.load(Ordering::SeqCst), 0);
    assert_eq!(weak.strong_count(), 9);
    let threads: Vec<_> = workers
        .into_iter()
        .map(|worker| {
            std::thread::spawn(move || {
                assert_eq!(worker.id(), id);
                let mut state = ParseState::new("", RunConfig::default());
                assert!(matches!(worker.parse(&mut state), Reply::Ok { .. }));
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    assert_eq!(calls.load(Ordering::SeqCst), 8);
    assert_eq!(weak.strong_count(), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(parser);
    assert_eq!(weak.strong_count(), 0);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    assert!(std::any::type_name::<Parser<String>>().contains("parse::combinator::Parser"));
}
