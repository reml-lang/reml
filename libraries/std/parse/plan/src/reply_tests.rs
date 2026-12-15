use super::*;

mod before {
    use super::{PlanDiagnostic, PlanValue};
    #[derive(Clone, Debug)]
    pub(super) struct Reply {
        pub(super) value: Option<PlanValue>,
        pub(super) offset: usize,
        pub(super) consumed: bool,
        pub(super) committed: bool,
        pub(super) recovered: bool,
        pub(super) callback_failed: bool,
        pub(super) resource_limited: bool,
        pub(super) diagnostics: Vec<PlanDiagnostic>,
    }

    impl Reply {
        pub(super) fn success(value: PlanValue, start: usize, offset: usize) -> Self {
            Self {
                value: Some(value),
                offset,
                consumed: offset > start,
                committed: false,
                recovered: false,
                callback_failed: false,
                resource_limited: false,
                diagnostics: Vec::new(),
            }
        }

        pub(super) fn failure(diagnostic: PlanDiagnostic, start: usize, offset: usize) -> Self {
            Self {
                value: None,
                offset,
                consumed: offset > start,
                committed: false,
                recovered: false,
                callback_failed: false,
                resource_limited: false,
                diagnostics: vec![diagnostic],
            }
        }

        pub(super) fn resource(code: &str, offset: usize) -> Self {
            let mut reply = Self::failure(PlanDiagnostic::resource(code, offset), offset, offset);
            reply.resource_limited = true;
            reply
        }

        pub(super) fn is_success(&self) -> bool {
            self.value.is_some()
        }

        pub(super) fn inherit_prefix(&mut self, mut prefix: Reply) {
            self.consumed |= prefix.consumed;
            self.committed |= prefix.committed;
            self.recovered |= prefix.recovered;
            if !prefix.diagnostics.is_empty() {
                prefix.diagnostics.append(&mut self.diagnostics);
                self.diagnostics = prefix.diagnostics;
            }
        }

        pub(super) fn inherit_suffix(&mut self, mut suffix: Reply) {
            self.consumed |= suffix.consumed;
            self.committed |= suffix.committed;
            self.recovered |= suffix.recovered;
            self.diagnostics.append(&mut suffix.diagnostics);
        }
    }
}

fn current_projection(reply: &Reply) -> serde_json::Value {
    serde_json::json!([
        reply.value,
        reply.offset,
        reply.consumed,
        reply.committed,
        reply.recovered,
        reply.callback_failed,
        reply.resource_limited,
        reply.diagnostics
    ])
}

fn original_projection(reply: &before::Reply) -> serde_json::Value {
    serde_json::json!([
        reply.value,
        reply.offset,
        reply.consumed,
        reply.committed,
        reply.recovered,
        reply.callback_failed,
        reply.resource_limited,
        reply.diagnostics
    ])
}

fn pair(flags: u8, label: &str) -> (Reply, before::Reply) {
    let diagnostic = PlanDiagnostic::expected(label.to_owned(), 7);
    let mut current = Reply::failure(diagnostic.clone(), 4, 7);
    let mut old = before::Reply::failure(diagnostic, 4, 7);
    for (consumed, committed, recovered, callback_failed, resource_limited) in [
        (
            &mut current.consumed,
            &mut current.committed,
            &mut current.recovered,
            &mut current.callback_failed,
            &mut current.resource_limited,
        ),
        (
            &mut old.consumed,
            &mut old.committed,
            &mut old.recovered,
            &mut old.callback_failed,
            &mut old.resource_limited,
        ),
    ] {
        *consumed = flags & 1 != 0;
        *committed = flags & 2 != 0;
        *recovered = flags & 4 != 0;
        *callback_failed = flags & 8 != 0;
        *resource_limited = flags & 16 != 0;
    }
    if flags & 32 != 0 {
        current.value = Some(PlanValue::Unit);
        old.value = Some(PlanValue::Unit);
    }
    if flags & 64 != 0 {
        current.diagnostics.clear();
        old.diagnostics.clear();
    }
    (current, old)
}

#[test]
fn constructors_preserve_consumption_resource_and_success_flags() {
    for start in [0, 3, 8] {
        for end in [0, 3, 8] {
            let current = Reply::success(PlanValue::Int(42), start, end);
            let old = before::Reply::success(PlanValue::Int(42), start, end);
            assert_eq!(current_projection(&current), original_projection(&old));
            assert_eq!(current.is_success(), old.is_success());
            let current = Reply::failure(PlanDiagnostic::expected("終端", 8), start, end);
            let old = before::Reply::failure(PlanDiagnostic::expected("終端", 8), start, end);
            assert_eq!(current_projection(&current), original_projection(&old));
            assert_eq!(current.is_success(), old.is_success());
        }
        let current = Reply::resource("parse.resource.step_limit", start);
        let old = before::Reply::resource("parse.resource.step_limit", start);
        assert_eq!(current_projection(&current), original_projection(&old));
        assert!(current.resource_limited && !current.consumed);
    }
}

#[test]
fn prefix_suffix_move_diagnostics_in_order_and_keep_failure_ownership() {
    for flags in 0..128 {
        for other_flags in 0..128 {
            for prefix in [true, false] {
                let (mut current, mut old) = pair(flags, "自身");
                let (other, original_other) = pair(other_flags, "先行または後続");
                if prefix {
                    current.inherit_prefix(other);
                    old.inherit_prefix(original_other);
                } else {
                    current.inherit_suffix(other);
                    old.inherit_suffix(original_other);
                }
                assert_eq!(
                    current_projection(&current),
                    original_projection(&old),
                    "{flags}/{other_flags}/prefix={prefix}"
                );
                assert_eq!(current.is_success(), old.is_success());
                assert_eq!(current.callback_failed, flags & 8 != 0);
                assert_eq!(current.resource_limited, flags & 16 != 0);
            }
        }
    }
    let mut current = Reply::failure(PlanDiagnostic::expected("自身", 1), 0, 1);
    let prefix = Reply::failure(PlanDiagnostic::expected("先行", 0), 0, 0);
    current.inherit_prefix(prefix);
    let suffix = Reply::failure(PlanDiagnostic::expected("後続", 2), 1, 2);
    current.inherit_suffix(suffix);
    assert_eq!(
        current
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.expected[0].as_ref())
            .collect::<Vec<_>>(),
        ["先行", "自身", "後続"]
    );
}
