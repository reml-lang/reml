//! Lowers parse precedence and OpBuilder with a fixed ABI and handles fixity ownership.
use super::super::{
    emit_parse_i64_arg, emit_parse_parser_arg, emit_value_expr, ensure_call_arg_pointer,
    library_callbacks, register_refcount_decls, release_borrowed_call_temporary, EmittedValue,
    LlvmBuilder, LlvmInstr, MirExpr, MirExprId, INTRINSIC_DEC_REF, INTRINSIC_PARSE_OPBUILDER_BUILD,
    INTRINSIC_PARSE_OPBUILDER_LEVEL, INTRINSIC_PARSE_OPBUILDER_NEW, INTRINSIC_PARSE_PRECEDENCE,
    INTRINSIC_PARSE_PRECEDENCE_BUILD, INTRINSIC_PARSE_PRECEDENCE_LEVEL,
};
use std::collections::HashMap;

pub(in crate::codegen) fn precedence(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.is_empty() || args.len() > 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_PRECEDENCE,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let operand_value = emit_value_expr(args[0], expr_map, ssa);
    let (operand_ptr, mut instrs) = emit_parse_parser_arg(operand_value, ssa, "parse.precedence");
    let config_ptr = if let Some(config_id) = args.get(1) {
        let config_value = emit_value_expr(*config_id, expr_map, ssa);
        let config_ptr = ensure_call_arg_pointer(config_value, ssa);
        instrs.extend(config_ptr.instrs);
        config_ptr.operand
    } else {
        "null".into()
    };
    let result = ssa.new_tmp("parse_precedence");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_PRECEDENCE.into(),
        args: vec![
            (ssa.pointer_type(), operand_ptr),
            (ssa.pointer_type(), config_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn precedence_level(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_PRECEDENCE_LEVEL,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let builder_value = emit_value_expr(args[0], expr_map, ssa);
    let builder_ptr = ensure_call_arg_pointer(builder_value, ssa);
    let level_value = emit_value_expr(args[1], expr_map, ssa);
    let level_ptr = ensure_call_arg_pointer(level_value, ssa);
    let mut instrs = builder_ptr.instrs;
    instrs.extend(level_ptr.instrs);
    let result = ssa.new_tmp("parse_precedence_level");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_PRECEDENCE_LEVEL.into(),
        args: vec![
            (ssa.pointer_type(), builder_ptr.operand),
            (ssa.pointer_type(), level_ptr.operand),
        ],
    });
    library_callbacks::checkpoint(INTRINSIC_PARSE_PRECEDENCE_LEVEL, &instrs, ssa);
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn precedence_build(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let decl = format!(
        "declare {} {}({})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_PRECEDENCE_BUILD,
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let builder_value = emit_value_expr(args[0], expr_map, ssa);
    let builder_ptr = ensure_call_arg_pointer(builder_value, ssa);
    let mut instrs = builder_ptr.instrs;
    let result = ssa.new_tmp("parse_precedence_build");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_PRECEDENCE_BUILD.into(),
        args: vec![(ssa.pointer_type(), builder_ptr.operand)],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn op_builder_new(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!(
        "declare {} {}()",
        ssa.pointer_type(),
        INTRINSIC_PARSE_OPBUILDER_NEW
    );
    ssa.register_decl(decl);
    let result = ssa.new_tmp("parse_opbuilder_new");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_OPBUILDER_NEW.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

struct LevelArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
    fixity_operand: String,
    tokens_operand: String,
}

pub(in crate::codegen) fn op_builder_level(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 4 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, i64, {}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_OPBUILDER_LEVEL,
        ssa.pointer_type(),
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let mut prepared = evaluate_level_arguments(args, expr_map, ssa);
    let result = ssa.new_tmp("parse_opbuilder_level");
    prepared.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_OPBUILDER_LEVEL.into(),
        args: prepared.call_args,
    });
    release_level_temporaries(
        args[3],
        prepared.fixity_operand,
        &prepared.tokens_operand,
        expr_map,
        &mut prepared.instrs,
        ssa,
    );
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs: prepared.instrs,
    })
}

pub(in crate::codegen) fn op_builder_build(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let decl = format!(
        "declare {} {}({}, {})",
        ssa.pointer_type(),
        INTRINSIC_PARSE_OPBUILDER_BUILD,
        ssa.pointer_type(),
        ssa.pointer_type()
    );
    ssa.register_decl(decl);
    let builder_value = emit_value_expr(args[0], expr_map, ssa);
    let builder_ptr = ensure_call_arg_pointer(builder_value, ssa);
    let atom_value = emit_value_expr(args[1], expr_map, ssa);
    let (atom_ptr, atom_instrs) = emit_parse_parser_arg(atom_value, ssa, "parse.opbuilder.build");
    let mut instrs = builder_ptr.instrs;
    instrs.extend(atom_instrs);
    let result = ssa.new_tmp("parse_opbuilder_build");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_PARSE_OPBUILDER_BUILD.into(),
        args: vec![
            (ssa.pointer_type(), builder_ptr.operand),
            (ssa.pointer_type(), atom_ptr),
        ],
    });
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

fn evaluate_level_arguments(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> LevelArguments {
    let builder_value = emit_value_expr(args[0], expr_map, ssa);
    let builder_ptr = ensure_call_arg_pointer(builder_value, ssa);
    let priority_value = emit_value_expr(args[1], expr_map, ssa);
    let (priority_operand, priority_instrs) =
        emit_parse_i64_arg(priority_value, ssa, "parse.opbuilder.level");
    let fixity_value = emit_value_expr(args[2], expr_map, ssa);
    let fixity_ptr = ensure_call_arg_pointer(fixity_value, ssa);
    let tokens_value = emit_value_expr(args[3], expr_map, ssa);
    let tokens_ptr = ensure_call_arg_pointer(tokens_value, ssa);
    let fixity_operand = fixity_ptr.operand.clone();
    let tokens_operand = tokens_ptr.operand.clone();
    let mut instrs = builder_ptr.instrs;
    instrs.extend(priority_instrs);
    instrs.extend(fixity_ptr.instrs);
    instrs.extend(tokens_ptr.instrs);
    let call_args = vec![
        (ssa.pointer_type(), builder_ptr.operand),
        ("i64".into(), priority_operand),
        (ssa.pointer_type(), fixity_ptr.operand),
        (ssa.pointer_type(), tokens_ptr.operand),
    ];
    LevelArguments {
        instrs,
        call_args,
        fixity_operand,
        tokens_operand,
    }
}

fn release_level_temporaries(
    tokens_id: MirExprId,
    fixity_operand: String,
    tokens_operand: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    // Fixity was converted from a raw `Str` to a boxed pointer for this call.
    // Release only the box owner, whether the source was a literal or a local value.
    register_refcount_decls(ssa);
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: INTRINSIC_DEC_REF.into(),
        args: vec![(ssa.pointer_type(), fixity_operand)],
    });
    instrs.extend(release_borrowed_call_temporary(
        tokens_id,
        tokens_operand,
        expr_map,
        ssa,
    ));
}
