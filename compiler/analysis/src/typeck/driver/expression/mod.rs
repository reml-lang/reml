//! Inference handlers for individual expression kinds, separate from the common driver.
pub(super) mod field_access;
pub(super) mod identifier;
pub(super) mod index;
pub(super) mod json_literal;
pub(super) mod list_items;
pub(super) mod literal;
pub(super) mod module_path;
mod operand_bindings;
pub(super) mod ordering;
pub(super) mod record_update;
mod reference_state;
pub(super) mod tuple_access;
pub(super) use reference_state::NameLookupState;
pub(super) mod as_cast;
pub(super) mod asm;
pub(super) mod assign;
pub(super) mod async_block;
pub(super) mod await_expr;
pub(super) mod binary;
pub(super) mod block;
pub(super) mod break_expr;
pub(super) mod call;
pub(super) mod comparison;
pub(super) mod effect_block;
pub(super) mod for_expr;
pub(super) mod function_address;
pub(super) mod handle;
pub(super) mod if_else;
pub(super) mod interpolated_string;
pub(super) mod join;
pub(super) mod lambda;
pub(super) mod llvm_ir;
pub(super) mod loop_expr;
pub(super) mod match_expr;
pub(super) mod perform_call;
pub(super) mod pipe;
pub(super) mod propagate;
pub(super) mod rec;
pub(super) mod resume;
pub(super) mod return_expr;
pub(super) mod spawn;
pub(super) mod type_selection;
pub(super) mod unary;
pub(super) mod unsafe_block;
pub(super) mod variants;
pub(super) mod while_expr;
pub(super) mod yield_expr;

pub(super) mod captures;

use super::{BuiltinType, Type, TypedExprKindDraft};
use reml_mir::c_scalar::{CFunctionPointer, C_CALLBACK_BIND, C_CALLBACK_FREE, C_FUNCTION_POINTER};

pub(super) fn c_function_pointer_parts(ty: &Type) -> Option<(&[Type], &Type)> {
    let Type::App {
        constructor,
        arguments,
    } = ty
    else {
        return None;
    };
    if constructor.as_str() != C_FUNCTION_POINTER {
        return None;
    }
    let [arguments, result] = arguments.as_slice() else {
        return None;
    };
    match arguments {
        Type::Builtin(BuiltinType::Unit) => Some((&[], result)),
        Type::App {
            constructor,
            arguments,
        } if constructor.as_str() == "Tuple" => Some((arguments, result)),
        _ => None,
    }
}

/// `Option<FnPtr<...>>` に包んだ `FnPtr` の型。
pub(super) fn optional_function_pointer(ty: &Type) -> Option<&Type> {
    let Type::App {
        constructor,
        arguments,
    } = ty
    else {
        return None;
    };
    match arguments.as_slice() {
        [inner] if constructor == "Option" => c_function_pointer_parts(inner).map(|_| inner),
        _ => None,
    }
}

/// 引数と戻り値をすべて C へ渡せるときの `FnPtr` の型。
fn function_pointer_type(parameters: &[Type], result: &Type) -> Option<Type> {
    let labels = parameters.iter().map(Type::label).collect::<Vec<_>>();
    CFunctionPointer::from_signature(labels.iter().map(String::as_str), &result.label())?;
    let arguments = if parameters.is_empty() {
        Type::builtin(BuiltinType::Unit)
    } else {
        Type::app("Tuple", parameters.to_vec())
    };
    Some(Type::app(
        C_FUNCTION_POINTER,
        vec![arguments, result.clone()],
    ))
}

fn extern_function_value(
    env: &super::TypeEnv,
    violations: &mut Vec<super::TypecheckViolation>,
    name: &str,
    span: super::Span,
    ty: &mut Type,
) -> Option<TypedExprKindDraft> {
    let metadata = env.lookup_surface_metadata(name)?;
    if metadata.canonical_name.as_deref()
        == Some(reml_contracts::stdlib::v3::OFFICIAL_TEXT_REGISTER_PURE_FILTER)
    {
        let mut violation = super::TypecheckViolation::safety_contract_violation(
            span,
            "register_pure",
            "pure",
            "フィルター関数の効果は登録する呼び出しで検査します。",
        );
        violation.code = "template.filter.registration_requires_call";
        violation.message = "register_pure を直接呼び出してください".into();
        violations.push(violation);
        return None;
    }
    if matches!(
        metadata.canonical_name.as_deref(),
        Some("std.io.watch" | "std.io.watch_with_limits")
    ) {
        let mut violation = super::TypecheckViolation::safety_contract_violation(
            span,
            name,
            "watch_callback",
            "ファイル監視のコールバックの効果は登録する呼び出しで検査します。",
        );
        violation.code = "io.watch.registration_requires_call";
        violation.message = "ファイル監視の登録操作を直接呼び出してください".into();
        violations.push(violation);
        return None;
    }
    if matches!(
        metadata.canonical_name.as_deref(),
        Some(C_CALLBACK_BIND | C_CALLBACK_FREE)
    ) {
        violations.push(super::TypecheckViolation::ffi_call_boundary(
            span,
            name,
            "ffi.contract.callback_operation_value",
            "C コールバックの登録・解放操作を直接呼び出してください",
        ));
        return None;
    }
    if metadata.canonical_name.as_deref().is_some_and(|canonical| {
        reml_contracts::stdlib::v3::FFI_LAUNCH_ROUTES
            .iter()
            .any(|(path, _)| canonical == *path)
    }) {
        violations.push(super::TypecheckViolation::ffi_call_boundary(
            span,
            name,
            "ffi.contract.direct_call_required",
            "このFFI操作を直接呼び出してください",
        ));
        return None;
    }
    if metadata.role != super::SurfaceRole::UserExtern {
        return None;
    }
    if metadata.extern_c_address {
        if let Type::Arrow {
            parameters, result, ..
        } = ty
        {
            if let Some(pointer) = function_pointer_type(parameters, result) {
                *ty = pointer;
                return Some(TypedExprKindDraft::ExternAddress {
                    binding: metadata.canonical_name.as_deref().unwrap_or(name).to_owned(),
                });
            }
        }
    }
    violations.push(super::TypecheckViolation::ffi_call_boundary(
        span,
        name,
        "ffi.contract.function_value_unsupported",
        "この extern 宣言からは C の関数ポインタを作れません。引数の個数を固定し、引数と戻り値を C のスカラーかポインタにしてください",
    ));
    None
}
