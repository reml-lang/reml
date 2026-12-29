//! Infers literal expressions. The driver entry point handles shared counting and preliminary resolution.
use super::super::{
    coerce_expected_literal, comptime, declared_record_field_type, decode_limits,
    expand_type_aliases, finalize_typed_expr, immutable, infer_expr_with_expected,
    lookup_imported_type_decl, make_typed, type_for_literal, unify_with_span,
    validate_integer_constants, BuiltinType, Constraint, Expr, ExprKind, HashSet, InferState, Literal,
    LiteralKind, Type, TypeDeclKind, TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use crate::parser::ast::TypeArrayLength;

pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let ExprKind::Literal(literal) = &expr.kind else {
        unreachable!("式dispatchの担当不一致")
    };
    match &literal.value {
        LiteralKind::Tuple { .. } => infer_tuple(expr, literal, expected, state),
        LiteralKind::Array { elements } => {
            let expected = resolve_literal_expectation(expected, state);
            let expected_element = expected.as_ref().and_then(super::super::array_element_type);
            let kind = if matches!(expected, Some(Type::App { constructor, .. }) if constructor.as_str() == "List")
            {
                CollectionKind::List
            } else {
                CollectionKind::Array
            };
            infer_collection(
                expr,
                literal,
                elements,
                kind,
                expected_element.as_ref(),
                state,
            )
        }
        LiteralKind::Buffer { elements } => {
            let initial_values = Expr::literal(
                Literal {
                    value: LiteralKind::Array {
                        elements: elements.clone(),
                    },
                },
                expr.span,
            );
            let expected = resolve_literal_expectation(expected, state);
            let expected_element = match expected.as_ref() {
                Some(Type::App {
                    constructor,
                    arguments,
                }) if constructor.as_str() == "Buffer" => arguments.first(),
                _ => None,
            };
            let values = infer_collection(
                &initial_values,
                literal,
                elements,
                CollectionKind::List,
                expected_element,
                state,
            );
            super::call::infer_storage_call(
                reml_contracts::stdlib::v3::BUFFER_NEW,
                expr.span,
                vec![initial_values],
                values,
                state,
            )
        }
        LiteralKind::Repeat { value, length } => infer_repeat(expr, value, length, expected, state),
        LiteralKind::Set { elements } => {
            infer_collection(expr, literal, elements, CollectionKind::Set, None, state)
        }
        LiteralKind::Record { .. } => infer_record(expr, literal, expected, state),
        _ => {
            if matches!(&literal.value, LiteralKind::String { value, string_kind: crate::parser::ast::StringKind::C } if value.contains('\0'))
            {
                state.violations.push(TypecheckViolation::ffi_call_boundary(
                    expr.span,
                    "CStrView",
                    "ffi.string.literal_nul",
                    "C 文字列リテラルには NUL を含められません",
                ));
            }
            let ty = type_for_literal(literal);
            make_typed(
                expr,
                TypedExprKindDraft::Literal(literal.clone()),
                ty,
                Vec::new(),
            )
        }
    }
}

/// `[値; 長さ]` は値を一度だけ評価し、同じ値を固定長配列の各要素へコピーする。
fn infer_repeat(
    expr: &Expr,
    value: &Expr,
    length: &TypeArrayLength,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let expected_element = match resolve_literal_expectation(expected, state) {
        Some(Type::FixedArray { element, .. }) => Some(*element),
        _ => None,
    };
    let mut result = infer_expr_with_expected(value, expected_element.as_ref(), state);
    if let Some(expected) = &expected_element {
        coerce_expected_literal(&mut result, expected, state);
    }
    let element = state.solver.substitution().apply(&result.ty);
    if !element.is_never()
        && !matches!(element, Type::Builtin(BuiltinType::Unknown))
        && !immutable::can_copy(&element, state)
    {
        state
            .violations
            .push(TypecheckViolation::record_field_error(
                value.span,
                "language.collection.repeat_requires_copy",
                format!(
                    "`[値; 長さ]` の値はコピーできる型に限ります。`{}` は `Copy` を満たしません。",
                    element.source_display()
                ),
            ));
    }
    let length = comptime::resolve_array_length(state.env, length, state.violations);
    let dicts = result.dict_ref_ids.clone();
    let ty = match length {
        Some(length) => Type::fixed_array(element, length),
        None => Type::builtin(BuiltinType::Unknown),
    };
    make_typed(
        expr,
        TypedExprKindDraft::ArrayRepeat {
            value: Box::new(result),
            length: length.unwrap_or_default(),
        },
        ty,
        dicts,
    )
}

pub(super) fn resolve_literal_expectation(
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Option<Type> {
    let resolved = state.solver.substitution().apply(expected?);
    let target = match &resolved {
        Type::Ref { target, .. } => target.as_ref(),
        _ => &resolved,
    };
    Some(expand_type_aliases(target, state.env, state.violations))
}

fn infer_tuple(
    expr: &Expr,
    literal: &Literal,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let LiteralKind::Tuple { elements } = &literal.value else {
        unreachable!("tuple担当のliteral種別不一致")
    };
    let mut dicts = Vec::new();
    let mut element_types = Vec::new();
    let mut typed_elements = Vec::with_capacity(elements.len());
    let expected = resolve_literal_expectation(expected, state);
    let expected_elements = match &expected {
        Some(Type::App {
            constructor,
            arguments,
        }) if constructor.as_str() == "Tuple" => arguments.as_slice(),
        _ => &[],
    };
    for (index, element) in elements.iter().enumerate() {
        let expected_element = expected_elements.get(index);
        let mut result = infer_expr_with_expected(element, expected_element, state);
        if let Some(expected) = expected_element {
            super::function_address::coerce(&mut result, expected, state);
        }
        dicts.extend(result.dict_ref_ids.iter().copied());
        element_types.push(state.solver.substitution().apply(&result.ty));
        typed_elements.push(result);
    }
    let ty = Type::app("Tuple", element_types);
    make_typed(
        expr,
        TypedExprKindDraft::Tuple {
            elements: typed_elements,
        },
        ty,
        dicts,
    )
}
#[derive(Clone, Copy)]
enum CollectionKind {
    Array,
    List,
    Set,
}
impl CollectionKind {
    fn constraint_metric(self) -> &'static str {
        match self {
            Self::Array | Self::List => "literal.array.element",
            Self::Set => "literal.set.element",
        }
    }
    fn result_type(self, element: Type, len: usize) -> Type {
        match self {
            Self::Array => Type::fixed_array(element, len as u64),
            Self::List => Type::app("List", vec![element]),
            Self::Set => Type::app("Set", vec![element]),
        }
    }
}
fn infer_collection(
    expr: &Expr,
    literal: &Literal,
    elements: &[Expr],
    kind: CollectionKind,
    expected_element: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let mut dicts = Vec::new();
    let mut typed_elements = Vec::new();
    let element_ty = state.var_gen.fresh_type();
    for element in elements {
        let mut result = infer_expr_with_expected(element, expected_element, state);
        if let Some(expected) = expected_element {
            coerce_expected_literal(&mut result, expected, state);
        }
        dicts.extend(result.dict_ref_ids.iter().copied());
        state.stats.constraints += 1;
        state.metrics.record_constraint(kind.constraint_metric());
        state
            .constraints
            .push(Constraint::equal(result.ty.clone(), element_ty.clone()));
        state.metrics.record_unify_call();
        unify_with_span(
            state.env,
            state.solver,
            element_ty.clone(),
            result.ty.clone(),
            element.span(),
            state.violations,
        );
        match kind {
            CollectionKind::Array | CollectionKind::List => typed_elements.push(result),
            CollectionKind::Set => validate_embedded_literals(result, state),
        }
    }
    let mut element_ty = state.solver.substitution().apply(&element_ty);
    if typed_elements
        .iter()
        .any(|value| state.solver.substitution().apply(&value.ty) != element_ty)
    {
        element_ty.forget_call_effects();
    }
    let ty = kind.result_type(element_ty, elements.len());
    let kind = match kind {
        CollectionKind::Array | CollectionKind::List => TypedExprKindDraft::Array {
            elements: typed_elements,
        },
        CollectionKind::Set => TypedExprKindDraft::Literal(literal.clone()),
    };
    make_typed(expr, kind, ty, dicts)
}
fn infer_record(
    expr: &Expr,
    literal: &Literal,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let LiteralKind::Record { fields, type_name } = &literal.value else {
        unreachable!("record担当のliteral種別不一致")
    };
    let mut dicts = Vec::new();
    let mut typed_fields = Vec::with_capacity(fields.len());
    let mut labels = HashSet::new();
    let is_security_policy_literal = type_name
        .as_ref()
        .is_some_and(|name| name.name.rsplit('.').next() == Some("SecurityPolicy"));
    let named = type_name.as_ref().map(|name| {
        let binding = state
            .env
            .lookup_type_decl(&name.name)
            .or_else(|| lookup_imported_type_decl(state.env, &name.name));
        let Some(binding) = binding else {
            state
                .violations
                .push(TypecheckViolation::type_unresolved_ident(
                    name.span, &name.name,
                ));
            let ty = state.var_gen.fresh_type();
            return (name.span, ty.clone(), ty);
        };
        state.env.record_editor_type_reference(name, binding);
        let args = binding
            .generics
            .iter()
            .map(|_| state.var_gen.fresh_type())
            .collect();
        let named_ty = Type::app(binding.name.clone(), args);
        let expanded = expand_type_aliases(&named_ty, state.env, state.violations);
        let expanded = declared_record_shape(&expanded, state).unwrap_or(expanded);
        if !matches!(expanded, Type::Record { .. }) {
            state
                .violations
                .push(TypecheckViolation::record_field_error(
                    name.span,
                    "type.record.literal.not_record",
                    format!("`{}` はレコード型ではありません", name.name),
                ));
        }
        (name.span, named_ty, expanded)
    });
    let expected = resolve_literal_expectation(expected, state);
    let expected = named
        .as_ref()
        .map(|(_, _, shape)| shape)
        .or(expected.as_ref());
    for field in fields {
        let canonical_name = if is_security_policy_literal && field.key.name == "allow_traversal" {
            state
                .violations
                .push(TypecheckViolation::deprecated_stdlib_field(
                    field.key.span,
                    "SecurityPolicy",
                    "allow_traversal",
                    "allow_relative",
                ));
            "allow_relative"
        } else {
            field.key.name.as_str()
        };
        if field.quoted {
            state
                .violations
                .push(TypecheckViolation::record_field_error(
                    field.key.span,
                    "type.record.literal.string_key",
                    format!(
                        "文字列のキー `\"{}\"` は、`Json` か `Map<string, T>` を期待する位置だけで使えます。",
                        field.key.name
                    ),
                ));
        }
        if !labels.insert(canonical_name) {
            state
                .violations
                .push(TypecheckViolation::record_field_error(
                    field.key.span,
                    "type.record.literal.duplicate_field",
                    format!("recordのfield `{}` が重複しています", field.key.name),
                ));
        }
        let expected_field = match expected {
            Some(Type::Record { fields }) => fields
                .get(canonical_name)
                .map(|ty| state.solver.substitution().apply(ty)),
            _ => None,
        };
        let mut result = infer_expr_with_expected(&field.value, expected_field.as_ref(), state);
        state.env.mark_editor_field_shorthand(&field.key, field.value.span);
        if let Some(expected_field) = &expected_field {
            coerce_expected_literal(&mut result, expected_field, state);
        }
        dicts.extend(result.dict_ref_ids.iter().copied());
        typed_fields.push((canonical_name.to_string(), result));
    }
    let record_ty = Type::record(
        typed_fields
            .iter()
            .map(|(name, value)| (name.clone(), state.solver.substitution().apply(&value.ty))),
    );
    let ty = match named {
        Some((span, named_ty, expanded_named_ty)) => {
            if matches!(&expanded_named_ty, Type::Record { .. }) {
                state.stats.constraints += 1;
                state.metrics.record_constraint("literal.record.named");
                state.constraints.push(Constraint::equal(
                    record_ty.clone(),
                    expanded_named_ty.clone(),
                ));
                state.metrics.record_unify_call();
                unify_with_span(
                    state.env,
                    state.solver,
                    record_ty,
                    expanded_named_ty,
                    span,
                    state.violations,
                );
                state.solver.substitution().apply(&named_ty)
            } else {
                state.solver.substitution().apply(&expanded_named_ty)
            }
        }
        None => state.solver.substitution().apply(&record_ty),
    };
    let record = make_typed(
        expr,
        TypedExprKindDraft::Record {
            fields: typed_fields,
            type_name: type_name.as_ref().map(|name| name.name.clone()),
        },
        ty,
        dicts,
    );
    decode_limits::validate_expected(&record, &record.ty, state.env, state.violations);
    record
}

pub(super) fn declared_record_shape(ty: &Type, state: &mut InferState<'_, '_>) -> Option<Type> {
    let Type::App { constructor, .. } = ty else {
        return None;
    };
    let declaration = state
        .env
        .lookup_type_decl(constructor.as_str())
        .or_else(|| lookup_imported_type_decl(state.env, constructor.as_str()))?;
    if declaration.kind != TypeDeclKind::CStruct {
        return None;
    }
    let fields = declaration
        .record_fields
        .iter()
        .filter_map(|field| {
            let name = &field.label.name;
            declared_record_field_type(ty, name, state.env, state.violations)
                .map(|field_ty| (name.clone(), field_ty))
        })
        .collect::<Vec<_>>();
    Some(Type::record(fields))
}

fn validate_embedded_literals(result: TypedExprDraft, state: &mut InferState<'_, '_>) {
    // The typed AST for array and set literals omits typed element nodes.
    let result = finalize_typed_expr(result, state.solver.substitution(), state.env);
    validate_integer_constants(&result, state.violations);
}
