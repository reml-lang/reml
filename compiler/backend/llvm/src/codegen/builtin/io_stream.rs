//! Lowers `std.io.stream`, CSV, and JSON witness and callback ABIs and cleans up borrowed temporaries.
use super::super::{
    emit_boxed_value_expr, emit_native_callback_layout, emit_native_io_result_conversion,
    emit_value_expr, ensure_call_arg_pointer, ensure_i64_value, native_record_boundary_plan,
    register_direct_call_decl, release_borrowed_call_temporary, release_inline_arc,
    sanitize_llvm_ident, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    MirExprKind,
};
use std::collections::HashMap;

struct StreamArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
    resource_operand: String,
    argument_operands: Vec<String>,
    resource_was_boxed: bool,
    callback_operand: String,
    /// ランタイムの並びに直したレコード。元の値とは別に解放する。
    converted_records: Vec<String>,
}

pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    // 公開引数の個数に、型検査が加えたコールバックの1個を含める。
    let (symbol, expected, scalar_second) = match kind {
        BuiltinCallKind::IoCsvWriteRecord => ("reml_std_encode_csv_write_record_v2", 4, false),
        BuiltinCallKind::IoJsonRead => ("reml_std_encode_json_read_v2", 3, false),
        BuiltinCallKind::IoJsonWrite => ("reml_std_encode_json_write_v2", 4, false),
        BuiltinCallKind::IoStreamFlush => ("reml_std_io_stream_flush_v1", 2, false),
        BuiltinCallKind::IoStreamRead => ("reml_std_io_stream_read_v2", 3, true),
        BuiltinCallKind::IoStreamReadExact => ("reml_std_io_stream_read_exact_v1", 3, true),
        BuiltinCallKind::IoStreamWrite => ("reml_std_io_stream_write_v1", 3, false),
        BuiltinCallKind::IoStreamWriteAll => ("reml_std_io_stream_write_all_v1", 3, false),
        _ => unreachable!("fixed io stream witness lowering"),
    };
    if args.len() != expected {
        return None;
    }
    let mut prepared = evaluate_arguments(symbol, expected, scalar_second, args, expr_map, ssa);
    // `Buffer` を貸す読み取りは、パニックした関数から借用を必ず返してもらう。
    let lends_buffer = matches!(
        kind,
        BuiltinCallKind::IoStreamRead | BuiltinCallKind::IoJsonRead
    );
    let callback = emit_native_callback_layout(
        &prepared.callback_operand,
        None,
        Some("IoError"),
        lends_buffer || ssa.record_panic_checkpoint,
        ssa,
    );
    prepared.instrs.extend(callback.instrs);
    prepared.call_args.last_mut().expect("I/O callback").1 = callback.operand.clone();
    let ret_ty = ssa.pointer_type();
    register_direct_call_decl(ssa, symbol, &ret_ty, &prepared.call_args);
    let result = ssa.new_tmp("io_stream");
    prepared.instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol)),
        args: prepared.call_args.clone(),
    });
    release_temporaries(expected, scalar_second, args, expr_map, &mut prepared, ssa);
    prepared
        .instrs
        .push(release_inline_arc(callback.operand, ssa));
    if ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(prepared.instrs.len());
    }
    // 形式の変換の失敗は `code` と `message` だけなので、配置を変換しない。
    let result = if symbol.starts_with("reml_std_io_stream_") {
        let converted = emit_native_io_result_conversion(&result, symbol, false, ssa);
        prepared.instrs.extend(converted.instrs);
        prepared.instrs.push(release_inline_arc(result, ssa));
        converted.operand
    } else {
        result
    };
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs: prepared.instrs,
    })
}

fn evaluate_arguments(
    symbol: &str,
    expected: usize,
    scalar_second: bool,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> StreamArguments {
    let resource = emit_value_expr(args[0], expr_map, ssa);
    let resource_was_boxed = resource.ty != ssa.pointer_type();
    let resource = ensure_call_arg_pointer(resource, ssa);
    let mut instrs = resource.instrs;
    let mut call_args = vec![(ssa.pointer_type(), resource.operand.clone())];
    let plan = native_record_boundary_plan(symbol);
    let mut argument_operands = vec![resource.operand.clone()];
    let mut converted_records = Vec::new();
    for (index, arg) in args.iter().enumerate().take(expected - 1).skip(1) {
        let value = if scalar_second {
            ensure_i64_value(
                emit_value_expr(*arg, expr_map, ssa),
                ssa,
                "std.io.stream size",
            )
        } else {
            emit_boxed_value_expr(*arg, expr_map, ssa)
        };
        let ty = if scalar_second {
            "i64".into()
        } else {
            ssa.pointer_type()
        };
        instrs.extend(value.instrs);
        argument_operands.push(value.operand.clone());
        let record = plan
            .as_ref()
            .and_then(|plan| plan.parameters.get(index)?.as_ref());
        let operand = if let Some(record) = record {
            let converted = record.emit(&value.operand, true, ssa);
            instrs.extend(converted.instrs);
            converted_records.push(converted.operand.clone());
            converted.operand
        } else {
            value.operand
        };
        call_args.push((ty, operand));
    }
    let callback_index = expected - 1;
    let callback =
        ensure_call_arg_pointer(emit_value_expr(args[callback_index], expr_map, ssa), ssa);
    instrs.extend(callback.instrs);
    call_args.push((ssa.pointer_type(), callback.operand.clone()));
    StreamArguments {
        instrs,
        call_args,
        resource_operand: resource.operand,
        resource_was_boxed,
        callback_operand: callback.operand,
        argument_operands,
        converted_records,
    }
}

fn release_temporaries(
    expected: usize,
    scalar_second: bool,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    prepared: &mut StreamArguments,
    ssa: &mut LlvmBuilder,
) {
    let mut resource_cleanup =
        release_borrowed_call_temporary(args[0], &prepared.resource_operand, expr_map, ssa);
    if resource_cleanup.is_empty()
        && (prepared.resource_was_boxed
            || expr_map
                .get(&args[0])
                .is_some_and(|expr| matches!(expr.kind, MirExprKind::Call { .. })))
    {
        resource_cleanup.push(release_inline_arc(prepared.resource_operand.clone(), ssa));
    }
    prepared.instrs.extend(resource_cleanup);
    if !scalar_second {
        for index in 1..expected - 1 {
            prepared.instrs.extend(release_borrowed_call_temporary(
                args[index],
                &prepared.argument_operands[index],
                expr_map,
                ssa,
            ));
        }
    }
    for record in std::mem::take(&mut prepared.converted_records) {
        prepared.instrs.push(release_inline_arc(record, ssa));
    }
    prepared.instrs.extend(release_borrowed_call_temporary(
        args[expected - 1],
        &prepared.callback_operand,
        expr_map,
        ssa,
    ));
}
