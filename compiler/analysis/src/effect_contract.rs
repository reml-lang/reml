//! Builds effect row contracts from the current typed AST and MIR.

use crate::typeck::TypecheckReport;
use crate::{
    semantics::{mir::MirExprKind, typed::TypedExprKind},
    typeck::visit_typed_expr,
};
use reml_analysis_model::effect_contract::{EffectContractArtifact, EffectContractError};
use reml_analysis_model::effect_outcome::{
    EffectOutcomeArtifact, EffectOutcomeError, EffectOutcomeKind, EffectOutcomeSite,
    EffectOutcomeSource, EFFECT_OUTCOME_SCHEMA,
};
use reml_analysis_model::handler_completeness::{
    ExpectedHandlerOperation, HandlerCompletenessArtifact, HandlerCompletenessEntry,
    HandlerCompletenessError, HandlerOperationBinding, HANDLER_COMPLETENESS_SCHEMA,
};
use reml_analysis_model::handler_residual::{
    HandlerResidualArtifact, HandlerResidualEntry, HandlerResidualError, HANDLER_RESIDUAL_SCHEMA,
};
use reml_analysis_model::semantic_query::{ContractTarget, SemanticQueryArtifact};
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, thiserror::Error)]
pub enum EffectContractLoweringError {
    #[error("effect contract artifact is invalid: {0}")]
    InvalidArtifact(#[from] EffectContractError),
    #[error("Semantic Query is invalid: {0}")]
    InvalidQuery(String),
    #[error("effect contract target function is absent")]
    TargetFunctionMissing,
    #[error("Typed and MIR effect rows disagree")]
    TypedMirMismatch,
    #[error("Semantic Query effect row disagrees with current Typed authority")]
    QueryMismatch,
    #[error("candidate effect contract differs from current frontend authority")]
    CurrentAuthorityMismatch,
    #[error("effect outcome artifact is invalid: {0}")]
    InvalidOutcome(#[from] EffectOutcomeError),
    #[error("effect outcome site ordinal overflow")]
    OutcomeOrdinalOverflow,
    #[error("candidate effect outcome differs from current frontend authority")]
    CurrentOutcomeAuthorityMismatch,
    #[error("handler completeness artifact is invalid: {0}")]
    InvalidHandlerCompleteness(#[from] HandlerCompletenessError),
    #[error("handler completeness target contains an unsupported or malformed handler")]
    MalformedHandler,
    #[error("nested handler inside an operation body is not yet a closed completeness boundary")]
    NestedHandlerUnsupported,
    #[error("Typed and MIR handlers disagree")]
    TypedMirHandlerMismatch,
    #[error("handler ordinal overflow")]
    HandlerOrdinalOverflow,
    #[error("candidate handler completeness differs from current frontend authority")]
    CurrentHandlerAuthorityMismatch,
    #[error("handler residual artifact is invalid: {0}")]
    InvalidHandlerResidual(#[from] HandlerResidualError),
    #[error("candidate handler residual differs from current frontend authority")]
    CurrentHandlerResidualAuthorityMismatch,
}

pub fn lower_handler_residual(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    effect_contract: &EffectContractArtifact,
    completeness: &HandlerCompletenessArtifact,
) -> Result<HandlerResidualArtifact, EffectContractLoweringError> {
    validate_current_handler_completeness(report, query, effect_contract, completeness)?;
    let typed = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.definition == query.definition)
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;
    let mut typed_handlers = Vec::new();
    visit_typed_expr(&typed.body, &mut |expression| {
        if let TypedExprKind::Handle { target, handler } = &expression.kind {
            typed_handlers.push((expression.span, (**target).clone(), handler.clone()));
        }
    });
    typed_handlers.sort_by_key(|(span, _, _)| (span.start, span.end));

    let mut captured_sites = HashSet::new();
    let mut handlers = Vec::new();
    for (index, (_, target, handler)) in typed_handlers.into_iter().enumerate() {
        let effect_name = handler.name.name.to_ascii_lowercase();
        let target_usages = typed_perform_usages(&target);
        let target_effects = target_usages
            .iter()
            .map(|(operation, _)| operation.clone())
            .collect::<BTreeSet<_>>();
        let captured_effects = target_usages
            .iter()
            .filter(|(operation, span)| {
                let captured = operation
                    .split_once("::")
                    .is_some_and(|(effect, _)| effect == effect_name);
                if captured {
                    captured_sites.insert((span.start, span.end));
                }
                captured
            })
            .map(|(operation, _)| operation.clone())
            .collect::<BTreeSet<_>>();
        let clause_effects = handler
            .entries
            .iter()
            .flat_map(|entry| match entry {
                crate::semantics::typed::TypedHandlerEntry::Operation { body, .. }
                | crate::semantics::typed::TypedHandlerEntry::Return { body, .. } => {
                    typed_perform_usages(body)
                }
            })
            .map(|(operation, _)| operation)
            .collect::<BTreeSet<_>>();
        let residual_effects = target_effects
            .difference(&captured_effects)
            .cloned()
            .chain(clause_effects.iter().cloned())
            .collect::<BTreeSet<_>>();
        handlers.push(HandlerResidualEntry {
            ordinal: u32::try_from(index)
                .map_err(|_| EffectContractLoweringError::HandlerOrdinalOverflow)?,
            effect_name,
            target_effects: target_effects.into_iter().collect(),
            captured_effects: captured_effects.into_iter().collect(),
            clause_effects: clause_effects.into_iter().collect(),
            residual_effects: residual_effects.into_iter().collect(),
        });
    }
    let function_residual_effects = typed_perform_usages(&typed.body)
        .into_iter()
        .filter(|(_, span)| !captured_sites.contains(&(span.start, span.end)))
        .map(|(operation, _)| operation)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut artifact = HandlerResidualArtifact {
        schema: HANDLER_RESIDUAL_SCHEMA.into(),
        target: effect_contract.target.clone(),
        typed_sha256: effect_contract.typed_sha256.clone(),
        mir_sha256: effect_contract.mir_sha256.clone(),
        effect_contract_sha256: effect_contract.effect_contract_sha256.clone(),
        handler_completeness_sha256: completeness.handler_completeness_sha256.clone(),
        handlers,
        function_residual_effects,
        handler_residual_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate()?;
    Ok(artifact)
}

fn typed_perform_usages(
    expression: &crate::semantics::typed::TypedExpr,
) -> Vec<(String, crate::span::Span)> {
    let mut usages = Vec::new();
    visit_typed_expr(expression, &mut |node| {
        if let TypedExprKind::PerformCall { call } = &node.kind {
            usages.push((call.effect.name.to_ascii_lowercase(), node.span));
        }
    });
    usages
}

pub fn validate_current_handler_residual(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    effect_contract: &EffectContractArtifact,
    completeness: &HandlerCompletenessArtifact,
    candidate: &HandlerResidualArtifact,
) -> Result<(), EffectContractLoweringError> {
    candidate.validate()?;
    let current = lower_handler_residual(report, query, effect_contract, completeness)?;
    if &current != candidate {
        return Err(EffectContractLoweringError::CurrentHandlerResidualAuthorityMismatch);
    }
    Ok(())
}

pub fn lower_handler_completeness(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    effect_contract: &EffectContractArtifact,
) -> Result<HandlerCompletenessArtifact, EffectContractLoweringError> {
    validate_current_effect_contract(report, query, effect_contract)?;
    let typed = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.definition == query.definition)
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;
    let mir = report
        .mir
        .functions
        .iter()
        .find(|function| function.definition.as_ref() == Some(&query.definition))
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;

    let mut typed_handlers = Vec::new();
    visit_typed_expr(&typed.body, &mut |expression| {
        if let TypedExprKind::Handle { handler, .. } = &expression.kind {
            typed_handlers.push((expression.span, handler.clone()));
        }
    });
    typed_handlers.sort_by_key(|(span, _)| (span.start, span.end));
    let mut mir_handlers = mir
        .exprs
        .iter()
        .filter_map(|expression| match &expression.kind {
            MirExprKind::Handle { handler, .. } => Some((expression.span, handler)),
            _ => None,
        })
        .collect::<Vec<_>>();
    mir_handlers.sort_by_key(|(span, _)| (span.start, span.end));
    if typed_handlers.len() != mir_handlers.len() {
        return Err(EffectContractLoweringError::TypedMirHandlerMismatch);
    }

    let mut handlers = Vec::with_capacity(typed_handlers.len());
    for (index, ((typed_span, handler), (mir_span, mir_handler))) in
        typed_handlers.into_iter().zip(mir_handlers).enumerate()
    {
        if typed_span != mir_span || !same_typed_mir_handler(&handler, mir_handler) {
            return Err(EffectContractLoweringError::TypedMirHandlerMismatch);
        }
        let declaration = report
            .typed_module
            .effect_declarations
            .iter()
            .find(|declaration| declaration.name == handler.name.name)
            .ok_or(EffectContractLoweringError::MalformedHandler)?;
        let mut expected_operations = declaration
            .operations
            .iter()
            .map(|operation| {
                Ok(ExpectedHandlerOperation {
                    name: operation.name.clone(),
                    signature: operation
                        .signature
                        .clone()
                        .ok_or(EffectContractLoweringError::MalformedHandler)?,
                    parameter_types: operation.parameter_types.clone(),
                    return_type: operation
                        .return_type
                        .clone()
                        .ok_or(EffectContractLoweringError::MalformedHandler)?,
                })
            })
            .collect::<Result<Vec<_>, EffectContractLoweringError>>()?;
        expected_operations.sort();

        let mut bindings = Vec::new();
        let mut has_return_clause = false;
        for entry in &handler.entries {
            match entry {
                crate::semantics::typed::TypedHandlerEntry::Operation {
                    name,
                    params,
                    body,
                    ..
                } => {
                    let mut nested = false;
                    let mut resume_value_types = Vec::new();
                    visit_typed_expr(body, &mut |expression| match &expression.kind {
                        TypedExprKind::Handle { .. } => nested = true,
                        TypedExprKind::Resume { value } => {
                            resume_value_types.push(source_type_label(&value.ty))
                        }
                        _ => {}
                    });
                    if nested {
                        return Err(EffectContractLoweringError::NestedHandlerUnsupported);
                    }
                    resume_value_types.sort();
                    bindings.push(HandlerOperationBinding {
                        name: name.name.clone(),
                        handler_parameter_types: params
                            .iter()
                            .take(params.len().saturating_sub(1))
                            .map(|param| source_type_label(&param.ty))
                            .collect(),
                        resume_value_types,
                        has_resume_binder: !params.is_empty(),
                    });
                }
                crate::semantics::typed::TypedHandlerEntry::Return { .. } => {
                    has_return_clause = true
                }
            }
        }
        bindings.sort();
        handlers.push(HandlerCompletenessEntry {
            ordinal: u32::try_from(index)
                .map_err(|_| EffectContractLoweringError::HandlerOrdinalOverflow)?,
            effect_name: handler.name.name.clone(),
            expected_operations,
            bindings,
            has_return_clause,
            complete: true,
        });
    }

    let mut artifact = HandlerCompletenessArtifact {
        schema: HANDLER_COMPLETENESS_SCHEMA.into(),
        target: effect_contract.target.clone(),
        typed_sha256: effect_contract.typed_sha256.clone(),
        mir_sha256: effect_contract.mir_sha256.clone(),
        effect_contract_sha256: effect_contract.effect_contract_sha256.clone(),
        handlers,
        handler_completeness_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate()?;
    Ok(artifact)
}

fn same_typed_mir_handler(
    typed: &crate::semantics::typed::TypedHandlerDecl,
    mir: &crate::semantics::mir::MirHandlerDecl,
) -> bool {
    if typed.name.name != mir.name || typed.entries.len() != mir.entries.len() {
        return false;
    }
    typed
        .entries
        .iter()
        .zip(&mir.entries)
        .all(|(typed, mir)| match (typed, mir) {
            (
                crate::semantics::typed::TypedHandlerEntry::Operation { name, params, .. },
                crate::semantics::mir::MirHandlerEntry::Operation {
                    name: mir_name,
                    params: mir_params,
                    ..
                },
            ) => {
                name.name == *mir_name
                    && params.len() == mir_params.len()
                    && params
                        .iter()
                        .zip(mir_params)
                        .enumerate()
                        .all(|(index, (typed, mir))| {
                            typed.name == mir.name
                                && (index + 1 == params.len() || typed.ty == mir.ty)
                        })
            }
            (
                crate::semantics::typed::TypedHandlerEntry::Return { value_ident, .. },
                crate::semantics::mir::MirHandlerEntry::Return {
                    value_ident: mir_ident,
                    ..
                },
            ) => value_ident.name == *mir_ident,
            _ => false,
        })
}

pub fn validate_current_handler_completeness(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    effect_contract: &EffectContractArtifact,
    candidate: &HandlerCompletenessArtifact,
) -> Result<(), EffectContractLoweringError> {
    candidate.validate()?;
    let current = lower_handler_completeness(report, query, effect_contract)?;
    if &current != candidate {
        return Err(EffectContractLoweringError::CurrentHandlerAuthorityMismatch);
    }
    Ok(())
}

pub fn lower_effect_outcome(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    effect_contract: &EffectContractArtifact,
) -> Result<EffectOutcomeArtifact, EffectContractLoweringError> {
    validate_current_effect_contract(report, query, effect_contract)?;
    let typed = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.definition == query.definition)
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;
    let mir = report
        .mir
        .functions
        .iter()
        .find(|function| function.definition.as_ref() == Some(&query.definition))
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;
    let result_return = typed.return_type.starts_with("Result<");
    let mut sites = Vec::new();
    let mut traversal_ordinal = 0usize;
    visit_typed_expr(&typed.body, &mut |expression| {
        let ordinal = traversal_ordinal;
        traversal_ordinal += 1;
        let source = match &expression.kind {
            TypedExprKind::Propagate { .. } => Some(EffectOutcomeSource::Propagate),
            TypedExprKind::Call { callee, args, .. }
                if result_return
                    && args.len() == 1
                    && matches!(
                        &callee.kind,
                        TypedExprKind::Identifier { ident } if ident.name == "Err"
                    ) =>
            {
                Some(EffectOutcomeSource::ResultErr)
            }
            _ => None,
        };
        if let (Some(source), Ok(ordinal)) = (source, u32::try_from(ordinal)) {
            sites.push(EffectOutcomeSite {
                kind: EffectOutcomeKind::TypedFailure,
                source,
                ordinal,
            });
        }
    });
    if traversal_ordinal > u32::MAX as usize {
        return Err(EffectContractLoweringError::OutcomeOrdinalOverflow);
    }
    let mut direct_panic = false;
    for expression in &mir.exprs {
        if matches!(expression.kind, MirExprKind::Panic { .. }) {
            direct_panic = true;
            sites.push(EffectOutcomeSite {
                kind: EffectOutcomeKind::Panic,
                source: EffectOutcomeSource::DirectPanic,
                ordinal: u32::try_from(expression.id)
                    .map_err(|_| EffectContractLoweringError::OutcomeOrdinalOverflow)?,
            });
        }
    }
    let panic_effect = effect_contract
        .effective_effects
        .iter()
        .any(|effect| effect == "panic");
    if panic_effect && !direct_panic {
        sites.push(EffectOutcomeSite {
            kind: EffectOutcomeKind::Panic,
            source: EffectOutcomeSource::TransitivePanic,
            ordinal: 0,
        });
    }
    sites.sort();
    sites.dedup();
    let no_panic_contract = typed
        .attributes
        .iter()
        .any(|attribute| attribute == "no_panic");
    let mut artifact = EffectOutcomeArtifact {
        schema: EFFECT_OUTCOME_SCHEMA.into(),
        target: effect_contract.target.clone(),
        typed_sha256: effect_contract.typed_sha256.clone(),
        mir_sha256: effect_contract.mir_sha256.clone(),
        effect_contract_sha256: effect_contract.effect_contract_sha256.clone(),
        sites,
        panic_effect,
        no_panic_contract,
        panic_free: no_panic_contract && !panic_effect,
        effect_outcome_sha256: String::new(),
    };
    artifact.reseal()?;
    artifact.validate()?;
    Ok(artifact)
}

pub fn validate_current_effect_outcome(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    effect_contract: &EffectContractArtifact,
    candidate: &EffectOutcomeArtifact,
) -> Result<(), EffectContractLoweringError> {
    candidate.validate()?;
    let current = lower_effect_outcome(report, query, effect_contract)?;
    if &current != candidate {
        return Err(EffectContractLoweringError::CurrentOutcomeAuthorityMismatch);
    }
    Ok(())
}

pub fn lower_effect_contract(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
) -> Result<EffectContractArtifact, EffectContractLoweringError> {
    query
        .validate()
        .map_err(|error| EffectContractLoweringError::InvalidQuery(error.to_string()))?;
    let typed = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.definition == query.definition)
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;
    let mir = report
        .mir
        .functions
        .iter()
        .find(|function| function.definition.as_ref() == Some(&query.definition))
        .ok_or(EffectContractLoweringError::TargetFunctionMissing)?;
    if typed.declared_effects != mir.declared_effects || typed.effects != mir.effects {
        return Err(EffectContractLoweringError::TypedMirMismatch);
    }
    if typed.effects != query.effects {
        return Err(EffectContractLoweringError::QueryMismatch);
    }
    EffectContractArtifact::new(
        ContractTarget {
            definition: query.definition.clone(),
            semantic_target_sha256: query.digests.contract_target.sha256.clone(),
        },
        query.digests.typed.sha256.clone(),
        query.digests.mir.sha256.clone(),
        typed.declared_effects.clone(),
        typed.effects.clone(),
    )
    .map_err(Into::into)
}

pub fn validate_current_effect_contract(
    report: &TypecheckReport,
    query: &SemanticQueryArtifact,
    candidate: &EffectContractArtifact,
) -> Result<(), EffectContractLoweringError> {
    candidate.validate()?;
    let current = lower_effect_contract(report, query)?;
    if &current != candidate {
        return Err(EffectContractLoweringError::CurrentAuthorityMismatch);
    }
    Ok(())
}

/// Rewrites internal builtin labels such as `Int` to the source spelling `int`,
/// so that checked handler types compare equal to the declared operation types.
fn source_type_label(label: &str) -> String {
    let mut output = String::new();
    let mut start = 0;
    let push_word = |word: &str, output: &mut String| {
        output.push_str(
            reml_contracts::canonical_language_profile::builtin_type_source_name(word)
                .unwrap_or(word),
        );
    };
    for (index, ch) in label.char_indices() {
        if !(ch.is_alphanumeric() || ch == '_') {
            push_word(&label[start..index], &mut output);
            output.push(ch);
            start = index + ch.len_utf8();
        }
    }
    push_word(&label[start..], &mut output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::ParserDriver;
    use crate::semantic_query::build_function_query;
    use crate::typeck::{TypecheckConfig, TypecheckDriver};
    fn compile(source: &str) -> TypecheckReport {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(report.is_success(), "{:?}", report.violations);
        report
    }

    fn compile_effects(source: &str) -> TypecheckReport {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let config = TypecheckConfig::builder()
            .experimental_effects(true)
            .build();
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
        assert!(report.is_success(), "{:?}", report.violations);
        report
    }

    #[test]
    fn typed_mir_query_records_explicit_effect_bound() {
        let source = "module Demo\nfn crash() -> Unit !{io, panic} { panic(\"boom\") }";
        let report = compile(source);
        let query = build_function_query(&report, "crash", source).unwrap();
        let artifact = lower_effect_contract(&report, &query).unwrap();
        assert_eq!(artifact.declared_effects, vec!["io", "panic"]);
        assert_eq!(artifact.effective_effects, vec!["io", "panic"]);
        assert!(artifact.inferred_effects.is_empty());
        validate_current_effect_contract(&report, &query, &artifact).unwrap();
    }

    #[test]
    fn current_authority_rejects_resealed_removal_of_inferred_effects() {
        let source = "module Demo\nfn crash() -> Unit { panic(\"boom\") }";
        let report = compile(source);
        let query = build_function_query(&report, "crash", source).unwrap();
        let mut artifact = lower_effect_contract(&report, &query).unwrap();
        artifact.effective_effects.clear();
        artifact.inferred_effects.clear();
        artifact.reseal().unwrap();
        assert!(validate_current_effect_contract(&report, &query, &artifact).is_err());
    }

    #[test]
    fn typed_failure_and_panic_are_classified_as_distinct_outcome_sites() {
        let source = "module Demo\nfn fail(flag: bool) -> Result<int, bool> { if flag { Err(true) } else { panic(\"boom\") } }";
        let report = compile(source);
        let query = build_function_query(&report, "fail", source).unwrap();
        let effect = lower_effect_contract(&report, &query).unwrap();
        let outcome = lower_effect_outcome(&report, &query, &effect).unwrap();
        assert!(outcome.sites.iter().any(|site| {
            site.kind == EffectOutcomeKind::TypedFailure
                && site.source == EffectOutcomeSource::ResultErr
        }));
        assert!(outcome.sites.iter().any(|site| {
            site.kind == EffectOutcomeKind::Panic && site.source == EffectOutcomeSource::DirectPanic
        }));
        assert!(!outcome.panic_free);
    }

    #[test]
    fn no_panic_is_verified_and_a_modified_outcome_is_rejected() {
        let source = "module Demo\n@no_panic\nfn safe(value: int) -> int = value";
        let report = compile(source);
        let query = build_function_query(&report, "safe", source).unwrap();
        let effect = lower_effect_contract(&report, &query).unwrap();
        let mut outcome = lower_effect_outcome(&report, &query, &effect).unwrap();
        assert!(outcome.panic_free);
        outcome.sites.push(EffectOutcomeSite {
            kind: EffectOutcomeKind::TypedFailure,
            source: EffectOutcomeSource::ResultErr,
            ordinal: 0,
        });
        outcome.reseal().unwrap();
        assert!(validate_current_effect_outcome(&report, &query, &effect, &outcome).is_err());
    }

    #[test]
    fn lowering_preserves_effect_operations_from_typed_ast_to_mir() {
        let source = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Counter : state {\n  operation next : Unit -> int\n  operation reset : int -> Unit\n}\nfn value() -> int = 1";
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let config = TypecheckConfig::builder()
            .experimental_effects(true)
            .build();
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
        assert!(report.is_success(), "{:?}", report.violations);
        let typed = &report.typed_module.effect_declarations[0];
        assert_eq!(
            typed
                .operations
                .iter()
                .map(|operation| operation.name.as_str())
                .collect::<Vec<_>>(),
            vec!["next", "reset"]
        );
        assert_eq!(typed.operations[0].parameter_types, vec!["Unit"]);
        assert_eq!(typed.operations[0].return_type.as_deref(), Some("int"));
        assert_eq!(typed.operations[1].parameter_types, vec!["int"]);
        assert_eq!(typed.operations[1].return_type.as_deref(), Some("Unit"));
        // MIR also carries the standard `Io` effect so handlers can name it; keep the user
        // declaration intact and treat the rest as stdlib provenance.
        let (user, stdlib): (Vec<_>, Vec<_>) = report
            .mir
            .effect_declarations
            .iter()
            .partition(|declaration| declaration.provenance != "stdlib");
        assert_eq!(user, vec![typed]);
        assert!(stdlib.iter().any(|declaration| declaration.name == "Io"));
    }

    #[test]
    fn handler_completeness_is_sealed_from_operation_declarations_and_typed_mir() {
        let source = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Console : state {\n  operation log : string -> Unit\n}\nfn logged() -> Unit =\n  handle perform Console.log(\"hello\") with handler Console {\n    operation log(message, resume) { resume(()) }\n    return value { value }\n  }";
        let report = compile_effects(source);
        let query = build_function_query(&report, "logged", source).unwrap();
        let effect = lower_effect_contract(&report, &query).unwrap();
        let artifact = lower_handler_completeness(&report, &query, &effect).unwrap();
        assert_eq!(artifact.handlers.len(), 1);
        assert_eq!(
            artifact.handlers[0].bindings[0].handler_parameter_types,
            vec!["string"]
        );
        assert_eq!(
            artifact.handlers[0].bindings[0].resume_value_types,
            vec!["Unit"]
        );
        assert!(artifact.handlers[0].complete);
    }

    #[test]
    fn current_authority_rejects_a_modified_handler_artifact() {
        let source = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Counter : state { operation get : Unit -> int }\nfn read() -> int = handle perform Counter.get(()) with handler Counter { operation get(resume) { resume(1) } return value { value } }";
        let report = compile_effects(source);
        let query = build_function_query(&report, "read", source).unwrap();
        let effect = lower_effect_contract(&report, &query).unwrap();
        let mut artifact = lower_handler_completeness(&report, &query, &effect).unwrap();
        artifact.handlers[0].has_return_clause = false;
        artifact.reseal().unwrap();
        assert!(
            validate_current_handler_completeness(&report, &query, &effect, &artifact).is_err()
        );
    }

    #[test]
    fn type_checker_rejects_handler_signature_and_resume_type_mismatches() {
        let missing_resume = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Counter : state { operation get : Unit -> int }\nfn read() -> int = handle perform Counter.get(()) with handler Counter { operation get() { 1 } return value { value } }";
        let parsed = ParserDriver::parse(missing_resume);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let config = TypecheckConfig::builder()
            .experimental_effects(true)
            .build();
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
        assert!(report
            .violations
            .iter()
            .any(|violation| { violation.code == "effects.handler.operation_signature_mismatch" }));

        let wrong_resume = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Console : state { operation log : string -> Unit }\nfn logged() -> Unit = handle perform Console.log(\"hello\") with handler Console { operation log(message, resume) { resume(1) } return value { value } }";
        let parsed = ParserDriver::parse(wrong_resume);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
        assert!(report
            .violations
            .iter()
            .any(|violation| violation.code == "effects.handler.resume_type_mismatch"));
    }

    #[test]
    fn handler_residuals_distinguish_captured_effects_from_clause_effects() {
        let source = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Console : state { operation log : string -> Unit }\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Audit : state { operation record : string -> Unit }\nfn logged() -> Unit = handle perform Console.log(\"hello\") with handler Console { operation log(message, resume) { perform Audit.record(message); resume(()) } return value { value } }";
        let report = compile_effects(source);
        let query = build_function_query(&report, "logged", source).unwrap();
        let effect = lower_effect_contract(&report, &query).unwrap();
        assert_eq!(effect.effective_effects, vec!["audit::record"]);
        let completeness = lower_handler_completeness(&report, &query, &effect).unwrap();
        let mut residual = lower_handler_residual(&report, &query, &effect, &completeness).unwrap();
        assert_eq!(residual.handlers[0].captured_effects, vec!["console::log"]);
        assert_eq!(residual.handlers[0].clause_effects, vec!["audit::record"]);
        assert_eq!(residual.handlers[0].residual_effects, vec!["audit::record"]);
        assert_eq!(residual.function_residual_effects, vec!["audit::record"]);

        residual.handlers[0].residual_effects.clear();
        residual.reseal().unwrap();
        assert!(validate_current_handler_residual(
            &report,
            &query,
            &effect,
            &completeness,
            &residual
        )
        .is_err());
    }

    #[test]
    fn reperforming_the_same_operation_in_a_clause_preserves_the_function_effect() {
        let source = "module Demo\n@effect_stage(\"experimental\")\n@effect_realm(\"local\")\neffect Console : state { operation log : string -> Unit }\nfn logged() -> Unit = handle perform Console.log(\"hello\") with handler Console { operation log(message, resume) { perform Console.log(message); resume(()) } return value { value } }";
        let report = compile_effects(source);
        assert_eq!(
            report.typed_module.functions[0].effects,
            vec!["console::log"]
        );
        assert_eq!(report.mir.functions[0].effects, vec!["console::log"]);
    }
}
