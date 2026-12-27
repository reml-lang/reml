//! 期待する型が `Json` か `Map<string, T>` の位置のリテラルを、標準ライブラリの値の組み立てにする。
//!
//! `Json` の中に置ける値は、失敗せずに変換できるものだけにする。
use super::super::{
    coerce_expected_literal, infer_expr_with_expected, make_typed, unify_with_span, BuiltinType,
    Expr, ExprKind, HashSet, Ident, InferState, Literal, LiteralKind, Type, TypeDeclBody,
    TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use super::literal::resolve_literal_expectation;
use crate::parser::ast::{RecordField, StmtKind, StringKind};
use crate::span::Span;

/// 変換する値を一度だけ評価するための名前。`$` は利用者の識別子に現れない。
const VALUE: &str = "$json_value";
const ITEM: &str = "$json_item";

pub(in crate::typeck::driver) fn is_json(ty: &Type, state: &InferState<'_, '_>) -> bool {
    matches!(ty, Type::App { constructor, arguments }
        if constructor.as_str() == "Json" && arguments.is_empty())
        && !state.env.lookup_type_decl("Json").is_some_and(|declaration| {
            matches!(
                declaration.body,
                Some(TypeDeclBody::Sum { .. } | TypeDeclBody::Newtype { .. })
            )
        })
}

fn json() -> Type {
    Type::app("Json", Vec::new())
}

fn app_argument<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    match ty {
        Type::App {
            constructor,
            arguments,
        } if constructor.as_str() == name => arguments.last(),
        _ => None,
    }
}

fn is_text(ty: &Type) -> bool {
    matches!(ty, Type::Builtin(BuiltinType::Str))
}

/// `Map<string, T>` の `T`。
fn text_map_value(ty: &Type) -> Option<&Type> {
    match ty {
        Type::App {
            constructor,
            arguments,
        } if constructor.as_str() == "Map" && arguments.first().is_some_and(is_text) => {
            arguments.get(1)
        }
        _ => None,
    }
}

/// 中身のない波括弧。構文木では空のブロックになる。
pub(super) fn is_empty_braces(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Block { comptime: false, attrs, statements, defers }
        if attrs.is_empty() && statements.is_empty() && defers.is_empty())
}

fn is_generated_list(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Block { statements, .. }
        if statements.first().is_some_and(super::list_items::is_builder))
}

/// `{ name }` のような、名前1つだけのブロック。欄が1つのレコードの省略形と書き間違えやすい。
fn lone_name(expr: &Expr) -> Option<&Ident> {
    let ExprKind::Block {
        comptime: false,
        attrs,
        statements,
        defers,
    } = &expr.kind
    else {
        return None;
    };
    if !attrs.is_empty() || !defers.is_empty() || statements.len() != 1 {
        return None;
    }
    let StmtKind::Expr { expr } = &statements[0].kind else {
        return None;
    };
    match &expr.kind {
        ExprKind::Identifier(name)
            if !statements[0].terminated_with_semicolon
                && !name.name.starts_with(char::is_uppercase) =>
        {
            Some(name)
        }
        _ => None,
    }
}

fn lone_name_violation(expr: &Expr, name: &Ident) -> TypecheckViolation {
    let name = &name.name;
    TypecheckViolation::record_field_error(
        expr.span,
        "type.record.literal.lone_shorthand",
        format!(
            "`{{ {name} }}` は欄を作らず、`{name}` の値そのものになります。欄にするには `{{ {name}: {name} }}` か `{{ {name}, }}` と書いてください"
        ),
    )
}

/// `Json`、`Map`、同じ名前の欄を持つレコードが期待される位置の `{ name }` で、
/// `name` が数値や文字列など型の合わない値なら、書き間違いとして報告する。
pub(in crate::typeck::driver) fn misused_lone_name(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let name = lone_name(expr)?;
    // 関数の本体では、戻り値の型は末尾の式に伝わる。
    let returned = state
        .context
        .root_return_ty
        .filter(|_| state.context.root_expr_span == Some(name.span));
    let expected = resolve_literal_expectation(expected.or(returned), state)?;
    let wants_fields = is_json(&expected, state)
        || text_map_value(&expected).is_some()
        || matches!(&super::super::expand_type_aliases(&expected, state.env, state.violations),
            Type::Record { fields } if fields.len() == 1 && fields.contains_key(name.name.as_str()));
    if !wants_fields {
        return None;
    }
    let before = state.violations.len();
    let mut value = infer_expr_with_expected(&Expr::identifier(name.clone()), None, state);
    if state.violations.len() > before {
        state.violations.truncate(before);
        return None;
    }
    let ty = state.solver.substitution().apply(&value.ty);
    let ty = super::super::expand_type_aliases(&ty, state.env, state.violations);
    let cannot_be = match &ty {
        Type::Builtin(BuiltinType::Unknown) => false,
        Type::Builtin(_) => !ty.is_never(),
        _ => app_argument(&ty, "List").is_some() || app_argument(&ty, "Option").is_some(),
    };
    if !cannot_be {
        return None;
    }
    state.violations.push(lone_name_violation(expr, name));
    value.ty = expected;
    Some(value)
}

/// `expr` が `Json` か `Map` を期待する位置のリテラルなら、その値を組み立てる。
pub(in crate::typeck::driver) fn infer(
    expr: &Expr,
    expected: Option<&Type>,
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let is_record = matches!(&expr.kind, ExprKind::Literal(Literal {
        value: LiteralKind::Record { type_name: None, .. },
    })) || is_empty_braces(expr) && state.context.root_expr_span != Some(expr.span);
    let is_list = matches!(&expr.kind, ExprKind::Literal(Literal {
        value: LiteralKind::Array { .. },
    })) || is_generated_list(expr);
    if !is_record && !is_list {
        return None;
    }
    let expected = resolve_literal_expectation(expected, state)?;
    if is_json(&expected, state) {
        return Some(element(expr, state));
    }
    let value = text_map_value(&expected).filter(|_| is_record)?.clone();
    let fields = match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::Record { fields, .. },
        }) => fields.as_slice(),
        _ => &[],
    };
    let values = entries(fields, state, |field, state| {
        if let Some(name) = lone_name(field) {
            let keyed = is_json(&value, state) || text_map_value(&value).is_some();
            if keyed {
                state.violations.push(lone_name_violation(field, name));
                let mut result = infer_expr_with_expected(field, None, state);
                result.ty = value.clone();
                return result;
            }
        }
        let mut result = infer_expr_with_expected(field, Some(&value), state);
        coerce_expected_literal(&mut result, &value, state);
        if !result.ty.is_never() {
            unify_with_span(
                state.env,
                state.solver,
                value.clone(),
                result.ty.clone(),
                field.span,
                state.violations,
            );
        }
        result
    });
    Some(map(expr, values, value.clone(), state))
}

/// `Json` のリテラルの中の1つの値。
pub(super) fn element(expr: &Expr, state: &mut InferState<'_, '_>) -> TypedExprDraft {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::Record {
                type_name: None,
                fields,
            },
        }) => {
            let values = entries(fields, state, element);
            let object = map(expr, values, json(), state);
            wrap("object", expr, object, state)
        }
        ExprKind::Literal(Literal {
            value: LiteralKind::Array { elements },
        }) => {
            let elements = elements
                .iter()
                .map(|value| element(value, state))
                .collect::<Vec<_>>();
            let list = list(expr, elements, json());
            wrap("array", expr, list, state)
        }
        _ if is_empty_braces(expr) => {
            let object = map(expr, Vec::new(), json(), state);
            wrap("object", expr, object, state)
        }
        _ if is_generated_list(expr) => {
            let previous = std::mem::replace(&mut state.context.in_json_items, true);
            let list = infer_expr_with_expected(expr, Some(&Type::app("List", vec![json()])), state);
            state.context.in_json_items = previous;
            wrap("array", expr, list, state)
        }
        _ => match lone_name(expr) {
            Some(name) => {
                state.violations.push(lone_name_violation(expr, name));
                poisoned(infer_expr_with_expected(expr, None, state))
            }
            None => scalar(expr, state),
        },
    }
}

fn scalar(expr: &Expr, state: &mut InferState<'_, '_>) -> TypedExprDraft {
    let before = state.violations.len();
    let previous = std::mem::replace(&mut state.context.in_json_items, false);
    let value = infer_expr_with_expected(expr, None, state);
    state.context.in_json_items = previous;
    let ty = state.solver.substitution().apply(&value.ty);
    let ty = super::super::pattern_referent(&ty).clone();
    let ty = super::super::expand_type_aliases(&ty, state.env, state.violations);
    if ty.is_never() || is_json(&ty, state) || matches!(ty, Type::Builtin(BuiltinType::Unknown)) {
        return value;
    }
    if state.violations.len() > before {
        return poisoned(value);
    }
    match &ty {
        Type::Builtin(BuiltinType::Str) => return wrap("string", expr, value, state),
        Type::Builtin(BuiltinType::Bool) => return wrap("bool", expr, value, state),
        Type::Builtin(BuiltinType::Float) if is_float_literal(expr) => {
            return wrap("number", expr, value, state)
        }
        Type::Builtin(builtin) if builtin.is_integer() => {
            return wrap("number", expr, value, state)
        }
        Type::Var(_) => {
            unify_with_span(
                state.env,
                state.solver,
                json(),
                ty,
                expr.span,
                state.violations,
            );
            return value;
        }
        _ => {}
    }
    if app_argument(&ty, "List").is_some_and(|item| is_json(item, state)) {
        return wrap("array", expr, value, state);
    }
    if text_map_value(&ty).is_some_and(|item| is_json(item, state)) {
        return wrap("object", expr, value, state);
    }
    if !convertible(&ty, state) {
        state.violations.push(TypecheckViolation::record_field_error(
            expr.span,
            "type.json.literal_value",
            unsupported(&ty),
        ));
        return poisoned(value);
    }
    // 値の中身を1つずつ変換する。値は一度だけ評価する。
    let span = expr.span;
    let name = |name: &str| Ident {
        name: name.into(),
        span,
    };
    let source = Expr::identifier(name(VALUE));
    let converted = if let Type::Record { fields } = &ty {
        Expr::literal(
            Literal {
                value: LiteralKind::Record {
                    type_name: None,
                    fields: fields
                        .keys()
                        .map(|field| RecordField {
                            key: name(field),
                            quoted: true,
                            value: Expr::field_access(source.clone(), name(field), span),
                        })
                        .collect(),
                },
            },
            span,
        )
    } else {
        crate::parser::generated_list_from(
            name(ITEM),
            source,
            Expr::identifier(name(ITEM)),
            span,
        )
    };
    let block = Expr::block(
        vec![
            super::list_items::binding(name(VALUE), expr.clone(), span),
            super::list_items::tail(converted),
        ],
        span,
    );
    let previous = std::mem::replace(&mut state.context.in_json_items, true);
    let value = infer_expr_with_expected(&block, Some(&json()), state);
    state.context.in_json_items = previous;
    value
}

/// 診断を出した値を、型の不一致を重ねて報告しない `Json` として扱う。
fn poisoned(mut value: TypedExprDraft) -> TypedExprDraft {
    value.ty = json();
    value
}

fn is_float_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::Float { .. },
        }) => true,
        ExprKind::Unary { expr, .. } => is_float_literal(expr),
        _ => false,
    }
}

/// 中身をすべて失敗せずに変換できる型か。
fn convertible(ty: &Type, state: &mut InferState<'_, '_>) -> bool {
    let ty = super::super::expand_type_aliases(ty, state.env, state.violations);
    match &ty {
        Type::Builtin(BuiltinType::Str | BuiltinType::Bool) => true,
        Type::Builtin(builtin) => builtin.is_integer(),
        Type::Record { fields } => fields.values().all(|field| convertible(field, state)),
        _ if is_json(&ty, state) => true,
        _ => match (app_argument(&ty, "List"), text_map_value(&ty)) {
            (Some(item), _) => convertible(&item.clone(), state),
            (_, Some(item)) => is_json(item, state),
            _ => false,
        },
    }
}

fn unsupported(ty: &Type) -> String {
    let name = ty.source_display();
    let advice = if matches!(ty, Type::Builtin(BuiltinType::Float)) {
        "有限でない値は JSON にできません。有限だと分かっていれば `std.encode.json.number(値)` と書いてください。"
    } else {
        "失敗しうる変換なので、`try std.encode.data.to_json(値)` のように先に変換してください。"
    };
    format!("`Json` のリテラルの中に、型 `{name}` の値はそのまま置けません。{advice}")
}

/// 名前と値の組。同じ名前は拒否する。
fn entries(
    fields: &[RecordField],
    state: &mut InferState<'_, '_>,
    mut infer_value: impl FnMut(&Expr, &mut InferState<'_, '_>) -> TypedExprDraft,
) -> Vec<TypedExprDraft> {
    let mut names = HashSet::new();
    fields
        .iter()
        .map(|field| {
            if !names.insert(field.key.name.as_str()) {
                state.violations.push(TypecheckViolation::record_field_error(
                    field.key.span,
                    "type.record.literal.duplicate_field",
                    format!("キー `{}` が重複しています", field.key.name),
                ));
            }
            let value = infer_value(&field.value, state);
            state
                .env
                .mark_editor_field_shorthand(&field.key, field.value.span);
            let text = Expr::literal(
                Literal {
                    value: LiteralKind::String {
                        value: field.key.name.clone(),
                        string_kind: StringKind::Normal,
                    },
                },
                field.key.span,
            );
            let ExprKind::Literal(literal) = &text.kind else {
                unreachable!("文字列リテラル")
            };
            let key = make_typed(
                &text,
                TypedExprKindDraft::Literal(literal.clone()),
                Type::builtin(BuiltinType::Str),
                Vec::new(),
            );
            let span = Span::new(field.key.span.start, field.value.span.end);
            let dicts = value.dict_ref_ids.clone();
            let ty = Type::app("Tuple", vec![key.ty.clone(), value.ty.clone()]);
            make_typed(
                &Expr { span, ..text },
                TypedExprKindDraft::Tuple {
                    elements: vec![key, value],
                },
                ty,
                dicts,
            )
        })
        .collect()
}

fn list(expr: &Expr, elements: Vec<TypedExprDraft>, item: Type) -> TypedExprDraft {
    let dicts = elements
        .iter()
        .flat_map(|element| element.dict_ref_ids.iter().copied())
        .collect();
    make_typed(
        expr,
        TypedExprKindDraft::Array { elements },
        Type::app("List", vec![item]),
        dicts,
    )
}

fn map(
    expr: &Expr,
    entries: Vec<TypedExprDraft>,
    value: Type,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    if entries.is_empty() {
        // 組がなければ値の型が引数から決まらないので、結果の型から決める。
        let callee = Expr::identifier(Ident {
            name: "std.collections.map.empty".into(),
            span: expr.span,
        });
        let result = Type::app("Map", vec![Type::builtin(BuiltinType::Str), value]);
        let mut empty = infer_expr_with_expected(
            &Expr::call(callee, Vec::new(), expr.span),
            Some(&result),
            state,
        );
        unify_with_span(
            state.env,
            state.solver,
            result.clone(),
            empty.ty,
            expr.span,
            state.violations,
        );
        empty.ty = result;
        return empty;
    }
    let entry = Type::app("Tuple", vec![Type::builtin(BuiltinType::Str), value]);
    let entries = list(expr, entries, entry);
    super::call::infer_storage_call(
        "std.collections.map.from_list",
        expr.span,
        vec![expr.clone()],
        entries,
        state,
    )
}

fn wrap(
    function: &str,
    expr: &Expr,
    value: TypedExprDraft,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    super::call::infer_storage_call(
        &format!("std.encode.json.{function}"),
        expr.span,
        vec![expr.clone()],
        value,
        state,
    )
}
