//! 型が確定したコンパイル時ブロックを、実行用 MIR の生成前に値へ置き換える。

use super::{
    mir, split_top_level_type_list, typed, IntBase, Literal, LiteralKind, Span, StdApiId,
    TypecheckViolation,
};
use crate::parser::ast::{StringKind, TypeArrayLength, TypeArrayLengthKind};
use reml_contracts::stdlib::v3::{
    BUFFER_FREEZE, BUFFER_GET, BUFFER_LEN, BUFFER_NEW, BUFFER_POP, BUFFER_PUSH, BUFFER_RESERVE,
    BUFFER_SET, BUFFER_SHRINK_TO_FIT, BUFFER_SWAP, BUFFER_VIEW, BUFFER_WITH_CAPACITY,
    READ_VIEW_GET, READ_VIEW_LEN, SLOT_FREEZE, SLOT_GET, SLOT_NEW, SLOT_SET,
};
#[cfg(any(feature = "comptime", test))]
mod interpreter;

use crate::typeck::{ComptimeEvaluator, EvaluationLimits};

pub(in crate::typeck) fn default_evaluator() -> Option<ComptimeEvaluator> {
    #[cfg(any(feature = "comptime", test))]
    {
        Some(ComptimeEvaluator {
            version: "reml.comptime-evaluator/1",
            evaluate: interpreter::run,
        })
    }
    #[cfg(not(any(feature = "comptime", test)))]
    {
        None
    }
}

use typed::{TypedExpr, TypedExprKind as Expr, TypedStmtKind as Stmt};

mod artifact;
mod associated;
mod cache;
mod named;
pub(super) use artifact::decode_package_value;
pub(in crate::typeck) use artifact::encode_package_value;
pub(in crate::typeck) use associated::ComptimeTraitScope;
pub(super) use associated::{
    impl_value_symbol, resolve_module_declarations, resolved_trait_defaults, trait_default_symbol,
    ComptimeImplHead,
};
pub(in crate::typeck) use cache::ComptimeCache;

pub(super) fn reference(
    expr: &super::Expr,
    binding: &super::super::env::Binding,
) -> Option<super::TypedExprDraft> {
    let value = binding.comptime_value.as_ref()?;
    Some(super::make_typed(
        expr,
        super::TypedExprKindDraft::EmbeddedComptime(value.clone()),
        binding.scheme.ty.clone(),
        Vec::new(),
    ))
}

/// 通常の const のうち、コンパイル時に求められる整数・文字を境界用に記録する。
pub(super) fn pattern_constant(expr: &TypedExpr, env: &super::TypeEnv) -> Option<TypedExpr> {
    use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;

    if FixedIntegerType::from_type_token(&expr.ty).is_none() && expr.ty != "Char" {
        return None;
    }
    fn substitute(expr: &mut TypedExpr, env: &super::TypeEnv) {
        match &mut expr.kind {
            Expr::Identifier { ident } => {
                if let Some(value) = env.lookup(&ident.name).and_then(|binding| {
                    binding
                        .pattern_constant
                        .as_deref()
                        .or(binding.comptime_value.as_deref())
                }) {
                    expr.kind = value.kind.clone();
                }
            }
            Expr::Binary { left, right, .. } => {
                substitute(left, env);
                substitute(right, env);
            }
            Expr::AsCast { expr, .. } => substitute(expr, env),
            _ => {}
        }
    }
    let mut expression = expr.clone();
    substitute(&mut expression, env);
    let value = if matches!(expression.kind, Expr::Literal(_)) {
        expression
    } else {
        evaluate(&expression, None, env).ok()?
    };
    matches!(
        value.kind,
        Expr::Literal(Literal {
            value: LiteralKind::Int { .. } | LiteralKind::Char { .. }
        })
    )
    .then_some(value)
}

pub(in crate::typeck) fn evaluated_length(value: &TypedExpr) -> Option<i64> {
    let Expr::Literal(Literal {
        value: LiteralKind::Int { value, .. },
    }) = &value.kind
    else {
        return None;
    };
    let value = i64::try_from(*value).ok()?;
    (value >= 0).then_some(value)
}

pub(super) fn array_length_value(env: &super::TypeEnv, length: &TypeArrayLength) -> Option<u64> {
    match &length.kind {
        TypeArrayLengthKind::Literal { value } => (*value).try_into().ok(),
        TypeArrayLengthKind::Name { name } => {
            env.record_comptime_length_request(&name.name);
            let value = env.comptime_type_value(&name.name)?;
            evaluated_length(value).and_then(|value| value.try_into().ok())
        }
        TypeArrayLengthKind::Projection { projection } => {
            let crate::parser::ast::TypeKind::Projection {
                self_type,
                trait_ref,
                item,
            } = &projection.kind
            else {
                return None;
            };
            let mut violations = Vec::new();
            let target = super::type_from_annotation(self_type, None, env, &mut violations)?;
            let arguments = trait_ref
                .args
                .iter()
                .map(|argument| super::type_from_annotation(argument, None, env, &mut violations))
                .collect::<Option<Vec<_>>>()?;
            resolve_projected_length(
                env,
                length,
                trait_ref,
                item,
                &target,
                &arguments,
                &mut violations,
            )
        }
    }
}

pub(super) fn resolve_projected_length(
    env: &super::TypeEnv,
    length: &TypeArrayLength,
    trait_ref: &super::TraitRef,
    item: &super::Ident,
    target: &super::Type,
    arguments: &[super::Type],
    violations: &mut Vec<TypecheckViolation>,
) -> Option<u64> {
    let Some(scope) = env.comptime_trait_scope() else {
        violations.push(TypecheckViolation::record_field_error(
            length.span,
            "comptime.associated_requires_comptime",
            format!(
                "配列長 `{}` には `comptime let` で宣言した関連値が必要です。",
                length.raw
            ),
        ));
        return None;
    };
    let value = match scope.select(
        env,
        &trait_ref.name.name,
        &item.name,
        target,
        arguments,
        length.span,
    ) {
        Ok(value) => value,
        Err(error) => {
            violations.push(error);
            return None;
        }
    };
    let Some(value) = evaluated_length(value) else {
        violations.push(TypecheckViolation::record_field_error(
            length.span,
            "comptime.length_invalid",
            format!("配列長 `{}` には範囲内の非負整数が必要です。", length.raw),
        ));
        return None;
    };
    env.record_comptime_projection(&length.raw, value);
    Some(value as u64)
}

pub(super) fn resolve_array_length(
    env: &super::TypeEnv,
    length: &TypeArrayLength,
    violations: &mut Vec<TypecheckViolation>,
) -> Option<u64> {
    let value = array_length_value(env, length);
    if value.is_none() {
        let (code, message) = match &length.kind {
            TypeArrayLengthKind::Name { name } if env.comptime_type_value(&name.name).is_none() => {
                (
                    "comptime.length_unresolved",
                    format!(
                        "配列長に使う名前 `{}` のコンパイル時の値を解決できません。",
                        length.raw
                    ),
                )
            }
            _ => (
                "comptime.length_invalid",
                format!("配列長 `{}` には範囲内の非負整数が必要です。", length.raw),
            ),
        };
        violations.push(TypecheckViolation::record_field_error(
            length.span,
            code,
            message,
        ));
    }
    value
}

pub(super) fn materialize(
    module: &mut typed::TypedModule,
    env: &super::TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) {
    for root in module
        .functions
        .iter_mut()
        .map(|item| &mut item.body)
        .chain(module.tests.iter_mut().map(|item| &mut item.body))
        .chain(module.active_patterns.iter_mut().map(|item| &mut item.body))
        .chain(
            module
                .module_bindings
                .iter_mut()
                .map(|item| &mut item.value),
        )
    {
        materialize_expr(root, env, violations);
    }
}

pub(super) fn materialize_expr(
    expr: &mut TypedExpr,
    env: &super::TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) {
    let mut visit = |child: &mut TypedExpr| materialize_expr(child, env, violations);
    match &mut expr.kind {
        Expr::Block { comptime: true, .. } => match evaluate(expr, None, env) {
            Ok(value) => *expr = value,
            Err(error) => violations.push(error),
        },
        Expr::Block {
            statements,
            tail,
            defers,
            ..
        } => {
            for statement in statements {
                match &mut statement.kind {
                    Stmt::Let { value: expr, .. }
                    | Stmt::Var { value: expr, .. }
                    | Stmt::Expr { expr }
                    | Stmt::Defer { expr }
                    | Stmt::Expect { condition: expr }
                    | Stmt::Require { condition: expr } => visit(expr),
                    Stmt::Assign { target, value, .. } => {
                        visit(target);
                        visit(value);
                    }
                }
            }
            if let Some(tail) = tail {
                visit(tail);
            }
            defers.iter_mut().for_each(&mut visit);
        }
        Expr::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            visit(condition);
            visit(then_branch);
            visit(else_branch);
        }
        Expr::While {
            condition, body, ..
        }
        | Expr::For {
            iterator: condition,
            body,
            ..
        } => {
            visit(condition);
            visit(body);
        }
        Expr::Binary { left, right, .. }
        | Expr::Index {
            target: left,
            index: right,
        } => {
            visit(left);
            visit(right);
        }
        Expr::Call { callee, args, .. } => {
            visit(callee);
            args.iter_mut().for_each(&mut visit);
        }
        Expr::ArrayRepeat { value, .. } => visit(value),
        Expr::Tuple { elements }
        | Expr::Array { elements }
        | Expr::FormatCall { args: elements, .. }
        | Expr::LlvmIr {
            inputs: elements, ..
        } => elements.iter_mut().for_each(&mut visit),
        Expr::Record { fields, .. } => {
            for (_, value) in fields {
                visit(value);
            }
        }
        Expr::InterpolatedString { segments } => {
            for segment in segments {
                if let typed::TypedInterpolatedStringSegment::Expr { expr } = segment {
                    visit(expr);
                }
            }
        }
        Expr::Match { target, arms, .. } => {
            visit(target);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    visit(guard);
                }
                visit(&mut arm.body);
            }
        }
        Expr::Handle { target, handler } => {
            visit(target);
            for entry in &mut handler.entries {
                match entry {
                    typed::TypedHandlerEntry::Operation { body, .. }
                    | typed::TypedHandlerEntry::Return { body, .. } => visit(body),
                }
            }
        }
        Expr::Asm {
            outputs, inputs, ..
        } => {
            for output in outputs {
                visit(&mut output.target);
            }
            for input in inputs {
                visit(&mut input.expr);
            }
        }
        Expr::PerformCall { call } => visit(&mut call.argument),
        Expr::AsCast { expr, .. }
        | Expr::FunctionAddress { function: expr }
        | Expr::FieldAccess { target: expr, .. }
        | Expr::TupleAccess { target: expr, .. }
        | Expr::Rec { target: expr, .. }
        | Expr::EffectBlock { body: expr, .. }
        | Expr::TaskBody { body: expr, .. }
        | Expr::Unsafe { body: expr }
        | Expr::Lambda { body: expr, .. }
        | Expr::Loop { body: expr }
        | Expr::Return { value: Some(expr) }
        | Expr::LoopControl {
            value: Some(expr), ..
        }
        | Expr::Propagate { expr }
        | Expr::Yield { expr }
        | Expr::Spawn { expr }
        | Expr::Join { expr }
        | Expr::TaskOp { argument: Some(expr), .. }
        | Expr::Resume { value: expr } => visit(expr),
        Expr::Return { value: None }
        | Expr::LoopControl { .. }
        | Expr::Identifier { .. }
        | Expr::ExternAddress { .. }
        | Expr::TaskOp { argument: None, .. }
        | Expr::Literal(_)
        | Expr::Unknown => {}
    }
}

fn evaluate(
    expr: &TypedExpr,
    expected: Option<&super::Type>,
    env: &super::TypeEnv,
) -> Result<TypedExpr, TypecheckViolation> {
    validate(expr, &mut Vec::new(), 0)?;
    let module = typed::TypedModule {
        module_bindings: vec![typed::TypedModuleBinding {
            name: "comptime".into(),
            span: expr.span,
            mutable: false,
            ty: expr.ty.clone(),
            value: expr.clone(),
        }],
        ..Default::default()
    };
    let mut input = mir::MirModule::from_typed_module(&module);
    let entry = input.module_bindings.remove(0).function;
    input.functions.retain(|function| function.name == entry);
    let evaluation_error = |detail| {
        TypecheckViolation::record_field_error(expr.span, "comptime.evaluation_failed", detail)
    };
    let bytes = serde_json::to_vec(&input).map_err(|error| evaluation_error(error.to_string()))?;
    let evaluator = env.comptime_evaluator.ok_or_else(|| {
        evaluation_error("この解析ではコンパイル時評価を有効にしていません。".into())
    })?;
    let budget = cache::evaluation_budget();
    let slot = env
        .comptime_cache()
        .and_then(|cache| cache.entry(&bytes, &expr.ty, &budget));
    if let Some(value) = slot
        .as_ref()
        .and_then(|slot| slot.load(expr, expected, env))
    {
        return Ok(value);
    }
    let value = (evaluator.evaluate)(&bytes, &entry, &expr.ty, expr.span, budget)?;
    if let Some(slot) = slot {
        let _ = slot.publish(&value);
    }
    Ok(value)
}

fn validate<'a>(
    expr: &'a TypedExpr,
    locals: &mut Vec<&'a str>,
    loop_depth: usize,
) -> Result<(), TypecheckViolation> {
    let rejected = |code, message| {
        TypecheckViolation::record_field_error(expr.span, code, String::from(message))
    };
    match &expr.kind {
        Expr::Identifier { ident } if locals.contains(&ident.name.as_str()) => Ok(()),
        Expr::Identifier { ident } => Err(TypecheckViolation::record_field_error(
            expr.span,
            "comptime.runtime_dependency",
            format!(
                "名前 `{}` はコンパイル時ブロックの外で定義されています。",
                ident.name
            ),
        )),
        Expr::Literal(_) => Ok(()),
        Expr::LoopControl { value, .. } if loop_depth > 0 => value
            .as_deref()
            .map_or(Ok(()), |value| validate(value, locals, loop_depth)),
        Expr::Block {
            statements, tail, ..
        } => {
            let base = locals.len();
            for statement in statements {
                match &statement.kind {
                    Stmt::Let { pattern, value } | Stmt::Var { pattern, value } => {
                        validate(value, locals, loop_depth)?;
                        bind_pattern(pattern, locals)?;
                    }
                    Stmt::Expr { expr } => validate(expr, locals, loop_depth)?,
                    Stmt::Assign { target, value, .. } => {
                        validate(target, locals, loop_depth)?;
                        validate(value, locals, loop_depth)?;
                    }
                    Stmt::Defer { expr } => validate(expr, locals, loop_depth)?,
                    Stmt::Expect { .. } | Stmt::Require { .. } => {
                        return Err(rejected(
                            "comptime.operation_unsupported",
                            "テストの検査文はコンパイル時計算に使えません。",
                        ));
                    }
                }
            }
            if let Some(tail) = tail {
                validate(tail, locals, loop_depth)?;
            }
            locals.truncate(base);
            Ok(())
        }
        Expr::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            validate(condition, locals, loop_depth)?;
            validate(then_branch, locals, loop_depth)?;
            validate(else_branch, locals, loop_depth)
        }
        Expr::While {
            pattern,
            condition,
            body,
        } => {
            validate(condition, locals, loop_depth)?;
            let base = locals.len();
            if let Some(pattern) = pattern {
                bind_pattern(pattern, locals)?;
            }
            validate(body, locals, loop_depth + 1)?;
            locals.truncate(base);
            Ok(())
        }
        Expr::Loop { body } => validate(body, locals, loop_depth + 1),
        Expr::For {
            pattern,
            iterator,
            body,
            ..
        } => {
            validate(iterator, locals, loop_depth)?;
            let base = locals.len();
            bind_pattern(pattern, locals)?;
            validate(body, locals, loop_depth + 1)?;
            locals.truncate(base);
            Ok(())
        }
        Expr::Match { target, arms, .. } => {
            validate(target, locals, loop_depth)?;
            let base = locals.len();
            for arm in arms {
                bind_pattern(&arm.pattern, locals)?;
                if let Some(alias) = &arm.alias {
                    locals.push(alias);
                }
                if let Some(guard) = &arm.guard {
                    validate(guard, locals, loop_depth)?;
                }
                validate(&arm.body, locals, loop_depth)?;
                locals.truncate(base);
            }
            Ok(())
        }
        Expr::Binary { left, right, .. }
        | Expr::Index {
            target: left,
            index: right,
        } => {
            validate(left, locals, loop_depth)?;
            validate(right, locals, loop_depth)
        }
        Expr::AsCast { expr, .. }
        | Expr::FieldAccess { target: expr, .. }
        | Expr::ArrayRepeat { value: expr, .. }
        | Expr::TupleAccess { target: expr, .. } => validate(expr, locals, loop_depth),
        Expr::Array { elements } | Expr::Tuple { elements } => elements
            .iter()
            .try_for_each(|element| validate(element, locals, loop_depth)),
        Expr::Record { fields, .. } => fields
            .iter()
            .try_for_each(|(_, field)| validate(field, locals, loop_depth)),
        Expr::Call {
            callee,
            args,
            extern_binding,
            ..
        } if extern_binding.is_none() && allowed_call(expr.std_api_id, callee) => args
            .iter()
            .try_for_each(|arg| validate(arg, locals, loop_depth)),
        Expr::Return { .. } | Expr::Propagate { .. } | Expr::LoopControl { .. } => Err(rejected(
            "comptime.control_escape",
            "コンパイル時ブロックから外側の関数へ脱出できません。",
        )),
        _ => Err(rejected(
            "comptime.operation_unsupported",
            "この操作はコンパイル時評価で利用できません。",
        )),
    }
}

fn allowed_call(id: Option<StdApiId>, callee: &TypedExpr) -> bool {
    let id = id.or(callee.std_api_id);
    [
        BUFFER_NEW,
        BUFFER_WITH_CAPACITY,
        BUFFER_GET,
        BUFFER_SET,
        BUFFER_SWAP,
        BUFFER_LEN,
        BUFFER_PUSH,
        BUFFER_POP,
        BUFFER_RESERVE,
        BUFFER_SHRINK_TO_FIT,
        BUFFER_FREEZE,
        BUFFER_VIEW,
        READ_VIEW_GET,
        READ_VIEW_LEN,
        SLOT_NEW,
        SLOT_GET,
        SLOT_SET,
        SLOT_FREEZE,
        "std.text.utf8.encode",
        "std.text.bytes.from_list",
    ]
    .iter()
    .any(|path| id == Some(StdApiId::from_canonical_path(path)))
        || id.is_none()
            && matches!(&callee.kind, Expr::Identifier { ident } if ident.name == "panic")
}

fn bind_pattern<'a>(
    pattern: &'a typed::TypedPattern,
    locals: &mut Vec<&'a str>,
) -> Result<(), TypecheckViolation> {
    use typed::TypedPatternKind::*;
    match &pattern.kind {
        Var { name } => locals.push(name),
        Binding { name, pattern, .. } => {
            locals.push(name);
            bind_pattern(pattern, locals)?;
        }
        Tuple { elements } | Constructor { args: elements, .. } => {
            for element in elements {
                bind_pattern(element, locals)?;
            }
        }
        Record { fields, .. } => {
            for field in fields {
                if let Some(value) = &field.value {
                    bind_pattern(value, locals)?;
                } else {
                    locals.push(&field.key);
                }
            }
        }
        Or { variants } => {
            for pattern in variants {
                bind_pattern(pattern, locals)?;
            }
        }
        Slice { elements } => {
            for element in elements {
                match element {
                    typed::TypedSlicePatternItem::Element(pattern) => {
                        bind_pattern(pattern, locals)?
                    }
                    typed::TypedSlicePatternItem::Rest { ident } => locals.extend(ident.as_deref()),
                }
            }
        }
        Regex { .. } | ActivePattern { .. } => {
            return Err(TypecheckViolation::record_field_error(
                pattern.span,
                "comptime.operation_unsupported",
                "コンパイル時評価で利用できないパターンです。".into(),
            ));
        }
        Wildcard | Literal(_) | Range { .. } => {}
    }
    Ok(())
}

use reml_contracts::trait_environment::PackageComptimeValue as PackageValue;

fn embed(value: PackageValue, ty: &str, span: Span) -> Option<TypedExpr> {
    let literal = |value| Expr::Literal(Literal { value });
    let integer = |value: i128| {
        literal(LiteralKind::Int {
            value,
            raw: value.to_string(),
            base: IntBase::Base10,
        })
    };
    let kind = match value {
        PackageValue::Unit => literal(LiteralKind::Unit),
        PackageValue::Integer(value) => integer(value.parse().ok()?),
        PackageValue::Float(bytes) => literal(LiteralKind::Float {
            raw: f64::from_be_bytes(bytes).to_string(),
        }),
        PackageValue::Bool(value) => literal(LiteralKind::Bool { value }),
        PackageValue::Char(value) => literal(LiteralKind::Char {
            value: value.to_string(),
        }),
        PackageValue::Str(value) => literal(LiteralKind::String {
            value,
            string_kind: StringKind::Normal,
        }),
        PackageValue::Bytes(value) if ty == "Bytes" => literal(LiteralKind::Bytes { value }),
        PackageValue::Array(values) => {
            let element = ty
                .strip_prefix("List<")
                .and_then(|rest| rest.strip_suffix('>'))
                .or_else(|| {
                    ty.strip_prefix('[')
                        .and_then(|rest| rest.strip_suffix(']'))
                        .map(|array| {
                            array
                                .rsplit_once(';')
                                .map_or(array, |(element, _)| element)
                                .trim()
                        })
                })?;
            Expr::Array {
                elements: values
                    .into_iter()
                    .map(|value| embed(value, element, span))
                    .collect::<Option<_>>()?,
            }
        }
        PackageValue::Tuple(values) => {
            let types = split_top_level_type_list(ty.strip_prefix("Tuple<")?.strip_suffix('>')?);
            if types.len() != values.len() {
                return None;
            }
            Expr::Tuple {
                elements: values
                    .into_iter()
                    .zip(types)
                    .map(|(value, ty)| embed(value, &ty, span))
                    .collect::<Option<_>>()?,
            }
        }
        PackageValue::Record(mut values) => {
            let fields = split_top_level_type_list(ty.strip_prefix('{')?.strip_suffix('}')?);
            if fields.len() != values.len() {
                return None;
            }
            let fields = fields
                .into_iter()
                .map(|field| {
                    let (name, ty) = field.split_once(':')?;
                    let name = name.trim();
                    Some((
                        name.to_owned(),
                        embed(values.remove(name)?, ty.trim(), span)?,
                    ))
                })
                .collect::<Option<_>>()?;
            Expr::Record {
                fields,
                type_name: None,
            }
        }
        _ => return None,
    };
    Some(TypedExpr {
        span,
        kind,
        ty: ty.to_owned(),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        dict_ref_ids: Vec::new(),
    })
}
