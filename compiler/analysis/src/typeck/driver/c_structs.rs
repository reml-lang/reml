//! C 互換構造体の宣言とインラインフィールドの型を検査する。

use std::collections::HashSet;

use reml_api_ids::StdApiId;
use reml_mir::c_scalar::CScalarType;
use reml_contracts::target_layout::c_struct::{CStructDeclaration, CStructField, CStructFieldType};

use super::{
    lookup_named_type_decl, register_type_decls, type_from_annotation, Decl, DeclKind, Expr,
    ExprKind, InferState, Literal, LiteralKind, Span, Type, TypeDeclBinding, TypeDeclBody,
    TypeDeclKind, TypeEnv, TypecheckViolation,
};

const LOAD_UNCHECKED: StdApiId =
    StdApiId::from_canonical_path("std.interop.c.pointer.load_unchecked");
const STORE_UNCHECKED: StdApiId =
    StdApiId::from_canonical_path("std.interop.c.pointer.store_unchecked");
const LOAD_FIELD: StdApiId =
    StdApiId::from_canonical_path("std.interop.c.pointer.load_field_unchecked");
const STORE_FIELD: StdApiId =
    StdApiId::from_canonical_path("std.interop.c.pointer.store_field_unchecked");

/// アトミック操作の引数の中の、メモリ順序の位置と選べる順序。
type AtomicOrders = &'static [(usize, &'static [&'static str])];

const LOAD_ORDER: AtomicOrders = &[(1, &["Relaxed", "Acquire", "SeqCst"])];
const STORE_ORDER: AtomicOrders = &[(2, &["Relaxed", "Release", "SeqCst"])];
const UPDATE_ORDER: AtomicOrders = &[(2, &["Relaxed", "Acquire", "Release", "AcqRel", "SeqCst"])];
const COMPARE_EXCHANGE_ORDERS: AtomicOrders = &[(3, UPDATE_ORDER[0].1), (4, LOAD_ORDER[0].1)];

/// C ポインタの先のアトミック操作。
const POINTER_ATOMICS: [(StdApiId, AtomicOrders); 9] = [
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_load"),
        LOAD_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_store"),
        STORE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_compare_exchange"),
        COMPARE_EXCHANGE_ORDERS,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_exchange"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_add"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_sub"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_and"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_or"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.interop.c.pointer.atomic_fetch_xor"),
        UPDATE_ORDER,
    ),
];

/// `Atomic<T>` の操作。値の寿命を型が守るので `unsafe` は要らない。
const SHARED_ATOMICS: [(StdApiId, AtomicOrders); 6] = [
    (
        StdApiId::from_canonical_path("std.concurrency.atomic.load"),
        LOAD_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.concurrency.atomic.store"),
        STORE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.concurrency.atomic.compare_exchange"),
        COMPARE_EXCHANGE_ORDERS,
    ),
    (
        StdApiId::from_canonical_path("std.concurrency.atomic.exchange"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.concurrency.atomic.fetch_add"),
        UPDATE_ORDER,
    ),
    (
        StdApiId::from_canonical_path("std.concurrency.atomic.fetch_sub"),
        UPDATE_ORDER,
    ),
];

fn atomic_orders(api: Option<StdApiId>) -> Option<AtomicOrders> {
    POINTER_ATOMICS
        .iter()
        .chain(&SHARED_ATOMICS)
        .find(|(id, _)| Some(*id) == api)
        .map(|(_, orders)| *orders)
}

pub(super) const HOLD: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.hold");
const READ_HELD: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.read_held");
const TAKE_HELD: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.take_held");
const OFFSET: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.offset");
const OFFSET_MUT: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.offset_mut");
const CAST: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.cast");
const CAST_MUT: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.cast_mut");
const AS_CONST: StdApiId = StdApiId::from_canonical_path("std.interop.c.pointer.as_const");

fn is_pointer_access(api: Option<StdApiId>) -> bool {
    matches!(
        api,
        Some(LOAD_UNCHECKED | STORE_UNCHECKED | LOAD_FIELD | STORE_FIELD | READ_HELD | TAKE_HELD)
    ) || POINTER_ATOMICS.iter().any(|(id, _)| Some(*id) == api)
}

/// `Atomic<T>` を作る操作か、読み書きする操作か。
fn is_shared_atomic(api: Option<StdApiId>) -> bool {
    const NEW: StdApiId = StdApiId::from_canonical_path("std.concurrency.atomic.new");
    api == Some(NEW) || SHARED_ATOMICS.iter().any(|(id, _)| Some(*id) == api)
}

fn is_pointer_offset(api: Option<StdApiId>) -> bool {
    matches!(api, Some(OFFSET | OFFSET_MUT))
}

fn is_pointer_conversion(api: Option<StdApiId>) -> bool {
    matches!(api, Some(CAST | CAST_MUT | AS_CONST))
}

pub(super) fn pointer_target(ty: &Type) -> Option<&Type> {
    let Type::App {
        constructor,
        arguments,
    } = ty
    else {
        return None;
    };
    let [target] = arguments.as_slice() else {
        return None;
    };
    matches!(constructor.as_str(), "CPtr" | "CMutPtr").then_some(target)
}

pub(super) fn is_pointer_value(value: &super::TypedExprDraft, state: &mut InferState<'_, '_>) -> bool {
    let ty = state.solver.substitution().apply(&value.ty);
    let Type::App { constructor, .. } = &ty else { return false };
    if pointer_target(&ty).is_some() {
        return true;
    }
    lookup_named_type_decl(state.env, constructor)
        .is_some_and(|binding| matches!(binding.body, Some(TypeDeclBody::Alias { .. })))
        && pointer_target(&super::expand_type_aliases(&ty, state.env, state.violations)).is_some()
}

fn apply_pointer_type(value: &super::TypedExprDraft, state: &mut InferState<'_, '_>) -> Type {
    let ty = super::apply_substitution_fully(state.solver.substitution(), &value.ty);
    super::expand_type_aliases(&ty, state.env, state.violations)
}

/// ソースのフィールド名を、既存の C メモリアクセスへ渡す。
pub(super) fn field_operation(
    receiver: &Expr,
    field: &super::Ident,
    value: Option<&Expr>,
) -> (&'static str, Vec<Expr>) {
    let selector = Expr {
        kind: ExprKind::Literal(Literal {
            value: LiteralKind::String {
                value: field.name.clone(),
                string_kind: crate::parser::ast::StringKind::Normal,
            },
        }),
        span: field.span,
    };
    let mut operands = vec![receiver.clone(), selector];
    let operation = if let Some(value) = value {
        operands.push(value.clone());
        "std.interop.c.pointer.store_field_unchecked"
    } else {
        "std.interop.c.pointer.load_field_unchecked"
    };
    (operation, operands)
}

pub(super) fn pointer_value_type(ty: &Type, env: &TypeEnv) -> bool {
    scalar_field(ty).is_some() || binding(ty, env).is_some() || describe_pointer(ty).is_some()
}

/// 1つの命令でアトミックに読み書きできる型か。構造体と浮動小数点は含めない。
pub(super) fn atomic_value_type(ty: &Type) -> bool {
    atomic_integer_type(ty)
        || matches!(
            scalar_field(ty),
            Some(CStructFieldType::Scalar {
                scalar: CScalarType::Bool
            })
        )
        || describe_pointer(ty).is_some()
}

/// 固定幅の整数か、C の整数型か。
pub(super) fn atomic_integer_type(ty: &Type) -> bool {
    matches!(
        scalar_field(ty),
        Some(
            CStructFieldType::Scalar {
                scalar: CScalarType::Integer(_)
            } | CStructFieldType::CInteger { .. }
        )
    )
}

fn describe_pointer(ty: &Type) -> Option<CStructFieldType> {
    let (pointer, nullable) = match ty_as_option(ty) {
        Some(pointer) => (pointer, true),
        None => (ty, false),
    };
    if super::expression::c_function_pointer_parts(pointer).is_some() {
        return Some(CStructFieldType::FunctionPointer { signature: pointer.label(), nullable });
    }
    let target = pointer_target(pointer)?;
    let mutable = matches!(pointer, Type::App { constructor, .. } if constructor == "CMutPtr");
    Some(CStructFieldType::Pointer { target: target.label(), mutable, nullable })
}

fn ty_as_option(ty: &Type) -> Option<&Type> {
    match ty {
        Type::App { constructor, arguments } if constructor == "Option" => {
            let [argument] = arguments.as_slice() else { return None };
            Some(argument)
        }
        _ => None,
    }
}

/// 値として受け渡すときだけ、同じ参照先の書き込み権限を外せる。
pub(super) fn widening_targets<'a>(expected: &'a Type, actual: &'a Type) -> Option<(&'a Type, &'a Type)> {
    let (expected, actual) = match (ty_as_option(expected), ty_as_option(actual)) {
        (Some(expected), Some(actual)) => (expected, actual),
        (None, None) => (expected, actual),
        _ => return None,
    };
    match (expected, actual) {
        (
            Type::App { constructor: expected, arguments: left },
            Type::App { constructor: actual, arguments: right },
        ) if expected == "CPtr" && actual == "CMutPtr" => Some((left.first()?, right.first()?)),
        _ => None,
    }
}

pub(super) fn validate(decls: &[Decl], env: &TypeEnv, violations: &mut Vec<TypecheckViolation>) {
    let mut fields = FieldValidator {
        env,
        violations,
        active: HashSet::new(),
        checked: HashSet::new(),
    };
    for decl in decls {
        match &decl.kind {
            DeclKind::Module(module) => {
                let mut nested = env.enter_scope();
                register_type_decls(&module.body.decls, &mut nested);
                validate(&module.body.decls, &nested, fields.violations);
            }
            DeclKind::Struct(decl) => {
                if decl.fields.is_empty() {
                    fields.error(
                        decl.span,
                        "type.struct.empty",
                        "C 互換の構造体にはフィールドが必要です".into(),
                    );
                }
                if let Some(parameter) = decl.generics.first() {
                    fields.error(
                        parameter.span,
                        "type.struct.generic_unsupported",
                        "C 互換の構造体を型引数付きで宣言することはできません".into(),
                    );
                    continue;
                }
                let mut names = HashSet::new();
                for field in &decl.fields {
                    if !names.insert(field.label.name.as_str()) {
                        fields.error(
                            field.label.span,
                            "type.struct.duplicate_field",
                            format!("フィールド `{}` が重複しています", field.label.name),
                        );
                    }
                    if let Some(default) = &field.default_expr {
                        fields.error(
                            default.span,
                            "type.struct.field_default_unsupported",
                            "C 互換の構造体の各フィールドは構築時に指定します".into(),
                        );
                    }
                }
                if let Some(binding) = env.lookup_type_decl(&decl.name.name) {
                    fields.visit_struct(binding, decl.name.span);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn collect<'a>(
    decls: impl Iterator<Item = &'a Decl>,
    env: &TypeEnv,
) -> Vec<CStructDeclaration> {
    decls
        .filter_map(|declaration| {
            let DeclKind::Struct(decl) = &declaration.kind else {
                return None;
            };
            let fields = decl
                .fields
                .iter()
                .map(|field| {
                    let ty = type_from_annotation(&field.ty, None, env, &mut Vec::new())?;
                    Some(CStructField {
                        name: field.label.name.clone(),
                        ty: describe_field(&ty, env).ok()?,
                    })
                })
                .collect::<Option<_>>()?;
            Some(CStructDeclaration {
                name: decl.name.name.clone(),
                fields,
            })
        })
        .collect()
}

pub(super) fn mark_constructions(module: &mut super::mir::MirModule, env: &TypeEnv) {
    use super::mir::MirExprKind;
    for expression in module
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.exprs)
        .chain(
            module
                .active_patterns
                .iter_mut()
                .flat_map(|pattern| &mut pattern.exprs),
        )
    {
        if let MirExprKind::Record { c_struct, .. } = &mut expression.kind {
            *c_struct = lookup_named_type_decl(env, &expression.ty)
                .is_some_and(|binding| binding.kind == TypeDeclKind::CStruct);
        }
    }
}

pub(super) fn shared_reference_target<'a>(ty: &'a Type, env: &TypeEnv) -> Option<&'a Type> {
    let Type::Ref {
        target,
        mutable: false,
    } = ty else {
        return None;
    };
    binding(target, env).map(|_| target.as_ref())
}

pub(in crate::typeck) fn binding<'a>(ty: &Type, env: &'a TypeEnv) -> Option<&'a TypeDeclBinding> {
    let Type::App {
        constructor,
        arguments,
    } = ty
    else {
        return None;
    };
    lookup_named_type_decl(env, constructor.as_str())
        .filter(|binding| binding.kind == TypeDeclKind::CStruct && arguments.is_empty())
}

enum FieldTypeError {
    ZeroLengthArray,
    Unsupported(Type),
}

fn describe_field(ty: &Type, env: &TypeEnv) -> Result<CStructFieldType, FieldTypeError> {
    match ty {
        Type::Builtin(_) => scalar_field(ty).ok_or_else(|| FieldTypeError::Unsupported(ty.clone())),
        Type::FixedArray { length: 0, .. } => Err(FieldTypeError::ZeroLengthArray),
        Type::FixedArray { element, length } => Ok(CStructFieldType::Array {
            element: Box::new(describe_field(element, env)?),
            length: *length,
        }),
        Type::App { arguments, .. } if arguments.is_empty() => {
            if let Some(binding) = binding(ty, env).filter(|binding| binding.generics.is_empty()) {
                Ok(CStructFieldType::Struct { name: binding.name.clone() })
            } else {
                ffi_newtype_scalar(ty, env)
                    .and_then(|carrier| scalar_field(&carrier))
                    .ok_or_else(|| FieldTypeError::Unsupported(ty.clone()))
            }
        }
        _ => describe_pointer(ty).ok_or_else(|| FieldTypeError::Unsupported(ty.clone())),
    }
}

fn scalar_field(ty: &Type) -> Option<CStructFieldType> {
    let Type::Builtin(kind) = ty else { return None };
    CScalarType::from_type_token(kind.as_str())
        .map(|scalar| CStructFieldType::Scalar { scalar })
        .or_else(|| {
            reml_mir::c_scalar::CIntegerType::from_mir_token(kind.as_str())
                .map(|integer| CStructFieldType::CInteger { integer })
        })
}

pub(super) fn ffi_newtype_scalar(ty: &Type, env: &TypeEnv) -> Option<Type> {
    let Type::App { constructor, arguments } = ty else { return None };
    if !arguments.is_empty() {
        return None;
    }
    newtype_scalar_carrier(constructor, env, &mut HashSet::new())
}

pub(super) fn validate_pointer_access(
    api: Option<StdApiId>,
    operation_span: Span,
    in_unsafe_block: bool,
    violations: &mut Vec<TypecheckViolation>,
) {
    if (is_pointer_access(api) || is_pointer_offset(api)) && !in_unsafe_block {
        let operation = if is_pointer_offset(api) {
            "C ポインタの移動"
        } else {
            "C ポインタの読み書き"
        };
        let mut diagnostic = TypecheckViolation::native_unsafe_required(operation_span, operation);
        let example = match api {
            Some(OFFSET | OFFSET_MUT) => "`unsafe C.offset(p, 1)` のように、呼び出し全体を囲んでください。",
            Some(READ_HELD | TAKE_HELD) => "`unsafe C.take_held(state)` のように、呼び出し全体を囲んでください。",
            _ if atomic_orders(api).is_some() => "`unsafe C.atomic_load(p, MemoryOrder.Acquire)` のように、呼び出し全体を囲んでください。",
            Some(LOAD_FIELD) => "`unsafe node.value` のように、フィールドの読み取りを囲んでください。",
            Some(STORE_FIELD) => "`unsafe { node.value = value }` のように、代入文を囲んでください。",
            _ => "`unsafe C.load_unchecked(p)` のように、呼び出し全体を囲んでください。",
        };
        diagnostic.notes.push(super::ViolationNote::plain(example));
        violations.push(diagnostic);
    }
}

pub(super) fn bind_pointer_field(
    api: Option<StdApiId>,
    address: &super::TypedExprDraft,
    selector: Option<&Expr>,
    parameters: &[Type],
    result: &Type,
    state: &mut InferState<'_, '_>,
) {
    let value_type = match api {
        Some(LOAD_FIELD) => result,
        Some(STORE_FIELD) => {
            let Some(value) = parameters.get(2) else {
                return;
            };
            value
        }
        _ => return,
    };
    let Some(selector) = selector else { return };
    let ExprKind::Literal(Literal {
        value: LiteralKind::String { value: name, .. },
    }) = &selector.kind
    else {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                selector.span,
                "type.c_pointer.field_literal_required",
                "C ポインタのフィールド名は文字列リテラルで指定してください".into(),
            ));
        return;
    };
    let address_type = apply_pointer_type(address, state);
    let Some(target) = pointer_target(&address_type) else {
        return;
    };
    let Some(structure) = binding(target, state.env) else {
        state.violations.push(TypecheckViolation::record_field_error(
            address.span,
            "type.c_pointer.struct_required",
            format!("フィールドを読み書きするには C 互換構造体へのポインタが必要です。実際の参照先は `{target}` です"),
        ));
        return;
    };
    let Some(field) = structure
        .record_fields
        .iter()
        .find(|field| field.label.name == *name)
    else {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                selector.span,
                "type.c_pointer.field_unknown",
                format!(
                    "構造体 `{}` にフィールド `{name}` はありません",
                    structure.name
                ),
            ));
        return;
    };
    let Some(field_type) = type_from_annotation(&field.ty, None, state.env, state.violations)
    else {
        return;
    };
    if !pointer_value_type(&field_type, state.env) {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                selector.span,
                "type.c_pointer.field_type_unsupported",
                format!("型 `{field_type}` のフィールドは C ポインタから直接読み書きできません"),
            ));
        return;
    }
    state.stats.constraints += 1;
    state.metrics.record_constraint("call.c_pointer.field_type");
    state.constraints.push(super::Constraint::equal(
        value_type.clone(),
        field_type.clone(),
    ));
    state.metrics.record_unify_call();
    super::unify_with_span(
        state.env,
        state.solver,
        field_type,
        value_type.clone(),
        selector.span,
        state.violations,
    );
}

pub(super) fn validate_pointer_callees(
    module: &super::mir::MirModule,
    violations: &mut Vec<TypecheckViolation>,
) {
    use super::mir::MirExprKind;

    for function in &module.functions {
        validate_cast_targets(function, violations);
        validate_atomic_orders(&function.exprs, violations);
    }
    for pattern in &module.active_patterns {
        validate_atomic_orders(&pattern.exprs, violations);
    }
    let bodies = module
        .functions
        .iter()
        .map(|function| &function.exprs)
        .chain(module.active_patterns.iter().map(|pattern| &pattern.exprs));
    for body in bodies {
        let accesses = body
            .iter()
            .filter_map(|expr| {
                let diagnostic = if is_pointer_access(expr.std_api_id) {
                    (
                        "type.c_pointer.operation_requires_direct_call",
                        "C ポインタの読み書きは `unsafe` の範囲で直接呼び出してください。",
                    )
                } else if is_pointer_offset(expr.std_api_id) {
                    (
                        "type.c_pointer.operation_requires_direct_call",
                        "C ポインタの移動は `unsafe` の範囲で直接呼び出してください。",
                    )
                } else if is_pointer_conversion(expr.std_api_id) {
                    (
                        "type.c_pointer.operation_requires_direct_call",
                        "C ポインタの型変換は直接呼び出してください。関数値が必要なら `p => C.cast(p)` のように書きます。",
                    )
                } else if is_shared_atomic(expr.std_api_id) {
                    (
                        "type.atomic.operation_requires_direct_call",
                        "アトミック操作は直接呼び出してください。関数値が必要なら `value => Atomic.new(value)` のように書きます。",
                    )
                } else if expr.std_api_id == Some(HOLD) {
                    (
                        "type.c_pointer.operation_requires_direct_call",
                        "値を C に預ける操作は直接呼び出してください。関数値が必要なら `value => C.hold(value)` のように書きます。",
                    )
                } else if super::raw_memory_copy_operand(expr.std_api_id).is_some() {
                    (
                        "type.raw_memory.operation_requires_direct_call",
                        "raw メモリ操作は `unsafe` の範囲で直接呼び出してください。",
                    )
                } else {
                    return None;
                };
                Some((expr, diagnostic))
            })
            .collect::<Vec<_>>();
        let callees = accesses
            .iter()
            .filter_map(|(expr, _)| match expr.kind {
                MirExprKind::Call { callee, .. } => Some(callee),
                _ => None,
            })
            .collect::<HashSet<_>>();
        for (expr, (code, message)) in accesses {
            if !matches!(expr.kind, MirExprKind::Call { .. }) && !callees.contains(&expr.id) {
                violations.push(TypecheckViolation::record_field_error(
                    expr.span,
                    code,
                    message.into(),
                ));
            }
        }
    }
}

/// 命令はコンパイル時に決まるので、メモリ順序には名前だけを受け付ける。
fn validate_atomic_orders(exprs: &[super::mir::MirExpr], violations: &mut Vec<TypecheckViolation>) {
    use super::mir::MirExprKind;

    let by_id = |id| exprs.iter().find(|expr| expr.id == id);
    for call in exprs {
        let MirExprKind::Call { callee, args, .. } = &call.kind else {
            continue;
        };
        let api = call.std_api_id.or_else(|| by_id(*callee)?.std_api_id);
        for &(position, allowed) in atomic_orders(api).unwrap_or_default() {
            let Some(order) = args.get(position).and_then(|id| by_id(*id)) else {
                continue;
            };
            let name = match &order.kind {
                MirExprKind::Identifier { ident } => ident.name.strip_prefix("MemoryOrder::"),
                _ => None,
            };
            let choices = allowed
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join("、");
            let (code, message) = match name {
                Some(name) if allowed.contains(&name) => continue,
                Some(name) => (
                    "type.atomic.memory_order_invalid",
                    format!("この操作の順序に `{name}` は使えません。{choices} から選んでください"),
                ),
                None => (
                    "type.atomic.memory_order_literal_required",
                    format!("アトミック操作の順序は、`MemoryOrder.SeqCst` のように名前で書いてください。使えるのは {choices} です"),
                ),
            };
            violations.push(TypecheckViolation::record_field_error(
                order.span, code, message,
            ));
        }
    }
}

/// 変換先の型が、関数の型引数にも具体的な型にも決まらない `cast` を拒否する。
fn validate_cast_targets(
    function: &super::mir::MirFunction,
    violations: &mut Vec<TypecheckViolation>,
) {
    let casts = function.exprs.iter().filter(|expr| {
        matches!(expr.std_api_id, Some(CAST | CAST_MUT))
            && matches!(expr.kind, super::mir::MirExprKind::Call { .. })
            && expr.ty.contains('\'')
    });
    for expr in casts {
        let mut signature = HashSet::new();
        for ty in function
            .params
            .iter()
            .map(|param| param.ty.as_str())
            .chain([function.return_type.as_str()])
        {
            signature.extend(type_variables(ty));
        }
        if type_variables(&expr.ty).all(|variable| signature.contains(variable)) {
            continue;
        }
        let mut violation = TypecheckViolation::record_field_error(
            expr.span,
            "type.c_pointer.cast_target_unresolved",
            "C ポインタの変換先の型が決まりません".into(),
        );
        violation.notes.push(super::ViolationNote::plain(
            "`let bytes: CMutPtr<u8> = C.cast_mut(p)` のように、受け取る側に型を書いてください。",
        ));
        violations.push(violation);
    }
}

fn type_variables(ty: &str) -> impl Iterator<Item = &str> {
    ty.split(|character: char| !character.is_alphanumeric() && !matches!(character, '\'' | '_'))
        .filter(|name| name.starts_with('\''))
}

fn newtype_scalar_carrier(
    constructor: &str,
    env: &TypeEnv,
    active: &mut HashSet<String>,
) -> Option<Type> {
    let declaration = lookup_named_type_decl(env, constructor)?;
    let Some(TypeDeclBody::Newtype { ty }) = &declaration.body else { return None };
    if !declaration.generics.is_empty() || !active.insert(declaration.name.clone()) {
        return None;
    }
    let carrier = type_from_annotation(ty, None, env, &mut Vec::new())?;
    if let Type::App { constructor, arguments } = &carrier {
        if arguments.is_empty() {
            return newtype_scalar_carrier(constructor, env, active);
        }
    }
    scalar_field(&carrier).map(|_| carrier)
}

struct FieldValidator<'a, 'b> {
    env: &'a TypeEnv,
    violations: &'b mut Vec<TypecheckViolation>,
    active: HashSet<*const TypeDeclBinding>,
    checked: HashSet<*const TypeDeclBinding>,
}

impl FieldValidator<'_, '_> {
    fn visit_struct(&mut self, binding: &TypeDeclBinding, span: Span) {
        let identity = std::ptr::from_ref(binding);
        if self.checked.contains(&identity) {
            return;
        }
        if !self.active.insert(identity) {
            self.error(
                span,
                "type.struct.recursive_layout",
                format!(
                    "構造体 `{}` に再帰するインライン配置があります",
                    binding.name
                ),
            );
            return;
        }
        for field in &binding.record_fields {
            let diagnostic_count = self.violations.len();
            if let Some(ty) = type_from_annotation(&field.ty, None, self.env, self.violations) {
                if diagnostic_count == self.violations.len() {
                    let span = field.ty.span;
                    match describe_field(&ty, self.env) {
                        Ok(ty) => self.visit_field(&ty, span),
                        Err(FieldTypeError::ZeroLengthArray) => self.error(
                            span,
                            "type.struct.zero_length_array",
                            "C 互換の構造体に含まれる配列の長さは正の整数が必要です".into(),
                        ),
                        Err(FieldTypeError::Unsupported(ty)) => self.error(
                            span,
                            "type.struct.field_type_unsupported",
                            format!("型 `{ty}` は C 互換の構造体のフィールドに使用できません"),
                        ),
                    }
                }
            }
        }
        self.active.remove(&identity);
        self.checked.insert(identity);
    }

    fn visit_field(&mut self, ty: &CStructFieldType, span: Span) {
        match ty {
            CStructFieldType::Scalar { .. }
            | CStructFieldType::CInteger { .. }
            | CStructFieldType::Pointer { .. }
            | CStructFieldType::FunctionPointer { .. } => {}
            CStructFieldType::Array { element, .. } => self.visit_field(element, span),
            CStructFieldType::Struct { name } => {
                if let Some(binding) = lookup_named_type_decl(self.env, name) {
                    self.visit_struct(binding, span);
                }
            }
        }
    }

    fn error(&mut self, span: Span, code: &'static str, message: String) {
        self.violations
            .push(TypecheckViolation::record_field_error(span, code, message));
    }
}
