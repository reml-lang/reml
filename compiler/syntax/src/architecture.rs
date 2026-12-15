//! Shared contracts for the project-wide module graph and architecture policy.
//!
//! The IDE and public CLI use the same functions to aggregate `SyntaxIndexFile`
//! values and evaluate policies with fail-closed behavior. Filesystem scanning
//! and parser ownership belong to callers.

use crate::index::{SyntaxIndexFile, SyntaxModuleDependency, SyntaxParseState};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const ARCHITECTURE_POLICY_SCHEMA: &str = "reml.architecture-policy/1";
pub const ARCHITECTURE_REPORT_SCHEMA: &str = "reml.architecture-report/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchitectureDefaultAction {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchitectureRuleAction {
    Allow,
    Deny,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureLayer {
    pub name: String,
    pub modules: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureSelector {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureRule {
    pub id: String,
    pub from: ArchitectureSelector,
    pub to: ArchitectureSelector,
    pub action: ArchitectureRuleAction,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureException {
    pub id: String,
    pub from_module: String,
    pub to_module: String,
    pub expires_at_epoch_seconds: u64,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitecturePolicy {
    pub schema: String,
    #[serde(default = "default_true")]
    pub strict_parse: bool,
    pub default_action: ArchitectureDefaultAction,
    #[serde(default)]
    pub external_modules: Vec<String>,
    #[serde(default)]
    pub layers: Vec<ArchitectureLayer>,
    #[serde(default)]
    pub rules: Vec<ArchitectureRule>,
    #[serde(default)]
    pub exceptions: Vec<ArchitectureException>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchitectureGraphStatus {
    Complete,
    Incomplete,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchitectureDecisionStatus {
    Pass,
    Fail,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ArchitectureModule {
    pub name: String,
    pub path: String,
    pub parse_state: SyntaxParseState,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ArchitectureEdge {
    pub from_module: String,
    pub to_module: String,
    pub resolved_to_module: Option<String>,
    pub from_path: String,
    pub line: u32,
    pub column: u32,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub external: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ArchitectureProblem {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ArchitectureGraph {
    pub status: ArchitectureGraphStatus,
    pub modules: Vec<ArchitectureModule>,
    pub edges: Vec<ArchitectureEdge>,
    pub problems: Vec<ArchitectureProblem>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ArchitectureReport {
    pub schema: String,
    pub status: ArchitectureDecisionStatus,
    pub graph_status: ArchitectureGraphStatus,
    pub module_count: usize,
    pub dependency_count: usize,
    pub parsed_file_count: usize,
    pub incomplete_file_count: usize,
    pub problems: Vec<ArchitectureProblem>,
}

pub fn build_project_graph(files: Vec<SyntaxIndexFile>) -> ArchitectureGraph {
    let mut modules = Vec::new();
    let mut dependencies = Vec::new();
    let mut problems = Vec::new();

    for file in files {
        for diagnostic in file.diagnostics.iter().filter(|diagnostic| {
            diagnostic.code.as_deref() == Some("architecture.dependency.pending")
        }) {
            problems.push(ArchitectureProblem {
                code: "architecture.dependency.pending".into(),
                message: diagnostic.message.clone(),
                path: Some(file.path.clone()),
                line: Some(diagnostic.line),
                column: Some(diagnostic.column),
                rule_id: None,
            });
        }
        let module_name = module_name_for_file(&file);
        if module_name.trim().is_empty() {
            problems.push(problem_at(
                "architecture.graph.incomplete",
                "module identity could not be determined",
                Some(&file.path),
                None,
            ));
            continue;
        }
        modules.push(ArchitectureModule {
            name: module_name,
            path: file.path.clone(),
            parse_state: file.parse_state,
        });
        dependencies.extend(file.module_dependencies);
    }

    modules.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.path.cmp(&right.path))
    });
    let module_names = modules
        .iter()
        .filter(|module| module.parse_state != SyntaxParseState::Failed)
        .map(|module| module.name.clone())
        .collect::<BTreeSet<_>>();
    for pair in modules.windows(2) {
        if pair[0].name == pair[1].name {
            problems.push(ArchitectureProblem {
                code: "architecture.module.duplicate".into(),
                message: format!(
                    "module {} is declared by both {} and {}",
                    pair[0].name, pair[0].path, pair[1].path
                ),
                path: Some(pair[1].path.clone()),
                line: None,
                column: None,
                rule_id: None,
            });
        }
    }

    dependencies.sort_by(|left, right| dependency_key(left).cmp(&dependency_key(right)));
    let mut edges = Vec::new();
    for dependency in dependencies {
        let resolved = resolve_module(&dependency.to_module, &module_names);
        edges.push(ArchitectureEdge {
            from_module: dependency.from_module,
            to_module: dependency.to_module,
            resolved_to_module: resolved,
            from_path: dependency.from_path,
            line: dependency.line,
            column: dependency.column,
            kind: dependency.kind,
            alias: dependency.alias,
            external: false,
        });
    }

    let status = if problems.is_empty()
        && modules
            .iter()
            .all(|module| module.parse_state == SyntaxParseState::Parsed)
    {
        ArchitectureGraphStatus::Complete
    } else {
        ArchitectureGraphStatus::Incomplete
    };
    ArchitectureGraph {
        status,
        modules,
        edges,
        problems,
    }
}

pub fn evaluate_architecture(
    mut graph: ArchitectureGraph,
    policy: &ArchitecturePolicy,
    now_epoch_seconds: u64,
) -> ArchitectureReport {
    let mut problems = validate_policy(policy, now_epoch_seconds);
    problems.append(&mut graph.problems);
    let module_names = graph
        .modules
        .iter()
        .map(|module| module.name.clone())
        .collect::<BTreeSet<_>>();
    let module_layers = classify_modules(&graph.modules, policy, &mut problems);

    if policy.strict_parse {
        for module in &graph.modules {
            if module.parse_state != SyntaxParseState::Parsed {
                problems.push(problem_at(
                    "architecture.graph.incomplete",
                    &format!(
                        "{} was indexed with parse state {:?}",
                        module.name, module.parse_state
                    ),
                    Some(&module.path),
                    None,
                ));
            }
        }
    }

    for edge in &mut graph.edges {
        let Some(target) = edge.resolved_to_module.clone() else {
            if policy
                .external_modules
                .iter()
                .any(|pattern| pattern_matches(pattern, &edge.to_module))
            {
                edge.external = true;
                continue;
            }
            let (code, message) = if graph.status == ArchitectureGraphStatus::Complete {
                (
                    "architecture.module.unknown",
                    format!(
                        "{} の参照先モジュール {} が見つかりません",
                        edge.from_module, edge.to_module
                    ),
                )
            } else {
                (
                    "architecture.dependency.pending",
                    format!(
                        "探索が完了するまで {} から {} への依存を保留します",
                        edge.from_module, edge.to_module
                    ),
                )
            };
            problems.push(ArchitectureProblem {
                code: code.into(),
                message,
                path: Some(edge.from_path.clone()),
                line: Some(edge.line),
                column: Some(edge.column),
                rule_id: None,
            });
            continue;
        };
        if edge.from_module == target {
            continue;
        }
        let action = matching_action(policy, &edge.from_module, &target, &module_layers);
        if action == ArchitectureRuleAction::Deny
            && active_exception(policy, &edge.from_module, &target, now_epoch_seconds).is_none()
        {
            let rule_id = matching_deny_rule(policy, &edge.from_module, &target, &module_layers);
            problems.push(ArchitectureProblem {
                code: "architecture.dependency.forbidden".into(),
                message: format!(
                    "{} から {} への依存は規則 {} で禁止されています",
                    edge.from_module,
                    target,
                    rule_id.as_deref().unwrap_or("default_action"),
                ),
                path: Some(edge.from_path.clone()),
                line: Some(edge.line),
                column: Some(edge.column),
                rule_id,
            });
        }
    }

    for cycle in dependency_cycles(&graph.edges, &module_names) {
        problems.push(ArchitectureProblem {
            code: "architecture.dependency.cycle".into(),
            message: format!("dependency cycle: {}", cycle.join(" -> ")),
            path: None,
            line: None,
            column: None,
            rule_id: None,
        });
    }

    problems.sort_by(|left, right| {
        left.code
            .cmp(&right.code)
            .then_with(|| left.path.cmp(&right.path))
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| left.message.cmp(&right.message))
    });
    problems.dedup();
    let parsed_file_count = graph
        .modules
        .iter()
        .filter(|module| module.parse_state == SyntaxParseState::Parsed)
        .count();
    let incomplete_file_count = graph.modules.len().saturating_sub(parsed_file_count);
    ArchitectureReport {
        schema: ARCHITECTURE_REPORT_SCHEMA.into(),
        status: if problems.iter().any(|problem| {
            policy.strict_parse
                || !matches!(
                    problem.code.as_str(),
                    "architecture.dependency.pending" | "architecture.graph.incomplete"
                )
        }) {
            ArchitectureDecisionStatus::Fail
        } else {
            ArchitectureDecisionStatus::Pass
        },
        graph_status: graph.status,
        module_count: graph.modules.len(),
        dependency_count: graph.edges.len(),
        parsed_file_count,
        incomplete_file_count,
        problems,
    }
}

fn module_name_for_file(file: &SyntaxIndexFile) -> String {
    file.symbols
        .iter()
        .find(|symbol| symbol.kind == "module")
        .map(|symbol| symbol.qualified_name.clone())
        .or_else(|| {
            file.module_dependencies
                .first()
                .map(|dependency| dependency.from_module.clone())
        })
        .unwrap_or_else(|| {
            file.path
                .trim_end_matches(".reml")
                .replace(['/', '\\'], ".")
        })
}

fn dependency_key(dependency: &SyntaxModuleDependency) -> (&str, &str, &str, u32, u32) {
    (
        dependency.from_module.as_str(),
        dependency.to_module.as_str(),
        dependency.from_path.as_str(),
        dependency.line,
        dependency.column,
    )
}

fn resolve_module(target: &str, modules: &BTreeSet<String>) -> Option<String> {
    let target = target.strip_prefix("package.").unwrap_or(target);
    modules
        .iter()
        .filter(|module| target == module.as_str() || target.starts_with(&format!("{module}.")))
        .max_by_key(|module| module.len())
        .cloned()
}

fn validate_policy(
    policy: &ArchitecturePolicy,
    now_epoch_seconds: u64,
) -> Vec<ArchitectureProblem> {
    let mut problems = Vec::new();
    if policy.schema != ARCHITECTURE_POLICY_SCHEMA {
        problems.push(policy_problem(
            "architecture.policy.invalid",
            "unsupported architecture policy schema",
            None,
        ));
    }
    let mut layer_names = BTreeSet::new();
    for layer in &policy.layers {
        if layer.name.trim().is_empty()
            || layer.modules.is_empty()
            || !layer_names.insert(layer.name.clone())
            || layer.modules.iter().any(|pattern| !valid_pattern(pattern))
        {
            problems.push(policy_problem(
                "architecture.policy.invalid",
                &format!("invalid or duplicate layer {}", layer.name),
                None,
            ));
        }
    }
    let mut rule_ids = BTreeSet::new();
    for rule in &policy.rules {
        if rule.id.trim().is_empty()
            || !rule_ids.insert(rule.id.clone())
            || !valid_selector(&rule.from, &layer_names)
            || !valid_selector(&rule.to, &layer_names)
        {
            problems.push(policy_problem(
                "architecture.policy.invalid",
                &format!("invalid or duplicate rule {}", rule.id),
                Some(&rule.id),
            ));
        }
    }
    let mut exception_ids = BTreeSet::new();
    for exception in &policy.exceptions {
        if exception.id.trim().is_empty()
            || !exception_ids.insert(exception.id.clone())
            || exception.from_module.trim().is_empty()
            || exception.to_module.trim().is_empty()
            || exception.reason.trim().is_empty()
        {
            problems.push(policy_problem(
                "architecture.policy.invalid",
                &format!("invalid or duplicate exception {}", exception.id),
                Some(&exception.id),
            ));
        } else if exception.expires_at_epoch_seconds <= now_epoch_seconds {
            problems.push(policy_problem(
                "architecture.policy.exception_expired",
                &format!("architecture exception {} has expired", exception.id),
                Some(&exception.id),
            ));
        }
    }
    if policy
        .external_modules
        .iter()
        .any(|pattern| !valid_pattern(pattern))
    {
        problems.push(policy_problem(
            "architecture.policy.invalid",
            "external_modules contains an invalid pattern",
            None,
        ));
    }
    problems
}

fn valid_selector(selector: &ArchitectureSelector, layers: &BTreeSet<String>) -> bool {
    match (&selector.layer, &selector.module) {
        (Some(layer), None) => layers.contains(layer),
        (None, Some(module)) => valid_pattern(module),
        _ => false,
    }
}

fn valid_pattern(pattern: &str) -> bool {
    !pattern.trim().is_empty()
        && (!pattern.contains('*')
            || (pattern.ends_with(".*") && pattern.matches('*').count() == 1))
}

fn pattern_matches(pattern: &str, module: &str) -> bool {
    pattern
        .strip_suffix(".*")
        .map_or(pattern == module, |prefix| {
            module == prefix || module.starts_with(&format!("{prefix}."))
        })
}

fn classify_modules(
    modules: &[ArchitectureModule],
    policy: &ArchitecturePolicy,
    problems: &mut Vec<ArchitectureProblem>,
) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    for module in modules {
        let matches = policy
            .layers
            .iter()
            .filter(|layer| {
                layer
                    .modules
                    .iter()
                    .any(|pattern| pattern_matches(pattern, &module.name))
            })
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [layer] => {
                result.insert(module.name.clone(), layer.name.clone());
            }
            [] if !policy.layers.is_empty() => problems.push(problem_at(
                "architecture.module.unclassified",
                &format!("module {} does not match any layer", module.name),
                Some(&module.path),
                None,
            )),
            [_, _, ..] => problems.push(problem_at(
                "architecture.module.ambiguous_layer",
                &format!("module {} matches multiple layers", module.name),
                Some(&module.path),
                None,
            )),
            _ => {}
        }
    }
    result
}

fn selector_matches(
    selector: &ArchitectureSelector,
    module: &str,
    layers: &BTreeMap<String, String>,
) -> bool {
    selector
        .module
        .as_deref()
        .is_some_and(|pattern| pattern_matches(pattern, module))
        || selector
            .layer
            .as_deref()
            .is_some_and(|layer| layers.get(module).is_some_and(|value| value == layer))
}

fn matching_action(
    policy: &ArchitecturePolicy,
    from: &str,
    to: &str,
    layers: &BTreeMap<String, String>,
) -> ArchitectureRuleAction {
    let actions = policy
        .rules
        .iter()
        .filter(|rule| {
            selector_matches(&rule.from, from, layers) && selector_matches(&rule.to, to, layers)
        })
        .map(|rule| rule.action)
        .collect::<Vec<_>>();
    if actions.contains(&ArchitectureRuleAction::Deny) {
        ArchitectureRuleAction::Deny
    } else if actions.contains(&ArchitectureRuleAction::Allow) {
        ArchitectureRuleAction::Allow
    } else {
        match policy.default_action {
            ArchitectureDefaultAction::Allow => ArchitectureRuleAction::Allow,
            ArchitectureDefaultAction::Deny => ArchitectureRuleAction::Deny,
        }
    }
}

fn matching_deny_rule(
    policy: &ArchitecturePolicy,
    from: &str,
    to: &str,
    layers: &BTreeMap<String, String>,
) -> Option<String> {
    policy
        .rules
        .iter()
        .find(|rule| {
            rule.action == ArchitectureRuleAction::Deny
                && selector_matches(&rule.from, from, layers)
                && selector_matches(&rule.to, to, layers)
        })
        .map(|rule| rule.id.clone())
}

fn active_exception<'a>(
    policy: &'a ArchitecturePolicy,
    from: &str,
    to: &str,
    now_epoch_seconds: u64,
) -> Option<&'a ArchitectureException> {
    policy.exceptions.iter().find(|exception| {
        exception.from_module == from
            && exception.to_module == to
            && exception.expires_at_epoch_seconds > now_epoch_seconds
            && !exception.reason.trim().is_empty()
    })
}

fn dependency_cycles(edges: &[ArchitectureEdge], modules: &BTreeSet<String>) -> Vec<Vec<String>> {
    let mut adjacency = BTreeMap::<String, BTreeSet<String>>::new();
    for edge in edges {
        if let Some(target) = &edge.resolved_to_module {
            if edge.from_module != *target
                && modules.contains(&edge.from_module)
                && modules.contains(target)
            {
                adjacency
                    .entry(edge.from_module.clone())
                    .or_default()
                    .insert(target.clone());
            }
        }
    }
    let mut cycles = BTreeSet::new();
    for start in modules {
        let mut path = Vec::new();
        let mut visiting = BTreeSet::new();
        find_cycles(
            start,
            start,
            &adjacency,
            &mut path,
            &mut visiting,
            &mut cycles,
        );
    }
    cycles.into_iter().collect()
}

fn find_cycles(
    start: &str,
    current: &str,
    adjacency: &BTreeMap<String, BTreeSet<String>>,
    path: &mut Vec<String>,
    visiting: &mut BTreeSet<String>,
    cycles: &mut BTreeSet<Vec<String>>,
) {
    if !visiting.insert(current.to_string()) {
        return;
    }
    path.push(current.to_string());
    if let Some(targets) = adjacency.get(current) {
        for target in targets {
            if target == start && path.len() > 1 {
                let mut cycle = path.clone();
                cycle.push(start.to_string());
                cycles.insert(canonical_cycle(cycle));
            } else if !visiting.contains(target) {
                find_cycles(start, target, adjacency, path, visiting, cycles);
            }
        }
    }
    path.pop();
    visiting.remove(current);
}

fn canonical_cycle(mut cycle: Vec<String>) -> Vec<String> {
    cycle.pop();
    let minimum = cycle
        .iter()
        .enumerate()
        .min_by_key(|(_, value)| *value)
        .map(|(index, _)| index)
        .unwrap_or(0);
    cycle.rotate_left(minimum);
    cycle.push(cycle[0].clone());
    cycle
}

fn problem_at(
    code: &str,
    message: &str,
    path: Option<&str>,
    rule_id: Option<&str>,
) -> ArchitectureProblem {
    ArchitectureProblem {
        code: code.into(),
        message: message.into(),
        path: path.map(str::to_string),
        line: None,
        column: None,
        rule_id: rule_id.map(str::to_string),
    }
}

fn policy_problem(code: &str, message: &str, rule_id: Option<&str>) -> ArchitectureProblem {
    problem_at(code, message, None, rule_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{
        extract_project_items_from_ast, SyntaxAstImport, SyntaxAstIndexInput, SyntaxSpan,
    };

    fn indexed(module: &str, imports: &[&str], path: &str) -> SyntaxIndexFile {
        let source = format!("module {module}\n");
        extract_project_items_from_ast(
            &source,
            SyntaxAstIndexInput {
                path: path.into(),
                module_name: module.into(),
                module_span: Some(SyntaxSpan { start: 0, end: 6 }),
                imports: imports
                    .iter()
                    .map(|target| SyntaxAstImport {
                        target: (*target).into(),
                        binding: None,
                        alias: None,
                        kind: "use".into(),
                        span: SyntaxSpan { start: 0, end: 1 },
                    })
                    .collect(),
                symbols: Vec::new(),
            },
        )
    }

    fn layered_policy() -> ArchitecturePolicy {
        ArchitecturePolicy {
            schema: ARCHITECTURE_POLICY_SCHEMA.into(),
            strict_parse: true,
            default_action: ArchitectureDefaultAction::Deny,
            external_modules: vec!["std.*".into()],
            layers: vec![
                ArchitectureLayer {
                    name: "application".into(),
                    modules: vec!["App.*".into()],
                },
                ArchitectureLayer {
                    name: "domain".into(),
                    modules: vec!["Domain.*".into()],
                },
            ],
            rules: vec![ArchitectureRule {
                id: "application-to-domain".into(),
                from: ArchitectureSelector {
                    layer: Some("application".into()),
                    module: None,
                },
                to: ArchitectureSelector {
                    layer: Some("domain".into()),
                    module: None,
                },
                action: ArchitectureRuleAction::Allow,
            }],
            exceptions: Vec::new(),
        }
    }

    #[test]
    fn layered_dependency_passes_and_unknown_fails() {
        let graph = build_project_graph(vec![
            indexed("App.Main", &["Domain.Model", "std.text"], "app.reml"),
            indexed("Domain.Model", &[], "domain.reml"),
        ]);
        let report = evaluate_architecture(graph, &layered_policy(), 100);
        assert_eq!(report.status, ArchitectureDecisionStatus::Pass);

        let graph = build_project_graph(vec![indexed("App.Main", &["Missing.Api"], "app.reml")]);
        let report = evaluate_architecture(graph, &layered_policy(), 100);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.code == "architecture.module.unknown"));
    }

    #[test]
    fn forbidden_cycle_and_incomplete_parse_are_distinct() {
        let mut heuristic = indexed("Domain.Model", &["App.Main"], "domain.reml");
        heuristic.parse_state = SyntaxParseState::Heuristic;
        let graph = build_project_graph(vec![
            indexed("App.Main", &["Domain.Model"], "app.reml"),
            heuristic,
        ]);
        let report = evaluate_architecture(graph, &layered_policy(), 100);
        let codes = report
            .problems
            .iter()
            .map(|problem| problem.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("architecture.dependency.forbidden"));
        assert!(codes.contains("architecture.dependency.cycle"));
        assert!(codes.contains("architecture.graph.incomplete"));
    }

    #[test]
    fn duplicate_module_and_expired_exception_fail_closed() {
        let graph = build_project_graph(vec![
            indexed("App.Main", &["Domain.Model"], "one.reml"),
            indexed("App.Main", &[], "two.reml"),
            indexed("Domain.Model", &[], "domain.reml"),
        ]);
        let mut policy = layered_policy();
        policy.exceptions.push(ArchitectureException {
            id: "temporary".into(),
            from_module: "App.Main".into(),
            to_module: "Domain.Model".into(),
            expires_at_epoch_seconds: 99,
            reason: "migration".into(),
        });
        let report = evaluate_architecture(graph, &policy, 100);
        let codes = report
            .problems
            .iter()
            .map(|problem| problem.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("architecture.module.duplicate"));
        assert!(codes.contains("architecture.policy.exception_expired"));
    }

    #[test]
    fn malformed_selector_is_policy_invalid() {
        let graph = build_project_graph(vec![indexed("App.Main", &[], "app.reml")]);
        let mut policy = layered_policy();
        policy.rules[0].from.module = Some("App.*".into());
        let report = evaluate_architecture(graph, &policy, 100);
        assert!(report
            .problems
            .iter()
            .any(|problem| problem.code == "architecture.policy.invalid"));
    }
}
