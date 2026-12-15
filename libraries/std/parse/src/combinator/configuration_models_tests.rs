//! Compares configuration defaults and public callback, clone, and ownership behavior with the original models.
use super::*;
use std::sync::atomic::AtomicUsize;
impl AutoWhitespaceConfig {
    fn before_default() -> Self {
        Self {
            profile: None,
            layout: None,
            strategy: AutoWhitespaceStrategy::PreferRunConfig,
        }
    }
}
impl<T> ExprOpLevel<T> {
    fn before_default() -> Self {
        Self {
            prefix: Vec::new(),
            postfix: Vec::new(),
            infixl: Vec::new(),
            infixr: Vec::new(),
            infixn: Vec::new(),
            ternary: Vec::new(),
        }
    }
}
impl ExprBuilderConfig {
    fn before_default() -> Self {
        Self {
            space: None,
            operand_label: None,
            commit_style: ExprCommit::Preserve,
        }
    }
}
struct NonClone;
#[test]
fn default_models_preserve_empty_lists_copy_strategies_and_noncloneable_types() {
    let old = AutoWhitespaceConfig::before_default();
    let current = AutoWhitespaceConfig::default();
    assert_eq!(format!("{old:?}"), format!("{current:?}"));
    assert!(current.profile.is_none());
    assert!(current.layout.is_none());
    assert_eq!(current.strategy, AutoWhitespaceStrategy::PreferRunConfig);
    let old = ExprBuilderConfig::before_default();
    let current = ExprBuilderConfig::default();
    assert_eq!(old.space.is_none(), current.space.is_none());
    assert_eq!(old.operand_label, current.operand_label);
    assert_eq!(old.commit_style, current.commit_style);
    assert!(current.space.is_none());
    assert!(current.operand_label.is_none());
    assert_eq!(current.commit_style, ExprCommit::Preserve);
    let old = ExprOpLevel::<NonClone>::before_default();
    let current = ExprOpLevel::<NonClone>::default();
    assert_eq!(
        (
            old.prefix.len(),
            old.postfix.len(),
            old.infixl.len(),
            old.infixr.len(),
            old.infixn.len(),
            old.ternary.len()
        ),
        (0, 0, 0, 0, 0, 0)
    );
    assert_eq!(
        (
            current.prefix.len(),
            current.postfix.len(),
            current.infixl.len(),
            current.infixr.len(),
            current.infixn.len(),
            current.ternary.len()
        ),
        (0, 0, 0, 0, 0, 0)
    );
    assert_eq!(
        (
            current.prefix.capacity(),
            current.postfix.capacity(),
            current.infixl.capacity(),
            current.infixr.capacity(),
            current.infixn.capacity(),
            current.ternary.capacity()
        ),
        (0, 0, 0, 0, 0, 0)
    );
    for strategy in [
        AutoWhitespaceStrategy::PreferRunConfig,
        AutoWhitespaceStrategy::ForceProfile,
        AutoWhitespaceStrategy::NoLexBridge,
    ] {
        let copied = strategy;
        assert_eq!(strategy, copied);
    }
    for commit in [ExprCommit::Preserve, ExprCommit::CommitOperators] {
        let copied = commit;
        assert_eq!(commit, copied);
    }
    assert!(std::any::type_name::<AutoWhitespaceConfig>()
        .contains("parse::combinator::AutoWhitespaceConfig"));
    assert!(
        std::any::type_name::<ExprOpLevel<NonClone>>().contains("parse::combinator::ExprOpLevel")
    );
}
struct CountDrop(Arc<AtomicUsize>);
impl Drop for CountDrop {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
fn unit_parser(raw: u32, drops: Arc<AtomicUsize>) -> Parser<()> {
    let marker = CountDrop(drops);
    Parser::with_id(ParserId::from_raw(raw), move |state| {
        let _ = &marker;
        Reply::Ok {
            value: (),
            span: empty_span(state.input()),
            consumed: false,
            committed: false,
            rest: state.input().clone(),
        }
    })
}
#[test]
fn configuration_clones_share_parser_and_copy_layout_and_label_until_final_release() {
    for strategy in [
        AutoWhitespaceStrategy::PreferRunConfig,
        AutoWhitespaceStrategy::ForceProfile,
        AutoWhitespaceStrategy::NoLexBridge,
    ] {
        let drops = Arc::new(AtomicUsize::new(0));
        let parser = unit_parser(17, drops.clone());
        let weak = Arc::downgrade(&parser.f);
        let cfg = AutoWhitespaceConfig {
            profile: Some(parser),
            layout: Some(LayoutProfile {
                indent_token: "β\0".into(),
                dedent_token: "".into(),
                newline_token: " a ".into(),
                offside: true,
                allow_mixed_tabs: false,
            }),
            strategy,
        };
        let cloned = cfg.clone();
        assert_eq!(format!("{cfg:?}"), format!("{cloned:?}"));
        assert_eq!(weak.strong_count(), 2);
        assert!(Arc::ptr_eq(
            &cfg.profile.as_ref().unwrap().f,
            &cloned.profile.as_ref().unwrap().f
        ));
        assert_eq!(
            cfg.profile.as_ref().unwrap().id(),
            cloned.profile.as_ref().unwrap().id()
        );
        assert_ne!(
            cfg.layout.as_ref().unwrap().indent_token.as_ptr(),
            cloned.layout.as_ref().unwrap().indent_token.as_ptr()
        );
        drop(cfg);
        assert_eq!(weak.strong_count(), 1);
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        drop(cloned);
        assert_eq!(weak.strong_count(), 0);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
    }
    for commit in [ExprCommit::Preserve, ExprCommit::CommitOperators] {
        let drops = Arc::new(AtomicUsize::new(0));
        let parser = unit_parser(0, drops.clone());
        let weak = Arc::downgrade(&parser.f);
        let cfg = ExprBuilderConfig {
            space: Some(parser),
            operand_label: Some("β\0".into()),
            commit_style: commit,
        };
        let cloned = cfg.clone();
        assert!(Arc::ptr_eq(
            &cfg.space.as_ref().unwrap().f,
            &cloned.space.as_ref().unwrap().f
        ));
        assert_eq!(cloned.space.as_ref().unwrap().id().as_u32(), 0);
        assert_eq!(cloned.commit_style, commit);
        assert_eq!(cloned.operand_label.as_deref(), Some("β\0"));
        assert_ne!(
            cfg.operand_label.as_ref().unwrap().as_ptr(),
            cloned.operand_label.as_ref().unwrap().as_ptr()
        );
        assert_eq!(weak.strong_count(), 2);
        drop(cfg);
        assert_eq!(drops.load(Ordering::SeqCst), 0);
        drop(cloned);
        assert_eq!(weak.strong_count(), 0);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
    }
}
#[derive(Debug)]
struct Value {
    number: i64,
    clones: Arc<AtomicUsize>,
}
impl Clone for Value {
    fn clone(&self) -> Self {
        self.clones.fetch_add(1, Ordering::SeqCst);
        Self {
            number: self.number,
            clones: self.clones.clone(),
        }
    }
}
#[test]
fn operator_level_clones_share_callbacks_preserve_order_and_do_not_clone_values() {
    let clones = Arc::new(AtomicUsize::new(0));
    let drops = Arc::new(AtomicUsize::new(0));
    let marker = CountDrop(drops.clone());
    let unary: UnaryOp<Value> = Arc::new(move |mut value| {
        let _ = &marker;
        value.number += 1;
        value
    });
    let marker = CountDrop(drops.clone());
    let binary: BinaryOp<Value> = Arc::new(move |mut left, right| {
        let _ = &marker;
        left.number += right.number;
        left
    });
    let marker = CountDrop(drops.clone());
    let ternary: TernaryBuild<Value> = Arc::new(move |mut first, second, third| {
        let _ = &marker;
        first.number += second.number + third.number;
        first
    });
    let unary_weak = Arc::downgrade(&unary);
    let binary_weak = Arc::downgrade(&binary);
    let ternary_weak = Arc::downgrade(&ternary);
    let up = ok(unary.clone());
    let bp = ok(binary.clone());
    let head = unit_parser(17, Arc::new(AtomicUsize::new(0)));
    let mid = unit_parser(u32::MAX, Arc::new(AtomicUsize::new(0)));
    let mut level = ExprOpLevel {
        prefix: vec![up.clone(), up.clone()],
        postfix: vec![up.clone()],
        infixl: vec![bp.clone()],
        infixr: vec![bp.clone(), bp.clone()],
        infixn: vec![bp.clone()],
        ternary: vec![TernaryOp {
            head,
            mid,
            build: ternary.clone(),
        }],
    };
    let copied = level.clone();
    assert_eq!(clones.load(Ordering::SeqCst), 0);
    for (old, new) in [&level.prefix, &level.postfix]
        .into_iter()
        .zip([&copied.prefix, &copied.postfix])
    {
        assert_eq!(old.len(), new.len());
        assert_ne!(old.as_ptr(), new.as_ptr());
        for (a, b) in old.iter().zip(new) {
            assert_eq!(a.id(), b.id());
            assert!(Arc::ptr_eq(&a.f, &b.f));
        }
    }
    for (old, new) in [&level.infixl, &level.infixr, &level.infixn]
        .into_iter()
        .zip([&copied.infixl, &copied.infixr, &copied.infixn])
    {
        assert_eq!(old.len(), new.len());
        for (a, b) in old.iter().zip(new) {
            assert_eq!(a.id(), b.id());
            assert!(Arc::ptr_eq(&a.f, &b.f));
        }
    }
    let old = &level.ternary[0];
    let new = &copied.ternary[0];
    assert!(Arc::ptr_eq(&old.head.f, &new.head.f));
    assert!(Arc::ptr_eq(&old.mid.f, &new.mid.f));
    assert!(Arc::ptr_eq(&old.build, &new.build));
    let value = |number| Value {
        number,
        clones: clones.clone(),
    };
    assert_eq!(unary(value(1)).number, 2);
    assert_eq!(binary(value(2), value(3)).number, 5);
    assert_eq!((new.build)(value(1), value(2), value(3)).number, 6);
    assert_eq!(clones.load(Ordering::SeqCst), 0);
    level.prefix.clear();
    assert_eq!(copied.prefix.len(), 2);
    drop(level);
    drop(copied);
    drop(up);
    drop(bp);
    drop(unary);
    drop(binary);
    drop(ternary);
    assert_eq!(
        (
            unary_weak.strong_count(),
            binary_weak.strong_count(),
            ternary_weak.strong_count()
        ),
        (0, 0, 0)
    );
    assert_eq!(drops.load(Ordering::SeqCst), 3);
}
