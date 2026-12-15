//! Projects one type-checked function into a read-only semantic snapshot.

use reml_analysis_model::canonical_json::canonical_json_bytes;
use reml_contracts::canonical_language_profile::{registry, CANONICAL_LANGUAGE_PROFILE_ID};
use reml_analysis_model::effect_row::{canonicalize_effect_row, compare_effects};
use reml_analysis_model::semantic_query::{
    SemanticDependencyClosure, SemanticDependencyEdge, SemanticDependencyNode, SemanticDigest,
    SemanticFunctionSignature, SemanticParameter, SemanticProducerProfile, SemanticQueryArtifact,
    SemanticQueryContractError, SemanticQueryDigests, SemanticSourceIdentity,
    SEMANTIC_DEPENDENCY_CLOSURE_SCHEMA, SEMANTIC_QUERY_SCHEMA,
};
use reml_contracts::trait_environment::PackageResolutionLock;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::semantics::{mir, typed};
use crate::typeck::TypecheckReport;

#[derive(Debug, thiserror::Error)]
pub enum SemanticQueryError {
    #[error("semantic query requires a successful typecheck")]
    UnpublishableTypecheck,
    #[error("semantic query function was not found: {0}")]
    FunctionNotFound(String),
    #[error("semantic query function selector is ambiguous: {0}")]
    AmbiguousFunction(String),
    #[error("semantic query requires an explicit module header")]
    MissingModuleIdentity,
    #[error("typed/MIR definition identity mismatch for {0}")]
    IdentityMismatch(String),
    #[error("semantic query serialization failed: {0}")]
    Serialization(String),
    #[error("semantic query dependency is unavailable or stale: {0}")]
    StaleDependency(String),
    #[error("semantic query projection is unsupported: {projection}: {reason}")]
    ProjectionUnsupported {
        projection: &'static str,
        reason: String,
    },
    #[error("semantic query contract is invalid: {0}")]
    InvalidContract(#[from] SemanticQueryContractError),
}

/// Builds a snapshot for one function without changing the type-checking results.
pub fn build_function_query(
    report: &TypecheckReport,
    function_selector: &str,
    source: &str,
) -> Result<SemanticQueryArtifact, SemanticQueryError> {
    build_function_query_with_lock(report, function_selector, source, None)
}

/// If a package lock is present, also seals the transitive closure of packages actually referenced.
pub fn build_function_query_with_lock(
    report: &TypecheckReport,
    function_selector: &str,
    source: &str,
    lock: Option<&PackageResolutionLock>,
) -> Result<SemanticQueryArtifact, SemanticQueryError> {
    build_query(report, function_selector, source, lock)
}

fn build_query(
    report: &TypecheckReport,
    function_selector: &str,
    source: &str,
    lock: Option<&PackageResolutionLock>,
) -> Result<SemanticQueryArtifact, SemanticQueryError> {
    if !report.can_publish_mir() {
        return Err(SemanticQueryError::UnpublishableTypecheck);
    }
    let matches = report
        .typed_module
        .functions
        .iter()
        .filter(|function| {
            function.name == function_selector || function.definition.def_id == function_selector
        })
        .collect::<Vec<_>>();
    let typed_function = match matches.as_slice() {
        [] => {
            return Err(SemanticQueryError::FunctionNotFound(
                function_selector.into(),
            ))
        }
        [function] => *function,
        _ => {
            return Err(SemanticQueryError::AmbiguousFunction(
                function_selector.into(),
            ))
        }
    };
    if typed_function.definition.module_id == "<current>" {
        return Err(SemanticQueryError::MissingModuleIdentity);
    }
    let mir_function = report
        .mir
        .functions
        .iter()
        .find(|function| function.definition.as_ref() == Some(&typed_function.definition))
        .ok_or_else(|| SemanticQueryError::IdentityMismatch(function_selector.into()))?;

    let mut resolved_calls = report
        .mir
        .qualified_calls
        .values()
        .filter(|call| {
            call.span.is_some_and(|span| {
                span.start >= typed_function.span.start && span.end <= typed_function.span.end
            })
        })
        .map(|call| normalized_projection(call, "resolved_call"))
        .collect::<Result<Vec<_>, _>>()?;
    sort_values(&mut resolved_calls)?;
    let allocation_summary = serde_json::to_value(mir_function.allocation_summary)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_else(|| "unknown".into());
    let typed_projection = normalized_projection(typed_function, "typed")?;
    let mir_projection = normalized_projection(mir_function, "mir")?;
    let dependency_closure = build_dependency_closure(report, typed_function, lock)?;
    let source_digest = SemanticDigest::seal_source(source);
    let mut effects = typed_function.effects.clone();
    canonicalize_effect_row(&mut effects);
    let mut seen_capabilities = BTreeSet::new();
    let capabilities = typed_function
        .capability_requirements
        .iter()
        .filter(|requirement| seen_capabilities.insert(requirement.id.as_str()))
        .map(|requirement| requirement.id.clone())
        .collect::<Vec<_>>();
    let mut trait_witnesses = typed_function
        .dict_ref_ids
        .iter()
        .map(|id| {
            report
                .typed_module
                .dict_refs
                .iter()
                .find(|reference| reference.id == *id)
                .map(|reference| {
                    reference
                        .witness
                        .as_ref()
                        .map(|witness| witness.impl_identity.clone())
                        .unwrap_or_else(|| reference.impl_id.clone())
                })
                .unwrap_or_else(|| format!("unresolved_dict_ref:{id}"))
        })
        .collect::<Vec<_>>();
    trait_witnesses.sort();
    trait_witnesses.dedup();
    let digests = SemanticQueryDigests {
        source: source_digest.clone(),
        contract_target: seal("contract_target", &typed_function.definition)?,
        typed: seal("typed", &typed_projection)?,
        mir: seal("mir", &mir_projection)?,
        dependency_closure: seal("dependency_closure", &dependency_closure)?,
    };
    let artifact = SemanticQueryArtifact {
        schema: SEMANTIC_QUERY_SCHEMA.into(),
        producer: SemanticProducerProfile {
            language_profile: CANONICAL_LANGUAGE_PROFILE_ID.into(),
            edition: registry().edition,
            compiler: "reml-frontend".into(),
            compiler_version: env!("CARGO_PKG_VERSION").into(),
            mir_schema_version: report.mir.schema_version.into(),
        },
        definition: typed_function.definition.clone(),
        name: typed_function.name.clone(),
        visibility: if typed_function.is_public {
            "public".into()
        } else {
            "private".into()
        },
        source: SemanticSourceIdentity {
            sha256: source_digest.sha256.clone(),
            span_start: typed_function.span.start,
            span_end: typed_function.span.end,
        },
        signature: SemanticFunctionSignature {
            parameters: typed_function
                .params
                .iter()
                .map(|parameter| SemanticParameter {
                    name: parameter.name.clone(),
                    ty: canonical_public_type(&parameter.ty),
                })
                .collect(),
            return_type: canonical_public_type(&typed_function.return_type),
            is_async: typed_function.is_async,
            is_unsafe: typed_function.is_unsafe,
            call_effects: typed_function
                .scheme_id
                .and_then(|id| report.typed_module.schemes.get(id))
                .and_then(|scheme| scheme.callable_type.as_ref())
                .and_then(|ty| ty.call_effects().map(<[_]>::to_vec)),
        },
        effects,
        effect_details: typed_function.effect_details.clone(),
        capabilities,
        allocation_summary,
        trait_witnesses,
        resolved_calls,
        typed_projection,
        mir_projection,
        dependency_closure,
        digests,
    };
    artifact.validate()?;
    Ok(artifact)
}

fn serialize_value(value: &impl serde::Serialize) -> Result<Value, SemanticQueryError> {
    serde_json::to_value(value)
        .map_err(|error| SemanticQueryError::Serialization(error.to_string()))
}

fn seal(domain: &str, value: &impl serde::Serialize) -> Result<SemanticDigest, SemanticQueryError> {
    SemanticDigest::seal(domain, value)
        .map_err(|error| SemanticQueryError::Serialization(error.to_string()))
}

fn normalized_projection(
    value: &impl serde::Serialize,
    projection: &'static str,
) -> Result<Value, SemanticQueryError> {
    let mut value = serialize_value(value)?;
    if let Some(reason) = unsupported_projection_reason(&value) {
        return Err(SemanticQueryError::ProjectionUnsupported { projection, reason });
    }
    normalize_projection_value(&mut value, None)?;
    Ok(value)
}

fn unsupported_projection_reason(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => {
            if object.get("kind").and_then(Value::as_str) == Some("unknown") {
                return Some("unknown expression kind".into());
            }
            if object.get("ty").and_then(Value::as_str) == Some("Unknown") {
                return Some("unknown type".into());
            }
            object.values().find_map(unsupported_projection_reason)
        }
        Value::Array(values) => values.iter().find_map(unsupported_projection_reason),
        _ => None,
    }
}

fn normalize_projection_value(
    value: &mut Value,
    field: Option<&str>,
) -> Result<(), SemanticQueryError> {
    match value {
        Value::Object(object) => {
            for ignored in [
                "span",
                "annotation",
                "return_annotation",
                "allocation_body_sha256",
                "scheme_id",
                "dict_ref_ids",
                "stable_id",
            ] {
                object.remove(ignored);
            }
            if object.contains_key("value") && object.contains_key("base") {
                object.remove("raw");
                object.remove("base");
            }
            for (key, child) in object.iter_mut() {
                normalize_projection_value(child, Some(key))?;
            }
        }
        Value::Array(values) => {
            for child in values.iter_mut() {
                normalize_projection_value(child, field)?;
            }
            if matches!(
                field,
                Some(
                    "effects"
                        | "declared_effects"
                        | "declared_upper_bound"
                        | "inferred_effects"
                        | "dsl_allowed_effects"
                )
            ) && values.iter().all(Value::is_string)
            {
                values.sort_unstable_by(|left, right| {
                    compare_effects(
                        left.as_str().unwrap_or_default(),
                        right.as_str().unwrap_or_default(),
                    )
                });
                values.dedup();
            } else if field.is_some_and(is_set_semantics_field) {
                sort_values(values)?;
                values.dedup();
            }
        }
        Value::String(text) if field.is_some_and(is_type_field) => {
            *text = canonical_public_type(text);
        }
        _ => {}
    }
    Ok(())
}

fn is_set_semantics_field(field: &str) -> bool {
    matches!(
        field,
        "attributes"
            | "effects"
            | "allocation_evidence"
            | "requirements"
            | "impl_candidates"
            | "trait_arguments"
    )
}

fn is_type_field(field: &str) -> bool {
    matches!(
        field,
        "ty" | "return_type" | "self_type" | "result_type" | "receiver_ty"
    )
}

fn sort_values(values: &mut [Value]) -> Result<(), SemanticQueryError> {
    let mut keyed = values
        .iter()
        .map(|value| {
            canonical_json_bytes(value)
                .map(|bytes| (bytes, value.clone()))
                .map_err(|error| SemanticQueryError::Serialization(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    for (slot, (_, value)) in values.iter_mut().zip(keyed) {
        *slot = value;
    }
    Ok(())
}

fn build_dependency_closure(
    report: &TypecheckReport,
    root: &typed::TypedFunction,
    lock: Option<&PackageResolutionLock>,
) -> Result<SemanticDependencyClosure, SemanticQueryError> {
    if let Some(lock) = lock {
        lock.validate()
            .map_err(|error| SemanticQueryError::StaleDependency(error.to_string()))?;
    }
    let typed_by_id = report
        .typed_module
        .functions
        .iter()
        .map(|function| (function.definition.def_id.clone(), function))
        .collect::<BTreeMap<_, _>>();
    let typed_by_name = report
        .typed_module
        .functions
        .iter()
        .map(|function| (function.name.clone(), function))
        .collect::<BTreeMap<_, _>>();
    let mir_by_id = report
        .mir
        .functions
        .iter()
        .filter_map(|function| {
            function
                .definition
                .as_ref()
                .map(|identity| (identity.def_id.clone(), function))
        })
        .collect::<BTreeMap<_, _>>();
    let mut nodes = BTreeMap::<String, SemanticDependencyNode>::new();
    let mut edges = Vec::new();
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::from([root.definition.def_id.clone()]);

    while let Some(caller_id) = queue.pop_front() {
        if !visited.insert(caller_id.clone()) {
            continue;
        }
        let typed_function = typed_by_id.get(&caller_id).ok_or_else(|| {
            SemanticQueryError::StaleDependency(format!("missing Typed definition: {caller_id}"))
        })?;
        let mir_function = mir_by_id.get(&caller_id).ok_or_else(|| {
            SemanticQueryError::StaleDependency(format!("missing MIR definition: {caller_id}"))
        })?;

        for callee_name in direct_local_callees(mir_function) {
            let Some(callee) = typed_by_name.get(&callee_name) else {
                continue;
            };
            let callee_id = callee.definition.def_id.clone();
            edges.push(SemanticDependencyEdge {
                from: caller_id.clone(),
                to: callee_id.clone(),
                kind: "local_call".into(),
            });
            if callee_id != root.definition.def_id {
                let callee_mir = mir_by_id.get(&callee_id).ok_or_else(|| {
                    SemanticQueryError::StaleDependency(format!(
                        "missing MIR local dependency: {callee_id}"
                    ))
                })?;
                let projection = serde_json::json!({
                    "typed": normalized_projection(*callee, "typed_dependency")?,
                    "mir": normalized_projection(*callee_mir, "mir_dependency")?,
                });
                insert_node(
                    &mut nodes,
                    SemanticDependencyNode {
                        id: callee_id.clone(),
                        kind: "local_definition".into(),
                        sha256: seal("dependency_node", &projection)?.sha256,
                    },
                )?;
            }
            queue.push_back(callee_id);
        }

        add_primitive_dependencies(&caller_id, mir_function, &mut nodes, &mut edges)?;
        add_witness_dependencies(
            report,
            typed_function,
            &caller_id,
            lock,
            &mut nodes,
            &mut edges,
        )?;
        let dispatch_targets = add_resolved_call_dependencies(
            report,
            typed_function,
            &caller_id,
            lock,
            &typed_by_id,
            &mir_by_id,
            &root.definition.def_id,
            &mut nodes,
            &mut edges,
        )?;
        queue.extend(dispatch_targets);
    }

    let mut closure = SemanticDependencyClosure {
        schema: SEMANTIC_DEPENDENCY_CLOSURE_SCHEMA.into(),
        status: "complete".into(),
        root: root.definition.def_id.clone(),
        nodes: nodes.into_values().collect(),
        edges,
    };
    closure.canonicalize();
    Ok(closure)
}

fn direct_local_callees(function: &mir::MirFunction) -> BTreeSet<String> {
    function
        .exprs
        .iter()
        .filter_map(|expression| match &expression.kind {
            mir::MirExprKind::Call { callee, .. } => {
                function
                    .exprs
                    .get(*callee)
                    .and_then(|callee| match &callee.kind {
                        mir::MirExprKind::Identifier { ident } => Some(ident.name.clone()),
                        _ => None,
                    })
            }
            _ => None,
        })
        .collect()
}

fn add_primitive_dependencies(
    caller_id: &str,
    function: &mir::MirFunction,
    nodes: &mut BTreeMap<String, SemanticDependencyNode>,
    edges: &mut Vec<SemanticDependencyEdge>,
) -> Result<(), SemanticQueryError> {
    for expression in &function.exprs {
        for (kind, value) in [
            (
                "std_api",
                expression.std_api_id.as_ref().map(serialize_value),
            ),
            (
                "runtime_call",
                expression.runtime_call_id.as_ref().map(serialize_value),
            ),
        ] {
            let Some(value) = value else { continue };
            let value = value?;
            let digest = seal("dependency_node", &value)?.sha256;
            let id = format!("{kind}:{digest}");
            insert_node(
                nodes,
                SemanticDependencyNode {
                    id: id.clone(),
                    kind: kind.into(),
                    sha256: digest,
                },
            )?;
            edges.push(SemanticDependencyEdge {
                from: caller_id.into(),
                to: id,
                kind: kind.into(),
            });
        }
    }
    Ok(())
}

fn add_witness_dependencies(
    report: &TypecheckReport,
    function: &typed::TypedFunction,
    caller_id: &str,
    lock: Option<&PackageResolutionLock>,
    nodes: &mut BTreeMap<String, SemanticDependencyNode>,
    edges: &mut Vec<SemanticDependencyEdge>,
) -> Result<(), SemanticQueryError> {
    for reference_id in &function.dict_ref_ids {
        let reference = report
            .typed_module
            .dict_refs
            .iter()
            .find(|reference| reference.id == *reference_id)
            .ok_or_else(|| {
                SemanticQueryError::StaleDependency(format!(
                    "missing trait witness reference: {reference_id}"
                ))
            })?;
        let value = normalized_projection(reference, "trait_witness")?;
        let digest = seal("dependency_node", &value)?.sha256;
        let witness_id = reference
            .witness
            .as_ref()
            .map(|witness| witness.impl_identity.as_str())
            .unwrap_or(reference.impl_id.as_str());
        let id = format!("trait_witness:{witness_id}");
        insert_node(
            nodes,
            SemanticDependencyNode {
                id: id.clone(),
                kind: "trait_witness".into(),
                sha256: digest,
            },
        )?;
        edges.push(SemanticDependencyEdge {
            from: caller_id.into(),
            to: id,
            kind: "trait_witness".into(),
        });
        if let Some(witness) = &reference.witness {
            if lock.is_some_and(|lock| {
                lock.packages
                    .iter()
                    .any(|node| node.identity.canonical_id() == witness.trait_definition_package)
            }) {
                add_package_closure(
                    caller_id,
                    &witness.trait_definition_package,
                    lock,
                    nodes,
                    edges,
                )?;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_resolved_call_dependencies(
    report: &TypecheckReport,
    function: &typed::TypedFunction,
    caller_id: &str,
    lock: Option<&PackageResolutionLock>,
    local_definitions: &BTreeMap<String, &typed::TypedFunction>,
    local_mir: &BTreeMap<String, &mir::MirFunction>,
    root_id: &str,
    nodes: &mut BTreeMap<String, SemanticDependencyNode>,
    edges: &mut Vec<SemanticDependencyEdge>,
) -> Result<Vec<String>, SemanticQueryError> {
    let mut dispatch_targets = Vec::new();
    for call in report.mir.qualified_calls.values().filter(|call| {
        call.span
            .is_some_and(|span| span.start >= function.span.start && span.end <= function.span.end)
    }) {
        let Some(identity) = &call.identity else {
            return Err(SemanticQueryError::StaleDependency(
                "qualified call has no resolved identity".into(),
            ));
        };
        let local_target = local_definitions
            .get(&identity.def_id)
            .copied()
            .or_else(|| {
                local_definitions.values().copied().find(|candidate| {
                    candidate.name == identity.def_id
                        || candidate
                            .definition
                            .def_id
                            .ends_with(&format!("::{}", identity.def_id))
                })
            });
        if let Some(local_target) = local_target {
            let target_id = local_target.definition.def_id.clone();
            edges.push(SemanticDependencyEdge {
                from: caller_id.into(),
                to: target_id.clone(),
                kind: "local_call".into(),
            });
            if target_id != root_id {
                let target_mir = local_mir.get(&target_id).ok_or_else(|| {
                    SemanticQueryError::StaleDependency(format!(
                        "missing MIR dispatch dependency: {target_id}"
                    ))
                })?;
                let projection = serde_json::json!({
                    "typed": normalized_projection(local_target, "typed_dependency")?,
                    "mir": normalized_projection(*target_mir, "mir_dependency")?,
                });
                insert_node(
                    nodes,
                    SemanticDependencyNode {
                        id: target_id.clone(),
                        kind: "local_definition".into(),
                        sha256: seal("dependency_node", &projection)?.sha256,
                    },
                )?;
            }
            dispatch_targets.push(target_id);
            continue;
        }
        let value = normalized_projection(identity.as_ref(), "resolved_call_identity")?;
        let digest = seal("dependency_node", &value)?.sha256;
        let id = format!("resolved_call:{}", identity.def_id);
        insert_node(
            nodes,
            SemanticDependencyNode {
                id: id.clone(),
                kind: "resolved_call".into(),
                sha256: digest,
            },
        )?;
        edges.push(SemanticDependencyEdge {
            from: caller_id.into(),
            to: id,
            kind: "resolved_call".into(),
        });
        if identity.package_id != function.definition.package_id
            && identity.package_id != "workspace"
        {
            add_package_closure(caller_id, &identity.package_id, lock, nodes, edges)?;
        }
    }
    Ok(dispatch_targets)
}

fn add_package_closure(
    caller_id: &str,
    package_id: &str,
    lock: Option<&PackageResolutionLock>,
    nodes: &mut BTreeMap<String, SemanticDependencyNode>,
    edges: &mut Vec<SemanticDependencyEdge>,
) -> Result<(), SemanticQueryError> {
    let lock = lock.ok_or_else(|| {
        SemanticQueryError::StaleDependency(format!(
            "package dependency is not sealed by a lock: {package_id}"
        ))
    })?;
    let packages = lock
        .packages
        .iter()
        .map(|node| (node.identity.canonical_id(), node))
        .collect::<BTreeMap<_, _>>();
    let mut queue = VecDeque::from([(caller_id.to_string(), package_id.to_string())]);
    let mut visited = BTreeSet::new();
    while let Some((from, current)) = queue.pop_front() {
        let Some(node) = packages.get(&current) else {
            return Err(SemanticQueryError::StaleDependency(format!(
                "package is absent from lock: {current}"
            )));
        };
        edges.push(SemanticDependencyEdge {
            from,
            to: current.clone(),
            kind: "package_dependency".into(),
        });
        insert_node(
            nodes,
            SemanticDependencyNode {
                id: current.clone(),
                kind: "package".into(),
                sha256: node.artifact_sha256.clone(),
            },
        )?;
        if !visited.insert(current.clone()) {
            continue;
        }
        for dependency in &node.dependencies {
            queue.push_back((current.clone(), dependency.clone()));
        }
    }
    Ok(())
}

fn insert_node(
    nodes: &mut BTreeMap<String, SemanticDependencyNode>,
    node: SemanticDependencyNode,
) -> Result<(), SemanticQueryError> {
    if let Some(existing) = nodes.get(&node.id) {
        if existing != &node {
            return Err(SemanticQueryError::StaleDependency(format!(
                "conflicting dependency identity: {}",
                node.id
            )));
        }
        return Ok(());
    }
    nodes.insert(node.id.clone(), node);
    Ok(())
}

pub(crate) fn canonical_public_type(label: &str) -> String {
    let mut output = String::with_capacity(label.len());
    let mut token = String::new();
    for character in label.chars().chain(std::iter::once('\0')) {
        if character.is_alphanumeric() || character == '_' {
            token.push(character);
            continue;
        }
        if !token.is_empty() {
            output.push_str(canonical_type_token(&token));
            token.clear();
        }
        if character != '\0' {
            output.push(character);
        }
    }
    output
}

fn canonical_type_token(token: &str) -> &str {
    match token {
        "Int" | "i64" => "Int64",
        "UInt" | "u64" => "UInt64",
        "Float" | "f64" => "Float64",
        "i8" => "Int8",
        "i16" => "Int16",
        "i32" => "Int32",
        "u8" => "UInt8",
        "u16" => "UInt16",
        "u32" => "UInt32",
        "f32" => "Float32",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ParserDriver;
    use crate::semantics::typed::{TypedExprKind, TypedMatchCoverage, TypedMatchCoverageDomain};
    use crate::typeck::{TypecheckConfig, TypecheckDriver};
    use reml_contracts::trait_environment::{
        PackageIdentity, ResolvedDependencyEdge, ResolvedPackageNode,
        PACKAGE_RESOLUTION_LOCK_SCHEMA,
    };

    #[test]
    fn builds_query_without_mutating_typecheck_output() {
        let source = "module demo.query\nfn answer(value: Int64) -> Int64 = value";
        let parsed = ParserDriver::parse(source);
        let before = parsed.value.as_ref().expect("AST");
        let report = TypecheckDriver::infer_module(Some(before), &TypecheckConfig::default());
        let original = serde_json::to_value(&report.typed_module).expect("typed JSON");
        let query = build_function_query(&report, "answer", source).expect("semantic query");
        assert_eq!(query.schema, SEMANTIC_QUERY_SCHEMA);
        assert_eq!(query.definition.module_id, "demo.query");
        assert_eq!(query.definition.def_id, "workspace::demo.query::answer");
        assert_eq!(query.signature.parameters[0].ty, "Int64");
        assert_eq!(
            original,
            serde_json::to_value(&report.typed_module).expect("typed JSON")
        );
    }

    #[test]
    fn rejects_source_without_module_identity() {
        let source = "fn answer() = 42";
        let parsed = ParserDriver::parse(source);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(matches!(
            build_function_query(&report, "answer", source),
            Err(SemanticQueryError::MissingModuleIdentity)
        ));
    }

    #[test]
    fn canonical_and_compatibility_types_share_semantic_digests() {
        let canonical = "module demo.query\nfn helper(value: Int64) -> Int64 = value\nfn answer(value: Int64) -> Int64 = helper(value)";
        let compatibility = "module demo.query\nfn helper(value: Int) -> Int = value\nfn answer(value: Int) -> Int = helper(value)";
        let canonical_query = query_for(canonical, "answer");
        let compatibility_query = query_for(compatibility, "answer");

        assert_eq!(canonical_query.definition, compatibility_query.definition);
        assert_eq!(
            canonical_query.digests.typed,
            compatibility_query.digests.typed
        );
        assert_eq!(canonical_query.digests.mir, compatibility_query.digests.mir);
        assert_eq!(
            canonical_query.digests.dependency_closure,
            compatibility_query.digests.dependency_closure
        );
        assert_ne!(
            canonical_query.digests.source,
            compatibility_query.digests.source
        );
        assert!(canonical_query
            .dependency_closure
            .nodes
            .iter()
            .any(|node| node.kind == "local_definition"));
    }

    #[test]
    fn finite_sum_match_carries_a_sealed_exhaustiveness_witness() {
        let source = "module demo.query\ntype Token = | Number(Int64) | Empty\nfn classify(token: Token) -> Int64 { match token with | Number(_) -> 1 | Token.Empty -> 0 }";
        let parsed = ParserDriver::parse(source);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(report.violations.is_empty(), "{:?}", report.violations);
        let coverage = match_coverage(&report, "classify");
        assert_eq!(coverage.schema, "reml.match-coverage/1");
        assert_eq!(coverage.domain, TypedMatchCoverageDomain::FiniteSum);
        assert_eq!(coverage.nominal_identity.as_deref(), Some("Token"));
        assert_eq!(coverage.constructors, ["Number", "Empty"]);
        assert!(coverage.exhaustive);
        assert!(coverage.missing_constructors.is_empty());
        assert_eq!(coverage.arms[0].constructors, ["Number"]);
        assert_eq!(coverage.arms[1].constructors, ["Empty"]);
        assert!(coverage.match_id.ends_with("::classify#match:0"));
        assert_eq!(coverage.coverage_sha256.len(), 64);
        let mir_coverage = report
            .mir
            .functions
            .iter()
            .find(|function| function.name == "classify")
            .and_then(|function| {
                function
                    .exprs
                    .iter()
                    .find_map(|expression| match &expression.kind {
                        mir::MirExprKind::Match { lowering, .. } => Some(&lowering.coverage),
                        _ => None,
                    })
            })
            .expect("MIR coverage witness");
        assert_eq!(mir_coverage.coverage_sha256, coverage.coverage_sha256);
    }

    #[test]
    fn match_witness_is_format_stable_and_pattern_order_invalidates_digests() {
        let compact = "module demo.query\ntype Token = | Number(Int64) | Empty\nfn classify(token: Token) -> Int64 { match token with | Number(_) -> 1 | Token.Empty -> 0 }";
        let formatted = "module demo.query\n\ntype Token =\n  | Number(Int64)\n  | Empty\n\nfn classify(token: Token) -> Int64 {\n  match token with\n    | Number(_) -> 1\n    | Token.Empty -> 0\n}\n";
        let reordered = "module demo.query\ntype Token = | Number(Int64) | Empty\nfn classify(token: Token) -> Int64 { match token with | Token.Empty -> 0 | Number(_) -> 1 }";
        let compact_report = report_for(compact);
        let formatted_report = report_for(formatted);
        let reordered_report = report_for(reordered);
        assert_eq!(
            match_coverage(&compact_report, "classify").match_id,
            match_coverage(&formatted_report, "classify").match_id
        );
        assert_eq!(
            match_coverage(&compact_report, "classify").coverage_sha256,
            match_coverage(&formatted_report, "classify").coverage_sha256
        );
        assert_ne!(
            match_coverage(&compact_report, "classify").coverage_sha256,
            match_coverage(&reordered_report, "classify").coverage_sha256
        );
        let compact_query = build_function_query(&compact_report, "classify", compact).unwrap();
        let formatted_query =
            build_function_query(&formatted_report, "classify", formatted).unwrap();
        let reordered_query =
            build_function_query(&reordered_report, "classify", reordered).unwrap();
        assert_eq!(compact_query.digests.typed, formatted_query.digests.typed);
        assert_eq!(compact_query.digests.mir, formatted_query.digests.mir);
        assert_ne!(compact_query.digests.typed, reordered_query.digests.typed);
        assert_ne!(compact_query.digests.mir, reordered_query.digests.mir);
    }

    #[test]
    fn missing_and_unsupported_match_domains_remain_explicit() {
        let missing = report_for("module demo.query\ntype Token = | Number(Int64) | Empty\nfn classify(token: Token) -> Int64 { match token with | Number(_) -> 1 }");
        let missing_coverage = match_coverage(&missing, "classify");
        assert!(!missing_coverage.exhaustive);
        assert_eq!(missing_coverage.missing_constructors, ["Empty"]);
        assert!(missing
            .violations
            .iter()
            .any(|violation| violation.code == "pattern.exhaustiveness.missing"));

        let unsupported = report_for("module demo.query\nfn classify(value: Int64) -> Int64 { match value with | 0 -> 0 | _ -> 1 }");
        assert_eq!(
            match_coverage(&unsupported, "classify").domain,
            TypedMatchCoverageDomain::Unsupported
        );
    }

    #[test]
    fn schema_staleness_and_projection_unsupported_are_distinct() {
        let source = "module demo.query\nfn answer() = 42";
        let parsed = ParserDriver::parse(source);
        let mut report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        let query = build_function_query(&report, "answer", source).expect("query");

        let mut wrong_schema = query.clone();
        wrong_schema.schema = "reml.semantic-query/0".into();
        assert!(matches!(
            wrong_schema.validate(),
            Err(SemanticQueryContractError::SchemaMismatch(_))
        ));

        let mut stale = query;
        stale.dependency_closure.root.push_str("::stale");
        assert!(matches!(
            stale.validate(),
            Err(SemanticQueryContractError::StaleDependency(_))
        ));

        report.mir.functions[0].exprs[0].kind = mir::MirExprKind::Unknown;
        assert!(matches!(
            build_function_query(&report, "answer", source),
            Err(SemanticQueryError::ProjectionUnsupported {
                projection: "mir",
                ..
            })
        ));
    }

    #[test]
    fn referenced_package_expands_to_transitive_locked_closure() {
        let source = r#"module demo.query
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn answer() -> Int64 { Show::show(42) }"#;
        let parsed = ParserDriver::parse(source);
        let mut report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        let direct = package("direct", 'd');
        let transitive = package("transitive", 'e');
        let direct_id = direct.canonical_id();
        let transitive_id = transitive.canonical_id();
        let identity = report
            .mir
            .qualified_calls
            .values_mut()
            .find_map(|call| call.identity.as_deref_mut())
            .expect("resolved call");
        identity.package_id = direct_id.clone();
        identity.def_id = "external::Show::show".into();
        let lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root: package("root", 'a'),
            direct_dependencies: vec![ResolvedDependencyEdge {
                import_alias: "direct".into(),
                package_id: direct_id.clone(),
            }],
            packages: vec![
                ResolvedPackageNode {
                    identity: direct,
                    artifact_sha256: "1".repeat(64),
                    dependencies: vec![transitive_id.clone()],
                    reexported_packages: Vec::new(),
                },
                ResolvedPackageNode {
                    identity: transitive,
                    artifact_sha256: "2".repeat(64),
                    dependencies: Vec::new(),
                    reexported_packages: Vec::new(),
                },
            ],
        };

        assert!(matches!(
            build_function_query(&report, "answer", source),
            Err(SemanticQueryError::StaleDependency(_))
        ));
        let query = build_function_query_with_lock(&report, "answer", source, Some(&lock))
            .expect("locked query");
        assert!(query
            .dependency_closure
            .nodes
            .iter()
            .any(|node| node.id == direct_id && node.sha256 == "1".repeat(64)));
        assert!(query
            .dependency_closure
            .nodes
            .iter()
            .any(|node| node.id == transitive_id && node.sha256 == "2".repeat(64)));
    }

    fn package(name: &str, checksum: char) -> PackageIdentity {
        PackageIdentity {
            name: name.into(),
            resolved_version: "1.0.0".into(),
            source_identity: format!("fixture:{name}"),
            checksum_sha256: checksum.to_string().repeat(64),
        }
    }

    fn query_for(source: &str, function: &str) -> SemanticQueryArtifact {
        let report = report_for(source);
        build_function_query(&report, function, source).expect("semantic query")
    }

    #[test]
    fn effect_details_separate_declared_bound_and_body_effects() {
        let source = r#"
module Review.Effects

fn log_value(value: Int) -> Int !{panic, io} {
  println("value")
  value
}

fn call_log(value: Int) -> Int !{ffi, io.async, unsafe, panic, mut, io} {
  log_value(value)
}

fn empty_bound() -> Int !{} = 1
fn no_bound() -> Int = 1
"#;
        let report = report_for(source);
        let query = build_function_query(&report, "log_value", source).unwrap();
        assert_eq!(query.effects, ["io", "panic"]);
        let details = query.effect_details.unwrap();
        assert_eq!(details.declared_upper_bound.unwrap(), ["io", "panic"]);
        assert_eq!(details.inferred_effects, ["io"]);
        assert!(details.inference_complete);

        let mut caller = build_function_query(&report, "call_log", source).unwrap();
        assert_eq!(
            caller.effects,
            ["mut", "io", "panic", "unsafe", "ffi", "io.async"]
        );
        assert_eq!(
            caller.signature.call_effects.as_ref(),
            Some(&caller.effects)
        );
        let details = caller.effect_details.as_mut().unwrap();
        assert_eq!(details.inferred_effects, ["io", "panic"]);
        details.inferred_effects.clear();
        assert!(caller.validate().is_err());
        let infer_bound = |name| {
            build_function_query(&report, name, source)
                .unwrap()
                .effect_details
                .unwrap()
                .declared_upper_bound
        };
        assert_eq!(infer_bound("empty_bound"), Some(Vec::new()));
        assert_eq!(infer_bound("no_bound"), None);
    }

    #[test]
    fn callable_values_keep_their_effects_and_ambiguous_choices_do_not_claim_a_row() {
        let source = r#"
module Review.CallableEffects

fn identity<T>(value: T) -> T = value

fn announce(value: Int) -> Int !{io} {
  println("value")
  value
}

fn quiet(value: Int) -> Int !{} = value
fn retain() = identity(announce)
fn choose(flag: Bool) = if flag { announce } else { quiet }
fn invoke() -> Int !{io} {
  let handlers = {call: announce}
  handlers.call(7)
}
"#;
        let report = report_for(source);
        assert!(report.is_success(), "{:?}", report.violations);
        let callable_for = |name| {
            let function = report
                .typed_module
                .functions
                .iter()
                .find(|function| function.name == name)
                .unwrap();
            report.typed_module.schemes[function.scheme_id.unwrap()]
                .callable_type
                .as_ref()
                .unwrap()
        };
        let retained = serde_json::to_value(callable_for("retain")).unwrap();
        assert_eq!(
            retained["result"]["call_effects"],
            serde_json::json!(["io"])
        );
        let choice = serde_json::to_value(callable_for("choose")).unwrap();
        assert_eq!(choice["result"]["kind"], "arrow");
        assert!(choice["result"].get("call_effects").is_none());
        let mut query = build_function_query(&report, "invoke", source).unwrap();
        assert_eq!(query.signature.call_effects.as_ref().unwrap(), &["io"]);
        assert_eq!(
            query.effect_details.as_ref().unwrap().inferred_effects,
            ["io"]
        );
        query.signature.call_effects = Some(Vec::new());
        assert!(query.validate().is_err());
    }

    fn report_for(source: &str) -> TypecheckReport {
        let parsed = ParserDriver::parse(source);
        TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
    }

    fn match_coverage<'a>(report: &'a TypecheckReport, function: &str) -> &'a TypedMatchCoverage {
        let function = report
            .typed_module
            .functions
            .iter()
            .find(|candidate| candidate.name == function)
            .expect("typed function");
        match &function.body.kind {
            TypedExprKind::Match { coverage, .. } => coverage,
            TypedExprKind::Block {
                tail: Some(tail), ..
            } => match &tail.kind {
                TypedExprKind::Match { coverage, .. } => coverage,
                _ => panic!("tail match"),
            },
            _ => panic!("function match body"),
        }
    }
}
