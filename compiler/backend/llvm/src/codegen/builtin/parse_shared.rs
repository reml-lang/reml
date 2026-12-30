//! Shared execution for MIR and inline parsers, preserving arity, evaluation limits, and aggregate and pointer ABIs.
use super::super::{
    emit_array_element_expr, emit_inline_parse_parser_value, emit_parse_parser_arg,
    emit_parse_string_ptr_arg, emit_value_expr, library_callbacks, parse_result_llvm_type,
    BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, INTRINSIC_PARSE_EOF,
    INTRINSIC_PARSE_RUN, INTRINSIC_PARSE_RUN_CONFIG_DEFAULT, INTRINSIC_PARSE_RUN_PARTIAL,
    INTRINSIC_PARSE_RUN_WITH_CST,
};
use std::collections::HashMap;

pub(in crate::codegen) fn handles(kind: BuiltinCallKind) -> bool {
    matches!(
        kind,
        BuiltinCallKind::ParseEof
            | BuiltinCallKind::ParseRun
            | BuiltinCallKind::ParseRunPartial
            | BuiltinCallKind::ParseRunWithCst
            | BuiltinCallKind::ParseRunConfigDefault
    )
}

fn arity_is_valid(kind: BuiltinCallKind, arity: usize) -> bool {
    match kind {
        BuiltinCallKind::ParseEof | BuiltinCallKind::ParseRunConfigDefault => arity == 0,
        BuiltinCallKind::ParseRun
        | BuiltinCallKind::ParseRunPartial
        | BuiltinCallKind::ParseRunWithCst => arity >= 2,
        _ => false,
    }
}

/// Emits parse intrinsic calls shared by the MIR and inline JSON lowering paths.
///
/// The caller evaluates the arguments and passes up to three evaluated values to this function.
pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    match kind {
        BuiltinCallKind::ParseEof | BuiltinCallKind::ParseRunConfigDefault => {
            constructor(kind, ssa)
        }
        BuiltinCallKind::ParseRun
        | BuiltinCallKind::ParseRunPartial
        | BuiltinCallKind::ParseRunWithCst => run(kind, args, ssa),
        _ => unreachable!("shared parse lowering called for an unsupported builtin"),
    }
}

pub(in crate::codegen) fn emit_mir(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !arity_is_valid(kind, args.len()) {
        return None;
    }
    let evaluated_args = args
        .iter()
        .take(3)
        .map(|arg| emit_value_expr(*arg, expr_map, ssa))
        .collect::<Vec<_>>();
    Some(emit(kind, &evaluated_args, ssa))
}

pub(in crate::codegen) fn emit_inline(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !arity_is_valid(kind, args.len()) {
        return None;
    }
    let evaluated_args = args
        .iter()
        .take(3)
        .enumerate()
        .map(|(index, arg)| {
            if index == 0
                && matches!(
                    kind,
                    BuiltinCallKind::ParseRun
                        | BuiltinCallKind::ParseRunPartial
                        | BuiltinCallKind::ParseRunWithCst
                )
            {
                emit_inline_parse_parser_value(arg, ssa)
            } else {
                emit_array_element_expr(arg, ssa)
            }
        })
        .collect::<Vec<_>>();
    Some(emit(kind, &evaluated_args, ssa))
}

fn constructor(kind: BuiltinCallKind, ssa: &mut LlvmBuilder) -> EmittedValue {
    let (intrinsic, result_name) = match kind {
        BuiltinCallKind::ParseEof => (INTRINSIC_PARSE_EOF, "parse_eof"),
        BuiltinCallKind::ParseRunConfigDefault => (
            INTRINSIC_PARSE_RUN_CONFIG_DEFAULT,
            "parse_run_config_default",
        ),
        _ => unreachable!(),
    };
    let ret_ty = ssa.pointer_type();
    ssa.register_decl(format!("declare {ret_ty} {intrinsic}()"));
    let result = ssa.new_tmp(result_name);
    EmittedValue {
        ty: ret_ty.clone(),
        operand: result.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(result),
            ret_ty,
            callee: intrinsic.into(),
            args: Vec::new(),
        }],
    }
}

fn run_abi(kind: BuiltinCallKind, wasm: bool) -> (&'static str, &'static str, &'static str) {
    match kind {
        BuiltinCallKind::ParseRun if wasm => ("@reml_std_parse_run", "parse.run", "parse_run"),
        BuiltinCallKind::ParseRun => (INTRINSIC_PARSE_RUN, "parse.run", "parse_run"),
        BuiltinCallKind::ParseRunPartial => (
            INTRINSIC_PARSE_RUN_PARTIAL,
            "parse.run_partial",
            "parse_run_partial",
        ),
        BuiltinCallKind::ParseRunWithCst => (
            INTRINSIC_PARSE_RUN_WITH_CST,
            "parse.run_with_cst",
            "parse_run_with_cst",
        ),
        _ => unreachable!(),
    }
}

fn convert_run_arguments(
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
    context: &str,
) -> (String, String, String, Vec<LlvmInstr>) {
    let (parser_ptr, mut instrs) = emit_parse_parser_arg(args[0].clone(), ssa, context);
    let (input_ptr, input_instrs) = emit_parse_string_ptr_arg(args[1].clone(), ssa, context);
    instrs.extend(input_instrs);
    let config_ptr = if let Some(config_value) = args.get(2) {
        let config_context = format!("{context} config");
        let (config_ptr, config_instrs) =
            emit_parse_parser_arg(config_value.clone(), ssa, &config_context);
        instrs.extend(config_instrs);
        config_ptr
    } else {
        "null".into()
    };
    (parser_ptr, input_ptr, config_ptr, instrs)
}

fn run(kind: BuiltinCallKind, args: &[EmittedValue], ssa: &mut LlvmBuilder) -> EmittedValue {
    let (intrinsic, context, result_name) = run_abi(kind, ssa.is_wasm_target());
    let ret_ty = if kind == BuiltinCallKind::ParseRunPartial {
        ssa.pointer_type()
    } else {
        parse_result_llvm_type(ssa)
    };
    let ptr_ty = ssa.pointer_type();
    ssa.register_decl(format!(
        "declare {ret_ty} {intrinsic}({ptr_ty}, {ptr_ty}, {ptr_ty})"
    ));
    let (parser_ptr, input_ptr, config_ptr, mut instrs) = convert_run_arguments(args, ssa, context);
    let result = ssa.new_tmp(result_name);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: intrinsic.into(),
        args: vec![
            (ptr_ty.clone(), parser_ptr),
            (ptr_ty.clone(), input_ptr),
            (ptr_ty, config_ptr),
        ],
    });
    library_callbacks::checkpoint(intrinsic, &instrs, ssa);
    EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    }
}
