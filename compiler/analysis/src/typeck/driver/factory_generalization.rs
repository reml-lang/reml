//! 関数を生成する呼び出しを、効果と戻り値の捕捉から一般化できるか検査する。

use super::{
    apply_substitution_fully, is_memory_layout_query, is_non_expansive_literal,
    resolve_immutable_local, span_within, typed, walk_typed_expr, FactoryLayoutDraft, HashMap,
    HashSet, Scheme, Span, Substitution, Type, TypeEnv, TypecheckReport, TypedExprDraft,
    TypedExprKindDraft,
};
use reml_mir::rewrite_type_identifiers;
use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;

/// 呼び出し側で評価する引数も、効果や共有状態を生成しない値であることを確かめる。
pub(super) fn allows(value: &TypedExprDraft, env: &TypeEnv) -> bool {
    let TypedExprKindDraft::Call {
        args,
        resolved_function: Some(definition),
        ..
    } = &value.kind
    else {
        return false;
    };
    env.can_generalize_result(definition) && args.iter().all(is_value_operand)
}

pub(super) fn generalize_layouts(
    value: &mut TypedExprDraft,
    scheme: &mut Scheme,
    substitution: &Substitution,
) {
    match &value.factory_layout {
        Some(FactoryLayoutDraft::Candidate(arguments)) => {
            let mut slots = Vec::new();
            let types = arguments
                .iter()
                .enumerate()
                .map(|(index, argument)| {
                    let ty = apply_substitution_fully(substitution, argument);
                    if matches!(&ty, Type::Var(variable) if scheme.quantifiers.contains(variable)) {
                        slots.push(index);
                        Some(ty)
                    } else {
                        None
                    }
                })
                .collect();
            if !slots.is_empty() {
                scheme.factory_layout_types = types;
                value.factory_layout = Some(FactoryLayoutDraft::Deferred(slots));
            }
        }
        Some(FactoryLayoutDraft::Instantiation(types)) => {
            let resolved = types
                .iter()
                .map(|ty| {
                    ty.as_ref()
                        .map(|ty| apply_substitution_fully(substitution, ty))
                })
                .collect::<Vec<_>>();
            if resolved.iter().flatten().any(|ty| {
                ty.free_type_variables()
                    .iter()
                    .any(|variable| scheme.quantifiers.contains(variable))
            }) {
                scheme.factory_layout_types = resolved;
                value.factory_layout = None;
            }
        }
        _ => {}
    }
}

fn is_value_operand(expr: &TypedExprDraft) -> bool {
    match &expr.kind {
        TypedExprKindDraft::Literal(literal) => is_non_expansive_literal(literal),
        TypedExprKindDraft::Identifier { ident } => !is_memory_layout_query(&ident.name),
        TypedExprKindDraft::Lambda { .. } => true,
        TypedExprKindDraft::Record { fields, .. } => {
            fields.iter().all(|(_, value)| is_value_operand(value))
        }
        TypedExprKindDraft::Tuple { elements } | TypedExprKindDraft::Array { elements } => {
            elements.iter().all(is_value_operand)
        }
        TypedExprKindDraft::ArrayRepeat { value, .. } => is_value_operand(value),
        _ => false,
    }
}

pub(super) fn collect(
    report: &TypecheckReport,
    env: &TypeEnv,
    sources: &HashMap<String, HashMap<Span, Span>>,
) -> Vec<SemanticDefinitionIdentity> {
    report
        .typed_module
        .functions
        .iter()
        .filter_map(|function| {
            let scheme = function
                .scheme_id
                .and_then(|id| report.typed_module.schemes.get(id))?;
            if function.is_async
                || function.is_unsafe
                || function.varargs
                || function.unresolved_effects
                || !function.effects.is_empty()
                || !scheme.constraints.is_empty()
                || !scheme.trait_obligations.is_empty()
                || !mentions_quantifier(&function.return_type, &scheme.quantifiers)
                || report.violations.iter().any(|violation| {
                    !violation.is_warning()
                        && (violation.function.as_deref() == Some(function.name.as_str())
                            || violation
                                .span
                                .is_some_and(|span| span_within(span, function.span)))
                })
            {
                return None;
            }
            let mut body_expressions = HashMap::new();
            walk_typed_expr(&function.body, false, |expr| {
                body_expressions.entry(expr.span).or_insert(expr);
                true
            });
            let returns = Returns {
                env,
                local_references: report.local_references.get(&function.name),
                sources: sources.get(&function.name),
                expressions: body_expressions,
            };
            if !returns.proven(&function.body)
                || !walk_typed_expr(&function.body, false, |expr| match &expr.kind {
                    typed::TypedExprKind::Return { value: Some(value) } => returns.proven(value),
                    // 生成時に型変数の具体的な表現を使う呼び出しは、利用時まで型を遅らせられない。
                    typed::TypedExprKind::Call {
                        callee, qualified, ..
                    } => {
                        !mentions_quantifier(&callee.ty, &scheme.quantifiers)
                            && qualified
                                .as_ref()
                                .and_then(|call| call.owner.as_deref())
                                .is_none_or(|owner| {
                                    !mentions_quantifier(owner, &scheme.quantifiers)
                                })
                    }
                    typed::TypedExprKind::Identifier { ident } => {
                        !is_memory_layout_query(&ident.name)
                    }
                    typed::TypedExprKind::Unknown | typed::TypedExprKind::Unsafe { .. } => false,
                    _ => true,
                })
            {
                return None;
            }
            Some(function.definition.clone())
        })
        .collect()
}

struct Returns<'a> {
    env: &'a TypeEnv,
    local_references: Option<&'a HashSet<Span>>,
    sources: Option<&'a HashMap<Span, Span>>,
    expressions: HashMap<Span, &'a typed::TypedExpr>,
}

impl Returns<'_> {
    fn proven(&self, expr: &typed::TypedExpr) -> bool {
        let expr = resolve_immutable_local(expr, self.sources, &self.expressions);
        match &expr.kind {
            typed::TypedExprKind::Lambda { body, captures, .. } => {
                captures
                    .iter()
                    .all(|capture| !capture.mutable && !has_open_type(&capture.ty))
                    && walk_typed_expr(body, true, |expr| match &expr.kind {
                        typed::TypedExprKind::Identifier { ident } => {
                            self.local_references
                                .is_some_and(|local| local.contains(&expr.span))
                                || self
                                    .env
                                    .lookup(&ident.name)
                                    .is_none_or(|binding| !binding.module_value)
                        }
                        typed::TypedExprKind::Unknown | typed::TypedExprKind::Unsafe { .. } => {
                            false
                        }
                        _ => true,
                    })
            }
            typed::TypedExprKind::Block {
                tail: Some(tail), ..
            } => self.proven(tail),
            typed::TypedExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => self.proven(then_branch) && self.proven(else_branch),
            typed::TypedExprKind::Match { arms, .. } => {
                !arms.is_empty() && arms.iter().all(|arm| self.proven(&arm.body))
            }
            typed::TypedExprKind::Return { value: Some(value) } => self.proven(value),
            _ => expr.ty == "Never",
        }
    }
}

fn mentions_quantifier(label: &str, quantifiers: &[String]) -> bool {
    has_type_identifier(label, |name| {
        quantifiers.iter().any(|quantifier| quantifier == name)
    })
}

fn has_open_type(label: &str) -> bool {
    has_type_identifier(label, |name| name.starts_with("'") || name == "Unknown")
}

fn has_type_identifier(label: &str, mut matches: impl FnMut(&str) -> bool) -> bool {
    let mut found = false;
    rewrite_type_identifiers(label, |name| {
        found |= matches(name);
        None
    });
    found
}
