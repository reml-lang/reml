//! Looks up unimplemented standard APIs and handles diagnostics and recovery once before evaluating children.
use super::super::{
    builtin_api_routes, extract_local_name_from_summary, map_type_token_to_llvm,
    module_binding_default_initializer, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    MirExprKind,
};
use reml_api_ids::StdApiId;
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Recovery {
    PointerNull,
    TypedDefault,
}
struct Rule {
    lookup: fn(StdApiId) -> Option<&'static str>,
    code: &'static str,
    label: &'static str,
    recovery: Recovery,
}
// Preserve the existing lookup precedence and provider classifications.
const RULES: &[Rule] = &[
    Rule {
        lookup: builtin_api_routes::unsupported_collections_api,
        code: "backend.lowering.unsupported_std_collections_api",
        label: "collections",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_time_api,
        code: "backend.lowering.unsupported_std_time_api",
        label: "time",
        recovery: Recovery::PointerNull,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_concurrency_api,
        code: "backend.lowering.unsupported_std_concurrency_api",
        label: "concurrency",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_encode_api,
        code: "backend.lowering.unsupported_std_encode_api",
        label: "encode",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_errors_api,
        code: "backend.lowering.unsupported_std_errors_api",
        label: "errors",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_io_api,
        code: "backend.lowering.unsupported_std_io_api",
        label: "IO",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_interop_api,
        code: "backend.lowering.unsupported_std_interop_api",
        label: "interop",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_platform_api,
        code: "backend.lowering.unsupported_std_platform_api",
        label: "platform",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_system_api,
        code: "backend.lowering.unsupported_std_system_api",
        label: "system",
        recovery: Recovery::TypedDefault,
    },
    Rule {
        lookup: builtin_api_routes::unsupported_tools_api,
        code: "backend.lowering.unsupported_std_tools_api",
        label: "tools",
        recovery: Recovery::TypedDefault,
    },
];

fn resolve(id: Option<StdApiId>) -> Option<(&'static str, &'static Rule)> {
    let id = id?;
    RULES
        .iter()
        .find_map(|rule| (rule.lookup)(id).map(|path| (path, rule)))
}

pub(in crate::codegen) fn reject(
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some((path, rule)) = resolve(expr.std_api_id) {
        let source_path = reml_contracts::stdlib::v3::source_spelling(path);
        ssa.record_recovery_error(
            rule.code,
            "LLVM AOT provider",
            &source_path,
            &format!("{source_path}のLLVM AOT providerは未接続です"),
        );
        return Some(recover(path, rule.label, rule.recovery, &expr.ty, ssa));
    }
    let callee = match &expr.kind {
        MirExprKind::Call { callee, .. } => expr_map.get(callee).copied()?,
        _ => expr,
    };
    let MirExprKind::Identifier { summary } = &callee.kind else {
        return None;
    };
    if !summary.contains("std.text.")
        && !summary.contains("official.text.")
        && !summary.contains("official.time.")
    {
        return None;
    }
    let name = extract_local_name_from_summary(summary)?;
    if let Some(code) = ssa
        .is_wasm_target()
        .then(|| official_package_wasm_rejection(&name))
        .flatten()
    {
        ssa.record_recovery_error(
            code,
            "Wasm provider",
            &name,
            &format!("{name}はこのWasmターゲットでは未対応です"),
        );
        return Some(recover(
            &name,
            "official package",
            Recovery::TypedDefault,
            &expr.ty,
            ssa,
        ));
    }
    let path = builtin_api_routes::unsupported_text_path(&name)?;
    ssa.record_recovery_error(
        "backend.lowering.unsupported_std_text_api",
        "LLVM AOT provider",
        path,
        &format!("{path}のLLVM AOT providerは未接続です"),
    );
    Some(recover(path, "text", Recovery::TypedDefault, &expr.ty, ssa))
}

fn official_package_wasm_rejection(path: &str) -> Option<&'static str> {
    use reml_contracts::stdlib::v3::{official_text_direct_symbol, official_time_direct_symbol};
    if official_text_direct_symbol(path).is_some() {
        Some("official.text.unsupported_target")
    } else if official_time_direct_symbol(path).is_some() {
        Some("official.time.unsupported_target")
    } else {
        None
    }
}

fn recover(
    path: &str,
    label: &str,
    recovery: Recovery,
    ty: &str,
    ssa: &LlvmBuilder,
) -> EmittedValue {
    match recovery {
        Recovery::PointerNull => EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: recovery_comment(path, label),
        },
        Recovery::TypedDefault => {
            let expected_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
            EmittedValue {
                ty: expected_ty.clone(),
                operand: module_binding_default_initializer(&expected_ty, ssa),
                instrs: recovery_comment(path, label),
            }
        }
    }
}

fn recovery_comment(path: &str, label: &str) -> Vec<LlvmInstr> {
    vec![LlvmInstr::Comment(format!(
        "unsupported {label} API: {path}"
    ))]
}
