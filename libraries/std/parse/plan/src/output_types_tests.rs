use super::*;

mod before {
    use super::*;
    pub(super) fn verify_output_types(plan: &ParserPlan) -> Result<(), PlanDiagnostic> {
        let mut inferred = vec![None; plan.nodes.len()];
        for node in 0..plan.nodes.len() {
            if let Err(mut diagnostic) = infer(plan, node, &mut inferred) {
                diagnostic
                    .context
                    .push(format!("node:{node}:{}", plan.nodes[node].operation_name()).into());
                return Err(diagnostic);
            }
        }
        Ok(())
    }

    fn compatible(expected: ValueKind, actual: ValueKind) -> bool {
        expected == ValueKind::Any || actual == ValueKind::Any || expected == actual
    }

    pub(super) fn infer(
        plan: &ParserPlan,
        node: usize,
        memo: &mut [Option<ValueKind>],
    ) -> Result<ValueKind, PlanDiagnostic> {
        if let Some(kind) = memo[node] {
            return Ok(kind);
        }
        let kind = match &plan.nodes[node] {
            PlanNode::RuleRef { .. } => ValueKind::Any,
            PlanNode::Literal { .. } | PlanNode::CaseInsensitiveLiteral { .. } => ValueKind::Text,
            PlanNode::NestedDelimited { .. }
            | PlanNode::LineComment { .. }
            | PlanNode::BlockComment { .. } => ValueKind::Unit,
            PlanNode::Identifier => ValueKind::Text,
            PlanNode::ByteAny | PlanNode::ByteLiteral { .. } | PlanNode::ByteRange { .. } => {
                ValueKind::Int
            }
            PlanNode::TakeBytes { .. } => ValueKind::Bytes,
            PlanNode::Unsigned { .. }
            | PlanNode::Signed { .. }
            | PlanNode::ZigZag { .. }
            | PlanNode::RemainingBytes => ValueKind::Int,
            PlanNode::UnsignedWide { .. } => ValueKind::Record,
            PlanNode::BitFields { .. } => ValueKind::List,
            PlanNode::BitPattern { .. } => ValueKind::Unit,
            PlanNode::Varint { output, .. } => match output {
                VarintOutput::Int => ValueKind::Int,
                VarintOutput::Wide => ValueKind::Record,
            },
            PlanNode::Magic { .. } | PlanNode::Crc32 { .. } => ValueKind::Bytes,
            PlanNode::LengthPrefixed { child, .. } => {
                infer(plan, child.index().expect("verified"), memo)?
            }
            PlanNode::Integer { output, .. } => match output {
                IntegerOutput::Text => ValueKind::Text,
                IntegerOutput::Int => ValueKind::Int,
            },
            PlanNode::Item | PlanNode::CharSet { .. } => ValueKind::Char,
            PlanNode::Satisfy { callback, .. } => {
                let (input, output) = match callback {
                    CallbackRef::Named { input, output, .. }
                    | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
                };
                if !compatible(input, ValueKind::Char) || !compatible(ValueKind::Bool, output) {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
                ValueKind::Char
            }
            PlanNode::TakeText { .. } => ValueKind::Bytes,
            PlanNode::TakeCodepoints { .. } | PlanNode::Till { .. } => ValueKind::Text,
            PlanNode::SyncTo { .. } => ValueKind::Unit,
            PlanNode::Grapheme => ValueKind::Text,
            PlanNode::UnicodeClass { .. } => ValueKind::Char,
            PlanNode::ForbidBidiControls => ValueKind::Unit,
            PlanNode::Float | PlanNode::StringLiteral { .. } => ValueKind::Text,
            PlanNode::IntegerAuto => ValueKind::Tuple,
            PlanNode::CharLiteral => ValueKind::Char,
            PlanNode::TakeWhile { callback, .. } => {
                let (input, output) = match callback {
                    CallbackRef::Named { input, output, .. }
                    | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
                };
                if !compatible(input, ValueKind::Char) || !compatible(ValueKind::Bool, output) {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
                ValueKind::Text
            }
            PlanNode::TokenAny | PlanNode::TokenKind { .. } | PlanNode::TokenLexeme { .. } => {
                ValueKind::Text
            }
            PlanNode::TokenViewAny
            | PlanNode::TokenViewKind { .. }
            | PlanNode::TokenViewLexeme { .. } => ValueKind::Record,
            PlanNode::TokenDecode { child, callback } => {
                let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                let input = match callback {
                    CallbackRef::Named { input, .. } | CallbackRef::OpaqueClosure { input, .. } => {
                        *input
                    }
                };
                if !compatible(input, child_kind) || child_kind != ValueKind::Record {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
                ValueKind::Record
            }
            PlanNode::TokenPosition | PlanNode::Position => ValueKind::Record,
            PlanNode::Boundary { .. }
            | PlanNode::LineEnding
            | PlanNode::Indent { .. }
            | PlanNode::Layout { .. }
            | PlanNode::LayoutToken { .. }
            | PlanNode::Whitespace { .. } => ValueKind::Unit,
            PlanNode::Column => ValueKind::Int,
            PlanNode::Peek => ValueKind::Variant,
            PlanNode::Commit => ValueKind::Unit,
            PlanNode::Value { value } => value.kind(),
            PlanNode::Fail { .. } => ValueKind::Any,
            PlanNode::Constant { index } => plan.constants[*index as usize].kind(),
            PlanNode::Then { .. } => ValueKind::Tuple,
            PlanNode::SkipLeft { right, .. } => {
                infer(plan, right.index().expect("verified"), memo)?
            }
            PlanNode::SkipRight { left, .. } => infer(plan, left.index().expect("verified"), memo)?,
            PlanNode::Choice { alternatives } => {
                let mut selected = ValueKind::Any;
                for alternative in alternatives {
                    let current = infer(plan, alternative.index().expect("verified"), memo)?;
                    if selected == ValueKind::Any {
                        selected = current;
                    } else if !compatible(selected, current) {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                }
                selected
            }
            PlanNode::Attempt { child }
            | PlanNode::Lookahead { child }
            | PlanNode::Cut { child }
            | PlanNode::Label { child, .. }
            | PlanNode::Context { child, .. } => {
                infer(plan, child.index().expect("verified"), memo)?
            }
            PlanNode::Optional { .. } => ValueKind::Variant,
            PlanNode::NotFollowedBy { .. } => ValueKind::Unit,
            PlanNode::Map { child, callback } => {
                let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                let (input, output) = match callback {
                    CallbackRef::Named { input, output, .. }
                    | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
                };
                if !compatible(input, child_kind) {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
                output
            }
            PlanNode::Repeat { .. } | PlanNode::ManyTill { .. } | PlanNode::Separated { .. } => {
                ValueKind::List
            }
            PlanNode::Chain { term, .. }
            | PlanNode::UnaryOperators { term, .. }
            | PlanNode::TernaryOperators { term, .. } => {
                infer(plan, term.index().expect("verified"), memo)?
            }
            PlanNode::RecoverDefault { child, value, .. } => {
                let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                if !compatible(child_kind, value.kind()) {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
                child_kind
            }
            PlanNode::RecoverBlock { child, value, .. } => {
                let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                if !compatible(child_kind, value.kind()) {
                    return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                }
                child_kind
            }
            PlanNode::Eof => ValueKind::Unit,
            PlanNode::Unknown => ValueKind::Any,
        };
        memo[node] = Some(kind);
        Ok(kind)
    }
}

fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: crate::PLAN_FORMAT_VERSION,
        root: crate::NodeId(0),
        nodes,
        constants: vec![],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    }
}
fn named(input: ValueKind, output: ValueKind) -> CallbackRef {
    CallbackRef::Named {
        symbol: "型比較".into(),
        input,
        output,
    }
}
fn values() -> Vec<PlanValue> {
    vec![
        PlanValue::Unit,
        PlanValue::Bool(true),
        PlanValue::Char('字'),
        PlanValue::Int(1),
        PlanValue::Float(0.5),
        PlanValue::Text("文字".into()),
        PlanValue::Bytes(vec![1]),
        PlanValue::Tuple(vec![]),
        PlanValue::List(vec![]),
        PlanValue::Record(Default::default()),
        PlanValue::Variant {
            tag: "V".into(),
            values: vec![],
        },
        PlanValue::Opaque {
            identity: "local".into(),
            capability: "cap".into(),
        },
    ]
}
fn compare(p: &ParserPlan) {
    let mut actual = vec![None; p.nodes.len()];
    let mut expected = actual.clone();
    assert_eq!(infer(p, 0, &mut actual), before::infer(p, 0, &mut expected));
    assert_eq!(actual, expected, "memo書込み/拒否時の途中状態");
    assert_eq!(
        verify_output_types(p),
        before::verify_output_types(p),
        "診断code/全context/優先順"
    );
}
#[test]
fn callback_recovery_and_choice_families_preserve_kinds_memo_and_refusals() {
    use crate::{NodeId, RecoveryStrategy};
    let kinds = [
        ValueKind::Any,
        ValueKind::Char,
        ValueKind::Bool,
        ValueKind::Int,
        ValueKind::Text,
        ValueKind::Record,
    ];
    for input in kinds {
        for output in kinds {
            compare(&plan(vec![PlanNode::Satisfy {
                callback: named(input, output),
                expected: "char".into(),
            }]));
            compare(&plan(vec![PlanNode::TakeWhile {
                callback: named(input, output),
                min: 0,
            }]));
            for value in values() {
                for root in [
                    PlanNode::Map {
                        child: NodeId(1),
                        callback: named(input, output),
                    },
                    PlanNode::TokenDecode {
                        child: NodeId(1),
                        callback: named(input, output),
                    },
                ] {
                    compare(&plan(vec![
                        root,
                        PlanNode::Value {
                            value: value.clone(),
                        },
                    ]));
                }
            }
        }
    }
    for child in values() {
        for fallback in values() {
            for root in [
                PlanNode::RecoverDefault {
                    child: NodeId(1),
                    until: NodeId(1),
                    value: fallback.clone(),
                    context: vec![],
                    strategy: RecoveryStrategy::SkipUntil,
                },
                PlanNode::RecoverBlock {
                    child: NodeId(1),
                    open: NodeId(1),
                    close: NodeId(1),
                    value: fallback.clone(),
                    context: vec![],
                },
            ] {
                compare(&plan(vec![
                    root,
                    PlanNode::Value {
                        value: child.clone(),
                    },
                ]));
            }
            compare(&plan(vec![
                PlanNode::Choice {
                    alternatives: vec![NodeId(1), NodeId(2), NodeId(1)],
                },
                PlanNode::Value {
                    value: child.clone(),
                },
                PlanNode::Value { value: fallback },
            ]));
        }
    }
    compare(&plan(vec![PlanNode::Choice {
        alternatives: vec![],
    }]));
}
#[test]
fn named_opaque_callbacks_and_any_selection_keep_original_priority() {
    use crate::NodeId;
    for input in [
        ValueKind::Any,
        ValueKind::Char,
        ValueKind::Record,
        ValueKind::Int,
    ] {
        let cb = CallbackRef::OpaqueClosure {
            identity: "id".into(),
            capability: "cap".into(),
            input,
            output: ValueKind::Text,
        };
        compare(&plan(vec![
            PlanNode::Map {
                child: NodeId(1),
                callback: cb.clone(),
            },
            PlanNode::Value {
                value: PlanValue::Int(1),
            },
        ]));
        compare(&plan(vec![PlanNode::Satisfy {
            callback: cb,
            expected: "char".into(),
        }]));
    }
    for order in [
        vec![1, 2, 1, 2],
        vec![2, 1, 2, 1],
        vec![1, 1, 1],
        vec![2, 2],
    ] {
        compare(&plan(vec![
            PlanNode::Choice {
                alternatives: order.into_iter().map(NodeId).collect(),
            },
            PlanNode::Value {
                value: PlanValue::Opaque {
                    identity: "any".into(),
                    capability: "cap".into(),
                },
            },
            PlanNode::Value {
                value: PlanValue::Int(7),
            },
        ]));
    }
}
#[test]
fn deep_recursive_edges_use_same_stack_and_memo_owner() {
    let mode = std::env::var("CMR_OUTPUT_TYPES_STACK_MODE").ok();
    let probe = mode.is_some();
    let worker = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let depths = if mode.is_some() {
                vec![512]
            } else {
                vec![1, 32, 128]
            };
            for depth in depths {
                let mut nodes = vec![PlanNode::Value {
                    value: PlanValue::Int(1),
                }];
                for node in 0..depth {
                    nodes.push(PlanNode::Map {
                        child: crate::NodeId(node),
                        callback: named(ValueKind::Int, ValueKind::Int),
                    });
                }
                let mut p = plan(nodes);
                p.root = crate::NodeId(depth);
                let mut a = vec![None; p.nodes.len()];
                let mut b = a.clone();
                if mode.as_deref() == Some("before") {
                    assert_eq!(
                        before::infer(&p, depth as usize, &mut b),
                        Ok(ValueKind::Int)
                    );
                    return;
                }
                if mode.as_deref() == Some("current") {
                    assert_eq!(infer(&p, depth as usize, &mut a), Ok(ValueKind::Int));
                    return;
                }
                assert_eq!(
                    infer(&p, depth as usize, &mut a),
                    before::infer(&p, depth as usize, &mut b)
                );
                assert_eq!(a, b);
                assert_eq!(verify_output_types(&p), before::verify_output_types(&p));
            }
        })
        .unwrap();
    worker.join().unwrap();
    if !probe {
        // The old implementation also aborts at depth 512 with a fixed 8 MiB stack. The parent test isolates both implementations and preserves the limit.
        let exe = std::env::current_exe().unwrap();
        let run = |mode| {
            std::process::Command::new(&exe)
            .arg("verification::output_types::tests::deep_recursive_edges_use_same_stack_and_memo_owner")
            .arg("--exact").arg("--nocapture")
            .env("CMR_OUTPUT_TYPES_STACK_MODE", mode).env("RUST_TEST_THREADS", "1")
            .output().unwrap()
        };
        let original = run("before");
        let current = run("current");
        assert_eq!(original.status.success(), current.status.success());
        assert_eq!(original.status.code(), current.status.code());
        if !original.status.success() {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt;
                assert_eq!(original.status.signal(), Some(6));
                assert_eq!(current.status.signal(), original.status.signal());
            }
            assert!(String::from_utf8_lossy(&original.stderr).contains("has overflowed its stack"));
            assert!(String::from_utf8_lossy(&current.stderr).contains("has overflowed its stack"));
        }
    }
}
