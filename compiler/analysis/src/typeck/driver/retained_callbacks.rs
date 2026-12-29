//! 登録先が保持するコールバックについて、登録時に効果を検査する。

use super::{
    observable_assignment_span, resolve_immutable_local, resolve_literal_projection,
    visit_typed_expr, walk_typed_expr, FunctionEffectFacts, HashMap, HashSet, Span, StdApiId,
    TypecheckViolation,
};
use crate::semantics::typed::{TypedExpr, TypedExprKind, TypedModule};
use reml_contracts::stdlib::v3::{
    OFFICIAL_TEXT_REGISTER_PURE_FILTER, PARALLEL_GENERATE, PARALLEL_REDUCE_CHUNKS,
    PARALLEL_REDUCE_RANGE,
};
use std::borrow::Cow;

const REGISTER_PURE: StdApiId = StdApiId::from_canonical_path(OFFICIAL_TEXT_REGISTER_PURE_FILTER);
const WATCH: StdApiId = StdApiId::from_canonical_path("std.io.watch");
const GENERATE: StdApiId = StdApiId::from_canonical_path(PARALLEL_GENERATE);
const REDUCE_CHUNKS: StdApiId = StdApiId::from_canonical_path(PARALLEL_REDUCE_CHUNKS);
const REDUCE_RANGE: StdApiId = StdApiId::from_canonical_path(PARALLEL_REDUCE_RANGE);
const WATCH_WITH_LIMITS: StdApiId = StdApiId::from_canonical_path("std.io.watch_with_limits");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Requirement {
    PureFilter,
    Watcher,
    Parallel,
    /// C に預けた関数。C から呼ばれるときには、利用者の効果を受け取るハンドラがない。
    Held,
}

impl Requirement {
    pub(super) fn allows(self, effect: &str) -> bool {
        match self {
            Self::PureFilter => false,
            Self::Watcher => matches!(effect, "io" | "io.blocking" | "write"),
            Self::Parallel => matches!(effect, "mem" | "read" | "panic"),
            Self::Held => true,
        }
    }
}

fn required_callbacks(id: StdApiId) -> &'static [(Requirement, usize)] {
    match id {
        REGISTER_PURE => &[(Requirement::PureFilter, 2)],
        WATCH => &[(Requirement::Watcher, 1)],
        WATCH_WITH_LIMITS => &[(Requirement::Watcher, 2)],
        GENERATE => &[(Requirement::Parallel, 1)],
        super::c_structs::HOLD => &[(Requirement::Held, 0)],
        REDUCE_CHUNKS | REDUCE_RANGE => &[(Requirement::Parallel, 3), (Requirement::Parallel, 4)],
        _ => &[],
    }
}

fn parallel_surface(id: StdApiId) -> bool {
    matches!(id, GENERATE | REDUCE_CHUNKS | REDUCE_RANGE)
}

fn parallel_capture(capture: &crate::semantics::typed::TypedLambdaCapture) -> bool {
    !capture.mutable
        && (capture.parallel_int_list || matches!(
            capture.ty.as_str(),
            "Float" | "float" | "Bool" | "bool" | "Char" | "char"
        ) || reml_analysis_model::fixed_integer_semantics::FixedIntegerType::from_type_token(
            &capture.ty,
        )
        .is_some())
}

pub(super) fn check(
    module: &TypedModule,
    references: &HashMap<String, HashSet<Span>>,
    sources: &HashMap<String, HashMap<Span, Span>>,
    allowed_name: impl Fn(&str, Requirement) -> bool,
    runs_without_handler: impl Fn(&str) -> bool,
    returned_is_allowed: impl Fn(&TypedExpr, Requirement) -> bool,
    lambda_facts: impl Fn(
        &TypedExpr,
        &str,
        Option<&HashSet<Span>>,
        Option<&HashMap<Span, Span>>,
        &HashMap<Span, &TypedExpr>,
    ) -> FunctionEffectFacts,
) -> Vec<TypecheckViolation> {
    let mut violations = Vec::new();
    let roots = module
        .functions
        .iter()
        .map(|item| {
            (
                item.name.as_str(),
                Cow::Borrowed(item.name.as_str()),
                &item.body,
            )
        })
        .chain(module.module_bindings.iter().map(|item| {
            (
                item.name.as_str(),
                Cow::Owned(format!("__reml_module_binding__{}", item.name)),
                &item.value,
            )
        }))
        .chain(module.active_patterns.iter().map(|item| {
            (
                item.name.as_str(),
                Cow::Owned(reml_mir::active_pattern_symbol(&item.name)),
                &item.body,
            )
        }))
        .chain(module.tests.iter().map(|item| {
            (
                item.identifier.as_str(),
                Cow::Owned(format!("test:{}", item.identifier)),
                &item.body,
            )
        }));

    for (owner, scope, body) in roots {
        if walk_typed_expr(body, true, |expr| {
            expr.std_api_id
                .is_none_or(|id| required_callbacks(id).is_empty())
        }) {
            continue;
        }
        let refs = references.get(scope.as_ref());
        let sources = sources.get(scope.as_ref());
        let mut expressions = HashMap::new();
        let mut direct_parallel_calls = HashSet::new();
        visit_typed_expr(body, &mut |node| {
            expressions.entry(node.span).or_insert(node);
            if let TypedExprKind::Call { callee, .. } = &node.kind {
                if callee.std_api_id.is_some_and(parallel_surface) {
                    direct_parallel_calls.insert(callee.span);
                }
            }
        });
        let callable_is_allowed = |argument: &TypedExpr, requirement: Requirement| {
            // 預ける値が関数でなければ、効果は起きない。
            if requirement == Requirement::Held
                && super::callable_type_parts(&argument.ty).is_none()
            {
                return true;
            }
            let mut pending = vec![argument];
            while let Some(value) = pending.pop() {
                let value = resolve_literal_projection(
                    resolve_immutable_local(value, sources, &expressions),
                    sources,
                    &expressions,
                );
                match &value.kind {
                    TypedExprKind::Identifier { ident }
                        if !refs.is_some_and(|refs| refs.contains(&value.span))
                            && allowed_name(&ident.name, requirement) => {}
                    TypedExprKind::Lambda { body, captures, .. } => {
                        if requirement == Requirement::Parallel
                            && captures.iter().any(|capture| !parallel_capture(capture))
                        {
                            return false;
                        }
                        let facts = lambda_facts(body, owner, refs, sources, &expressions);
                        if requirement == Requirement::Held {
                            if facts
                                .direct
                                .keys()
                                .all(|effect| runs_without_handler(effect))
                                && facts
                                    .local_callees
                                    .keys()
                                    .all(|name| allowed_name(name, requirement))
                            {
                                continue;
                            }
                            return false;
                        }
                        if (requirement == Requirement::Parallel && facts.parallel_state_unproved)
                            || (!requirement.allows("write")
                                && observable_assignment_span(body).is_some())
                            || facts
                                .direct
                                .keys()
                                .any(|effect| !requirement.allows(effect))
                            || !facts.unknown_call_spans.is_empty()
                            || !facts.future_polls.is_empty()
                            || !facts.imported_future_calls.is_empty()
                            || facts
                                .local_callees
                                .keys()
                                .any(|name| !allowed_name(name, requirement))
                        {
                            return false;
                        }
                    }
                    TypedExprKind::Block {
                        tail: Some(tail), ..
                    } => pending.push(tail),
                    TypedExprKind::IfElse {
                        then_branch,
                        else_branch,
                        ..
                    } => {
                        pending.push(then_branch);
                        pending.push(else_branch);
                    }
                    TypedExprKind::Match { arms, .. } if !arms.is_empty() => {
                        pending.extend(arms.iter().map(|arm| &arm.body));
                    }
                    // 引数など、変数を通して効果が分からなくなった関数は預けられる。
                    TypedExprKind::Identifier { .. }
                        if requirement == Requirement::Held
                            && refs.is_some_and(|refs| refs.contains(&value.span)) => {}
                    TypedExprKind::Identifier { .. } => return false,
                    TypedExprKind::Call { .. }
                        if requirement != Requirement::Parallel
                            && returned_is_allowed(value, requirement) => {}
                    TypedExprKind::Call { .. } => return false,
                    _ if requirement == Requirement::Held => {}
                    _ => return false,
                }
            }
            true
        };

        visit_typed_expr(body, &mut |node| {
            let TypedExprKind::Call { callee, args, .. } = &node.kind else {
                if node.std_api_id.is_some_and(parallel_surface)
                    && !direct_parallel_calls.contains(&node.span)
                {
                    violations.push(TypecheckViolation::safety_contract_violation(
                        node.span,
                        owner,
                        "parallel_callback",
                        "並列処理 API は直接呼び出してください。",
                    ));
                }
                return;
            };
            let resolved = resolve_immutable_local(callee, sources, &expressions);
            let Some(id) = node
                .std_api_id
                .or(callee.std_api_id)
                .or(resolved.std_api_id)
            else {
                return;
            };
            for &(requirement, index) in required_callbacks(id) {
                let argument = args.get(index);
                if argument.is_some_and(|argument| callable_is_allowed(argument, requirement)) {
                    continue;
                }
                let (contract, message, detail) = match requirement {
                    Requirement::PureFilter => (
                        "pure",
                        "テンプレートフィルターの純粋性を確認できません",
                        "register_pure には効果が空と確認できる関数値が必要です。",
                    ),
                    Requirement::Watcher => (
                        "watch_callback",
                        "ファイル監視のコールバックの効果を確認できません",
                        "監視のコールバックの効果は io、io.blocking、mut の範囲である必要があります。",
                    ),
                    Requirement::Held => {
                        violations.push(TypecheckViolation::ffi_call_boundary(
                            argument.map_or(node.span, |arg| arg.span),
                            "hold",
                            "ffi.contract.held_function_effect",
                            "利用者が定義した効果を起こす関数は C に預けられません。C から呼ばれるときには、効果を受け取るハンドラがないためです。関数の中で効果を処理してください",
                        ));
                        continue;
                    }
                    Requirement::Parallel => (
                        "parallel_callback",
                        "並列処理のコールバックをワーカーで実行できると確認できません",
                        "read、mem、panic の範囲で動作し、不変なスカラー値または List<int> を捕捉してください。可変のモジュール束縛は参照できません。",
                    ),
                };
                let span = argument.map_or(node.span, |arg| arg.span);
                let mut violation =
                    TypecheckViolation::safety_contract_violation(span, owner, contract, detail);
                violation.message = message.into();
                violations.push(violation);
            }
        });
    }
    violations
}
