use super::*;
mod before {
    use super::*;
    pub(super) fn verify_input_kind(
        plan: &ParserPlan,
        input_kind: InputKind,
    ) -> Result<(), PlanDiagnostic> {
        for (index, node) in plan.nodes.iter().enumerate() {
            let required = match node {
                PlanNode::Literal { .. }
                | PlanNode::CaseInsensitiveLiteral { .. }
                | PlanNode::Integer { .. }
                | PlanNode::Item
                | PlanNode::CharSet { .. }
                | PlanNode::Satisfy { .. }
                | PlanNode::Boundary { .. }
                | PlanNode::LineEnding
                | PlanNode::Column
                | PlanNode::Indent { .. }
                | PlanNode::Layout { .. }
                | PlanNode::LayoutToken { .. }
                | PlanNode::Peek
                | PlanNode::Whitespace { .. } => Some(InputKind::Text),
                PlanNode::TakeText { .. }
                | PlanNode::TakeCodepoints { .. }
                | PlanNode::TakeWhile { .. }
                | PlanNode::Till { .. } => Some(InputKind::Text),
                PlanNode::Grapheme
                | PlanNode::UnicodeClass { .. }
                | PlanNode::ForbidBidiControls
                | PlanNode::Float
                | PlanNode::IntegerAuto
                | PlanNode::StringLiteral { .. }
                | PlanNode::CharLiteral => Some(InputKind::Text),
                PlanNode::ByteAny
                | PlanNode::ByteLiteral { .. }
                | PlanNode::ByteRange { .. }
                | PlanNode::TakeBytes { .. }
                | PlanNode::Unsigned { .. }
                | PlanNode::Signed { .. }
                | PlanNode::UnsignedWide { .. }
                | PlanNode::BitFields { .. }
                | PlanNode::BitPattern { .. }
                | PlanNode::Varint { .. }
                | PlanNode::ZigZag { .. }
                | PlanNode::Magic { .. }
                | PlanNode::Crc32 { .. }
                | PlanNode::RemainingBytes
                | PlanNode::LengthPrefixed { .. } => Some(InputKind::Bytes),
                PlanNode::TokenAny
                | PlanNode::TokenKind { .. }
                | PlanNode::TokenLexeme { .. }
                | PlanNode::TokenViewAny
                | PlanNode::TokenViewKind { .. }
                | PlanNode::TokenViewLexeme { .. }
                | PlanNode::TokenDecode { .. }
                | PlanNode::TokenPosition => Some(InputKind::Tokens),
                _ => None,
            };
            if required.is_some_and(|required| required != input_kind) {
                let mut diagnostic = PlanDiagnostic::verification("parse.plan.input_kind_mismatch");
                diagnostic.context.push(
                    format!(
                        "node:{index}:{}:requires:{:?}:actual:{input_kind:?}",
                        node.operation_name(),
                        required.expect("checked as some")
                    )
                    .into(),
                );
                return Err(diagnostic);
            }
        }
        Ok(())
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
#[test]
fn input_families_preserve_acceptance_and_complete_diagnostic() {
    use crate::{CallbackRef, Endianness, NodeId, PlanValue, ValueKind, WhitespaceClass};
    let nodes = vec![
        PlanNode::Literal { text: "x".into() },
        PlanNode::Item,
        PlanNode::LineEnding,
        PlanNode::Column,
        PlanNode::Peek,
        PlanNode::Whitespace {
            class: WhitespaceClass::Any,
            min: 0,
        },
        PlanNode::TakeText { bytes: 0 },
        PlanNode::TakeCodepoints { count: 1 },
        PlanNode::Till { end: NodeId(0) },
        PlanNode::Grapheme,
        PlanNode::ForbidBidiControls,
        PlanNode::Float,
        PlanNode::IntegerAuto,
        PlanNode::CharLiteral,
        PlanNode::ByteAny,
        PlanNode::ByteLiteral { byte: 0 },
        PlanNode::ByteRange { min: 0, max: 255 },
        PlanNode::TakeBytes { length: 0 },
        PlanNode::Signed {
            width: 8,
            endian: Endianness::Big,
        },
        PlanNode::ZigZag { max_bytes: 1 },
        PlanNode::Magic { bytes: vec![0] },
        PlanNode::Crc32 {
            payload_length: 1,
            endian: Endianness::Little,
        },
        PlanNode::RemainingBytes,
        PlanNode::LengthPrefixed {
            prefix_width: 1,
            endian: Endianness::Big,
            max_length: 1,
            child: NodeId(0),
        },
        PlanNode::TokenAny,
        PlanNode::TokenKind { kind: 0 },
        PlanNode::TokenLexeme { text: "x".into() },
        PlanNode::TokenViewAny,
        PlanNode::TokenViewKind { kind: 0 },
        PlanNode::TokenViewLexeme { text: "x".into() },
        PlanNode::TokenPosition,
        PlanNode::TokenDecode {
            child: NodeId(0),
            callback: CallbackRef::Named {
                symbol: "x".into(),
                input: ValueKind::Any,
                output: ValueKind::Any,
            },
        },
        PlanNode::Value {
            value: PlanValue::Unit,
        },
        PlanNode::Constant { index: 99 },
        PlanNode::Position,
        PlanNode::Commit,
        PlanNode::Eof,
        PlanNode::Unknown,
        PlanNode::NestedDelimited {
            open: "(".into(),
            close: ")".into(),
        },
    ];
    for node in nodes {
        let p = plan(vec![node]);
        for kind in [InputKind::Text, InputKind::Bytes, InputKind::Tokens] {
            assert_eq!(
                verify_input_kind(&p, kind),
                before::verify_input_kind(&p, kind)
            );
        }
    }
}
#[test]
fn first_mismatch_index_and_no_graph_validation_are_preserved() {
    let neutral = PlanNode::Unknown;
    for (a, b) in [
        (PlanNode::ByteAny, PlanNode::TokenAny),
        (PlanNode::TokenAny, PlanNode::Item),
        (PlanNode::Item, PlanNode::ByteAny),
    ] {
        for kind in [InputKind::Text, InputKind::Bytes, InputKind::Tokens] {
            for prefix in [0, 1, 8] {
                let mut nodes = vec![neutral.clone(); prefix];
                nodes.extend([a.clone(), b.clone()]);
                let p = plan(nodes);
                assert_eq!(
                    verify_input_kind(&p, kind),
                    before::verify_input_kind(&p, kind)
                );
            }
        }
    }
    assert_eq!(verify_input_kind(&plan(vec![]), InputKind::Text), Ok(()));
}
