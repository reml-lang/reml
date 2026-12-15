//! Fixed ABI for builtin LSP server and severity constructors.
use super::super::{
    builtin_api_routes, BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExprId, StdApiId,
    INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_ERROR, INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_HINT,
    INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_INFORMATION, INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING,
    INTRINSIC_LSP_SERVER,
};

pub(in crate::codegen) fn severity_value_kind(id: Option<StdApiId>) -> Option<BuiltinCallKind> {
    match id.and_then(builtin_api_routes::resolve) {
        kind @ Some(
            BuiltinCallKind::LspDiagnosticSeverityError
            | BuiltinCallKind::LspDiagnosticSeverityWarning
            | BuiltinCallKind::LspDiagnosticSeverityInformation
            | BuiltinCallKind::LspDiagnosticSeverityHint,
        ) => kind,
        _ => None,
    }
}

pub(in crate::codegen) fn server(
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!("declare {} {}()", ssa.pointer_type(), INTRINSIC_LSP_SERVER);
    ssa.register_decl(decl);
    let result = ssa.new_tmp("lsp_server");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_LSP_SERVER.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

pub(in crate::codegen) fn severity(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let callee = severity_intrinsic(kind);
    let decl = format!("declare {} {}()", ssa.pointer_type(), callee);
    ssa.register_decl(decl);
    let result = ssa.new_tmp("lsp_diagnostic_severity");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

fn severity_intrinsic(kind: BuiltinCallKind) -> &'static str {
    match kind {
        BuiltinCallKind::LspDiagnosticSeverityError => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_ERROR,
        BuiltinCallKind::LspDiagnosticSeverityWarning => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING,
        BuiltinCallKind::LspDiagnosticSeverityInformation => {
            INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_INFORMATION
        }
        BuiltinCallKind::LspDiagnosticSeverityHint => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_HINT,
        _ => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING,
    }
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_server(
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let decl = format!("declare {} {}()", ssa.pointer_type(), INTRINSIC_LSP_SERVER);
    ssa.register_decl(decl);
    let result = ssa.new_tmp("lsp_server");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_LSP_SERVER.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

// Borrow the same SSA values as the inline path and leave cleanup with the caller.
pub(in crate::codegen) fn inline_severity(
    kind: BuiltinCallKind,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let callee = match kind {
        BuiltinCallKind::LspDiagnosticSeverityError => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_ERROR,
        BuiltinCallKind::LspDiagnosticSeverityWarning => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING,
        BuiltinCallKind::LspDiagnosticSeverityInformation => {
            INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_INFORMATION
        }
        BuiltinCallKind::LspDiagnosticSeverityHint => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_HINT,
        _ => INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING,
    };
    let decl = format!("declare {} {}()", ssa.pointer_type(), callee);
    ssa.register_decl(decl);
    let result = ssa.new_tmp("lsp_diagnostic_severity");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}
