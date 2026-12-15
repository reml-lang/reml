//! Shared MIR and inline parsing APIs for checking and evaluating arguments and preparing fixed ABI calls.
use super::super::{
    emit_array_element_expr, emit_parse_i64_arg, emit_parse_string_ptr_arg, emit_value_expr,
    ensure_call_arg_pointer, ensure_char_value, register_direct_call_decl, sanitize_llvm_ident,
    BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
};
use std::collections::HashMap;

pub(in crate::codegen) fn handles(kind: BuiltinCallKind) -> bool {
    matches!(
        kind,
        BuiltinCallKind::ParseChar
            | BuiltinCallKind::ParseDoNotation
            | BuiltinCallKind::ParseExpectKeyword
            | BuiltinCallKind::ParseExpectSymbol
            | BuiltinCallKind::ParseFailWithExpectations
            | BuiltinCallKind::ParseU64
            | BuiltinCallKind::ParseRequireNfc
            | BuiltinCallKind::ParseSpanEmpty
            | BuiltinCallKind::ParseStreamDemandHint
            | BuiltinCallKind::ParseStreamOutcome
            | BuiltinCallKind::ParseStringCaseInsensitive
            | BuiltinCallKind::ParseWarnConfusable
    )
}

pub(in crate::codegen) fn arity_is_valid(kind: BuiltinCallKind, arity: usize) -> bool {
    match kind {
        BuiltinCallKind::ParseSpanEmpty | BuiltinCallKind::ParseStreamDemandHint => arity == 0,
        BuiltinCallKind::ParseChar
        | BuiltinCallKind::ParseDoNotation
        | BuiltinCallKind::ParseExpectKeyword
        | BuiltinCallKind::ParseExpectSymbol
        | BuiltinCallKind::ParseRequireNfc
        | BuiltinCallKind::ParseStreamOutcome
        | BuiltinCallKind::ParseStringCaseInsensitive
        | BuiltinCallKind::ParseWarnConfusable => arity == 1,
        BuiltinCallKind::ParseFailWithExpectations => arity == 3,
        BuiltinCallKind::ParseU64 => arity == 2,
        _ => false,
    }
}

/// Lowers parse APIs wired to hook IDs in S1.3 through a common ABI for MIR and inline input.
pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let pointer_ty = ssa.pointer_type();
    let mut instrs = Vec::new();
    let (symbol, result_prefix, call_args) = match kind {
        BuiltinCallKind::ParseChar => char_arg(args, ssa, &mut instrs),
        BuiltinCallKind::ParseDoNotation => build_arg(args, ssa, &pointer_ty, &mut instrs),
        BuiltinCallKind::ParseExpectKeyword
        | BuiltinCallKind::ParseExpectSymbol
        | BuiltinCallKind::ParseRequireNfc
        | BuiltinCallKind::ParseStringCaseInsensitive
        | BuiltinCallKind::ParseWarnConfusable => {
            string_arg(kind, args, ssa, &pointer_ty, &mut instrs)
        }
        BuiltinCallKind::ParseFailWithExpectations => {
            failure_args(args, ssa, &pointer_ty, &mut instrs)
        }
        BuiltinCallKind::ParseU64 => u64_args(args, ssa, &pointer_ty, &mut instrs),
        BuiltinCallKind::ParseSpanEmpty => {
            ("reml_std_parse_span_empty", "parse_span_empty", Vec::new())
        }
        BuiltinCallKind::ParseStreamDemandHint => (
            "reml_std_parse_stream_demand_hint",
            "parse_stream_demand_hint",
            Vec::new(),
        ),
        BuiltinCallKind::ParseStreamOutcome => outcome_arg(args, ssa, &pointer_ty, &mut instrs),
        _ => unreachable!("explicit parse lowering called for a non-explicit builtin"),
    };
    register_direct_call_decl(ssa, symbol, &pointer_ty, &call_args);
    let result = ssa.new_tmp(result_prefix);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: pointer_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol)),
        args: call_args,
    });
    EmittedValue {
        ty: pointer_ty,
        operand: result,
        instrs,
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
        .map(|arg| emit_array_element_expr(arg, ssa))
        .collect::<Vec<_>>();
    Some(emit(kind, &evaluated_args, ssa))
}

type CallSpec = (&'static str, &'static str, Vec<(String, String)>);

fn char_arg(args: &[EmittedValue], ssa: &mut LlvmBuilder, instrs: &mut Vec<LlvmInstr>) -> CallSpec {
    let value = ensure_char_value(args[0].clone(), ssa, "parse.char");
    instrs.extend(value.instrs);
    (
        "reml_std_parse_char",
        "parse_char",
        vec![("i32".into(), value.operand)],
    )
}

fn build_arg(
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
    pointer_ty: &str,
    instrs: &mut Vec<LlvmInstr>,
) -> CallSpec {
    let build = ensure_call_arg_pointer(args[0].clone(), ssa);
    instrs.extend(build.instrs);
    (
        "reml_std_parse_do_notation",
        "parse_do_notation",
        vec![(pointer_ty.to_owned(), build.operand)],
    )
}

fn string_arg(
    kind: BuiltinCallKind,
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
    pointer_ty: &str,
    instrs: &mut Vec<LlvmInstr>,
) -> CallSpec {
    let (context, symbol, prefix) = string_abi(kind);
    let (value, more) = emit_parse_string_ptr_arg(args[0].clone(), ssa, context);
    instrs.extend(more);
    (symbol, prefix, vec![(pointer_ty.to_owned(), value)])
}

fn failure_args(
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
    pointer_ty: &str,
    instrs: &mut Vec<LlvmInstr>,
) -> CallSpec {
    let (message, more) =
        emit_parse_string_ptr_arg(args[0].clone(), ssa, "parse.fail_with_expectations");
    instrs.extend(more);
    let expected = ensure_call_arg_pointer(args[1].clone(), ssa);
    instrs.extend(expected.instrs);
    let (unexpected, more) = emit_parse_string_ptr_arg(
        args[2].clone(),
        ssa,
        "parse.fail_with_expectations unexpected",
    );
    instrs.extend(more);
    (
        "reml_std_parse_fail_with_expectations",
        "parse_fail_with_expectations",
        vec![
            (pointer_ty.to_owned(), message),
            (pointer_ty.to_owned(), expected.operand),
            (pointer_ty.to_owned(), unexpected),
        ],
    )
}

fn u64_args(
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
    pointer_ty: &str,
    instrs: &mut Vec<LlvmInstr>,
) -> CallSpec {
    let (value, more) = emit_parse_string_ptr_arg(args[0].clone(), ssa, "parse.parse_u64");
    instrs.extend(more);
    let (radix, more) = emit_parse_i64_arg(args[1].clone(), ssa, "parse.parse_u64");
    instrs.extend(more);
    (
        "reml_std_parse_parse_u64",
        "parse_u64",
        vec![(pointer_ty.to_owned(), value), ("i64".into(), radix)],
    )
}

fn outcome_arg(
    args: &[EmittedValue],
    ssa: &mut LlvmBuilder,
    pointer_ty: &str,
    instrs: &mut Vec<LlvmInstr>,
) -> CallSpec {
    let value = ensure_call_arg_pointer(args[0].clone(), ssa);
    instrs.extend(value.instrs);
    (
        "reml_std_parse_stream_outcome",
        "parse_stream_outcome",
        vec![(pointer_ty.to_owned(), value.operand)],
    )
}

fn string_abi(kind: BuiltinCallKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        BuiltinCallKind::ParseExpectKeyword => (
            "parse.expect_keyword",
            "reml_std_parse_expect_keyword",
            "parse_expect_keyword",
        ),
        BuiltinCallKind::ParseExpectSymbol => (
            "parse.expect_symbol",
            "reml_std_parse_expect_symbol",
            "parse_expect_symbol",
        ),
        BuiltinCallKind::ParseRequireNfc => (
            "parse.require_nfc",
            "reml_std_parse_require_nfc",
            "parse_require_nfc",
        ),
        BuiltinCallKind::ParseStringCaseInsensitive => (
            "parse.string_case_insensitive",
            "reml_std_parse_string_case_insensitive",
            "parse_string_case_insensitive",
        ),
        BuiltinCallKind::ParseWarnConfusable => (
            "parse.warn_confusable",
            "reml_std_parse_warn_confusable",
            "parse_warn_confusable",
        ),
        _ => unreachable!(),
    }
}
