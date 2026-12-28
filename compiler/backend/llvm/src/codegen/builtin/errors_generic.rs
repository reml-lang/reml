//! Selects error routes and evaluates MIR and inline values. A shared helper prepares generic pointers once.
use super::super::{
    box_unless_pointer, emit_array_element_expr, emit_consumed_diagnostic_builder,
    emit_managed_value_retain, emit_pointer_direct_call, emit_value_expr, infer_expr_source_type,
    prepare_binding_ownership, BuiltinCallKind, EmittedValue, LlvmBuilder, MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn route(
    kind: BuiltinCallKind,
) -> Option<(&'static str, &'static str, usize)> {
    match kind {
        BuiltinCallKind::ErrorsOptionAndThen => Some((
            "reml_std_errors_option_and_then_v1",
            "errors_option_and_then",
            2,
        )),
        BuiltinCallKind::ErrorsOptionMap => {
            Some(("reml_std_errors_option_map_v1", "errors_option_map", 2))
        }
        BuiltinCallKind::DiagnosticWithDomain => Some((
            "reml_std_errors_diagnostic_with_domain_v1",
            "diag_with_domain",
            2,
        )),
        BuiltinCallKind::DiagnosticWithSeverity => Some((
            "reml_std_errors_diagnostic_with_severity_v1",
            "diag_with_severity",
            2,
        )),
        BuiltinCallKind::DiagnosticWithSpan => Some((
            "reml_std_errors_diagnostic_with_span_v1",
            "diag_with_span",
            2,
        )),
        BuiltinCallKind::ErrorsEnsure => Some(("reml_std_errors_ensure_v1", "errors_ensure", 2)),
        BuiltinCallKind::ErrorsEnsureNotNull => Some((
            "reml_std_errors_ensure_not_null_v1",
            "errors_ensure_not_null",
            2,
        )),
        BuiltinCallKind::ErrorsOptionNone => {
            Some(("reml_std_errors_option_none_v1", "errors_option_none", 0))
        }
        BuiltinCallKind::ErrorsOptionOkOr => {
            Some(("reml_std_errors_option_ok_or_v1", "errors_option_ok_or", 2))
        }
        BuiltinCallKind::ErrorsOptionSome => {
            Some(("reml_std_errors_option_some_v1", "errors_option_some", 1))
        }
        BuiltinCallKind::ErrorsResultAndThen => Some((
            "reml_std_errors_result_and_then_v1",
            "errors_result_and_then",
            2,
        )),
        BuiltinCallKind::ErrorsResultErr => {
            Some(("reml_std_errors_result_err_v1", "errors_result_err", 1))
        }
        BuiltinCallKind::ErrorsResultIsErr => Some((
            "reml_std_errors_result_is_err_v1",
            "errors_result_is_err",
            1,
        )),
        BuiltinCallKind::ErrorsResultIsOk => {
            Some(("reml_std_errors_result_is_ok_v1", "errors_result_is_ok", 1))
        }
        BuiltinCallKind::ErrorsResultMap => {
            Some(("reml_std_errors_result_map_v1", "errors_result_map", 2))
        }
        BuiltinCallKind::ErrorsResultMapError => Some((
            "reml_std_errors_result_map_error_v1",
            "errors_result_map_error",
            2,
        )),
        BuiltinCallKind::ErrorsResultOk => {
            Some(("reml_std_errors_result_ok_v1", "errors_result_ok", 1))
        }
        BuiltinCallKind::ErrorsResultUnwrapOr => Some((
            "reml_std_errors_result_unwrap_or_v1",
            "errors_result_unwrap_or",
            2,
        )),
        _ => None,
    }
}

pub(in crate::codegen) fn emit_mir(
    route: (&str, &str, usize),
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let (symbol, prefix, arity) = route;
    if args.len() != arity {
        return None;
    }
    // The native ABI consumes this many arguments from the start of the argument list.
    let consumed_arguments = match symbol {
        "reml_std_errors_result_unwrap_or_v1" => 2,
        "reml_std_errors_option_some_v1"
        | "reml_std_errors_option_and_then_v1"
        | "reml_std_errors_option_map_v1"
        | "reml_std_errors_option_ok_or_v1"
        | "reml_std_errors_ensure_not_null_v1"
        | "reml_std_errors_result_err_v1"
        | "reml_std_errors_result_and_then_v1"
        | "reml_std_errors_result_map_v1"
        | "reml_std_errors_result_map_error_v1"
        | "reml_std_errors_result_ok_v1" => 1,
        _ => 0,
    };
    let values = args
        .iter()
        .enumerate()
        .map(|(index, &arg)| {
            if index == 0 && symbol.starts_with("reml_std_errors_diagnostic_with_") {
                return emit_consumed_diagnostic_builder(arg, expr_map, ssa);
            }
            let mut value = emit_value_expr(arg, expr_map, ssa);
            // Box scalars and Str values so each argument has an independent owner.
            if index < consumed_arguments && value.ty == ssa.pointer_type() {
                let source = infer_expr_source_type(arg, expr_map, ssa);
                if prepare_binding_ownership(
                    arg,
                    source.as_deref(),
                    expr_map,
                    ssa,
                    &mut value.instrs,
                ) {
                    value.instrs.extend(emit_managed_value_retain(
                        &value.operand,
                        &value.ty,
                        source.as_deref(),
                        ssa,
                    ));
                }
            }
            let source = infer_expr_source_type(arg, expr_map, ssa);
            box_unless_pointer(value, source.as_deref(), ssa)
        })
        .collect();
    Some(emit_pointer_direct_call(symbol, prefix, values, ssa))
}

pub(in crate::codegen) fn emit_inline(
    route: (&str, &str, usize),
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let (symbol, prefix, arity) = route;
    if args.len() != arity {
        return None;
    }
    let values = args
        .iter()
        .map(|arg| emit_array_element_expr(arg, ssa))
        .collect();
    Some(emit_pointer_direct_call(symbol, prefix, values, ssa))
}
