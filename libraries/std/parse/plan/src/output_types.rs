//! Validates node output types. Inference owns recursion and memoization, and each check borrows only computed types.

use crate::{
    CallbackRef, IntegerOutput, ParserPlan, PlanDiagnostic, PlanNode, PlanValue, ValueKind,
    VarintOutput,
};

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

fn infer(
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
        PlanNode::Satisfy { callback, .. } => character_callback_kind(callback, ValueKind::Char)?,
        PlanNode::TakeText { .. } => ValueKind::Bytes,
        PlanNode::TakeCodepoints { .. } | PlanNode::Till { .. } => ValueKind::Text,
        PlanNode::SyncTo { .. } => ValueKind::Unit,
        PlanNode::Grapheme => ValueKind::Text,
        PlanNode::UnicodeClass { .. } => ValueKind::Char,
        PlanNode::ForbidBidiControls => ValueKind::Unit,
        PlanNode::Float | PlanNode::StringLiteral { .. } => ValueKind::Text,
        PlanNode::IntegerAuto => ValueKind::Tuple,
        PlanNode::CharLiteral => ValueKind::Char,
        PlanNode::TakeWhile { callback, .. } => character_callback_kind(callback, ValueKind::Text)?,
        PlanNode::TokenAny | PlanNode::TokenKind { .. } | PlanNode::TokenLexeme { .. } => {
            ValueKind::Text
        }
        PlanNode::TokenViewAny
        | PlanNode::TokenViewKind { .. }
        | PlanNode::TokenViewLexeme { .. } => ValueKind::Record,
        PlanNode::TokenDecode { child, callback } => {
            let child_kind = infer(plan, child.index().expect("verified"), memo)?;
            token_decode_kind(child_kind, callback)?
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
        PlanNode::SkipLeft { right, .. } => infer(plan, right.index().expect("verified"), memo)?,
        PlanNode::SkipRight { left, .. } => infer(plan, left.index().expect("verified"), memo)?,
        PlanNode::Choice { alternatives } => {
            let mut selected = ValueKind::Any;
            for alternative in alternatives {
                let current = infer(plan, alternative.index().expect("verified"), memo)?;
                select_choice_kind(&mut selected, current)?;
            }
            selected
        }
        PlanNode::Attempt { child }
        | PlanNode::Lookahead { child }
        | PlanNode::Cut { child }
        | PlanNode::Label { child, .. }
        | PlanNode::Context { child, .. } => infer(plan, child.index().expect("verified"), memo)?,
        PlanNode::Optional { .. } => ValueKind::Variant,
        PlanNode::NotFollowedBy { .. } => ValueKind::Unit,
        PlanNode::Map { child, callback } => {
            let child_kind = infer(plan, child.index().expect("verified"), memo)?;
            map_kind(child_kind, callback)?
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
            recovery_kind(child_kind, value)?
        }
        PlanNode::RecoverBlock { child, value, .. } => {
            let child_kind = infer(plan, child.index().expect("verified"), memo)?;
            recovery_kind(child_kind, value)?
        }
        PlanNode::Eof => ValueKind::Unit,
        PlanNode::Unknown => ValueKind::Any,
    };
    memo[node] = Some(kind);
    Ok(kind)
}

fn character_callback_kind(
    callback: &CallbackRef,
    result: ValueKind,
) -> Result<ValueKind, PlanDiagnostic> {
    let (input, output) = match callback {
        CallbackRef::Named { input, output, .. }
        | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
    };
    if !compatible(input, ValueKind::Char) || !compatible(ValueKind::Bool, output) {
        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
    }
    Ok(result)
}

fn token_decode_kind(
    child_kind: ValueKind,
    callback: &CallbackRef,
) -> Result<ValueKind, PlanDiagnostic> {
    let input = match callback {
        CallbackRef::Named { input, .. } | CallbackRef::OpaqueClosure { input, .. } => *input,
    };
    if !compatible(input, child_kind) || child_kind != ValueKind::Record {
        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
    }
    Ok(ValueKind::Record)
}

fn map_kind(child_kind: ValueKind, callback: &CallbackRef) -> Result<ValueKind, PlanDiagnostic> {
    let (input, output) = match callback {
        CallbackRef::Named { input, output, .. }
        | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
    };
    if !compatible(input, child_kind) {
        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
    }
    Ok(output)
}

fn recovery_kind(child_kind: ValueKind, value: &PlanValue) -> Result<ValueKind, PlanDiagnostic> {
    if !compatible(child_kind, value.kind()) {
        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
    }
    Ok(child_kind)
}

fn select_choice_kind(selected: &mut ValueKind, current: ValueKind) -> Result<(), PlanDiagnostic> {
    if *selected == ValueKind::Any {
        *selected = current;
    } else if !compatible(*selected, current) {
        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "output_types_tests.rs"]
mod tests;
