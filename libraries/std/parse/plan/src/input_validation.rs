//! Checks input capabilities for plan nodes and rejects the first mismatch.

use crate::{InputKind, ParserPlan, PlanDiagnostic, PlanNode};

/// Checks the plan node's input capability before execution.
pub fn verify_input_kind(plan: &ParserPlan, input_kind: InputKind) -> Result<(), PlanDiagnostic> {
    for (index, node) in plan.nodes.iter().enumerate() {
        let required = required_input_kind(node);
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

fn required_input_kind(node: &PlanNode) -> Option<InputKind> {
    match node {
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
        | PlanNode::CharLiteral
        | PlanNode::Identifier
        | PlanNode::LineComment { .. }
        | PlanNode::BlockComment { .. } => Some(InputKind::Text),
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
    }
}

#[cfg(test)]
#[path = "input_validation_tests.rs"]
mod tests;
