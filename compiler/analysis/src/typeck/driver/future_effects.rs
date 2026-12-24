//! Futureの値が伝える効果を、実行される式の効果と分けて解決する。

use super::*;
use reml_analysis_model::effect_row::{
    canonicalize_effect_row, FutureCallableContract, FutureCallbackProjection, FutureEffectRow,
    FutureParameterProjection,
};
use typed::{TypedExpr, TypedExprKind as ExprKind};

pub(super) const SCHEDULER: &str = "scheduler";

pub(super) const MAP: StdApiId = StdApiId::from_canonical_path("std.concurrency.task.future.map");

pub(super) fn standard_contract(path: &str) -> FutureCallableContract {
    use FutureEffectRow as Row;

    let poll = |parameter| Row {
        polled_parameters: BTreeSet::from([parameter]),
        ..Default::default()
    };
    let timer = || Row {
        effects: vec!["io.timer".into()],
        ..Default::default()
    };
    let mapper = |depth| {
        BTreeSet::from([FutureCallbackProjection {
            parameter: 1,
            depth,
            argument: Some(Box::new(Row {
                projected_parameters: BTreeSet::from([FutureParameterProjection {
                    parameter: 0,
                    awaits: 1,
                }]),
                ..Default::default()
            })),
        }])
    };
    let mut contract = FutureCallableContract::default();
    match path {
        "std.concurrency.task.spawn" | "std.concurrency.task.spawn_supervised" => {
            contract.invoked = Some(poll(0));
        }
        "std.concurrency.task.task_scope.spawn" => contract.invoked = Some(poll(1)),
        "std.concurrency.task.sleep_async" => contract.result = Some(timer()),
        "std.concurrency.task.timeout" => {
            contract.result = Some(Row {
                polled_parameters: BTreeSet::from([0]),
                ..timer()
            });
        }
        "std.concurrency.task.select" => contract.result = Some(poll(0)),
        "std.concurrency.task.select_cancel_remaining" => {
            contract.result = Some(Row {
                polled_parameters: BTreeSet::from([0]),
                ..timer()
            });
        }
        "std.collections.list.empty" => contract.result = Some(Row::default()),
        "std.collections.list.singleton" => {
            contract.result = Some(Row {
                parameters: BTreeSet::from([0]),
                ..Default::default()
            });
        }
        "std.collections.list.append"
        | "std.collections.list.push_back"
        | "std.collections.list.push_front" => {
            contract.result = Some(Row {
                parameters: BTreeSet::from([0, 1]),
                ..Default::default()
            });
        }
        "std.concurrency.task.future.map" => {
            contract.result = Some(Row {
                callbacks: mapper(0),
                output: Some(Box::new(Row {
                    callbacks: mapper(1),
                    ..Default::default()
                })),
                ..poll(0)
            });
        }
        _ => {}
    }
    contract
}

fn unknown() -> FutureEffectRow {
    FutureEffectRow {
        unresolved: true,
        ..Default::default()
    }
}

fn merge(into: &mut FutureEffectRow, row: FutureEffectRow) {
    into.effects.extend(row.effects);
    into.parameters.extend(row.parameters);
    into.polled_parameters.extend(row.polled_parameters);
    into.projected_parameters.extend(row.projected_parameters);
    into.callbacks.extend(row.callbacks);
    into.unresolved |= row.unresolved;
    if let Some(output) = row.output {
        let target = into.output.get_or_insert_with(Default::default);
        merge(target, *output);
        canonicalize_effect_row(&mut target.effects);
    }
}

fn has_output_reference(row: &FutureEffectRow) -> bool {
    !row.parameters.is_empty()
        || !row.projected_parameters.is_empty()
        || row.callbacks.iter().any(|callback| callback.depth > 0)
}

fn project(mut row: FutureEffectRow, mut awaits: usize) -> FutureEffectRow {
    let mut parameters = BTreeSet::new();
    let mut callbacks = BTreeSet::new();
    let mut unresolved = false;
    while awaits > 0 {
        let has_parameters = has_output_reference(&row);
        parameters.extend(
            row.parameters
                .into_iter()
                .map(|parameter| FutureParameterProjection { parameter, awaits }),
        );
        parameters.extend(row.projected_parameters.into_iter().map(|projection| {
            FutureParameterProjection {
                parameter: projection.parameter,
                awaits: projection.awaits.saturating_add(awaits),
            }
        }));
        callbacks.extend(
            row.callbacks
                .into_iter()
                .filter(|callback| callback.depth > 0)
                .map(|callback| FutureCallbackProjection {
                    parameter: callback.parameter,
                    depth: callback.depth.saturating_add(awaits),
                    argument: callback.argument,
                }),
        );
        unresolved |= row.unresolved;
        let Some(output) = row.output else {
            return FutureEffectRow {
                projected_parameters: parameters,
                callbacks,
                unresolved: unresolved || !has_parameters,
                ..Default::default()
            };
        };
        row = *output;
        awaits -= 1;
    }
    row.projected_parameters.extend(parameters);
    row.callbacks.extend(callbacks);
    row.unresolved |= unresolved;
    row
}

fn callback_argument(mut row: FutureEffectRow) -> FutureEffectRow {
    // 再帰する呼び出しの要約に、変換関数の呼び出し式を繰り返し埋め込まない。
    row.unresolved |= !row.callbacks.is_empty();
    row.callbacks.clear();
    row.output = row
        .output
        .map(|output| Box::new(callback_argument(*output)));
    row
}

fn execution(mut row: FutureEffectRow) -> FutureEffectRow {
    row.output = None;
    row
}

fn apply_row(
    row: &FutureEffectRow,
    supplied: &impl Fn(usize) -> FutureEffectRow,
    invoke: &impl Fn(usize, Option<&FutureEffectRow>) -> FutureEffectRow,
) -> FutureEffectRow {
    let mut result = FutureEffectRow {
        effects: row.effects.clone(),
        unresolved: row.unresolved,
        output: row
            .output
            .as_deref()
            .map(|output| Box::new(apply_row(output, supplied, invoke))),
        ..Default::default()
    };
    for &position in &row.parameters {
        merge(&mut result, supplied(position));
    }
    for &position in &row.polled_parameters {
        merge(&mut result, execution(supplied(position)));
    }
    for projection in &row.projected_parameters {
        merge(
            &mut result,
            project(supplied(projection.parameter), projection.awaits),
        );
    }
    for callback in &row.callbacks {
        let argument = callback
            .argument
            .as_deref()
            .map(|row| apply_row(row, supplied, invoke));
        let value = invoke(callback.parameter, argument.as_ref());
        let contribution = if callback.depth == 0 {
            execution(value)
        } else {
            project(value, callback.depth)
        };
        merge(&mut result, contribution);
    }
    canonicalize_effect_row(&mut result.effects);
    result
}

fn returned_values(body: &TypedExpr) -> Vec<&TypedExpr> {
    let mut results = vec![body];
    let mut work = vec![body];
    while let Some(expr) = work.pop() {
        match &expr.kind {
            ExprKind::Return { value: Some(value) } => results.push(value),
            ExprKind::Async { .. } | ExprKind::Lambda { .. } => {}
            ExprKind::Handle { target, .. } => work.push(target),
            _ => push_typed_expr_children(expr, false, &mut work),
        }
    }
    results
}

struct DeferredBody<'a> {
    facts: FunctionEffectFacts,
    results: Vec<&'a TypedExpr>,
}

#[derive(Default)]
pub(super) struct FutureSummary {
    pub result: FutureEffectRow,
    pub invoked: FutureEffectRow,
    pub async_body: Option<FutureEffectRow>,
}

struct FunctionValues<'a> {
    expressions: HashMap<Span, &'a TypedExpr>,
    sources: Option<&'a HashMap<Span, Span>>,
    local_references: Option<&'a HashSet<Span>>,
    parameters: HashMap<Span, usize>,
    results: Vec<&'a TypedExpr>,
    deferred: HashMap<*const TypedExpr, DeferredBody<'a>>,
    deferred_rows: HashMap<*const TypedExpr, FutureEffectRow>,
    async_function: bool,
    declared_latent: Option<Vec<String>>,
}

impl<'a> FunctionValues<'a> {
    fn new(
        function: &'a typed::TypedFunction,
        sources: Option<&'a HashMap<Span, Span>>,
        local_references: Option<&'a HashSet<Span>>,
        mut analyze_deferred: impl FnMut(
            &'a TypedExpr,
            &HashMap<Span, &'a TypedExpr>,
        ) -> FunctionEffectFacts,
    ) -> Self {
        let mut expressions = HashMap::new();
        visit_typed_expr(&function.body, &mut |expr| {
            expressions.entry(expr.span).or_insert(expr);
        });
        let mut deferred = HashMap::new();
        // async fnの外側の式と本体が同じspanを持つため、登録は式を直接たどって行う。
        visit_typed_expr(&function.body, &mut |expr| {
            let (body, is_lambda) = match &expr.kind {
                ExprKind::Async { body, .. } => (body, false),
                ExprKind::Lambda { body, .. } => (body, true),
                _ => return,
            };
            deferred.entry(std::ptr::from_ref(expr)).or_insert_with(|| {
                let mut facts = analyze_deferred(body, &expressions);
                if is_lambda {
                    if let Some(span) = observable_assignment_span(body) {
                        facts.record_effect("write", span);
                    }
                }
                DeferredBody {
                    facts,
                    results: if body.ty.starts_with("Future<") || body.ty.starts_with('\'') {
                        returned_values(body)
                    } else {
                        Vec::new()
                    },
                }
            });
        });
        let parameters = function
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| (param.span, index))
            .collect();
        let deferred_rows = deferred
            .keys()
            .map(|span| (*span, FutureEffectRow::default()))
            .collect();
        Self {
            expressions,
            sources,
            local_references,
            parameters,
            results: returned_values(&function.body),
            deferred,
            deferred_rows,
            async_function: function.is_async,
            declared_latent: (function.is_async && function.effect_annotation_span.is_some())
                .then(|| function.declared_effects.clone()),
        }
    }

    fn local_value(&self, expr: &'a TypedExpr) -> &'a TypedExpr {
        let resolved = resolve_immutable_local(expr, self.sources, &self.expressions);
        resolve_literal_projection(resolved, self.sources, &self.expressions)
    }

    fn source_span(&self, expr: &TypedExpr) -> Option<Span> {
        let ExprKind::Identifier { ident } = &expr.kind else {
            return None;
        };
        let sources = self.sources?;
        sources
            .get(&expr.span)
            .or_else(|| sources.get(&ident.span))
            .copied()
    }

    fn parameter(&self, expr: &TypedExpr) -> Option<usize> {
        self.source_span(expr)
            .and_then(|span| self.parameters.get(&span).copied())
    }

    fn deferred_value(&self, expr: &'a TypedExpr, state: &Rows<'_>) -> FutureEffectRow {
        let key = std::ptr::from_ref(expr);
        let mut row = if state.local_argument.is_some() {
            self.deferred
                .get(&key)
                .map_or_else(unknown, |body| self.deferred_row(&body.facts, state))
        } else {
            self.deferred_rows
                .get(&key)
                .cloned()
                .unwrap_or_else(unknown)
        };
        if let Some(body) = self
            .deferred
            .get(&key)
            .filter(|body| !body.results.is_empty())
        {
            row.output = Some(Box::new(self.union(body.results.iter().copied(), state)));
        }
        row
    }

    fn callback(
        &self,
        expr: &'a TypedExpr,
        argument: Option<&FutureEffectRow>,
        state: &Rows<'_>,
    ) -> FutureEffectRow {
        let expr = self.local_value(expr);
        if let Some(parameter) = self.parameter(expr) {
            let argument = argument.cloned().map(callback_argument).map(Box::new);
            return FutureEffectRow {
                callbacks: BTreeSet::from([FutureCallbackProjection {
                    parameter,
                    depth: 0,
                    argument: argument.clone(),
                }]),
                output: Some(Box::new(FutureEffectRow {
                    callbacks: BTreeSet::from([FutureCallbackProjection {
                        parameter,
                        depth: 1,
                        argument,
                    }]),
                    ..Default::default()
                })),
                ..Default::default()
            };
        }
        let alternatives = match &expr.kind {
            ExprKind::Lambda { params, .. } => {
                if let (Some(parameter), Some(argument)) = (params.first(), argument) {
                    let binding = LocalArgument {
                        span: parameter.span,
                        value: argument,
                        parent: state.local_argument,
                    };
                    let state = Rows {
                        local_argument: Some(&binding),
                        ..*state
                    };
                    return self.deferred_value(expr, &state);
                }
                return self.deferred_value(expr, state);
            }
            ExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => {
                vec![then_branch.as_ref(), else_branch.as_ref()]
            }
            ExprKind::Match { arms, .. } => arms.iter().map(|arm| &arm.body).collect(),
            ExprKind::Block {
                tail: Some(tail), ..
            } => return self.callback(tail, argument, state),
            _ => {
                if let Some(symbol) = state.returned_callables.result_of(expr) {
                    return state.callback_for_name(symbol, argument);
                }
                if self
                    .local_references
                    .is_some_and(|refs| refs.contains(&expr.span))
                {
                    return unknown();
                }
                return typed_call_name(expr, None)
                    .map_or_else(unknown, |name| state.callback_for_name(&name, argument));
            }
        };
        let mut row = FutureEffectRow::default();
        for alternative in alternatives {
            merge(&mut row, self.callback(alternative, argument, state));
        }
        canonicalize_effect_row(&mut row.effects);
        row
    }

    fn result(&self, state: &Rows<'_>) -> FutureEffectRow {
        self.union(self.results.iter().copied(), state)
    }

    fn union(
        &self,
        values: impl IntoIterator<Item = &'a TypedExpr>,
        state: &Rows<'_>,
    ) -> FutureEffectRow {
        let mut row = FutureEffectRow::default();
        for value in values {
            merge(&mut row, self.value(value, state));
        }
        canonicalize_effect_row(&mut row.effects);
        row
    }

    fn value(&self, expr: &'a TypedExpr, state: &Rows<'_>) -> FutureEffectRow {
        let resolved = self.local_value(expr);
        let mut row = match &resolved.kind {
            ExprKind::Async { .. } => self.deferred_value(resolved, state),
            ExprKind::Await { expr } => project(self.value(expr, state), 1),
            ExprKind::Identifier { .. } => {
                if let Some(argument) = self
                    .source_span(resolved)
                    .and_then(|span| state.argument_at(span))
                {
                    argument.clone()
                } else {
                    self.parameter(resolved)
                        .map_or_else(unknown, |position| FutureEffectRow {
                            parameters: BTreeSet::from([position]),
                            ..Default::default()
                        })
                }
            }
            ExprKind::Call {
                callee,
                qualified,
                args,
                ..
            } => {
                let original = callee.as_ref();
                let callee = resolve_immutable_local(original, self.sources, &self.expressions);
                let row = typed_call_name(callee, qualified.as_ref())
                    .filter(|_| {
                        qualified.is_some()
                            || !self
                                .local_references
                                .is_some_and(|refs| refs.contains(&callee.span))
                    })
                    .and_then(|name| state.result_for_name(&name));
                row.map_or_else(unknown, |row| self.substitute(row, args, state))
            }
            ExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => self.union([then_branch.as_ref(), else_branch.as_ref()], state),
            ExprKind::Match { arms, .. } => self.union(arms.iter().map(|arm| &arm.body), state),
            ExprKind::Block { tail, .. } => tail
                .as_deref()
                .map_or_else(FutureEffectRow::default, |tail| self.value(tail, state)),
            ExprKind::EffectBlock { body, .. }
            | ExprKind::Unsafe { body }
            | ExprKind::Rec { target: body, .. } => self.value(body, state),
            ExprKind::Return { value } => value
                .as_deref()
                .map_or_else(FutureEffectRow::default, |value| self.value(value, state)),
            ExprKind::LoopControl { .. } => FutureEffectRow::default(),
            _ => unknown(),
        };
        let mut output = &mut row;
        let mut ty = resolved.ty.as_str();
        while let Some(result) = ty.strip_prefix("Future<") {
            ty = result;
            if !ty.starts_with("Future<") {
                break;
            }
            if output.output.is_none() && has_output_reference(output) {
                return row;
            }
            output = output.output.get_or_insert_with(|| Box::new(unknown()));
        }
        if !ty.starts_with('\'') {
            output.output = None;
        }
        row
    }

    fn substitute(
        &self,
        row: &FutureEffectRow,
        args: &'a [TypedExpr],
        state: &Rows<'_>,
    ) -> FutureEffectRow {
        apply_row(
            row,
            &|position| {
                args.get(position)
                    .map_or_else(unknown, |argument| self.value(argument, state))
            },
            &|position, input| {
                args.get(position)
                    .map_or_else(unknown, |argument| self.callback(argument, input, state))
            },
        )
    }

    fn invoked(
        &self,
        facts: &FunctionEffectFacts,
        state: &Rows<'_>,
    ) -> Vec<(Span, FutureEffectRow)> {
        let mut sites = Vec::new();
        for (site, future) in &facts.future_polls {
            sites.push((
                *site,
                self.expressions
                    .get(future)
                    .map_or_else(unknown, |value| execution(self.value(value, state))),
            ));
        }
        for (callee, spans) in &facts.local_callees {
            let Some(summary) = state
                .indices
                .get(callee)
                .and_then(|index| state.summaries.get(*index))
            else {
                continue;
            };
            if summary.invoked == FutureEffectRow::default() {
                continue;
            }
            for span in spans {
                sites.push((
                    *span,
                    execution(self.substitute(&summary.invoked, self.arguments(*span), state)),
                ));
            }
        }
        for (callee, span) in &facts.imported_future_calls {
            if let Some(row) = state
                .env
                .lookup(callee)
                .and_then(|binding| binding.scheme.future_contract.invoked.as_ref())
            {
                sites.push((
                    *span,
                    execution(self.substitute(row, self.arguments(*span), state)),
                ));
            }
        }
        sites
    }

    fn arguments(&self, span: Span) -> &'a [TypedExpr] {
        let node = self.expressions.get(&span).map(|node| match &node.kind {
            ExprKind::Async { body, .. } if body.span == span => body.as_ref(),
            _ => *node,
        });
        match node.map(|node| &node.kind) {
            Some(ExprKind::Call { args, .. }) => args,
            _ => &[],
        }
    }

    fn deferred_row(&self, facts: &FunctionEffectFacts, state: &Rows<'_>) -> FutureEffectRow {
        let mut row = FutureEffectRow {
            effects: facts.direct.keys().cloned().collect(),
            unresolved: !facts.unknown_call_spans.is_empty(),
            ..Default::default()
        };
        for callee in facts.local_callees.keys() {
            if let Some(index) = state.indices.get(callee) {
                row.effects.extend(state.call_rows[*index].iter().cloned());
                row.unresolved |= state.unresolved[*index];
            } else {
                row.unresolved = true;
            }
        }
        for (_, effect) in self.invoked(facts, state) {
            merge(&mut row, effect);
        }
        canonicalize_effect_row(&mut row.effects);
        row
    }
}

struct LocalArgument<'a> {
    span: Span,
    value: &'a FutureEffectRow,
    parent: Option<&'a LocalArgument<'a>>,
}

#[derive(Clone, Copy)]
struct Rows<'a> {
    indices: &'a HashMap<String, usize>,
    summaries: &'a [FutureSummary],
    call_rows: &'a [BTreeSet<String>],
    unresolved: &'a [bool],
    env: &'a TypeEnv,
    returned_callables: &'a ReturnedCallables,
    local_argument: Option<&'a LocalArgument<'a>>,
}

impl Rows<'_> {
    fn argument_at(&self, span: Span) -> Option<&FutureEffectRow> {
        let mut pending = self.local_argument;
        while let Some(argument) = pending {
            if argument.span == span {
                return Some(argument.value);
            }
            pending = argument.parent;
        }
        None
    }

    fn callback_for_name(&self, name: &str, argument: Option<&FutureEffectRow>) -> FutureEffectRow {
        let applied = |row: &FutureEffectRow| {
            apply_row(
                row,
                &|position| {
                    if position == 0 {
                        argument.cloned().unwrap_or_else(unknown)
                    } else {
                        unknown()
                    }
                },
                &|_, _| unknown(),
            )
        };
        let (mut row, contract) = if let Some(&index) = self.indices.get(name) {
            let summary = self.summaries.get(index);
            (
                FutureEffectRow {
                    effects: self.call_rows[index].iter().cloned().collect(),
                    unresolved: self.unresolved[index],
                    ..Default::default()
                },
                summary.map(|summary| (&summary.invoked, Some(&summary.result))),
            )
        } else if let Some(binding) = self.env.lookup(name) {
            let contract = &binding.scheme.future_contract;
            let mut row = FutureEffectRow {
                effects: binding.scheme.call_effects().cloned().collect(),
                unresolved: binding.scheme.unresolved_effects,
                ..Default::default()
            };
            row.output = contract
                .result
                .as_ref()
                .map(|result| Box::new(applied(result)));
            (
                row,
                contract.invoked.as_ref().map(|invoked| (invoked, None)),
            )
        } else {
            return unknown();
        };
        if let Some((invoked, result)) = contract {
            merge(&mut row, execution(applied(invoked)));
            if let Some(result) = result {
                row.output = Some(Box::new(applied(result)));
            }
        }
        canonicalize_effect_row(&mut row.effects);
        row
    }

    fn result_for_name(&self, name: &str) -> Option<&FutureEffectRow> {
        if let Some(summary) = self
            .indices
            .get(name)
            .and_then(|index| self.summaries.get(*index))
        {
            return Some(&summary.result);
        }
        let binding = self.env.lookup(name)?;
        binding
            .scheme
            .future_contract
            .result
            .as_ref()
            .or_else(|| binding.scheme.ty.future_result_effects())
    }
}

pub(super) struct Analysis<'a> {
    contexts: Vec<FunctionValues<'a>>,
    summaries: Vec<FutureSummary>,
    env: &'a TypeEnv,
    returned_callables: &'a ReturnedCallables,
}

impl<'a> Analysis<'a> {
    pub(super) fn new(
        functions: &'a [typed::TypedFunction],
        sources: &'a HashMap<String, HashMap<Span, Span>>,
        local_references: &'a HashMap<String, HashSet<Span>>,
        env: &'a TypeEnv,
        returned_callables: &'a ReturnedCallables,
        mut analyze_deferred: impl FnMut(
            &'a typed::TypedFunction,
            &'a TypedExpr,
            &HashMap<Span, &'a TypedExpr>,
        ) -> FunctionEffectFacts,
    ) -> Self {
        let contexts = functions
            .iter()
            .map(|function| {
                FunctionValues::new(
                    function,
                    sources.get(&function.name),
                    local_references.get(&function.name),
                    |body, expressions| analyze_deferred(function, body, expressions),
                )
            })
            .collect();
        let summaries = functions.iter().map(|_| FutureSummary::default()).collect();
        Self {
            contexts,
            summaries,
            env,
            returned_callables,
        }
    }

    pub(super) fn advance(
        &mut self,
        facts: &[FunctionEffectFacts],
        indices: &HashMap<String, usize>,
        call_rows: &[BTreeSet<String>],
        unresolved: &[bool],
    ) -> bool {
        let state = Rows {
            indices,
            summaries: &self.summaries,
            call_rows,
            unresolved,
            env: self.env,
            returned_callables: self.returned_callables,
            local_argument: None,
        };
        let mut changed = false;
        for context in &mut self.contexts {
            let rows = context
                .deferred
                .iter()
                .map(|(site, body)| (*site, context.deferred_row(&body.facts, &state)))
                .collect::<HashMap<_, _>>();
            changed |= rows != context.deferred_rows;
            context.deferred_rows = rows;
        }
        let updates = self
            .contexts
            .iter()
            .zip(facts)
            .map(|(context, facts)| {
                let mut invoked = FutureEffectRow::default();
                for (_, row) in context.invoked(facts, &state) {
                    merge(&mut invoked, row);
                }
                canonicalize_effect_row(&mut invoked.effects);
                let inferred = context.result(&state);
                let mut result = inferred.clone();
                if let Some(effects) = &context.declared_latent {
                    result = FutureEffectRow {
                        effects: effects.clone(),
                        output: inferred.output.clone(),
                        ..Default::default()
                    };
                }
                FutureSummary {
                    result,
                    invoked,
                    async_body: context.async_function.then_some(inferred),
                }
            })
            .collect::<Vec<_>>();
        changed |= updates.iter().zip(&self.summaries).any(|(next, old)| {
            next.result != old.result
                || next.invoked != old.invoked
                || next.async_body != old.async_body
        });
        self.summaries = updates;
        changed
    }

    pub(super) fn invoked(&self, index: usize) -> Option<&FutureEffectRow> {
        self.summaries.get(index).map(|summary| &summary.invoked)
    }

    pub(super) fn finish(
        self,
        facts: &mut [FunctionEffectFacts],
        indices: &HashMap<String, usize>,
        call_rows: &[BTreeSet<String>],
        unresolved: &[bool],
        ranges: &[(usize, usize)],
    ) -> (Vec<FutureSummary>, HashSet<usize>) {
        let state = Rows {
            indices,
            summaries: &self.summaries,
            call_rows,
            unresolved,
            env: self.env,
            returned_callables: self.returned_callables,
            local_argument: None,
        };
        for (context, facts) in self.contexts.iter().zip(facts.iter_mut()) {
            for (site, row) in context.invoked(facts, &state) {
                for effect in &row.effects {
                    facts.record_effect(effect, site);
                }
            }
        }
        // `effect {…}` の範囲は、それを含む関数の値の流れを使って待機の効果を解決する。
        let mut unproved = HashSet::new();
        for &(index, function) in ranges {
            let Some(context) = self.contexts.get(function) else {
                unproved.insert(index);
                continue;
            };
            for (site, row) in context.invoked(&facts[index], &state) {
                if row.unresolved || row.depends_on_parameters() {
                    unproved.insert(index);
                }
                for effect in &row.effects {
                    facts[index].record_effect(effect, site);
                }
            }
        }
        (self.summaries, unproved)
    }
}

pub(super) fn attach_signature(ty: &mut Type, summary: &FutureSummary) -> FutureCallableContract {
    match ty {
        Type::Forall { body, .. } => attach_signature(body, summary),
        Type::Arrow {
            parameters, result, ..
        } => {
            for (index, ty) in parameters.iter_mut().enumerate() {
                if let Type::Future { latent_effects, .. } = ty {
                    *latent_effects = Some(FutureEffectRow {
                        parameters: BTreeSet::from([index]),
                        ..Default::default()
                    });
                }
            }
            if let Type::Future { latent_effects, .. } = result.as_mut() {
                *latent_effects = Some(summary.result.clone());
            }
            FutureCallableContract {
                result: matches!(
                    result.as_ref(),
                    Type::Future { .. } | Type::Var(_) | Type::Bound { .. }
                )
                .then(|| summary.result.clone()),
                invoked: (summary.invoked != FutureEffectRow::default())
                    .then(|| summary.invoked.clone()),
            }
        }
        _ => FutureCallableContract::default(),
    }
}
