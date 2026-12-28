//! 構造化ログのwitnessを適用し、ABIへ渡す値を作る。

use super::super::{
    coerce_numeric_scalar, intrinsic_unbox_for_type, register_direct_call_decl,
    register_refcount_decls, register_unbox_decl, release_inline_arc, requires_numeric_unboxing,
    sanitize_llvm_global, EmittedValue, FixedIntegerType, LlvmBuilder, LlvmInstr,
    RecordBoundaryConversion,
};

pub(super) const FIELD: &str = "reml_std_observability_log_field_v1";
pub(super) const ERROR: &str = "reml_std_observability_log_error_v1";

pub(super) fn converts_argument(symbol: &str, index: usize) -> bool {
    matches!((symbol, index), (FIELD, 2) | (ERROR, 1))
}

/// providerの呼出し後に解放する変換結果を返す。変換前の引数は借用する。
pub(super) fn convert_argument(
    symbol: &str,
    ty: &str,
    value: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Option<String> {
    let operation = match symbol {
        FIELD => FIELD,
        ERROR => ERROR,
        _ => return None,
    };
    if let Some(method) = ssa.logging_witnesses.get(&(operation, ty.into())).cloned() {
        return emit_witness(operation, &method, ty, value, instrs, ssa);
    }
    let ptr = ssa.pointer_type();
    let mut args = vec![(ptr.clone(), value.to_owned())];
    if operation == FIELD {
        let converter = scalar_json_converter(ty, ssa.is_wasm_target())?;
        return Some(emit_conversion(converter, args, instrs, ssa));
    }
    if ssa.is_wasm_target() {
        let converter = match ty {
            "Str" => "reml_wasm_log_diagnostic_from_string_v1",
            "CollectError" => "reml_wasm_log_diagnostic_from_collect_error_v1",
            _ => return None,
        };
        return Some(emit_conversion(converter, args, instrs, ssa));
    }
    match ty {
        "Str" => {
            // from_errorは入力ownerを消費するので、借用中の入力を保持する。
            register_refcount_decls(ssa);
            instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: "@inc_ref".into(),
                args: args.clone(),
            });
            args.push(("i64".into(), "0".into()));
            Some(emit_conversion(
                "reml_std_errors_diagnostic_from_error_v1",
                args,
                instrs,
                ssa,
            ))
        }
        "CollectError" => {
            let record = RecordBoundaryConversion::for_type(ty)?.emit(value, true, ssa);
            instrs.extend(record.instrs);
            args[0].1.clone_from(&record.operand);
            let diagnostic =
                emit_conversion("reml_diagnostic_from_collect_error", args, instrs, ssa);
            instrs.push(release_inline_arc(record.operand, ssa));
            Some(diagnostic)
        }
        // フィールドから取り出した値の型は、別名を展開したレコードになる。型検査が認める
        // レコードは `Diagnostic` だけで、利用者の実装は先に処理している。
        ty if ty == "Diagnostic" || ty.starts_with('{') => {
            let converted =
                RecordBoundaryConversion::for_type("Diagnostic")?.emit(value, true, ssa);
            instrs.extend(converted.instrs);
            Some(converted.operand)
        }
        _ => None,
    }
}

fn scalar_json_converter(ty: &str, wasm: bool) -> Option<&'static str> {
    let (native, guest) = match ty {
        "Str" => (
            "reml_std_encode_json_string_v1",
            "reml_wasm_log_json_string_v1",
        ),
        "Bool" => ("reml_std_encode_json_bool_v1", "reml_wasm_log_json_bool_v1"),
        ty if matches!(ty, "Float" | "Float32" | "Float64")
            || FixedIntegerType::from_type_token(ty).is_some() =>
        {
            (
                "reml_std_encode_json_number_v1",
                "reml_wasm_log_json_number_v1",
            )
        }
        _ => return None,
    };
    Some(if wasm { guest } else { native })
}

fn emit_witness(
    operation: &str,
    method: &str,
    ty: &str,
    value: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> Option<String> {
    let ptr = ssa.pointer_type();
    let [parameter] = ssa.function_signature(method)?.as_slice() else {
        return None;
    };
    let parameter = parameter.clone();
    let mut input = value.to_owned();
    if requires_numeric_unboxing(&parameter, Some(ty)) {
        let boxed = EmittedValue {
            ty: ptr.clone(),
            operand: value.into(),
            instrs: Vec::new(),
        };
        let unboxed = coerce_numeric_scalar(boxed, &parameter, false, ssa, "log witness");
        instrs.extend(unboxed.instrs);
        input = unboxed.operand;
    } else if parameter != ptr {
        let unbox = intrinsic_unbox_for_type(&parameter, Some(ty), ssa)?;
        register_unbox_decl(ssa, unbox, &parameter);
        input = ssa.new_tmp("log_witness_input");
        instrs.push(LlvmInstr::Call {
            result: Some(input.clone()),
            ret_ty: parameter.clone(),
            callee: unbox.into(),
            args: vec![(ptr.clone(), value.into())],
        });
    }
    let result = ssa.new_tmp("log_witness_result");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ptr.clone(),
        callee: sanitize_llvm_global(method),
        args: vec![(parameter, input)],
    });
    match operation {
        FIELD => Some(retain_log_value(&result, instrs, ssa)),
        ERROR if !ssa.is_wasm_target() => {
            let converted =
                RecordBoundaryConversion::for_type("Diagnostic")?.emit(&result, true, ssa);
            instrs.extend(converted.instrs);
            instrs.push(release_inline_arc(result, ssa));
            Some(converted.operand)
        }
        _ => Some(result),
    }
}

/// 成功したJsonを保持する。失敗はproviderのSerializationFailedへ接続する。
fn retain_log_value(result: &str, instrs: &mut Vec<LlvmInstr>, ssa: &mut LlvmBuilder) -> String {
    let ptr = ssa.pointer_type();
    let operand = vec![(ptr.clone(), result.into())];
    let ok = ssa.new_tmp("log_witness_ok");
    let payload = ssa.new_tmp("log_witness_payload");
    let json = ssa.new_tmp("log_witness_json");
    register_direct_call_decl(ssa, "reml_is_ctor_Ok", "i1", &operand);
    register_direct_call_decl(ssa, "reml_adt_payload", &ptr, &operand);
    register_refcount_decls(ssa);
    instrs.push(LlvmInstr::Call {
        result: Some(ok.clone()),
        ret_ty: "i1".into(),
        callee: "@reml_is_ctor_Ok".into(),
        args: operand.clone(),
    });
    instrs.push(LlvmInstr::Call {
        result: Some(payload.clone()),
        ret_ty: ptr.clone(),
        callee: "@reml_adt_payload".into(),
        args: operand,
    });
    instrs.push(LlvmInstr::Raw(format!(
        "{json} = select i1 {ok}, {ptr} {payload}, {ptr} null"
    )));
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: "@inc_ref".into(),
        args: vec![(ptr, json.clone())],
    });
    instrs.push(release_inline_arc(result.into(), ssa));
    json
}

fn emit_conversion(
    callee: &str,
    args: Vec<(String, String)>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let ptr = ssa.pointer_type();
    register_direct_call_decl(ssa, callee, &ptr, &args);
    let converted = ssa.new_tmp("log_converted_argument");
    instrs.push(LlvmInstr::Call {
        result: Some(converted.clone()),
        ret_ty: ptr,
        callee: format!("@{callee}"),
        args,
    });
    converted
}
