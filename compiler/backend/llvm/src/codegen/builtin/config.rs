//! Handles configuration type identity, argument evaluation, calls, and borrowed box cleanup.
use super::super::{
    emit_io_diagnostic_result_conversion, emit_native_callback_layout, emit_value_expr,
    ensure_call_arg_pointer, register_direct_call_decl, register_refcount_decls,
    release_inline_arc, result_ok_type_label, sanitize_llvm_ident, stable_runtime_type_id,
    BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, INTRINSIC_DEC_REF,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    result_type_hint: Option<&str>,
) -> Option<EmittedValue> {
    let expected = match kind {
        BuiltinCallKind::ConfigCompare | BuiltinCallKind::ConfigApplyDiff => 3,
        BuiltinCallKind::ConfigDecodePatch => 4,
        BuiltinCallKind::ConfigLoad | BuiltinCallKind::ConfigValidate => 2,
        BuiltinCallKind::ConfigParseYamlStream => 2,
        _ => unreachable!("config witness lowering"),
    };
    if args.len() != expected {
        return None;
    }
    let type_id = type_identity(kind, args, expr_map, result_type_hint)?;
    let (mut evaluated, borrowed_boxed_temporaries) = evaluate_arguments(kind, args, expr_map, ssa);
    let mut instrs = Vec::new();
    let mut call_args = Vec::with_capacity(expected + 1);
    for value in &mut evaluated {
        instrs.append(&mut value.instrs);
        call_args.push((ssa.pointer_type(), value.operand.clone()));
    }
    call_args.push(("i64".into(), type_id.to_string()));
    let symbol_name = match kind {
        BuiltinCallKind::ConfigCompare => "reml_std_system_config_compare",
        BuiltinCallKind::ConfigApplyDiff => "reml_std_system_config_apply_diff",
        BuiltinCallKind::ConfigDecodePatch => "reml_std_system_config_decode_patch",
        BuiltinCallKind::ConfigLoad => "reml_std_system_config_load",
        BuiltinCallKind::ConfigParseYamlStream => "reml_std_system_config_parse_yaml_stream",
        BuiltinCallKind::ConfigValidate => "reml_std_system_config_validate",
        _ => unreachable!("config witness lowering"),
    };
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("config_witness");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: call_args,
    });
    release_borrowed_boxes(borrowed_boxed_temporaries, &mut instrs, ssa);
    let result = if matches!(
        kind,
        BuiltinCallKind::ConfigCompare
            | BuiltinCallKind::ConfigApplyDiff
            | BuiltinCallKind::ConfigDecodePatch
    ) {
        let converted = emit_io_diagnostic_result_conversion(&result, false, ssa);
        instrs.extend(converted.instrs);
        instrs.push(release_inline_arc(result, ssa));
        converted.operand
    } else {
        result
    };
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

fn type_identity(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    result_type_hint: Option<&str>,
) -> Option<u64> {
    let type_label = match kind {
        BuiltinCallKind::ConfigLoad | BuiltinCallKind::ConfigParseYamlStream => {
            result_ok_type_label(result_type_hint?)?
        }
        BuiltinCallKind::ConfigDecodePatch => expr_map
            .get(&args[1])?
            .ty
            .strip_prefix("Schema<")?
            .strip_suffix('>')?,
        _ => &expr_map.get(&args[0])?.ty,
    };
    Some(stable_runtime_type_id(type_label))
}

fn evaluate_arguments(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (Vec<EmittedValue>, Vec<String>) {
    let is_compare = matches!(kind, BuiltinCallKind::ConfigCompare);
    let mut borrowed_boxed_temporaries = Vec::new();
    let evaluated = args
        .iter()
        .enumerate()
        .map(|(index, arg)| {
            let value = emit_value_expr(*arg, expr_map, ssa);
            let boxed_borrowed = ((is_compare && index < 2)
                || (matches!(
                    kind,
                    BuiltinCallKind::ConfigValidate | BuiltinCallKind::ConfigDecodePatch
                ) && index == 0))
                && value.ty != ssa.pointer_type();
            let mut value = ensure_call_arg_pointer(value, ssa);
            if kind == BuiltinCallKind::ConfigDecodePatch && index >= 2 {
                let converted = emit_native_callback_layout(
                    &value.operand,
                    None,
                    Some("Diagnostic"),
                    false,
                    ssa,
                );
                value.instrs.extend(converted.instrs);
                value.operand = converted.operand;
                borrowed_boxed_temporaries.push(value.operand.clone());
            }
            if boxed_borrowed {
                borrowed_boxed_temporaries.push(value.operand.clone());
            }
            value
        })
        .collect::<Vec<_>>();

    (evaluated, borrowed_boxed_temporaries)
}

fn release_borrowed_boxes(
    borrowed_boxed_temporaries: Vec<String>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    if !borrowed_boxed_temporaries.is_empty() {
        register_refcount_decls(ssa);
        for operand in borrowed_boxed_temporaries {
            instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: INTRINSIC_DEC_REF.into(),
                args: vec![(ssa.pointer_type(), operand)],
            });
        }
    }
}
