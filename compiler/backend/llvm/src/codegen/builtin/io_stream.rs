//! Lowers `std.io.stream` witness and callback ABIs and cleans up borrowed temporaries.
use super::super::{
    emit_boxed_value_expr, emit_native_callback_layout, emit_native_io_result_conversion,
    emit_value_expr, ensure_call_arg_pointer, ensure_i64_value, library_callbacks,
    register_direct_call_decl, release_borrowed_call_temporary, release_inline_arc,
    sanitize_llvm_ident, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    MirExprKind,
};
use std::collections::HashMap;

struct StreamArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
    resource_operand: String,
    resource_was_boxed: bool,
    callback_operand: String,
}

pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let (symbol, scalar_second) = match kind {
        BuiltinCallKind::IoStreamFlush => ("reml_std_io_stream_flush_v1", false),
        BuiltinCallKind::IoStreamRead => ("reml_std_io_stream_read_v2", true),
        BuiltinCallKind::IoStreamReadExact => ("reml_std_io_stream_read_exact_v1", true),
        BuiltinCallKind::IoStreamWrite => ("reml_std_io_stream_write_v1", false),
        BuiltinCallKind::IoStreamWriteAll => ("reml_std_io_stream_write_all_v1", false),
        _ => unreachable!("fixed io stream witness lowering"),
    };
    let expected = if matches!(kind, BuiltinCallKind::IoStreamFlush) {
        2
    } else {
        3
    };
    if args.len() != expected {
        return None;
    }
    let mut prepared = evaluate_arguments(expected, scalar_second, args, expr_map, ssa);
    let short_read = matches!(kind, BuiltinCallKind::IoStreamRead);
    let native_callback = matches!(
        kind,
        BuiltinCallKind::IoStreamRead | BuiltinCallKind::IoStreamReadExact
    )
    .then(|| {
        let propagating = short_read || ssa.record_panic_checkpoint;
        let callback = emit_native_callback_layout(
            &prepared.callback_operand,
            None,
            Some("IoError"),
            propagating,
            ssa,
        );
        prepared.instrs.extend(callback.instrs);
        prepared.call_args.last_mut().expect("Reader callback").1 = callback.operand.clone();
        callback.operand
    });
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
    let result = if let Some(callback) = native_callback {
        prepared.instrs.push(release_inline_arc(callback, ssa));
        if ssa.record_panic_checkpoint {
            ssa.panic_checkpoint = Some(prepared.instrs.len());
        }
        let converted = emit_native_io_result_conversion(&result, symbol, false, ssa);
        prepared.instrs.extend(converted.instrs);
        prepared.instrs.push(release_inline_arc(result, ssa));
        converted.operand
    } else {
        library_callbacks::checkpoint(symbol, &prepared.instrs, ssa);
        result
    };
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs: prepared.instrs,
    })
}

fn evaluate_arguments(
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
    if expected == 3 {
        if scalar_second {
            let value = ensure_i64_value(
                emit_value_expr(args[1], expr_map, ssa),
                ssa,
                "std.io.stream size",
            );
            instrs.extend(value.instrs);
            call_args.push(("i64".into(), value.operand));
        } else {
            let value = emit_boxed_value_expr(args[1], expr_map, ssa);
            instrs.extend(value.instrs);
            call_args.push((ssa.pointer_type(), value.operand));
        }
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
    if expected == 3 && !scalar_second {
        prepared.instrs.extend(release_borrowed_call_temporary(
            args[1],
            &prepared.call_args[1].1,
            expr_map,
            ssa,
        ));
    }
    prepared.instrs.extend(release_borrowed_call_temporary(
        args[expected - 1],
        &prepared.callback_operand,
        expr_map,
        ssa,
    ));
}
