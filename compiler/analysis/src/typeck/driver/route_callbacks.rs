//! HTTP routeに渡す関数値の潜在効果を追跡する。

use super::{
    push_typed_expr_children, resolve_immutable_local, typed, visit_typed_expr, walk_typed_expr,
    BTreeSet, FunctionEffectFacts, HashMap, HashSet, Span, StdApiId, TypecheckViolation,
};
use typed::{TypedExpr, TypedExprKind, TypedFunction};

const ROUTE: &str = "profile.service.http.route";
const GET: &str = "profile.service.http.get";
const POST: &str = "profile.service.http.post";

fn registration(id: Option<StdApiId>) -> Option<&'static str> {
    const REGISTRATIONS: [(StdApiId, &str); 3] = [
        (StdApiId::from_canonical_path(ROUTE), ROUTE),
        (StdApiId::from_canonical_path(GET), GET),
        (StdApiId::from_canonical_path(POST), POST),
    ];
    let id = id?;
    REGISTRATIONS
        .into_iter()
        .find_map(|(api_id, path)| (id == api_id).then_some(path))
}

fn handler_slot(path: &str) -> Option<usize> {
    match path {
        ROUTE => Some(3),
        GET | POST => Some(1),
        _ => None,
    }
}

#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct CallableEffects {
    effects: BTreeSet<String>,
    parameters: BTreeSet<usize>,
    targets: BTreeSet<String>,
    target_parameters: BTreeSet<usize>,
}

impl CallableEffects {
    fn extend(&mut self, other: Self) -> bool {
        let previous = (
            self.effects.len(),
            self.parameters.len(),
            self.targets.len(),
            self.target_parameters.len(),
        );
        self.effects.extend(other.effects);
        self.parameters.extend(other.parameters);
        self.targets.extend(other.targets);
        self.target_parameters.extend(other.target_parameters);
        previous
            != (
                self.effects.len(),
                self.parameters.len(),
                self.targets.len(),
                self.target_parameters.len(),
            )
    }

    fn extend_invocation(&mut self, other: Self) {
        self.effects.extend(other.effects);
        self.parameters.extend(other.parameters);
    }

    fn resolve_parameters(&mut self, arguments: &[Self]) {
        for value in std::mem::take(&mut self.parameters)
            .into_iter()
            .filter_map(|slot| arguments.get(slot))
        {
            self.effects.extend(value.effects.iter().cloned());
        }
        for value in std::mem::take(&mut self.target_parameters)
            .into_iter()
            .filter_map(|slot| arguments.get(slot))
        {
            self.targets.extend(value.targets.iter().cloned());
        }
    }
}

struct Scope<'a> {
    function: &'a TypedFunction,
    local_references: Option<&'a HashSet<Span>>,
    sources: Option<&'a HashMap<Span, Span>>,
    expressions: HashMap<Span, &'a TypedExpr>,
}

impl<'a> Scope<'a> {
    fn resolve(&self, expr: &'a TypedExpr) -> &'a TypedExpr {
        resolve_immutable_local(expr, self.sources, &self.expressions)
    }

    fn is_local(&self, expr: &TypedExpr) -> bool {
        self.local_references
            .is_some_and(|references| references.contains(&expr.span))
    }

    fn parameter(&self, expr: &TypedExpr) -> Option<usize> {
        let source = self.sources?.get(&expr.span)?;
        self.function
            .params
            .iter()
            .position(|param| param.span == *source)
    }

    fn field(&self, expr: &'a TypedExpr, label: &str) -> Option<&'a TypedExpr> {
        match &self.resolve(expr).kind {
            TypedExprKind::Record { fields, .. } => fields
                .iter()
                .find_map(|(name, value)| (name == label).then_some(value)),
            TypedExprKind::FieldAccess { target, field } => {
                self.field(self.field(target, &field.name)?, label)
            }
            TypedExprKind::Block {
                tail: Some(tail), ..
            } => self.field(tail, label),
            _ => None,
        }
    }
}

struct Analysis<'a, Rows, Facts> {
    rows: Rows,
    facts: Facts,
    definitions: HashMap<&'a str, &'a str>,
    invoked: HashMap<&'a str, CallableEffects>,
    returned: HashMap<&'a str, CallableEffects>,
}

impl<'a, 'rows, Rows, Facts> Analysis<'a, Rows, Facts>
where
    Rows: Fn(&str) -> Option<&'rows BTreeSet<String>>,
    Facts: Fn(&TypedExpr, &str, Option<&HashSet<Span>>) -> FunctionEffectFacts,
{
    fn definition(
        &self,
        scope: &Scope<'a>,
        callee: &'a TypedExpr,
        resolved: Option<&'a reml_analysis_model::semantic_query::SemanticDefinitionIdentity>,
    ) -> Option<&'a str> {
        if let Some(resolved) = resolved {
            return Some(&resolved.def_id);
        }
        let value = scope.resolve(callee);
        match &value.kind {
            TypedExprKind::Identifier { ident } if !scope.is_local(value) => {
                self.definitions.get(ident.name.as_str()).copied()
            }
            _ => None,
        }
    }

    fn apply(
        &self,
        summary: &CallableEffects,
        scope: &Scope<'a>,
        args: &'a [TypedExpr],
        active_lambdas: &mut HashSet<Span>,
    ) -> CallableEffects {
        let mut result = CallableEffects {
            effects: summary.effects.clone(),
            targets: summary.targets.clone(),
            ..CallableEffects::default()
        };
        for argument in summary.parameters.iter().filter_map(|slot| args.get(*slot)) {
            result.extend_invocation(self.callable(scope, argument, active_lambdas));
        }
        for argument in summary
            .target_parameters
            .iter()
            .filter_map(|slot| args.get(*slot))
        {
            let value = self.callable(scope, argument, active_lambdas);
            result.targets.extend(value.targets);
            result.target_parameters.extend(value.target_parameters);
        }
        result
    }

    fn invoked_effects(
        &self,
        scope: &Scope<'a>,
        body: &'a TypedExpr,
        active_lambdas: &mut HashSet<Span>,
    ) -> CallableEffects {
        let facts = (self.facts)(body, &scope.function.name, scope.local_references);
        let mut result = CallableEffects {
            effects: facts.direct.into_keys().collect(),
            ..CallableEffects::default()
        };
        result.effects.extend(
            facts
                .local_callees
                .keys()
                .filter(|name| !self.definitions.contains_key(name.as_str()))
                .filter_map(|name| (self.rows)(name))
                .flatten()
                .cloned(),
        );
        walk_typed_expr(body, false, |node| {
            if let TypedExprKind::Call {
                callee,
                args,
                resolved_function,
                ..
            } = &node.kind
            {
                let definition = self.definition(scope, callee, resolved_function.as_deref());
                if let Some(summary) = definition.and_then(|name| self.invoked.get(name)) {
                    result.extend(self.apply(summary, scope, args, active_lambdas));
                } else if scope.is_local(callee)
                    || !matches!(callee.kind, TypedExprKind::Identifier { .. })
                {
                    result.extend_invocation(self.callable(scope, callee, active_lambdas));
                }
            }
            true
        });
        result
    }

    fn callable(
        &self,
        scope: &Scope<'a>,
        expr: &'a TypedExpr,
        active_lambdas: &mut HashSet<Span>,
    ) -> CallableEffects {
        let expr = scope.resolve(expr);
        let mut result = CallableEffects::default();
        if !matches!(expr.kind, TypedExprKind::Call { .. }) {
            if let Some(path) = registration(expr.std_api_id) {
                result.targets.insert(path.into());
            }
        }
        match &expr.kind {
            TypedExprKind::Identifier { ident } => {
                if let Some(parameter) = scope.parameter(expr) {
                    result.parameters.insert(parameter);
                    result.target_parameters.insert(parameter);
                } else if !scope.is_local(expr) {
                    let effects =
                        if let Some(definition) = self.definitions.get(ident.name.as_str()) {
                            result.targets.insert((*definition).into());
                            self.invoked.get(definition).map(|summary| &summary.effects)
                        } else {
                            (self.rows)(&ident.name)
                        };
                    result
                        .effects
                        .extend(effects.into_iter().flatten().cloned());
                }
            }
            TypedExprKind::Lambda { body, .. } if active_lambdas.insert(expr.span) => {
                result = self.invoked_effects(scope, body, active_lambdas);
                active_lambdas.remove(&expr.span);
            }
            TypedExprKind::Block {
                tail: Some(tail), ..
            }
            | TypedExprKind::Return { value: Some(tail) } => {
                return self.callable(scope, tail, active_lambdas);
            }
            TypedExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => {
                result.extend(self.callable(scope, then_branch, active_lambdas));
                result.extend(self.callable(scope, else_branch, active_lambdas));
            }
            TypedExprKind::Match { arms, .. } => {
                for arm in arms {
                    result.extend(self.callable(scope, &arm.body, active_lambdas));
                }
            }
            TypedExprKind::FieldAccess { target, field } => {
                if let Some(value) = scope.field(target, &field.name) {
                    return self.callable(scope, value, active_lambdas);
                }
            }
            TypedExprKind::TupleAccess { target, index } => {
                if let TypedExprKind::Tuple { elements } = &scope.resolve(target).kind {
                    if let Some(value) = elements.get(*index as usize) {
                        return self.callable(scope, value, active_lambdas);
                    }
                }
            }
            TypedExprKind::Call {
                callee,
                args,
                resolved_function,
                ..
            } => {
                let definition = self.definition(scope, callee, resolved_function.as_deref());
                if let Some(summary) = definition.and_then(|name| self.returned.get(name)) {
                    return self.apply(summary, scope, args, active_lambdas);
                }
            }
            _ => {}
        }
        result
    }

    fn returned_effects(&self, scope: &Scope<'a>) -> CallableEffects {
        let body = &scope.function.body;
        let mut active_lambdas = HashSet::new();
        let mut effects = self.callable(scope, body, &mut active_lambdas);
        let mut pending = vec![body];
        while let Some(expr) = pending.pop() {
            match &expr.kind {
                TypedExprKind::Return { value: Some(value) } => {
                    effects.extend(self.callable(scope, value, &mut active_lambdas));
                }
                TypedExprKind::Call { callee, args, .. } => {
                    pending.push(callee);
                    pending.extend(args);
                }
                _ => push_typed_expr_children(expr, false, &mut pending),
            }
        }
        effects
    }
}

fn indirect_route_checks<'a, 'rows>(
    analysis: &Analysis<
        'a,
        impl Fn(&str) -> Option<&'rows BTreeSet<String>>,
        impl Fn(&TypedExpr, &str, Option<&HashSet<Span>>) -> FunctionEffectFacts,
    >,
    scopes: &[Scope<'a>],
    known_requirements: &HashMap<&str, BTreeSet<usize>>,
) -> Vec<TypecheckViolation> {
    let definitions = scopes
        .iter()
        .enumerate()
        .map(|(index, scope)| (scope.function.definition.def_id.as_str(), index))
        .collect::<HashMap<_, _>>();
    let mut contexts = (0..scopes.len())
        .map(|index| (index, Vec::new()))
        .collect::<Vec<_>>();
    let mut visited = HashSet::new();
    let mut reported = HashSet::new();
    let mut violations = Vec::new();
    while let Some((index, inputs)) = contexts.pop() {
        if !visited.insert((index, inputs.clone())) {
            continue;
        }
        let scope = &scopes[index];
        visit_typed_expr(&scope.function.body, &mut |node| {
            let TypedExprKind::Call {
                callee,
                args,
                resolved_function,
                ..
            } = &node.kind
            else {
                return;
            };
            let mut targets = analysis.callable(scope, callee, &mut HashSet::new());
            targets.resolve_parameters(&inputs);
            let direct = analysis.definition(scope, callee, resolved_function.as_deref());
            if let Some(definition) = direct {
                targets.targets.insert(definition.into());
            }
            if targets.targets.is_empty() {
                return;
            }
            let values = args
                .iter()
                .map(|argument| {
                    let mut value = analysis.callable(scope, argument, &mut HashSet::new());
                    value.resolve_parameters(&inputs);
                    value
                })
                .collect::<Vec<_>>();
            for target in targets.targets {
                if direct.is_none()
                    && registration(node.std_api_id).is_none()
                    && registration(scope.resolve(callee).std_api_id).is_none()
                {
                    let required = if let Some(slot) = handler_slot(&target) {
                        Some(BTreeSet::from([slot]))
                    } else {
                        known_requirements.get(target.as_str()).cloned()
                    };
                    for slot in required.into_iter().flatten() {
                        if let Some((argument, effect)) = args
                            .get(slot)
                            .zip(values.get(slot).and_then(|value| value.effects.first()))
                        {
                            if reported.insert((index, argument.span, effect.clone())) {
                                violations.push(route_purity_violation(scope, argument, effect));
                            }
                        }
                    }
                }
                if let Some(&next) = definitions.get(target.as_str()) {
                    if values.iter().any(|arg| !arg.targets.is_empty()) {
                        contexts.push((next, values.clone()));
                    }
                }
            }
        });
    }
    violations
}

fn route_purity_violation(
    scope: &Scope<'_>,
    argument: &TypedExpr,
    effect: &str,
) -> TypecheckViolation {
    TypecheckViolation {
        message: "HTTP routeには純粋なハンドラが必要です".into(),
        ..TypecheckViolation::safety_contract_violation(
            argument.span,
            &scope.function.name,
            "pure",
            &format!("ハンドラの効果行に`{effect}`が含まれます。"),
        )
    }
}

pub(super) fn check<'rows>(
    functions: &[TypedFunction],
    local_references: &HashMap<String, HashSet<Span>>,
    local_value_sources: &HashMap<String, HashMap<Span, Span>>,
    rows: impl Fn(&str) -> Option<&'rows BTreeSet<String>>,
    facts: impl Fn(&TypedExpr, &str, Option<&HashSet<Span>>) -> FunctionEffectFacts,
) -> Vec<TypecheckViolation> {
    if functions.iter().all(|function| {
        walk_typed_expr(&function.body, true, |expr| {
            registration(expr.std_api_id).is_none()
        })
    }) {
        return Vec::new();
    }
    let scopes = functions
        .iter()
        .map(|function| {
            let sources = local_value_sources.get(&function.name);
            let mut expressions = HashMap::new();
            if sources.is_some() {
                visit_typed_expr(&function.body, &mut |expr| {
                    expressions.entry(expr.span).or_insert(expr);
                });
            }
            Scope {
                function,
                sources,
                expressions,
                local_references: local_references.get(&function.name),
            }
        })
        .collect::<Vec<_>>();

    let mut analysis = Analysis {
        rows,
        facts,
        definitions: functions
            .iter()
            .map(|function| (function.name.as_str(), function.definition.def_id.as_str()))
            .collect(),
        invoked: HashMap::new(),
        returned: HashMap::new(),
    };
    loop {
        let mut changed = false;
        for scope in &scopes {
            let mut invocation =
                analysis.invoked_effects(scope, &scope.function.body, &mut HashSet::new());
            invocation
                .effects
                .extend(scope.function.declared_effects.iter().cloned());
            changed |= analysis
                .invoked
                .entry(&scope.function.definition.def_id)
                .or_default()
                .extend(invocation);
            let effects = analysis.returned_effects(scope);
            changed |= analysis
                .returned
                .entry(&scope.function.definition.def_id)
                .or_default()
                .extend(effects);
        }
        if !changed {
            break;
        }
    }

    // routeまで届く仮引数の純粋性を、既知の呼出し元の実引数に要求する。
    let mut required: HashMap<&str, BTreeSet<usize>> = HashMap::new();
    loop {
        let mut violations = Vec::new();
        let mut changed = false;
        for scope in &scopes {
            let owner = &scope.function.definition.def_id;
            visit_typed_expr(&scope.function.body, &mut |expr| {
                let TypedExprKind::Call {
                    callee,
                    args,
                    resolved_function,
                    ..
                } = &expr.kind
                else {
                    return;
                };
                let slots = if let Some(slot) = registration(expr.std_api_id)
                    .or_else(|| registration(scope.resolve(callee).std_api_id))
                    .and_then(handler_slot)
                {
                    BTreeSet::from([slot])
                } else {
                    analysis
                        .definition(scope, callee, resolved_function.as_deref())
                        .and_then(|function| required.get(function))
                        .cloned()
                        .unwrap_or_default()
                };
                for argument in slots.iter().filter_map(|slot| args.get(*slot)) {
                    let effects = analysis.callable(scope, argument, &mut HashSet::new());
                    let parameters = required.entry(owner).or_default();
                    let previous = parameters.len();
                    parameters.extend(effects.parameters);
                    changed |= previous != parameters.len();
                    if let Some(effect) = effects.effects.first() {
                        violations.push(route_purity_violation(scope, argument, effect));
                    }
                }
            });
        }
        if !changed {
            violations.extend(indirect_route_checks(&analysis, &scopes, &required));
            return violations;
        }
    }
}
