//! 型検査後の DSL 公開型、効果、実行グラフの契約を照合する。

use super::{
    collect_exposed_value_effect_facts, execution_graph_named_callable_id,
    normalize_effect_tag_name, typed, typed_call_name, typed_identifier_name, typed_pattern_var,
    visit_typed_expr, Attribute, CapabilityDescriptor, DeclKind, ExprKind, Literal, LiteralKind,
    Module, Type, TypeEnv, TypecheckViolation, Visibility,
};
use reml_api_ids::StdApiId;
use reml_contracts::dsl_export::DslExportDeclarationKind;
use reml_contracts::execution_graph::ExecutionGraph;
use std::collections::{BTreeSet, HashMap, HashSet};

pub(super) type ExportTypes = HashMap<String, (DslExportDeclarationKind, String)>;

pub(super) fn attribute(attrs: &[Attribute]) -> Option<&Attribute> {
    attrs.iter().find(|attr| attr.name.name == "dsl_export")
}

pub(super) fn checked_types(module: &Module, typed: &typed::TypedModule) -> ExportTypes {
    let functions = module.functions.iter().filter_map(|source| {
        attribute(&source.attrs)?;
        let function = typed.functions.iter().find(|function| {
            function.name == source.name.name && function.span == source.span && function.is_public
        })?;
        let scheme = typed.schemes.get(function.scheme_id?)?;
        let kind = if scheme
            .execution_graph_types
            .iter()
            .any(|graph| graph.path == "type.result")
        {
            DslExportDeclarationKind::ExecutionGraph
        } else {
            DslExportDeclarationKind::Function
        };
        Some((source.binding_key(), (kind, scheme.ty.clone())))
    });
    let values = module.decls.iter().filter_map(|source| {
        let DeclKind::Const { name, .. } = &source.kind else {
            return None;
        };
        if source.visibility != Visibility::Public {
            return None;
        }
        attribute(&source.attrs)?;
        let binding = typed
            .module_bindings
            .iter()
            .find(|binding| binding.name == name.name && binding.span == source.span)?;
        Some((
            binding.name.clone(),
            (DslExportDeclarationKind::Value, binding.ty.clone()),
        ))
    });
    functions.chain(values).collect()
}

pub(super) fn allowed_effects(attrs: &[Attribute]) -> Option<Vec<String>> {
    let mut effects = strings(attribute(attrs)?, "allows_effects")
        .into_iter()
        .collect();
    reml_analysis_model::effect_row::canonicalize_effect_row(&mut effects);
    Some(effects)
}

pub(super) fn check_type(
    attr: &Attribute,
    name: &str,
    visibility: Visibility,
    ty: &Type,
    allows_graph: bool,
    violations: &mut Vec<TypecheckViolation>,
) {
    if visibility != Visibility::Public {
        violations.push(TypecheckViolation::effect_contract(
            attr.span,
            name,
            "dsl.export.not_public",
            "DSL 公開には `pub` 宣言が必要です。".into(),
        ));
    }
    let parser = matches!(ty, Type::App { constructor, arguments }
        if constructor.as_ref() == "Parser" && arguments.len() == 1);
    if parser || allows_graph && matches!(ty, Type::ExecutionGraph(_)) {
        return;
    }
    let expected = if allows_graph {
        "`Parser<T>` または `ExecutionGraph<I, O>`"
    } else {
        "`Parser<T>`"
    };
    violations.push(TypecheckViolation::effect_contract(
        attr.span,
        name,
        "dsl.export.type_mismatch",
        format!(
            "DSL 公開の型には {expected} が必要です。実際の型は `{}` です。",
            ty.label()
        ),
    ));
}

pub(super) fn check_effects(
    module: &Module,
    typed_module: &typed::TypedModule,
    env: &TypeEnv,
) -> Vec<TypecheckViolation> {
    let exported_functions = module.functions.iter().filter_map(|source| {
        attribute(&source.attrs).map(|attr| (source.name.name.as_str(), attr))
    });
    let exported_constants = module.decls.iter().filter_map(|decl| match &decl.kind {
        DeclKind::Const { name, .. } => attribute(&decl.attrs).map(|attr| (name, decl.span, attr)),
        _ => None,
    });
    if exported_functions.clone().next().is_none() && exported_constants.clone().next().is_none() {
        return Vec::new();
    }
    let mut violations = Vec::new();
    let functions: HashMap<_, _> = typed_module
        .functions
        .iter()
        .map(|function| (function.name.as_str(), function))
        .collect();
    for (name, attr) in exported_functions {
        let Some(function) = functions.get(name) else {
            continue;
        };
        let allowed = strings(attr, "allows_effects");
        check_allowed_effects(
            attr,
            &function.name,
            &function.effects,
            &allowed,
            !function.capability_requirements.is_empty(),
            &mut violations,
        );
        if let Some(graph) = function
            .scheme_id
            .and_then(|id| typed_module.schemes.get(id))
            .and_then(|scheme| {
                scheme
                    .execution_graph_types
                    .iter()
                    .find(|graph| graph.path == "type.result")
            })
        {
            let mut graph_effects: BTreeSet<_> = graph
                .latent_effects
                .iter()
                .map(|effect| normalize_effect_tag_name(effect))
                .collect();
            let mut required: BTreeSet<_> = graph
                .required_capabilities
                .iter()
                .map(|capability| capability.id.clone())
                .collect();
            collect_static_node_contracts(
                function,
                typed_module,
                env,
                &functions,
                &mut graph_effects,
                &mut required,
            );
            if graph_effects != allowed {
                violations.push(TypecheckViolation::effect_contract(
                    attr.span,
                    &function.name,
                    "E1304",
                    format!(
                        "グラフの潜在効果 [{}] が DSL の許可集合 [{}] と一致しません。",
                        display(&graph_effects),
                        display(&allowed)
                    ),
                ));
            }
            let declared = strings(attr, "requires_capabilities");
            if required != declared {
                violations.push(TypecheckViolation::effect_contract(
                    attr.span,
                    &function.name,
                    "dsl.execution_graph.incompatible",
                    format!(
                        "グラフの権限要求 [{}] が DSL の要求集合 [{}] と一致しません。",
                        display(&required),
                        display(&declared)
                    ),
                ));
            }
        }
    }
    if exported_constants.clone().next().is_none() {
        return violations;
    }
    let local_names = functions.keys().map(|name| (*name).to_owned()).collect();
    for (name, span, attr) in exported_constants {
        let Some(binding) = typed_module
            .module_bindings
            .iter()
            .find(|binding| binding.name == name.name && binding.span == span)
        else {
            continue;
        };
        let facts = collect_exposed_value_effect_facts(
            &binding.value,
            &local_names,
            env,
            &binding.name,
            &typed_module.effect_declarations,
        );
        let mut effects: Vec<_> = facts.direct.into_keys().collect();
        effects.extend(
            facts
                .local_callees
                .keys()
                .filter_map(|callee| functions.get(callee.as_str()))
                .flat_map(|callee| callee.effects.iter().cloned()),
        );
        effects.extend(
            facts
                .active_pattern_calls
                .iter()
                .filter_map(|(name, _)| {
                    typed_module
                        .active_patterns
                        .iter()
                        .find(|pattern| pattern.name == *name)
                })
                .flat_map(|pattern| pattern.effects.iter().cloned()),
        );
        check_allowed_effects(
            attr,
            &binding.name,
            &effects,
            &strings(attr, "allows_effects"),
            false,
            &mut violations,
        );
    }
    violations
}

/// 型推論の後に確定した推移的効果を、静的に解決した node の契約にも反映する。
fn collect_static_node_contracts(
    function: &typed::TypedFunction,
    module: &typed::TypedModule,
    env: &TypeEnv,
    functions: &HashMap<&str, &typed::TypedFunction>,
    effects: &mut BTreeSet<String>,
    required: &mut BTreeSet<String>,
) {
    let callables: HashMap<_, _> = functions
        .values()
        .map(|function| {
            (
                execution_graph_named_callable_id(&function.definition),
                *function,
            )
        })
        .collect();
    let local_names = functions.keys().map(|name| (*name).to_owned()).collect();
    for (owner, graph) in returned_static_graphs(function, module, functions) {
        for node in &graph.nodes {
            if let Some(callee) = callables.get(node.callable_id.as_str()) {
                effects.extend(callee.effects.iter().cloned());
                required.extend(
                    callee
                        .capability_requirements
                        .iter()
                        .map(|requirement| requirement.id.clone()),
                );
            } else if node.callable_id.starts_with("synthetic:") {
                visit_typed_expr(&owner.body, &mut |expr| {
                    if expr.span.start != node.span.start || expr.span.end != node.span.end {
                        return;
                    }
                    if let typed::TypedExprKind::Lambda { body, .. } = &expr.kind {
                        let facts = collect_exposed_value_effect_facts(
                            body,
                            &local_names,
                            env,
                            &owner.name,
                            &module.effect_declarations,
                        );
                        effects.extend(facts.direct.into_keys());
                        for callee in facts
                            .local_callees
                            .keys()
                            .filter_map(|name| functions.get(name.as_str()))
                        {
                            effects.extend(callee.effects.iter().cloned());
                            required.extend(
                                callee
                                    .capability_requirements
                                    .iter()
                                    .map(|requirement| requirement.id.clone()),
                            );
                        }
                    }
                });
            }
        }
    }
    required.extend(
        effects
            .iter()
            .map(|effect| CapabilityDescriptor::resolve(effect).id().to_string()),
    );
}

fn returned_static_graphs<'a>(
    function: &'a typed::TypedFunction,
    module: &'a typed::TypedModule,
    functions: &HashMap<&str, &'a typed::TypedFunction>,
) -> Vec<(&'a typed::TypedFunction, &'a ExecutionGraph)> {
    use typed::{TypedExprKind, TypedStmtKind};

    const FINISH: StdApiId = StdApiId::from_canonical_path("std.concurrency.plan.builder.finish");
    let mut selected = Vec::new();
    let mut owners = HashSet::from([&function.definition.def_id]);
    let mut pending = vec![(function, &function.body)];
    while let Some((owner, expr)) = pending.pop() {
        match &expr.kind {
            TypedExprKind::Block {
                statements, tail, ..
            } => {
                if let Some(tail) = tail {
                    let bound = typed_identifier_name(tail).and_then(|name| {
                        statements.iter().rev().find_map(|stmt| match &stmt.kind {
                            TypedStmtKind::Let { pattern, value }
                                if typed_pattern_var(pattern) == Some(name) =>
                            {
                                Some(value)
                            }
                            _ => None,
                        })
                    });
                    pending.push((owner, bound.unwrap_or(tail)));
                }
                pending.extend(statements.iter().filter_map(|stmt| match &stmt.kind {
                    TypedStmtKind::Expr { expr }
                        if matches!(expr.kind, TypedExprKind::Return { .. }) =>
                    {
                        Some((owner, expr))
                    }
                    _ => None,
                }));
            }
            TypedExprKind::Return { value: Some(value) } => pending.push((owner, value)),
            TypedExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => {
                pending.push((owner, then_branch));
                pending.push((owner, else_branch));
            }
            TypedExprKind::Match { arms, .. } => {
                pending.extend(arms.iter().map(|arm| (owner, &arm.body)))
            }
            TypedExprKind::Call {
                callee, qualified, ..
            } => {
                let id = format!(
                    "{}#plan:{}-{}",
                    owner.definition.def_id, expr.span.start, expr.span.end
                );
                if let Some(graph) = module
                    .execution_graphs
                    .iter()
                    .find(|graph| graph.graph_id == id)
                {
                    selected.push((owner, graph));
                } else if expr.std_api_id == Some(FINISH) {
                    let prefix = format!("{}#builder:", owner.definition.def_id);
                    let mut candidates = module
                        .execution_graphs
                        .iter()
                        .filter(|graph| graph.graph_id.starts_with(&prefix));
                    if let (Some(graph), None) = (candidates.next(), candidates.next()) {
                        selected.push((owner, graph));
                    }
                } else if let Some(factory) = typed_call_name(callee, qualified.as_ref())
                    .and_then(|name| functions.get(name.as_str()))
                {
                    if owners.insert(&factory.definition.def_id) {
                        pending.push((factory, &factory.body));
                    }
                }
            }
            _ => {}
        }
    }
    selected
}

fn check_allowed_effects(
    attr: &Attribute,
    name: &str,
    effects: &[String],
    allowed: &BTreeSet<String>,
    has_capability_requirement: bool,
    violations: &mut Vec<TypecheckViolation>,
) {
    let excess: BTreeSet<_> = effects
        .iter()
        .map(|effect| normalize_effect_tag_name(effect))
        .filter(|effect| !allowed.contains(effect))
        .collect();
    if !excess.is_empty() {
        violations.push(TypecheckViolation::effect_contract(
            attr.span,
            name,
            "E1303",
            format!(
                "残余効果 [{}] が DSL の許可集合 [{}] を超えています。",
                display(&excess),
                display(allowed)
            ),
        ));
    }
    if !has_capability_requirement && (allowed.contains("io") || allowed.contains("ffi")) {
        violations.push(TypecheckViolation::effect_contract(
            attr.span,
            name,
            "dsl.export.capability_required",
            "DSL 公開で `io` または `ffi` を許可するには `@requires_capability` が必要です。"
                .into(),
        ));
    }
}

fn strings(attr: &Attribute, key: &str) -> BTreeSet<String> {
    let Some(elements) = attr.args.iter().find_map(|arg| match &arg.kind {
        ExprKind::Assign { target, value } if matches!(&target.kind, ExprKind::Identifier(ident) if ident.name == key) => {
            match &value.kind {
                ExprKind::Literal(Literal { value: LiteralKind::Array { elements }, .. }) => Some(elements),
                _ => None,
            }
        }
        _ => None,
    }) else { return BTreeSet::new() };
    elements
        .iter()
        .filter_map(|element| match &element.kind {
            ExprKind::Literal(Literal {
                value: LiteralKind::String { value, .. },
                ..
            }) => Some(if key == "allows_effects" {
                normalize_effect_tag_name(value)
            } else {
                value.clone()
            }),
            _ => None,
        })
        .collect()
}

fn display(values: &BTreeSet<String>) -> String {
    let mut values: Vec<_> = values.iter().map(String::as_str).collect();
    reml_analysis_model::effect_row::canonicalize_effect_row(&mut values);
    values.join(", ")
}
