//! 生成関数が返す呼び出し可能な値の効果を、生成時の効果とは別に集める。

use super::{
    allocation_fact, collect_function_effect_facts_for_body, collect_named_call_effects,
    push_typed_expr_children, resolve_immutable_local, typed, BTreeSet, FunctionEffectBody,
    FunctionEffectFacts, HashMap, HashSet, Span, Type, TypeEnv,
};
use reml_mir::{MirAllocationSourceKind, MirAllocationSummary};
use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;
use reml_contracts::trait_environment::PackageReturnedCallable;

/// 検査済みのソース定義が返す関数を呼び出す際の契約。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct ReturnedCallableSummary {
    pub(super) effects: BTreeSet<String>,
    pub(super) unresolved: bool,
    pub(super) allocation: MirAllocationSummary,
    pub(super) expect_callees: BTreeSet<String>,
    pub(super) latent_run_effects: BTreeSet<String>,
}

impl From<&PackageReturnedCallable> for ReturnedCallableSummary {
    fn from(contract: &PackageReturnedCallable) -> Self {
        Self {
            effects: contract.effects.clone(),
            unresolved: !contract.effects_complete,
            allocation: contract.allocation,
            expect_callees: contract.expect_callees.clone(),
            latent_run_effects: contract.latent_run_effects.clone(),
        }
    }
}

impl ReturnedCallableSummary {
    /// ソース集合の固定点計算で使う初期値。公開成果物には書き出さない。
    pub(super) fn initial() -> Self {
        Self {
            effects: BTreeSet::new(),
            unresolved: false,
            allocation: MirAllocationSummary::NoAlloc,
            expect_callees: BTreeSet::new(),
            latent_run_effects: BTreeSet::new(),
        }
    }

    pub(super) fn unknown() -> Self {
        Self {
            unresolved: true,
            allocation: MirAllocationSummary::Unknown,
            ..Self::initial()
        }
    }

    pub(super) fn merge(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for effect in &other.effects {
            changed |= self.effects.insert(effect.clone());
        }
        for name in &other.expect_callees {
            changed |= self.expect_callees.insert(name.clone());
        }
        for effect in &other.latent_run_effects {
            changed |= self.latent_run_effects.insert(effect.clone());
        }
        changed |= other.unresolved && !self.unresolved;
        self.unresolved |= other.unresolved;
        let allocation = match (self.allocation, other.allocation) {
            (MirAllocationSummary::Unknown, _) | (_, MirAllocationSummary::Unknown) => {
                MirAllocationSummary::Unknown
            }
            (MirAllocationSummary::MayAlloc, _) | (_, MirAllocationSummary::MayAlloc) => {
                MirAllocationSummary::MayAlloc
            }
            _ => MirAllocationSummary::NoAlloc,
        };
        changed |= allocation != self.allocation;
        self.allocation = allocation;
        changed
    }

    pub(super) fn imported_facts(&self, name: &str) -> FunctionEffectFacts {
        let mut facts = FunctionEffectFacts {
            direct: self
                .effects
                .iter()
                .cloned()
                .map(|effect| (effect, Vec::new()))
                .collect(),
            latent_run_effects: self
                .latent_run_effects
                .iter()
                .map(|effect| (effect.clone(), Span::default()))
                .collect(),
            expect_calls: self
                .expect_callees
                .iter()
                .map(|callee| (Span::default(), callee.clone()))
                .collect(),
            ..FunctionEffectFacts::default()
        };
        if self.unresolved {
            facts.unknown_call_spans.push(Span::default());
        }
        let fact = || {
            allocation_fact(
                name,
                Span::default(),
                MirAllocationSourceKind::TransitiveCallee,
                self.allocation,
                Some(name.to_owned()),
                "導入した生成関数の戻り値を呼び出します。",
            )
        };
        match self.allocation {
            MirAllocationSummary::MayAlloc => facts.allocation_sources.push(fact()),
            MirAllocationSummary::Unknown => facts.allocation_unknowns.push(fact()),
            MirAllocationSummary::NoAlloc => {}
        }
        facts
    }
}

pub(super) type ReturnedCallableImports =
    HashMap<String, (SemanticDefinitionIdentity, ReturnedCallableSummary)>;

#[derive(Default)]
pub(super) struct ReturnedCallables {
    factories: HashMap<String, (SemanticDefinitionIdentity, String)>,
    imported: Vec<(String, FunctionEffectFacts)>,
}

impl ReturnedCallables {
    pub(super) fn new(
        module: &typed::TypedModule,
        env: &TypeEnv,
        imports: Option<&ReturnedCallableImports>,
    ) -> Self {
        let mut factories: HashMap<_, _> = module
            .functions
            .iter()
            .filter(|function| {
                env.lookup(&function.name).is_some_and(|binding| {
                    matches!(&binding.scheme.ty, Type::Arrow { result, .. }
                        if matches!(result.as_ref(), Type::Arrow { .. } | Type::Forall { .. }))
                })
            })
            .map(|function| {
                (
                    function.definition.def_id.clone(),
                    (
                        function.definition.clone(),
                        format!("$returned_callable${}", function.name),
                    ),
                )
            })
            .collect();
        let own = module
            .functions
            .iter()
            .map(|function| function.definition.def_id.as_str())
            .collect::<HashSet<_>>();
        let mut imported = Vec::new();
        let mut imports = imports.into_iter().flatten().collect::<Vec<_>>();
        imports.sort_by_key(|(id, _)| *id);
        for (id, (definition, summary)) in imports {
            if own.contains(id.as_str()) {
                continue;
            }
            let symbol = format!("$imported_returned_callable${id}");
            factories.insert(id.clone(), (definition.clone(), symbol.clone()));
            imported.push((symbol, summary.imported_facts(id)));
        }
        Self {
            factories,
            imported,
        }
    }

    pub(super) fn imported(&self) -> &[(String, FunctionEffectFacts)] {
        &self.imported
    }

    pub(super) fn symbol(&self, definition: &SemanticDefinitionIdentity) -> Option<&str> {
        let (owner, symbol) = self.factories.get(&definition.def_id)?;
        (owner == definition).then_some(symbol.as_str())
    }

    pub(super) fn result_of(&self, value: &typed::TypedExpr) -> Option<&str> {
        let typed::TypedExprKind::Call {
            resolved_function: Some(definition),
            ..
        } = &value.kind
        else {
            return None;
        };
        self.symbol(definition)
    }

    pub(super) fn collect(
        &self,
        function: &typed::TypedFunction,
        env: &TypeEnv,
        local_names: &HashSet<String>,
        references: Option<&HashSet<Span>>,
        sources: Option<&HashMap<Span, Span>>,
        effect_declarations: &[typed::TypedEffectDeclaration],
    ) -> FunctionEffectFacts {
        let mut expressions = HashMap::new();
        let mut exits = Vec::new();
        let mut body_expressions = vec![&function.body];
        while let Some(expr) = body_expressions.pop() {
            expressions.entry(expr.span).or_insert(expr);
            if let typed::TypedExprKind::Return { value: Some(value) } = &expr.kind {
                exits.push(value.as_ref());
            }
            if let typed::TypedExprKind::Call { callee, args, .. } = &expr.kind {
                body_expressions.push(callee);
                body_expressions.extend(args);
            } else {
                push_typed_expr_children(expr, false, &mut body_expressions);
            }
        }
        exits.push(&function.body);
        let mut facts = FunctionEffectFacts::default();
        let mut pending = exits;
        let mut visited = HashSet::new();
        while let Some(value) = pending.pop() {
            let value = resolve_immutable_local(value, sources, &expressions);
            if !visited.insert(std::ptr::from_ref(value)) {
                continue;
            }
            match &value.kind {
                typed::TypedExprKind::Lambda { body, .. } => {
                    facts.merge(collect_function_effect_facts_for_body(
                        body,
                        local_names,
                        env,
                        &function.name,
                        effect_declarations,
                        FunctionEffectBody::Immediate {
                            local_references: references,
                            local_value_sources: sources,
                            returned_callables: self,
                            enclosing_expressions: Some(&expressions),
                        },
                    ))
                }
                typed::TypedExprKind::Block {
                    tail: Some(tail), ..
                } => pending.push(tail),
                typed::TypedExprKind::Block { statements, .. } => {
                    // 末尾の明示的 return や、全ての分岐が終了する式を照合する。
                    if let Some(typed::TypedStmt {
                        kind: typed::TypedStmtKind::Expr { expr },
                        ..
                    }) = statements.last()
                    {
                        if terminates(expr) {
                            continue;
                        }
                    }
                    record_unknown(&mut facts, value.span, &function.name);
                }
                typed::TypedExprKind::IfElse {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    pending.extend([then_branch.as_ref(), else_branch.as_ref()]);
                }
                typed::TypedExprKind::Match { arms, .. } if !arms.is_empty() => {
                    pending.extend(arms.iter().map(|arm| &arm.body));
                }
                typed::TypedExprKind::Return { .. } => {}
                typed::TypedExprKind::Identifier { ident }
                    if !references.is_some_and(|spans| spans.contains(&value.span)) =>
                {
                    collect_named_call_effects(
                        Some(ident.name.clone()),
                        value.span,
                        &function.name,
                        local_names,
                        env,
                        &mut facts,
                    );
                }
                _ if value.ty == "Never" => {}
                _ => {
                    if let Some(symbol) = self.result_of(value) {
                        facts.record_call(symbol.to_owned(), value.span);
                    } else {
                        record_unknown(&mut facts, value.span, &function.name);
                    }
                }
            }
        }
        facts
    }
}

fn terminates(expr: &typed::TypedExpr) -> bool {
    use typed::{TypedExprKind, TypedStmtKind};
    match &expr.kind {
        TypedExprKind::Return { .. } => true,
        TypedExprKind::IfElse {
            then_branch,
            else_branch,
            ..
        } => terminates(then_branch) && terminates(else_branch),
        TypedExprKind::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|arm| terminates(&arm.body))
        }
        TypedExprKind::Block {
            statements, tail, ..
        } => {
            statements
                .iter()
                .any(|stmt| matches!(&stmt.kind, TypedStmtKind::Expr { expr } if terminates(expr)))
                || tail.as_deref().is_some_and(terminates)
        }
        _ => expr.ty == "Never",
    }
}

fn record_unknown(facts: &mut FunctionEffectFacts, span: Span, owner: &str) {
    facts.unknown_call_spans.push(span);
    facts.allocation_unknowns.push(allocation_fact(
        owner,
        span,
        MirAllocationSourceKind::IndirectCall,
        MirAllocationSummary::Unknown,
        None,
        "返された関数の allocation summary を確認できません。",
    ));
}
