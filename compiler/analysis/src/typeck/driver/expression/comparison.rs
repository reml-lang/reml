//! 等値演算と標準アサーションで同じトレイト実装を解決する。

use super::super::{
    apply_substitution_fully, declared_record_field_type, expand_type_alias, expand_type_aliases,
    lookup_type_decl_with_qualified_fallback, make_typed, register_dict_ref, requirement_label,
    resolve_trait_method_impl, trait_method_targets, trait_witness_from_proof, typed,
    unify_with_span, BinaryOp, BuiltinType, Expr, Ident, InferState, Literal, LiteralKind,
    ParamBinding, Pattern, PatternKind, PendingAssertionDraft, Span, Type, TypeAliasResolver,
    TypeEnv, TypecheckViolation, TypedExprDraft, TypedExprKindDraft, TypedHandlerEntryDraft,
    TypedInterpolatedStringSegmentDraft, TypedStmtDraft, TypedStmtKindDraft,
};
use super::operand_bindings::{bind_operand, with_operand_bindings};
use crate::typeck::env::AssertionValue;
use reml_api_ids::{StdApiId, ASSERTION_MISMATCH, ASSERTION_MISMATCH_KEY};
use std::collections::BTreeMap;
use std::rc::Rc;

const ASSERT_EQUAL: StdApiId = StdApiId::from_canonical_path("std.testing.assert_equal");
const ASSERT: StdApiId = StdApiId::from_canonical_path("std.testing.assert");

struct ComparisonMethod {
    owner: &'static str,
    name: &'static str,
    arity: usize,
    result: BuiltinType,
}

const EQ: ComparisonMethod = ComparisonMethod {
    owner: "Eq",
    name: "eq",
    arity: 2,
    result: BuiltinType::Bool,
};
const DEBUG: ComparisonMethod = ComparisonMethod {
    owner: "Debug",
    name: "debug",
    arity: 1,
    result: BuiltinType::Str,
};

#[derive(Clone)]
struct SelectedMethod {
    callee: TypedExprDraft,
    qualified: Option<typed::QualifiedCall>,
}

impl SelectedMethod {
    fn call(self, args: Vec<TypedExprDraft>, result: Type) -> TypedExprDraft {
        let mut call = invoke(self.callee, args, result);
        if let TypedExprKindDraft::Call { qualified, .. } = &mut call.kind {
            *qualified = self.qualified;
        }
        call
    }
}

pub(super) fn operator(
    expr: &Expr,
    operator: &BinaryOp,
    ty: &Type,
    operands: [&TypedExprDraft; 2],
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let ty = comparable_type(ty, state)?;
    let eq = method(expr.span, &ty, &EQ, false, state)?;
    let equality = eq.call(operands.into_iter().cloned().collect(), bool_ty.clone());
    if matches!(operator, BinaryOp::Ne) {
        let refs = equality.dict_ref_ids.clone();
        return Some(make_typed(
            expr,
            TypedExprKindDraft::Binary {
                operator: "!=".into(),
                left: Box::new(equality),
                right: Box::new(literal(
                    expr.span,
                    LiteralKind::Bool { value: true },
                    bool_ty.clone(),
                )),
            },
            bool_ty,
            refs,
        ));
    }
    Some(equality)
}

pub(super) fn assert_equal(
    call: TypedExprDraft,
    call_site: usize,
    state: &mut InferState<'_, '_>,
) -> TypedExprDraft {
    let TypedExprKindDraft::Call {
        callee,
        args,
        evaluation_order,
        ..
    } = &call.kind
    else {
        return call;
    };
    if !is_assert_equal_value(callee, state.env) {
        return call;
    }
    let [actual, expected] = args.as_slice() else {
        return call;
    };
    let evaluated_callee = preserve_projection(callee, call_site);
    let selected = match comparable_type(&actual.ty, state) {
        Some(ty) => {
            let eq = method(call.span, &ty, &EQ, true, state);
            let debug = method(call.span, &ty, &DEBUG, true, state);
            let (Some(eq), Some(debug)) = (eq, debug) else {
                return call;
            };
            Some((eq, debug))
        }
        None if evaluated_callee.is_some() => None,
        None => return call,
    };

    let mut actual = actual.clone();
    let mut expected = expected.clone();
    let first = bind_operand(&mut actual, &format!("__reml_eq_actual${call_site}"));
    let second = bind_operand(&mut expected, &format!("__reml_eq_expected${call_site}"));
    let mut statements = evaluated_callee.into_iter().collect::<Vec<_>>();
    if evaluation_order.as_slice() == [1, 0] {
        statements.extend([second, first]);
    } else {
        statements.extend([first, second]);
    }
    let Some((eq, debug)) = selected else {
        let signature = Type::arrow(
            vec![actual.ty.clone(), expected.ty.clone()],
            call.ty.clone(),
        );
        let mut canonical =
            identifier(call.span, "std.testing.assert_equal", signature, Vec::new());
        canonical.std_api_id = Some(ASSERT_EQUAL);
        let mut invoked = invoke(canonical, vec![actual, expected], call.ty);
        invoked.dict_ref_ids.extend(call.dict_ref_ids);
        return with_operand_bindings(invoked, statements);
    };
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let text_ty = Type::builtin(BuiltinType::Str);
    let condition = eq.call(vec![actual.clone(), expected.clone()], bool_ty.clone());
    let displayed = [
        debug.clone().call(vec![actual], text_ty.clone()),
        debug.call(vec![expected], text_ty.clone()),
    ];
    let mut mismatch = identifier(
        call.span,
        ASSERTION_MISMATCH_KEY,
        Type::arrow(vec![text_ty.clone(), text_ty.clone()], call.ty.clone()),
        Vec::new(),
    );
    mismatch.runtime_call_id = Some(ASSERTION_MISMATCH);
    let rejected = invoke(mismatch, displayed.into(), call.ty.clone());
    let mut assertion = identifier(
        call.span,
        "std.testing.assert",
        Type::arrow(vec![bool_ty.clone(), text_ty.clone()], call.ty.clone()),
        Vec::new(),
    );
    assertion.std_api_id = Some(ASSERT);
    let accepted = invoke(
        assertion,
        vec![
            literal(call.span, LiteralKind::Bool { value: true }, bool_ty),
            literal(
                call.span,
                LiteralKind::String {
                    value: String::new(),
                    string_kind: crate::parser::ast::StringKind::Normal,
                },
                text_ty,
            ),
        ],
        call.ty.clone(),
    );
    let mut refs = condition.dict_ref_ids.clone();
    for argument in args {
        refs.extend_from_slice(&argument.dict_ref_ids);
    }
    refs.extend_from_slice(&rejected.dict_ref_ids);
    with_operand_bindings(
        TypedExprDraft {
            span: call.span,
            ty: call.ty,
            kind: TypedExprKindDraft::IfElse {
                condition: Box::new(condition),
                then_branch: Box::new(accepted),
                else_branch: Box::new(rejected),
            },
            std_api_id: None,
            runtime_call_id: None,
            factory_layout: None,
            pending_assertion: None,
            dict_ref_ids: refs,
        },
        statements,
    )
}

fn is_assert_equal_value(value: &TypedExprDraft, env: &TypeEnv) -> bool {
    matches!(
        assertion_value(value, env).as_deref(),
        Some(AssertionValue::Equal)
    )
}

pub(in crate::typeck::driver) fn assertion_value(
    value: &TypedExprDraft,
    env: &TypeEnv,
) -> Option<Rc<AssertionValue>> {
    use TypedExprKindDraft::*;
    match &value.kind {
        Identifier { .. } | FieldAccess { .. } if value.std_api_id == Some(ASSERT_EQUAL) => {
            Some(Rc::new(AssertionValue::Equal))
        }
        Identifier { ident } => env.lookup_source(&ident.name)?.assertion_value.clone(),
        FieldAccess { target, field } => {
            let source = assertion_value(target, env)?;
            let AssertionValue::Record(fields) = source.as_ref() else {
                return None;
            };
            fields.get(&field.name).cloned()
        }
        TupleAccess { target, index } => {
            let source = assertion_value(target, env)?;
            let AssertionValue::Tuple(elements) = source.as_ref() else {
                return None;
            };
            elements.get(&(*index as usize)).cloned()
        }
        Record { fields, .. } => {
            let fields = fields
                .iter()
                .filter_map(|(name, child)| {
                    assertion_value(child, env).map(|source| (name.clone(), source))
                })
                .collect::<BTreeMap<_, _>>();
            (!fields.is_empty()).then(|| Rc::new(AssertionValue::Record(fields)))
        }
        Tuple { elements } => {
            let elements = elements
                .iter()
                .enumerate()
                .filter_map(|(index, child)| {
                    assertion_value(child, env).map(|source| (index, source))
                })
                .collect::<BTreeMap<_, _>>();
            (!elements.is_empty()).then(|| Rc::new(AssertionValue::Tuple(elements)))
        }
        _ => None,
    }
}

pub(in crate::typeck::driver) fn record_bound_assertions(
    pattern: &Pattern,
    source: &Rc<AssertionValue>,
    env: &mut TypeEnv,
) {
    match (&pattern.kind, source.as_ref()) {
        (PatternKind::Var(name), _) => env.record_assertion_value(&name.name, source),
        (PatternKind::Binding { name, pattern, .. }, _) => {
            env.record_assertion_value(&name.name, source);
            record_bound_assertions(pattern, source, env);
        }
        (PatternKind::Record { fields, .. }, AssertionValue::Record(values)) => {
            for field in fields {
                if let Some(source) = values.get(&field.key.name) {
                    if let Some(pattern) = &field.value {
                        record_bound_assertions(pattern, source, env);
                    } else {
                        env.record_assertion_value(&field.key.name, source);
                    }
                }
            }
        }
        (PatternKind::Tuple { elements }, AssertionValue::Tuple(values)) => {
            for (index, source) in values {
                if let Some(pattern) = elements.get(*index) {
                    record_bound_assertions(pattern, source, env);
                }
            }
        }
        _ => {}
    }
}

fn preserve_projection(value: &TypedExprDraft, call_site: usize) -> Option<TypedStmtDraft> {
    if matches!(value.kind, TypedExprKindDraft::Identifier { .. }) {
        return None;
    }
    // 既知の関数を具体化しても、レコードやタプルを得る式の評価順は保つ。
    let mut evaluated = value.clone();
    Some(bind_operand(
        &mut evaluated,
        &format!("__reml_assert_value${call_site}"),
    ))
}

pub(in crate::typeck::driver) fn prepare_reference(
    value: &mut TypedExprDraft,
    expected: &Type,
    call_site: usize,
    argument_index: usize,
    state: &mut InferState<'_, '_>,
) {
    let Some(source) = assertion_value(value, state.env) else {
        return;
    };
    let expected = apply_substitution_fully(state.solver.substitution(), expected);
    if let Some(specialized) =
        specialize_reference(value, &expected, &source, call_site, argument_index, state)
    {
        *value = specialized;
    } else if !expected.free_type_variables().is_empty() {
        // 呼び出しの結果が後から型を決める場合も、その場で確認した関数の出自を保持する。
        value.pending_assertion = Some(Box::new(PendingAssertionDraft { source, expected }));
    }
}

fn specialize_reference(
    value: &TypedExprDraft,
    expected: &Type,
    source: &AssertionValue,
    call_site: usize,
    argument_index: usize,
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    if !matches!(source, AssertionValue::Equal) {
        let key = format!("${call_site}${argument_index}");
        return specialize_aggregate(value, expected, source, &key, call_site, state);
    }
    let lambda = specialize_equal(value, expected.clone(), call_site, argument_index, state)?;
    Some(match preserve_projection(value, call_site) {
        Some(statement) => with_operand_bindings(lambda, vec![statement]),
        None => lambda,
    })
}

fn specialize_equal(
    value: &TypedExprDraft,
    expected: Type,
    call_site: usize,
    argument_index: usize,
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let expected = match expected {
        Type::App {
            constructor,
            arguments,
        } => {
            let name = Ident {
                name: constructor.to_string(),
                span: value.span,
            };
            let binding = lookup_type_decl_with_qualified_fallback(state.env, &name.name)?;
            let mut resolver = TypeAliasResolver::from_definition(state.env, state.violations);
            // 関数型の別名を開いても、引数の名前付きレコードは辞書探索まで保持する。
            expand_type_alias(&name, value.span, arguments, None, binding, &mut resolver)?
        }
        expected => expected,
    };
    let Type::Arrow {
        parameters, result, ..
    } = &expected
    else {
        return None;
    };
    let [actual, _] = parameters.as_slice() else {
        return None;
    };
    if !actual.free_type_variables().is_empty()
        && !has_declared_bound(actual, &EQ, state)
        && !has_declared_bound(actual, &DEBUG, state)
    {
        return None;
    }
    let span = value.span;
    let params = parameters
        .iter()
        .enumerate()
        .map(|(index, ty)| ParamBinding {
            display: format!("__reml_assert_arg${call_site}${argument_index}${index}"),
            pattern: None,
            span,
            ty: ty.clone(),
            annotation: None,
        })
        .collect::<Vec<_>>();
    let args = params
        .iter()
        .map(|param| identifier(span, &param.display, param.ty.clone(), Vec::new()))
        .collect();
    let mut callee = identifier(
        span,
        "std.testing.assert_equal",
        expected.clone(),
        Vec::new(),
    );
    callee.std_api_id = Some(ASSERT_EQUAL);
    let body = assert_equal(invoke(callee, args, (**result).clone()), call_site, state);
    Some(TypedExprDraft {
        span,
        ty: expected,
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: body.dict_ref_ids.clone(),
        kind: TypedExprKindDraft::Lambda {
            layout_parameters: Vec::new(),
            params,
            return_annotation: None,
            body: Box::new(body),
            captures: Vec::new(),
        },
    })
}

/// 境界で型が決まった位置だけを具体化し、他のフィールドは評価済みの値から引き継ぐ。
fn specialize_aggregate(
    value: &TypedExprDraft,
    expected: &Type,
    source: &AssertionValue,
    key: &str,
    call_site: usize,
    state: &mut InferState<'_, '_>,
) -> Option<TypedExprDraft> {
    let ty = apply_substitution_fully(state.solver.substitution(), &value.ty);
    let (mut kind, statement) = aggregate_fields(value, &ty, key, state)?;
    let mut replaced = false;
    let mut refs = value.dict_ref_ids.clone();

    let mut materialize = |child: &mut TypedExprDraft,
                           index,
                           expected: Option<Type>,
                           source: &AssertionValue,
                           state: &mut InferState<'_, '_>| {
        let expected = expected.unwrap_or_else(|| child.ty.clone());
        let specialized = if matches!(source, AssertionValue::Equal) {
            specialize_equal(child, expected, call_site, index, state).map(|lambda| {
                // 構造リテラルの子を置き換える場合は、その子の元の評価も保持する。
                if statement.is_none() {
                    if let Some(evaluation) = preserve_projection(child, call_site) {
                        return with_operand_bindings(lambda, vec![evaluation]);
                    }
                }
                lambda
            })
        } else {
            specialize_aggregate(
                child,
                &expected,
                source,
                &format!("{key}${index}"),
                call_site,
                state,
            )
        };
        if let Some(specialized) = specialized {
            replaced = true;
            refs.extend(specialized.dict_ref_ids.iter().copied());
            *child = specialized;
        }
    };
    match (&mut kind, source) {
        (TypedExprKindDraft::Record { fields, .. }, AssertionValue::Record(assertions)) => {
            for (index, (name, child)) in fields.iter_mut().enumerate() {
                if let Some(source) = assertions.get(name) {
                    let expected =
                        declared_record_field_type(expected, name, state.env, state.violations);
                    materialize(child, index, expected, source, state);
                }
            }
        }
        (TypedExprKindDraft::Tuple { elements }, AssertionValue::Tuple(assertions)) => {
            let expected_items = match expected {
                Type::App {
                    constructor,
                    arguments,
                } if constructor == "Tuple" => Some(arguments),
                _ => None,
            };
            for (&index, source) in assertions {
                if let Some(child) = elements.get_mut(index) {
                    let expected = expected_items.and_then(|items| items.get(index)).cloned();
                    materialize(child, index, expected, source, state);
                }
            }
        }
        _ => return None,
    };
    if !replaced {
        return None;
    }
    let rebuilt = TypedExprDraft {
        span: value.span,
        kind,
        ty,
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: refs,
    };
    Some(match statement {
        Some(statement) => with_operand_bindings(rebuilt, vec![statement]),
        None => rebuilt,
    })
}

fn aggregate_fields(
    value: &TypedExprDraft,
    ty: &Type,
    key: &str,
    state: &mut InferState<'_, '_>,
) -> Option<(TypedExprKindDraft, Option<TypedStmtDraft>)> {
    if matches!(
        value.kind,
        TypedExprKindDraft::Record { .. } | TypedExprKindDraft::Tuple { .. }
    ) {
        // リテラルは元のフィールド順のまま、その中で関数を具体化する。
        return Some((value.kind.clone(), None));
    }
    let mut base = value.clone();
    base.ty = ty.clone();
    let statement = bind_operand(&mut base, &format!("__reml_assert_aggregate{key}"));
    let projection = |kind, ty| TypedExprDraft {
        span: value.span,
        kind,
        ty,
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: Vec::new(),
    };
    if let Type::App {
        constructor,
        arguments,
    } = ty
    {
        if constructor == "Tuple" {
            let elements = arguments
                .iter()
                .enumerate()
                .map(|(index, ty)| {
                    projection(
                        TypedExprKindDraft::TupleAccess {
                            target: Box::new(base.clone()),
                            index: index as u32,
                        },
                        ty.clone(),
                    )
                })
                .collect();
            return Some((TypedExprKindDraft::Tuple { elements }, Some(statement)));
        }
    }
    let (fields, type_name) = assertion_record_shape(ty, state)?;
    let fields = fields
        .into_iter()
        .map(|(name, ty)| {
            let field = Ident {
                name: name.clone(),
                span: value.span,
            };
            let kind = TypedExprKindDraft::FieldAccess {
                target: Box::new(base.clone()),
                field,
            };
            (name, projection(kind, ty))
        })
        .collect();
    Some((
        TypedExprKindDraft::Record { fields, type_name },
        Some(statement),
    ))
}

fn assertion_record_shape(
    ty: &Type,
    state: &mut InferState<'_, '_>,
) -> Option<(BTreeMap<String, Type>, Option<String>)> {
    if let Type::Record { fields } = ty {
        return Some((fields.clone(), None));
    }
    if let Some(Type::Record { fields }) = super::literal::declared_record_shape(ty, state) {
        let Type::App { constructor, .. } = ty else {
            return None;
        };
        return Some((fields, Some(constructor.to_string())));
    }
    let Type::Record { mut fields } = expand_type_aliases(ty, state.env, state.violations) else {
        return None;
    };
    for (name, field) in &mut fields {
        if let Some(declared) = declared_record_field_type(ty, name, state.env, state.violations) {
            *field = declared;
        }
    }
    Some((fields, None))
}

/// 型が利用箇所で具体化された参照を、選択済みの実装を呼ぶ関数値に変える。
pub(in crate::typeck::driver) fn specialize_value_references(
    value: &mut TypedExprDraft,
    state: &mut InferState<'_, '_>,
) {
    use TypedExprKindDraft::*;

    let first_ref = state.dict_refs.len();
    let mut visit = |child: &mut TypedExprDraft| specialize_value_references(child, state);
    match &mut value.kind {
        Record { fields, .. } => fields.iter_mut().for_each(|(_, value)| visit(value)),
        ArrayRepeat { value, .. } => visit(value),
        Array { elements }
        | Tuple { elements }
        | FormatCall { args: elements, .. }
        | LlvmIr {
            inputs: elements, ..
        } => elements.iter_mut().for_each(visit),
        Block {
            statements,
            tail,
            defers,
            ..
        } => {
            for stmt in statements {
                match &mut stmt.kind {
                    TypedStmtKindDraft::Let { value, .. }
                    | TypedStmtKindDraft::Var { value, .. }
                    | TypedStmtKindDraft::Expr { expr: value }
                    | TypedStmtKindDraft::Defer { expr: value }
                    | TypedStmtKindDraft::Expect { condition: value }
                    | TypedStmtKindDraft::Require { condition: value } => visit(value),
                    TypedStmtKindDraft::Assign { target, value, .. } => {
                        visit(target);
                        visit(value);
                    }
                }
            }
            if let Some(tail) = tail {
                visit(tail);
            }
            for defer in defers {
                visit(defer);
            }
        }
        Call { callee, args, .. } => {
            // 直接呼び出しは推論中に処理済み。関数を返す式の内部だけをたどる。
            if !matches!(callee.kind, Identifier { .. }) {
                visit(callee);
            }
            args.iter_mut().for_each(visit);
        }
        IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            visit(condition);
            visit(then_branch);
            visit(else_branch);
        }
        Match { target, arms, .. } => {
            visit(target);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    visit(guard);
                }
                visit(&mut arm.body);
            }
        }
        Binary { left, right, .. }
        | Index {
            target: left,
            index: right,
        } => {
            visit(left);
            visit(right);
        }
        While {
            condition, body, ..
        }
        | For {
            iterator: condition,
            body,
            ..
        } => {
            visit(condition);
            visit(body);
        }
        FieldAccess { target, .. }
        | TupleAccess { target, .. }
        | Rec { target, .. }
        | AsCast { expr: target, .. }
        | FunctionAddress { function: target }
        | Propagate { expr: target }
        | Yield { expr: target }
        | Spawn { expr: target }
        | Join { expr: target }
        | TaskOp { argument: Some(target), .. }
        | Resume { value: target }
        | Return {
            value: Some(target),
        }
        | LoopControl {
            value: Some(target),
            ..
        }
        | Loop { body: target }
        | Lambda { body: target, .. }
        | EffectBlock { body: target, .. }
        | TaskBody { body: target, .. }
        | Unsafe { body: target } => visit(target),
        PerformCall { call } => visit(&mut call.argument),
        Handle { target, handler } => {
            visit(target);
            for entry in &mut handler.entries {
                match entry {
                    TypedHandlerEntryDraft::Operation { body, .. }
                    | TypedHandlerEntryDraft::Return { body, .. } => visit(body),
                }
            }
        }
        InterpolatedString { segments } => {
            for segment in segments {
                if let TypedInterpolatedStringSegmentDraft::Expr(child) = segment {
                    visit(child);
                }
            }
        }
        Asm {
            inputs, outputs, ..
        } => {
            for input in inputs {
                visit(&mut input.expr);
            }
            for output in outputs {
                visit(&mut output.target);
            }
        }
        Identifier { .. }
        | ExternAddress { .. }
        | Literal(_)
        | EmbeddedComptime(_)
        | Return { value: None }
        | TaskOp { argument: None, .. }
        | LoopControl { value: None, .. }
        | Unknown => {}
    }
    super::field_access::settled::check(value, state);
    super::binary::overload::specialize(value, state);
    if let Binary { operator, left, .. } = &value.kind {
        super::binary::reject_unsupported_operand(operator, value.span, &left.ty, true, state);
    }
    value.dict_ref_ids.extend(first_ref..state.dict_refs.len());
    if let Some(pending) = value.pending_assertion.take() {
        let expected = apply_substitution_fully(state.solver.substitution(), &pending.expected);
        if let Some(specialized) = specialize_reference(
            value,
            &expected,
            &pending.source,
            value.span.start as usize,
            0,
            state,
        ) {
            *value = specialized;
            return;
        }
    }
    if value.std_api_id == Some(ASSERT_EQUAL) && matches!(value.kind, Identifier { .. }) {
        let expected = apply_substitution_fully(state.solver.substitution(), &value.ty);
        if let Some(specialized) =
            specialize_equal(value, expected, value.span.start as usize, 0, state)
        {
            *value = specialized;
        } else if let Identifier { ident } = &mut value.kind {
            ident.name = "std.testing.assert_equal".into();
        }
    }
}

fn has_declared_bound(ty: &Type, method: &ComparisonMethod, state: &InferState<'_, '_>) -> bool {
    state
        .env
        .trait_identity(method.owner)
        .is_some_and(|identity| {
            state.context.where_trait_obligations.iter().any(|bound| {
                &bound.trait_identity == identity
                    && apply_substitution_fully(state.solver.substitution(), &bound.target_ty)
                        == *ty
            })
        })
}

fn comparable_type(ty: &Type, state: &mut InferState<'_, '_>) -> Option<Type> {
    let ty = apply_substitution_fully(state.solver.substitution(), ty);
    if !ty.free_type_variables().is_empty()
        && state.env.trait_identity(EQ.owner).is_none()
        && state.env.trait_identity(DEBUG.owner).is_none()
    {
        return None;
    }
    let expanded = expand_type_aliases(&ty, state.env, state.violations);
    (!matches!(
        expanded,
        Type::Builtin(
            BuiltinType::Unit
                | BuiltinType::Bool
                | BuiltinType::Char
                | BuiltinType::Str
                | BuiltinType::Int
                | BuiltinType::Int8
                | BuiltinType::Int16
                | BuiltinType::Int32
                | BuiltinType::UInt
                | BuiltinType::UInt8
                | BuiltinType::UInt16
                | BuiltinType::UInt32
                | BuiltinType::Float
                | BuiltinType::Float32
                | BuiltinType::Unknown
        )
    ))
    .then_some(ty)
}

fn method(
    span: Span,
    ty: &Type,
    method: &ComparisonMethod,
    required: bool,
    state: &mut InferState<'_, '_>,
) -> Option<SelectedMethod> {
    let ComparisonMethod {
        owner,
        name,
        arity,
        result,
    } = *method;
    let expected = Type::arrow(vec![ty.clone(); arity], Type::builtin(result));
    if !ty.free_type_variables().is_empty() {
        if has_declared_bound(ty, method, state) {
            return Some(SelectedMethod {
                callee: identifier(span, &format!("{owner}.{name}"), expected, Vec::new()),
                qualified: Some(typed::QualifiedCall {
                    kind: typed::QualifiedCallKind::TraitMethod,
                    owner: Some(owner.into()),
                    name: Some(name.into()),
                    impl_id: None,
                    witness: None,
                    identity: None,
                    evaluation: None,
                }),
            });
        }
        if required {
            state
                .violations
                .push(TypecheckViolation::trait_impl_missing(
                    span,
                    owner,
                    name,
                    &ty.label(),
                    Vec::new(),
                ));
        }
        return None;
    }
    let resolve = |target: &Type| {
        resolve_trait_method_impl(
            state.context.trait_method_impls,
            owner,
            name,
            target,
            state.context,
            state.env,
            state.solver.substitution(),
        )
    };
    let (mut candidates, mut blocked) = resolve(ty);
    if candidates.is_empty() && matches!(ty, Type::Record { .. }) {
        // 戻り値の型別名が構造レコードに展開されている場合も、同じ型の実装を探す。
        let mut targets =
            trait_method_targets(state.context.trait_method_impls, owner, name, state.env)
                .into_iter()
                .flat_map(|entries| entries.values().flatten())
                .filter(|entry| matches!(entry.head_target, Type::App { .. }))
                .map(|entry| entry.head_target.clone())
                .collect::<Vec<_>>();
        targets.sort_by_key(Type::identity_label);
        targets.dedup();
        for target in targets {
            if &expand_type_aliases(&target, state.env, state.violations) == ty {
                let (resolved, rejected) = resolve(&target);
                candidates.extend(resolved);
                blocked.extend(rejected);
            }
        }
        candidates.sort_by(|left, right| left.impl_id.cmp(&right.impl_id));
        candidates.dedup_by(|left, right| left.impl_id == right.impl_id);
        blocked.sort();
        blocked.dedup();
    }
    let candidate = match candidates.as_slice() {
        [candidate] => candidate,
        [] if !required => return None,
        [] => {
            state
                .violations
                .push(TypecheckViolation::trait_impl_missing(
                    span,
                    owner,
                    name,
                    &ty.label(),
                    blocked,
                ));
            return None;
        }
        _ => {
            state
                .violations
                .push(TypecheckViolation::trait_impl_ambiguous(
                    span,
                    owner,
                    name,
                    &ty.label(),
                    candidates
                        .iter()
                        .map(|candidate| candidate.impl_id.clone())
                        .collect(),
                ));
            return None;
        }
    };
    let proof = candidate.proof.as_ref()?;
    let signature = state
        .env
        .lookup(&candidate.function_name)?
        .scheme
        .instantiate(state.var_gen);
    unify_with_span(
        state.env,
        state.solver,
        expected,
        signature.clone(),
        span,
        state.violations,
    );
    let id = register_dict_ref(
        state.dict_refs,
        span,
        candidate.impl_id.clone(),
        ty,
        candidate
            .requirements
            .iter()
            .map(requirement_label)
            .collect(),
        Some(trait_witness_from_proof(proof, Some(candidate))),
    );
    Some(SelectedMethod {
        callee: identifier(
            span,
            &candidate.function_name,
            apply_substitution_fully(state.solver.substitution(), &signature),
            vec![id],
        ),
        qualified: None,
    })
}

pub(super) fn identifier(
    span: Span,
    name: &str,
    ty: Type,
    refs: Vec<typed::DictRefId>,
) -> TypedExprDraft {
    let ident = Ident {
        name: name.into(),
        span,
    };
    make_typed(
        &Expr::identifier(ident.clone()),
        TypedExprKindDraft::Identifier { ident },
        ty,
        refs,
    )
}

fn literal(span: Span, value: LiteralKind, ty: Type) -> TypedExprDraft {
    TypedExprDraft {
        span,
        ty,
        kind: TypedExprKindDraft::Literal(Literal { value }),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: Vec::new(),
    }
}

pub(super) fn invoke(
    callee: TypedExprDraft,
    args: Vec<TypedExprDraft>,
    result: Type,
) -> TypedExprDraft {
    let mut refs = callee.dict_ref_ids.clone();
    refs.extend(args.iter().flat_map(|arg| arg.dict_ref_ids.iter().copied()));
    TypedExprDraft {
        span: callee.span,
        ty: result,
        std_api_id: callee.std_api_id,
        runtime_call_id: callee.runtime_call_id,
        factory_layout: None,
        pending_assertion: None,
        dict_ref_ids: refs,
        kind: TypedExprKindDraft::Call {
            callee: Box::new(callee),
            args,
            qualified: None,
            extern_binding: None,
            resolved_function: None,
            invoked_latent_effects: Default::default(),
            invocation_types: Vec::new(),
            evaluation_order: Vec::new(),
            is_constructor: false,
        },
    }
}
