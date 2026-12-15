//! Recovers misplaced control expressions and unknown variants during value lowering, keeping the parent's acceptance rules.
use super::super::{EmittedValue, LlvmBuilder, LlvmInstr, MirExprId};

pub(in crate::codegen) fn misplaced_match(
    expr_id: MirExprId,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    ssa.record_recovery_error(
        "backend.lowering.misplaced_match_expression",
        "control-flow match lowering",
        "value expression lowering",
        &format!("match expression {expr_id} reached value lowering; recovered with null"),
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(format!(
            "expr#{expr_id} unsupported -> fallback null"
        ))],
    }
}

pub(in crate::codegen) fn misplaced_while(
    expr_id: MirExprId,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    ssa.record_recovery_error(
        "backend.lowering.misplaced_while_expression",
        "control-flow while lowering",
        "value expression lowering",
        &format!("while expression {expr_id} reached value lowering"),
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(format!(
            "while expr#{expr_id} misplaced -> fallback null"
        ))],
    }
}

pub(in crate::codegen) fn unknown(expr_id: MirExprId, ssa: &LlvmBuilder) -> EmittedValue {
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(format!(
            "expr#{expr_id} unsupported -> fallback null"
        ))],
    }
}
