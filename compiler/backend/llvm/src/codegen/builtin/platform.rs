//! Lowers platform-specific direct calls and checks provider target applicability.
use super::super::{
    emit_array_element_expr, emit_value_expr, ensure_call_arg_pointer, ensure_string_value,
    register_direct_call_decl, sanitize_llvm_ident, BuiltinCallKind, EmittedValue, LlvmBuilder,
    LlvmInstr, MirExpr, MirExprId,
};
use crate::target_machine::Triple;
use std::collections::HashMap;

pub(in crate::codegen) fn reject_unavailable_target(
    kind: BuiltinCallKind,
    arity: usize,
    ssa: &LlvmBuilder,
) -> Option<EmittedValue> {
    let darwin = matches!(ssa.triple, Triple::AppleDarwin | Triple::AppleDarwinArm64);
    let unix = darwin || matches!(ssa.triple, Triple::LinuxGNU | Triple::LinuxGNUArm64);
    let (path, target, ty, operand) = match (kind, arity) {
        (BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len, 1) if !darwin => (
            "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
            "apple-darwin",
            "i64".into(),
            "0",
        ),
        (BuiltinCallKind::PlatformPosixProcessSpawn, 1) if !unix => (
            "std.platform.posix.process.spawn",
            "unix",
            "i64".into(),
            "0",
        ),
        (BuiltinCallKind::PlatformPosixProcessSpawnHandle, 2) if !unix => (
            "std.platform.posix.process.spawn_handle",
            "unix",
            ssa.pointer_type(),
            "null",
        ),
        (BuiltinCallKind::PlatformPosixProcessWait, 1) if !unix => {
            ("std.platform.posix.process.wait", "unix", "i64".into(), "0")
        }
        (BuiltinCallKind::PlatformPosixProcessKill, 1) if !unix => (
            "std.platform.posix.process.kill",
            "unix",
            ssa.pointer_type(),
            "null",
        ),
        _ => return None,
    };
    let actual = ssa.triple.as_str();
    ssa.record_recovery_error(
        "backend.lowering.platform_target_unsupported",
        target,
        actual,
        &format!("{path}のLLVM AOT providerは{actual}に対応していません"),
    );
    Some(EmittedValue {
        ty,
        operand: operand.into(),
        instrs: Vec::new(),
    })
}

pub(in crate::codegen) fn mac_foundation_ns_string_utf16_len(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let value = ensure_string_value(
        emit_value_expr(args[0], expr_map, ssa),
        ssa,
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len value",
    );
    let mut instrs = value.instrs;
    let symbol_name = "std.platform.mac.cocoa.foundation.nsstring_utf16_len";
    let ret_ty = "i64".to_string();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(string_ty.clone(), value.operand.clone())],
    );
    let result = ssa.new_tmp("platform_nsstring_utf16_len");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(string_ty, value.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn system_daemon_daemonize(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let options = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = options.instrs;
    let symbol_name = "std.platform.system.daemon.daemonize";
    let ret_ty = ssa.pointer_type();
    let call_args = vec![(ssa.pointer_type(), options.operand.clone())];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("platform_system_daemon_daemonize");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn posix_process_spawn(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let value = ensure_string_value(
        emit_value_expr(args[0], expr_map, ssa),
        ssa,
        "std.platform.posix.process.spawn program",
    );
    let mut instrs = value.instrs;
    let symbol_name = "std.platform.posix.process.spawn";
    let ret_ty = "i64".to_string();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(string_ty.clone(), value.operand.clone())],
    );
    let result = ssa.new_tmp("platform_posix_process_spawn");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(string_ty, value.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn posix_process_spawn_handle(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let program = ensure_string_value(
        emit_value_expr(args[0], expr_map, ssa),
        ssa,
        "std.platform.posix.process.spawn_handle program",
    );
    let argv = ensure_call_arg_pointer(emit_value_expr(args[1], expr_map, ssa), ssa);
    let mut instrs = program.instrs;
    instrs.extend(argv.instrs);
    let symbol_name = "reml_std_platform_posix_process_spawn_handle_v2";
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    let call_args = vec![
        (string_ty.clone(), program.operand.clone()),
        (ssa.pointer_type(), argv.operand.clone()),
    ];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("platform_posix_process_spawn_handle");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![
            (string_ty, program.operand),
            (ssa.pointer_type(), argv.operand),
        ],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn posix_process_wait(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let handle = ensure_call_arg_pointer(emit_value_expr(args[0], expr_map, ssa), ssa);
    let mut instrs = handle.instrs;
    let (symbol_name, result_prefix, ret_ty) = match kind {
        BuiltinCallKind::PlatformPosixProcessWait => (
            "std.platform.posix.process.wait",
            "platform_posix_process_wait",
            "i64".to_string(),
        ),
        BuiltinCallKind::PlatformPosixProcessKill => (
            "reml_std_platform_posix_process_kill_v2",
            "platform_posix_process_kill",
            ssa.pointer_type(),
        ),
        _ => unreachable!(),
    };
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(ssa.pointer_type(), handle.operand.clone())],
    );
    let result = ssa.new_tmp(result_prefix);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(ssa.pointer_type(), handle.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_nsstring_utf16_len(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let value = ensure_string_value(
        emit_array_element_expr(&args[0], ssa),
        ssa,
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len value",
    );
    let mut instrs = value.instrs;
    let symbol_name = "std.platform.mac.cocoa.foundation.nsstring_utf16_len";
    let ret_ty = "i64".to_string();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(string_ty.clone(), value.operand.clone())],
    );
    let result = ssa.new_tmp("platform_nsstring_utf16_len");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(string_ty, value.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_daemonize(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let options = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let mut instrs = options.instrs;
    let symbol_name = "std.platform.system.daemon.daemonize";
    let ret_ty = ssa.pointer_type();
    let call_args = vec![(ssa.pointer_type(), options.operand.clone())];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("platform_system_daemon_daemonize");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: call_args,
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_process_spawn(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let value = ensure_string_value(
        emit_array_element_expr(&args[0], ssa),
        ssa,
        "std.platform.posix.process.spawn program",
    );
    let mut instrs = value.instrs;
    let symbol_name = "std.platform.posix.process.spawn";
    let ret_ty = "i64".to_string();
    let string_ty = ssa.string_type();
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(string_ty.clone(), value.operand.clone())],
    );
    let result = ssa.new_tmp("platform_posix_process_spawn");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(string_ty, value.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_process_spawn_handle(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 2 {
        return None;
    }
    let program = ensure_string_value(
        emit_array_element_expr(&args[0], ssa),
        ssa,
        "std.platform.posix.process.spawn_handle program",
    );
    let argv = ensure_call_arg_pointer(emit_array_element_expr(&args[1], ssa), ssa);
    let mut instrs = program.instrs;
    instrs.extend(argv.instrs);
    let symbol_name = "reml_std_platform_posix_process_spawn_handle_v2";
    let ret_ty = ssa.pointer_type();
    let string_ty = ssa.string_type();
    let call_args = vec![
        (string_ty.clone(), program.operand.clone()),
        (ssa.pointer_type(), argv.operand.clone()),
    ];
    register_direct_call_decl(ssa, symbol_name, &ret_ty, &call_args);
    let result = ssa.new_tmp("platform_posix_process_spawn_handle");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![
            (string_ty, program.operand),
            (ssa.pointer_type(), argv.operand),
        ],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_wait_or_kill(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if args.len() != 1 {
        return None;
    }
    let handle = ensure_call_arg_pointer(emit_array_element_expr(&args[0], ssa), ssa);
    let mut instrs = handle.instrs;
    let (symbol_name, result_prefix, ret_ty) = match kind {
        BuiltinCallKind::PlatformPosixProcessWait => (
            "std.platform.posix.process.wait",
            "platform_posix_process_wait",
            "i64".to_string(),
        ),
        BuiltinCallKind::PlatformPosixProcessKill => (
            "reml_std_platform_posix_process_kill_v2",
            "platform_posix_process_kill",
            ssa.pointer_type(),
        ),
        _ => unreachable!(),
    };
    register_direct_call_decl(
        ssa,
        symbol_name,
        &ret_ty,
        &[(ssa.pointer_type(), handle.operand.clone())],
    );
    let result = ssa.new_tmp(result_prefix);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(symbol_name)),
        args: vec![(ssa.pointer_type(), handle.operand)],
    });
    Some(EmittedValue {
        ty: ret_ty,
        operand: result,
        instrs,
    })
}
