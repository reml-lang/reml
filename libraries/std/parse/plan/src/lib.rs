//! Engine-independent versioned parser plans and execution for `std.parse`.
//!
//! This crate owns input scanning, backtracking, commit, recovery, diagnostic merging,
//! and resource budgets. It delegates Reml calls to [`CallbackHost`], which keeps
//! MIR and native closure representations outside this crate.

// The verification API returns the same rich diagnostic values as the result envelope.
#![allow(clippy::result_large_err)]

#[cfg(test)]
use smallvec::SmallVec;
#[cfg(test)]
use std::borrow::Cow;
#[cfg(test)]
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::BTreeSet;
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::time::Instant;

mod rule_analysis;
pub use rule_analysis::analyze_rule_plan_fixed_point;

mod rule_verification;
pub use rule_verification::verify_rule_plan;

mod input_validation;
pub use input_validation::verify_input_kind;

mod verification;
use verification::verify_impl;

mod model;
pub mod public_limits;
pub use model::{
    BitOrder, CallbackRef, ChainAssociativity, Endianness, ExecutionLimits, IndentRelation,
    InputKind, IntegerOutput, LayoutProfile, NodeId, NodeSource, ParserPlan, ParserRule, PlanNode,
    PlanResourceLimits, PlanValue, RecoveryStrategy, RuleFixedPointAnalysis, RuleId,
    RuleParserPlan, RulePlanAnalysisReport, StringLiteralKind, TernaryBranch, TextBoundary,
    ValueKind, VarintOutput, VerifyLimits, WhitespaceClass,
};

mod contract;
pub use contract::{
    plan_contract_manifest, rule_plan_contract_manifest, validate_plan_contract_manifest,
    validate_rule_plan_contract_manifest, PlanContractManifest, PublicPlanLowering,
    RulePlanContractManifest,
};

mod text_terminals;

mod rule_calls;

mod reply;
use reply::Reply;

mod execution_input;
use execution_input::ExecutionInput;

mod basic_execution;
use basic_execution::execute_input;
pub use basic_execution::{execute, execute_bytes, execute_rule_plan, execute_tokens};

mod backtracking;
mod callback_maps;
mod diagnostic_nodes;
mod evaluator_control;
mod evaluator_diagnostics;
mod evaluator_dispatch;
mod observation_collector;
mod observed_execution;
mod retained_allocations;
use observation_collector::{
    observe_rule_timing, observe_trace, ObservationCollector, ACTIVE_OBSERVATION,
};
pub use observed_execution::{execute_bytes_observed, execute_observed};
use retained_allocations::retained_allocation_estimate;
mod evaluator_limits;
use evaluator_control::Evaluator;
mod sequences;

mod recovery_block;

mod recovery_control;
use recovery_control::RecoverySpec;

mod recovery_actions;

mod separated_repetition;

mod operator_chain;
mod ternary_operators;
mod unary_operators;

mod terminated_repetition;

mod repetition;

mod choice;

mod binary_window;

mod binary_crc;

mod binary_varint;

mod binary_bits;

mod binary_integer;

mod binary_terminals;

mod layout;
use layout::LayoutRuntimeState;

mod scan_control;

mod unicode_nodes;

mod text_cursor;

mod token_nodes;

mod character_nodes;

mod scalar_terminals;

mod literal_scan;

mod text_support;
use text_support::literal_recovery_label;
pub use text_support::{identifier_length, parse_unsigned_text, UnsignedTextError};

mod callback;
pub use callback::{CallbackError, CallbackHost, RejectCallbacks};

mod execution_model;
pub use execution_model::{
    ExecutionMetrics, ObservationConfig, ObservedExecution, PlanEnvelope, PlanStatus,
    PlanTraceEvent, RetainedAllocationEstimate, RuleTiming, OBSERVATION_SCHEMA,
};

mod diagnostics;
pub use diagnostics::{
    lexical_diagnostics, render_diagnostics_human, ByteSpan, DiagnosticCause, DiagnosticSeverity,
    MachineFix, PlanDiagnostic, RecoveryAction, SecondarySpan,
};

mod canonical;
pub use canonical::{canonical_plan_bytes, plan_cache_identity, plan_cache_scope, PlanCacheScope};

mod composition;
pub use composition::{compose_binary, compose_nary, compose_unary};

pub mod analysis;
pub mod analysis_corpus;
pub mod green;
pub mod incremental;
pub mod lexer;
pub mod lexer_engine;
pub mod relative_green;
pub mod stream;

pub const PLAN_FORMAT_VERSION: u16 = 1;
pub const RULE_PLAN_FORMAT_VERSION: u16 = 1;
pub const REPORT_SCHEMA: &str = "reml.std-parse-plan-result/2";
pub const PLAN_CONTRACT_SCHEMA: &str = "reml.std-parse-plan-contract/1";
pub const RULE_PLAN_CONTRACT_SCHEMA: &str = "reml.std-parse-rule-plan-contract/1";

pub fn verify(plan: &ParserPlan, limits: &VerifyLimits) -> Result<(), PlanDiagnostic> {
    verify_impl(plan, limits, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn plan(nodes: Vec<PlanNode>, root: u32) -> ParserPlan {
        ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(root),
            nodes,
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        }
    }

    #[derive(Default)]
    struct Host;

    impl CallbackHost for Host {
        fn invoke(
            &mut self,
            callback: &CallbackRef,
            value: PlanValue,
        ) -> Result<PlanValue, CallbackError> {
            match (callback, value) {
                (CallbackRef::Named { symbol, .. }, PlanValue::List(values)) if symbol == "sum" => {
                    Ok(PlanValue::Int(
                        values
                            .into_iter()
                            .map(|value| match value {
                                PlanValue::Int(value) => value,
                                _ => 0,
                            })
                            .sum(),
                    ))
                }
                (CallbackRef::Named { symbol, .. }, PlanValue::Int(value))
                    if symbol == "increment" =>
                {
                    Ok(PlanValue::Int(value + 1))
                }
                (CallbackRef::Named { symbol, .. }, PlanValue::Char(value))
                    if symbol == "is_ascii_alpha" =>
                {
                    Ok(PlanValue::Bool(value.is_ascii_alphabetic()))
                }
                (CallbackRef::Named { symbol, .. }, PlanValue::Record(values))
                    if symbol == "decode_number" =>
                {
                    let Some(PlanValue::Text(lexeme)) = values.get("lexeme") else {
                        return Err(CallbackError {
                            code: "parse.token.decode_invalid".into(),
                            message: "missing token lexeme".into(),
                        });
                    };
                    lexeme
                        .parse::<i64>()
                        .map(PlanValue::Int)
                        .map_err(|_| CallbackError {
                            code: "parse.token.decode_invalid".into(),
                            message: "invalid decimal token".into(),
                        })
                }
                _ => Err(CallbackError {
                    code: "parse.plan.callback_unknown".into(),
                    message: "unknown callback".into(),
                }),
            }
        }
    }

    #[test]
    fn disabled_observation_creates_no_collector_and_stays_inactive_after_execution() {
        let parser = plan(vec![PlanNode::Literal { text: "ab".into() }], 0);
        let is_inactive = || ACTIVE_OBSERVATION.with(|active| active.borrow().is_none());
        assert!(is_inactive());
        let result = execute(
            &parser,
            "ab",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert!(is_inactive());
    }

    #[test]
    fn repeated_literals_share_text_and_count_retained_bytes_once() {
        let parser = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 2,
                    max: Some(2),
                    discard: false,
                },
            ],
            1,
        );
        let observed = execute_observed(
            &parser,
            "aa",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            ObservationConfig::default(),
            &mut Host,
        )
        .unwrap();
        assert_eq!(observed.execution.status, PlanStatus::Success);
        assert_eq!(observed.retained_allocations.values, 3);
        assert_eq!(observed.retained_allocations.owned_bytes, 1);
    }

    #[test]
    fn opt_in_observation_returns_validation_dump_trace_timings_and_metrics() {
        let parser = plan(
            vec![
                PlanNode::Literal { text: "ab".into() },
                PlanNode::Context {
                    child: NodeId(0),
                    name: "root_rule".into(),
                },
            ],
            1,
        );
        let mut host = Host;
        let observed = execute_observed(
            &parser,
            "ab",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            ObservationConfig {
                trace: true,
                rule_timing: true,
                max_trace_events: 1,
            },
            &mut host,
        )
        .unwrap();
        assert!(observed.plan_valid);
        assert!(observed.plan_dump.contains("root_rule"));
        assert!(observed.plan_identity.starts_with("v1:"));
        assert_eq!(observed.execution.status, PlanStatus::Success);
        assert_eq!(observed.trace.len(), 1);
        assert_eq!(observed.dropped_trace_events, 1);
        assert_eq!(observed.rule_timings["root_rule"].calls, 1);
        assert_eq!(observed.rule_timings["<root>"].calls, 1);
        assert!(observed.execution.metrics.steps >= 2);
        assert!(observed.retained_allocations.values >= 1);
    }

    #[test]
    fn expression_attempt_cut_recovery_and_callbacks_share_one_evaluator() {
        let sum_plan = plan(
            vec![
                PlanNode::Integer {
                    radix: 10,
                    output: IntegerOutput::Int,
                },
                PlanNode::Literal { text: "+".into() },
                PlanNode::Separated {
                    item: NodeId(0),
                    separator: NodeId(1),
                    min: 1,
                    allow_trailing: false,
                },
                PlanNode::Map {
                    child: NodeId(2),
                    callback: CallbackRef::Named {
                        symbol: "sum".into(),
                        input: ValueKind::List,
                        output: ValueKind::Int,
                    },
                },
                PlanNode::Eof,
                PlanNode::SkipRight {
                    left: NodeId(3),
                    right: NodeId(4),
                },
            ],
            5,
        );
        let result = execute(
            &sum_plan,
            "1+2+3",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success, "{result:#?}");
        assert_eq!(result.value, Some(PlanValue::Int(6)));
        assert_eq!(result.offset, 5);

        let attempt = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::Attempt { child: NodeId(2) },
                PlanNode::Choice {
                    alternatives: vec![NodeId(3), NodeId(0)],
                },
            ],
            4,
        );
        let result = execute(
            &attempt,
            "a",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.offset, 1);

        let cut = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::Label {
                    child: NodeId(1),
                    expected: "b".into(),
                },
                PlanNode::Cut { child: NodeId(2) },
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(3),
                },
                PlanNode::Choice {
                    alternatives: vec![NodeId(4), NodeId(0)],
                },
            ],
            5,
        );
        let result = execute(
            &cut,
            "a",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Failure);
        assert!(result.committed);
        assert_eq!(result.offset, 1);

        let attempted_cut = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::Cut { child: NodeId(1) },
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(2),
                },
                PlanNode::Attempt { child: NodeId(3) },
                PlanNode::Choice {
                    alternatives: vec![NodeId(4), NodeId(0)],
                },
            ],
            5,
        );
        let result = execute(
            &attempted_cut,
            "a",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Failure);
        assert!(result.committed);
        assert_eq!(result.offset, 1);

        let nested_context = plan(
            vec![
                PlanNode::Literal { text: "z".into() },
                PlanNode::Label {
                    child: NodeId(0),
                    expected: "letter z".into(),
                },
                PlanNode::Context {
                    child: NodeId(1),
                    name: "inner".into(),
                },
                PlanNode::Context {
                    child: NodeId(2),
                    name: "outer".into(),
                },
            ],
            3,
        );
        let result = execute(
            &nested_context,
            "x",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Failure);
        assert_eq!(
            result.diagnostics[0]
                .context
                .iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>(),
            ["outer", "inner"]
        );

        let recovery = plan(
            vec![
                PlanNode::Integer {
                    radix: 10,
                    output: IntegerOutput::Int,
                },
                PlanNode::Literal { text: "+".into() },
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Int(0),
                    context: vec!["sum".into(), "term".into()],
                    strategy: RecoveryStrategy::SkipUntil,
                },
            ],
            2,
        );
        let result = execute(
            &recovery,
            "?+3",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Recovered);
        assert_eq!(result.value, Some(PlanValue::Int(0)));
        assert_eq!(result.offset, 2);
        assert_eq!(result.diagnostics.len(), 1);
    }

    #[test]
    fn verifier_rejects_invalid_graphs_and_capabilities_before_execution() {
        for (invalid, code) in [
            (
                ParserPlan {
                    version: 2,
                    ..plan(vec![PlanNode::Eof], 0)
                },
                "parse.plan.version_unsupported",
            ),
            (
                plan(vec![PlanNode::Attempt { child: NodeId(0) }], 0),
                "parse.plan.cycle",
            ),
            (
                plan(vec![PlanNode::Unknown], 0),
                "parse.plan.unknown_operation",
            ),
            (
                plan(
                    vec![
                        PlanNode::Value {
                            value: PlanValue::Unit,
                        },
                        PlanNode::Map {
                            child: NodeId(0),
                            callback: CallbackRef::OpaqueClosure {
                                identity: "closure-1".into(),
                                capability: "parse.callback.opaque".into(),
                                input: ValueKind::Unit,
                                output: ValueKind::Any,
                            },
                        },
                    ],
                    1,
                ),
                "parse.plan.callback_capability_required",
            ),
        ] {
            let result = execute(
                &invalid,
                "",
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            );
            assert_eq!(result.status, PlanStatus::VerificationFailure);
            assert!(!result.execution_started);
            assert_eq!(result.diagnostics[0].code, code);
        }
    }

    #[test]
    fn contract_manifest_rejects_node_and_stdlib_surface_drift() {
        let manifest = plan_contract_manifest().expect("contract manifest must decode");
        validate_plan_contract_manifest(&manifest).expect("contract manifest must be valid");
        let rule_manifest =
            rule_plan_contract_manifest().expect("rule contract manifest must decode");
        validate_rule_plan_contract_manifest(&rule_manifest)
            .expect("rule contract manifest must be valid");

        let stdlib = reml_contracts::stdlib::v3::parse_values_catalog_contract();
        let surfaces = stdlib
            .surfaces
            .iter()
            .map(|surface| surface.canonical_path.clone())
            .collect::<BTreeSet<_>>();
        let frontend = stdlib
            .frontend
            .iter()
            .map(|entry| entry.surface_key.clone())
            .collect::<BTreeSet<_>>();
        let execution = stdlib
            .execution
            .iter()
            .map(|entry| entry.surface_key.clone())
            .collect::<BTreeSet<_>>();
        for lowering in &manifest.public_lowerings {
            assert!(
                surfaces.contains(&lowering.source_path),
                "lowering path is absent from stdlib contract: {}",
                lowering.source_path
            );
            let key = reml_contracts::stdlib::v3::SurfaceKey::from_category_path(
                reml_contracts::stdlib::StdlibCategory::Value,
                &lowering.source_path,
            );
            assert!(frontend.contains(&key), "frontend binding drift: {key:?}");
            assert!(execution.contains(&key), "execution route drift: {key:?}");
        }
        let contract_doc = include_str!("../../0-3-contract-and-schema.md");
        for lowering in &manifest.public_lowerings {
            let row = format!(
                "| `{}` | `{}` | `{}` | `{}` |",
                lowering.source_path, lowering.node_operation, lowering.input_kind, lowering.stage
            );
            assert!(contract_doc.contains(&row), "contract doc drift: {row}");
        }

        let mut drift = manifest.clone();
        drift.node_operations.pop();
        assert_eq!(
            validate_plan_contract_manifest(&drift).unwrap_err(),
            "parse.plan.contract.node_drift"
        );
        let mut drift = manifest.clone();
        drift
            .public_lowerings
            .push(drift.public_lowerings[0].clone());
        assert_eq!(
            validate_plan_contract_manifest(&drift).unwrap_err(),
            "parse.plan.contract.duplicate_lowering"
        );
        let mut drift = manifest;
        drift.public_lowerings[0].node_operation = "future_node".into();
        assert_eq!(
            validate_plan_contract_manifest(&drift).unwrap_err(),
            "parse.plan.contract.unknown_lowering_node"
        );
    }

    #[test]
    fn verifier_rejects_constant_source_limit_and_type_drift_before_execution() {
        let mut constant = plan(vec![PlanNode::Constant { index: 0 }], 0);
        assert_eq!(
            verify(&constant, &VerifyLimits::default())
                .unwrap_err()
                .code,
            "parse.plan.constant_out_of_bounds"
        );
        constant.constants.push(PlanValue::Int(42));
        constant.source_map.push(NodeSource {
            node: NodeId(0),
            source_id: "fixture.reml".into(),
            start: 4,
            end: 2,
        });
        assert_eq!(
            verify(&constant, &VerifyLimits::default())
                .unwrap_err()
                .code,
            "parse.plan.source_map_invalid"
        );

        let typed = plan(
            vec![
                PlanNode::Integer {
                    radix: 10,
                    output: IntegerOutput::Int,
                },
                PlanNode::Map {
                    child: NodeId(0),
                    callback: CallbackRef::Named {
                        symbol: "wrong".into(),
                        input: ValueKind::Char,
                        output: ValueKind::Unit,
                    },
                },
            ],
            1,
        );
        let result = execute(
            &typed,
            "42",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::VerificationFailure);
        assert!(!result.execution_started);
        assert_eq!(result.diagnostics[0].code, "parse.plan.type_mismatch");

        let mut limited = plan(vec![PlanNode::Eof], 0);
        limited.declared_limits = Some(PlanResourceLimits {
            max_steps: Some(0),
            ..PlanResourceLimits::default()
        });
        assert_eq!(
            verify(&limited, &VerifyLimits::default()).unwrap_err().code,
            "parse.plan.resource_limit_invalid"
        );

        let future = serde_json::from_value::<ParserPlan>(serde_json::json!({
            "version": PLAN_FORMAT_VERSION,
            "root": 0,
            "nodes": [{"op": "future_operation", "payload": 1}]
        }))
        .expect("unknown tagged operation must decode to fail-closed node");
        let result = execute(
            &future,
            "",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::VerificationFailure);
        assert!(!result.execution_started);
        assert_eq!(result.diagnostics[0].code, "parse.plan.unknown_operation");
    }

    #[test]
    fn empty_success_repeat_and_execution_budgets_fail_closed() {
        let repeated_empty = plan(
            vec![
                PlanNode::Value {
                    value: PlanValue::Text("fallback".into()),
                },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: None,
                    discard: false,
                },
            ],
            1,
        );
        let result = execute(
            &repeated_empty,
            "",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::ResourceLimit);
        assert_eq!(result.diagnostics[0].code, "parse.repeat.empty_success");

        let separated_empty_item = plan(
            vec![
                PlanNode::Value {
                    value: PlanValue::Text("item".into()),
                },
                PlanNode::Literal { text: ",".into() },
                PlanNode::Separated {
                    item: NodeId(0),
                    separator: NodeId(1),
                    min: 0,
                    allow_trailing: false,
                },
            ],
            2,
        );
        let result = execute(
            &separated_empty_item,
            "item",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::ResourceLimit);
        assert_eq!(result.diagnostics[0].code, "parse.repeat.empty_success");

        let discard_repeat = plan(
            vec![
                PlanNode::Literal { text: "x".into() },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: None,
                    discard: true,
                },
            ],
            1,
        );
        let result = execute(
            &discard_repeat,
            "xxx",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.offset, 3);
        assert_eq!(result.value, Some(PlanValue::Unit));
        assert_eq!(result.metrics.repeat_item_count, 3);

        let missing_discard = serde_json::from_value::<ParserPlan>(serde_json::json!({
            "version": PLAN_FORMAT_VERSION,
            "root": 1,
            "nodes": [
                {"op": "literal", "text": "x"},
                {"op": "repeat", "child": 0, "min": 0, "max": null}
            ]
        }));
        assert!(missing_discard.is_err());

        let literal = plan(
            vec![PlanNode::Literal {
                text: "hello".into(),
            }],
            0,
        );
        let result = execute(
            &literal,
            "hello",
            &VerifyLimits::default(),
            &ExecutionLimits {
                max_input_bytes: 4,
                ..ExecutionLimits::default()
            },
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::ResourceLimit);
        assert!(!result.execution_started);
        assert_eq!(result.diagnostics[0].code, "parser.budget.input_bytes");
    }

    #[test]
    fn item_satisfy_position_optional_and_lookahead_share_cursor_rules() {
        let parser = plan(
            vec![
                PlanNode::Position,
                PlanNode::Satisfy {
                    callback: CallbackRef::Named {
                        symbol: "is_ascii_alpha".into(),
                        input: ValueKind::Char,
                        output: ValueKind::Bool,
                    },
                    expected: "ASCII letter".into(),
                },
                PlanNode::Lookahead { child: NodeId(1) },
                PlanNode::Then {
                    left: NodeId(0),
                    right: NodeId(2),
                },
                PlanNode::Item,
                PlanNode::SkipLeft {
                    left: NodeId(3),
                    right: NodeId(4),
                },
                PlanNode::Literal { text: "!".into() },
                PlanNode::Optional { child: NodeId(6) },
                PlanNode::Then {
                    left: NodeId(5),
                    right: NodeId(7),
                },
                PlanNode::Literal { text: "?".into() },
                PlanNode::NotFollowedBy {
                    child: NodeId(9),
                    expected: "not ?".into(),
                },
                PlanNode::SkipRight {
                    left: NodeId(8),
                    right: NodeId(10),
                },
            ],
            11,
        );
        let result = execute(
            &parser,
            "a!",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success, "{result:#?}");
        assert_eq!(result.offset, 2);
        assert_eq!(result.metrics.callback_count, 1);
        assert_eq!(
            result.value,
            Some(PlanValue::Tuple(vec![
                PlanValue::Char('a'),
                PlanValue::Variant {
                    tag: "Some".into(),
                    values: vec![PlanValue::Text("!".into())],
                },
            ]))
        );

        let unicode = execute(
            &plan(vec![PlanNode::Item], 0),
            "界",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(unicode.offset, "界".len());
        assert_eq!(unicode.value, Some(PlanValue::Char('界')));
    }

    #[test]
    fn shared_evaluator_preserves_token_checkpoints_and_original_source_spans() {
        use crate::lexer::{
            LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
            LEXER_FORMAT_VERSION,
        };
        use crate::lexer_engine::CompiledLexer;

        let rule = |name: &str, kind: u32, text: &str, priority: i32, channel| LexerRule {
            name: name.into(),
            token_kind: kind,
            pattern: LexerPattern::Literal { text: text.into() },
            priority,
            channel,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let lexer = CompiledLexer::compile(LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: vec!["default".into()],
            rules: vec![
                rule("identifier", 1, "a", 10, TokenChannel::Main),
                rule("plus", 2, "+", 10, TokenChannel::Main),
                rule("space", 3, " ", 0, TokenChannel::Trivia),
            ],
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        })
        .unwrap();
        let output = lexer.tokenize("expr", "a + a");

        // Check the token checkpoint for attempt(identifier + plus + identifier) / identifier.
        let token_plan = plan(
            vec![
                PlanNode::TokenKind { kind: 1 },
                PlanNode::TokenLexeme { text: "+".into() },
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::TokenKind { kind: 1 },
                PlanNode::Then {
                    left: NodeId(2),
                    right: NodeId(3),
                },
                PlanNode::Eof,
                PlanNode::SkipRight {
                    left: NodeId(4),
                    right: NodeId(5),
                },
            ],
            6,
        );
        let mut host = RejectCallbacks;
        let success = execute_tokens(
            &token_plan,
            &output,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut host,
        );
        assert_eq!(success.status, PlanStatus::Success, "{success:?}");
        assert_eq!(success.offset, 5);

        let invalid = lexer.tokenize("expr", "a + ?");
        let failure = execute_tokens(
            &token_plan,
            &invalid,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut host,
        );
        assert_eq!(failure.status, PlanStatus::Failure);
        assert_eq!(failure.offset, 4);
        assert_eq!(failure.diagnostics[0].cause, DiagnosticCause::Lexical);
        assert_eq!(failure.diagnostics[0].stage.as_deref(), Some("lexer"));
        assert!(failure
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.cause == DiagnosticCause::Syntactic));
        assert_eq!(
            failure.diagnostics[0].primary_span.as_ref().unwrap().start,
            4
        );

        let fallback_plan = plan(
            vec![
                PlanNode::TokenKind { kind: 1 },
                PlanNode::TokenKind { kind: 2 },
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::Attempt { child: NodeId(2) },
                PlanNode::TokenKind { kind: 1 },
                PlanNode::Choice {
                    alternatives: vec![NodeId(3), NodeId(4)],
                },
            ],
            5,
        );
        let one = lexer.tokenize("expr", "a");
        let fallback = execute_tokens(
            &fallback_plan,
            &one,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut host,
        );
        assert_eq!(fallback.status, PlanStatus::Success);
        assert_eq!(fallback.offset, 1);
        assert_eq!(fallback.metrics.backtrack_count, 2);

        let invalid_many = lexer.tokenize("expr", "????????");
        let diagnostic_limits = ExecutionLimits {
            max_diagnostics: 2,
            ..ExecutionLimits::default()
        };
        let bounded = execute_tokens(
            &token_plan,
            &invalid_many,
            &VerifyLimits::default(),
            &diagnostic_limits,
            &mut host,
        );
        assert_eq!(bounded.status, PlanStatus::ResourceLimit);
        assert_eq!(bounded.diagnostics.len(), 2);
        assert_eq!(
            bounded.diagnostics.last().unwrap().code,
            "parse.resource.diagnostic_limit"
        );
    }

    #[test]
    fn typed_token_view_and_decode_project_the_same_occurrence_into_owned_values() {
        use crate::lexer::{
            LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
            LEXER_FORMAT_VERSION,
        };
        use crate::lexer_engine::CompiledLexer;

        let lexer = CompiledLexer::compile(LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: vec!["default".into()],
            rules: vec![LexerRule {
                name: "number".into(),
                token_kind: 41,
                pattern: LexerPattern::Literal { text: "42".into() },
                priority: 10,
                channel: TokenChannel::Main,
                active_modes: vec!["default".into()],
                mode_action: ModeAction::Stay,
            }],
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        })
        .unwrap();
        let output = lexer.tokenize("typed", "42");
        let parser = plan(
            vec![
                PlanNode::TokenViewKind { kind: 41 },
                PlanNode::TokenDecode {
                    child: NodeId(0),
                    callback: CallbackRef::Named {
                        symbol: "decode_number".into(),
                        input: ValueKind::Record,
                        output: ValueKind::Int,
                    },
                },
            ],
            1,
        );
        let result = execute_tokens(
            &parser,
            &output,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success, "{result:?}");
        let PlanValue::Record(typed) = result.value.unwrap() else {
            panic!("typed token must be a record");
        };
        let PlanValue::Record(view) = &typed["token"] else {
            panic!("token view must be a record");
        };
        assert_eq!(view["lexeme"], PlanValue::Text("42".into()));
        assert_eq!(
            view["kind"],
            PlanValue::Variant {
                tag: "Some".into(),
                values: vec![PlanValue::Int(41)],
            }
        );
        assert_eq!(
            typed["value"],
            PlanValue::Variant {
                tag: "Some".into(),
                values: vec![PlanValue::Int(42)],
            }
        );
        drop(output);
        assert_eq!(view["lexeme"], PlanValue::Text("42".into()));
    }

    #[test]
    fn typed_token_corpus_distinguishes_unicode_keywords_invalid_tokens_and_decode_failures() {
        use crate::lexer::{
            LexerLimits, LexerPattern, LexerRule, LexerSpec, ModeAction, TokenChannel,
            LEXER_FORMAT_VERSION,
        };
        use crate::lexer_engine::CompiledLexer;

        let rule = |name: &str, kind: u32, text: &str| LexerRule {
            name: name.into(),
            token_kind: kind,
            pattern: LexerPattern::Literal { text: text.into() },
            priority: 10,
            channel: TokenChannel::Main,
            active_modes: vec!["default".into()],
            mode_action: ModeAction::Stay,
        };
        let lexer = CompiledLexer::compile(LexerSpec {
            version: LEXER_FORMAT_VERSION,
            initial_mode: "default".into(),
            modes: vec!["default".into()],
            rules: vec![
                rule("keyword", 1, "if"),
                rule("unicode_identifier", 2, "変数"),
                rule("number", 3, "42"),
                rule("string", 4, "\"quoted\""),
            ],
            limits: LexerLimits::default(),
            metadata: BTreeMap::new(),
        })
        .unwrap();

        for (input, kind, end) in [("if", 1, 2), ("変数", 2, 6), ("\"quoted\"", 4, 8)] {
            let output = lexer.tokenize("typed", input);
            let result = execute_tokens(
                &plan(vec![PlanNode::TokenViewKind { kind }], 0),
                &output,
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            );
            assert_eq!(result.status, PlanStatus::Success, "{input}: {result:?}");
            let Some(PlanValue::Record(view)) = result.value else {
                panic!("view expected for {input}");
            };
            assert_eq!(view["lexeme"], PlanValue::Text(input.into()));
            let PlanValue::Record(span) = &view["span"] else {
                panic!("span expected");
            };
            let PlanValue::Record(end_position) = &span["end"] else {
                panic!("end position expected");
            };
            assert_eq!(end_position["byte"], PlanValue::Int(end));
        }

        let invalid = lexer.tokenize("typed", "?");
        let invalid_result = execute_tokens(
            &plan(vec![PlanNode::TokenViewAny], 0),
            &invalid,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(invalid_result.status, PlanStatus::Failure);
        let Some(PlanValue::Record(invalid_view)) = invalid_result.value else {
            panic!("invalid token still has a view");
        };
        assert_eq!(
            invalid_view["kind"],
            PlanValue::Variant {
                tag: "None".into(),
                values: Vec::new(),
            }
        );

        let keyword = lexer.tokenize("typed", "if");
        let decode = plan(
            vec![
                PlanNode::TokenViewAny,
                PlanNode::TokenDecode {
                    child: NodeId(0),
                    callback: CallbackRef::Named {
                        symbol: "decode_number".into(),
                        input: ValueKind::Record,
                        output: ValueKind::Int,
                    },
                },
            ],
            1,
        );
        let failed = execute_tokens(
            &decode,
            &keyword,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(failed.status, PlanStatus::Success);
        let Some(PlanValue::Record(typed)) = failed.value else {
            panic!("typed token expected");
        };
        let PlanValue::Variant { tag, values } = &typed["diagnostic"] else {
            panic!("decode diagnostic expected");
        };
        assert_eq!(tag, "Some");
        let PlanValue::Record(error) = &values[0] else {
            panic!("decode diagnostic expected");
        };
        assert_eq!(
            error["code"],
            PlanValue::Text("parse.token.decode_invalid".into())
        );

        let number = lexer.tokenize("typed", "42");
        let mismatch = plan(
            vec![
                PlanNode::TokenViewAny,
                PlanNode::TokenDecode {
                    child: NodeId(0),
                    callback: CallbackRef::Named {
                        symbol: "decode_number".into(),
                        input: ValueKind::Record,
                        output: ValueKind::Text,
                    },
                },
            ],
            1,
        );
        let mismatch = execute_tokens(
            &mismatch,
            &number,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        let Some(PlanValue::Record(typed)) = mismatch.value else {
            panic!("typed token expected");
        };
        let PlanValue::Variant { values, .. } = &typed["diagnostic"] else {
            panic!("decode diagnostic expected");
        };
        let PlanValue::Record(error) = &values[0] else {
            panic!("decode mismatch expected");
        };
        assert_eq!(
            error["code"],
            PlanValue::Text("parse.token.decode_output_type_mismatch".into())
        );
    }

    #[test]
    fn structured_diagnostics_and_recovery_are_bounded_and_deterministic() {
        let mut choice = plan(
            vec![
                PlanNode::Literal { text: "c".into() },
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1), NodeId(2)],
                },
            ],
            3,
        );
        choice.source_map.push(NodeSource {
            node: NodeId(3),
            source_id: "grammar.reml".into(),
            start: 10,
            end: 20,
        });
        let limits = ExecutionLimits {
            max_expected_items: 2,
            ..ExecutionLimits::default()
        };
        let result = execute(&choice, "?", &VerifyLimits::default(), &limits, &mut Host);
        assert_eq!(result.schema, "reml.std-parse-plan-result/2");
        assert_eq!(result.diagnostics[0].unexpected.as_deref(), Some("?"));
        assert_eq!(
            result.diagnostics[0].expected,
            SmallVec::<[Cow<'static, str>; 1]>::from_vec(vec![
                Cow::Borrowed("a"),
                Cow::Borrowed("b"),
            ])
        );
        assert_eq!(
            render_diagnostics_human(&result.diagnostics),
            "error[parse.expected] at 0..1: unexpected \"?\"; expected a, b"
        );
        assert_eq!(
            serde_json::to_value(&result).unwrap()["schema"],
            "reml.std-parse-plan-result/2"
        );

        let insertion = plan(
            vec![
                PlanNode::Literal { text: ")".into() },
                PlanNode::Eof,
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Text(")".into()),
                    context: vec!["call".into()],
                    strategy: RecoveryStrategy::Insert { token: ")".into() },
                },
            ],
            2,
        );
        let inserted = execute(
            &insertion,
            "",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(inserted.status, PlanStatus::Recovered);
        assert!(matches!(
            inserted.diagnostics[0].action,
            Some(RecoveryAction::Insert { ref token }) if token == ")"
        ));
        assert!(inserted.diagnostics[0]
            .fix
            .as_ref()
            .is_some_and(|fix| fix.applicable && fix.replacement == ")"));

        let multiple_delete = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Eof,
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Text("a".into()),
                    context: vec!["first".into()],
                    strategy: RecoveryStrategy::Delete,
                },
                PlanNode::Literal { text: "b".into() },
                PlanNode::RecoverDefault {
                    child: NodeId(3),
                    until: NodeId(1),
                    value: PlanValue::Text("b".into()),
                    context: vec!["second".into()],
                    strategy: RecoveryStrategy::Delete,
                },
                PlanNode::Then {
                    left: NodeId(2),
                    right: NodeId(4),
                },
            ],
            5,
        );
        let deleted = execute(
            &multiple_delete,
            "??",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(deleted.status, PlanStatus::Recovered);
        assert_eq!(deleted.diagnostics.len(), 2);
        assert_eq!(deleted.metrics.recovered_count, 2);
        assert_eq!(deleted.offset, 2);

        let storm = plan(
            vec![
                PlanNode::Literal {
                    text: "valid".into(),
                },
                PlanNode::Literal { text: "\n".into() },
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Text("fallback".into()),
                    context: Vec::new(),
                    strategy: RecoveryStrategy::SkipUntil,
                },
                PlanNode::Repeat {
                    child: NodeId(2),
                    min: 0,
                    max: None,
                    discard: true,
                },
            ],
            3,
        );
        let storm = execute(
            &storm,
            "@\n@\n@\n",
            &VerifyLimits::default(),
            &ExecutionLimits {
                max_diagnostics: 3,
                ..ExecutionLimits::default()
            },
            &mut Host,
        );
        assert_eq!(storm.status, PlanStatus::ResourceLimit);
        assert_eq!(storm.offset, 6);
        assert_eq!(storm.diagnostics.len(), 4);
        assert_eq!(storm.diagnostics[0].code, "parse.recovered.skip");
        assert_eq!(storm.diagnostics[1].code, "parse.recovered.skip");
        assert_eq!(storm.diagnostics[2].code, "parse.recovered.skip");
        assert_eq!(storm.diagnostics[3].code, "parse.resource.diagnostic_limit");
        assert_eq!(
            storm.diagnostics[3].primary_span,
            Some(ByteSpan { start: 6, end: 6 })
        );
        assert_eq!(storm.metrics.recovered_count, 3);

        let delimiter = plan(
            vec![
                PlanNode::Literal { text: "ok".into() },
                PlanNode::Eof,
                PlanNode::RecoverDefault {
                    child: NodeId(0),
                    until: NodeId(1),
                    value: PlanValue::Text("recovered".into()),
                    context: vec!["block".into()],
                    strategy: RecoveryStrategy::Delimiter {
                        open: "(".into(),
                        close: ")".into(),
                    },
                },
            ],
            2,
        );
        let balanced = execute(
            &delimiter,
            "(x(y)z)rest",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(balanced.status, PlanStatus::Recovered);
        assert_eq!(balanced.offset, 7);
        assert!(matches!(
            balanced.diagnostics[0].action,
            Some(RecoveryAction::Skip { .. })
        ));

        let scan_limited = execute(
            &plan(
                vec![
                    PlanNode::Literal { text: "ok".into() },
                    PlanNode::Literal { text: ";".into() },
                    PlanNode::RecoverDefault {
                        child: NodeId(0),
                        until: NodeId(1),
                        value: PlanValue::Text("fallback".into()),
                        context: Vec::new(),
                        strategy: RecoveryStrategy::SkipUntil,
                    },
                ],
                2,
            ),
            "abcdef",
            &VerifyLimits::default(),
            &ExecutionLimits {
                max_recovery_scan: 2,
                ..ExecutionLimits::default()
            },
            &mut Host,
        );
        assert_eq!(scan_limited.status, PlanStatus::ResourceLimit);
        assert_eq!(
            scan_limited.diagnostics[0].code,
            "parse.resource.recovery_scan_limit"
        );
    }

    #[test]
    fn label_preserves_grammar_source_as_secondary_span() {
        let mut labeled = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Label {
                    child: NodeId(0),
                    expected: "identifier".into(),
                },
            ],
            1,
        );
        labeled.source_map.push(NodeSource {
            node: NodeId(1),
            source_id: "grammar.reml".into(),
            start: 40,
            end: 51,
        });
        let result = execute(
            &labeled,
            "?",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            result.diagnostics[0].expected,
            SmallVec::from_buf([Cow::Borrowed("identifier")])
        );
        assert_eq!(result.diagnostics[0].secondary_spans.len(), 1);
        assert_eq!(
            result.diagnostics[0].secondary_spans[0]
                .source_id
                .as_deref(),
            Some("grammar.reml")
        );
    }

    #[test]
    fn input_kind_mismatch_is_rejected_before_execution() {
        let token_plan = plan(vec![PlanNode::TokenAny], 0);
        let mut host = RejectCallbacks;
        let text_failure = execute(
            &token_plan,
            "a",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut host,
        );
        assert_eq!(text_failure.status, PlanStatus::VerificationFailure);
        assert!(!text_failure.execution_started);
        assert_eq!(
            text_failure.diagnostics[0].code,
            "parse.plan.input_kind_mismatch"
        );

        let text_plan = plan(vec![PlanNode::Literal { text: "a".into() }], 0);
        assert!(verify_input_kind(&text_plan, InputKind::Bytes).is_err());
        assert!(verify_input_kind(&token_plan, InputKind::Bytes).is_err());
    }

    #[test]
    fn shared_evaluator_handles_binary_endianness_and_bounded_tlv_substreams() {
        let integers = plan(
            vec![
                PlanNode::Unsigned {
                    width: 2,
                    endian: Endianness::Big,
                },
                PlanNode::Unsigned {
                    width: 2,
                    endian: Endianness::Little,
                },
                PlanNode::Then {
                    left: NodeId(0),
                    right: NodeId(1),
                },
            ],
            2,
        );
        let result = execute_bytes(
            &integers,
            &[0x12, 0x34, 0x78, 0x56],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            result.value,
            Some(PlanValue::Tuple(vec![
                PlanValue::Int(0x1234),
                PlanValue::Int(0x5678),
            ]))
        );

        let tlv = plan(
            vec![
                PlanNode::TakeBytes { length: 3 },
                PlanNode::LengthPrefixed {
                    prefix_width: 1,
                    endian: Endianness::Big,
                    max_length: 16,
                    child: NodeId(0),
                },
            ],
            1,
        );
        let result = execute_bytes(
            &tlv,
            &[3, b'a', b'b', b'c'],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.value, Some(PlanValue::Bytes(b"abc".to_vec())));
        assert_eq!(result.offset, 4);
    }

    #[test]
    fn binary_parsers_reject_incomplete_input_oversized_remainders_and_overflow() {
        let tlv = |max_length| {
            plan(
                vec![
                    PlanNode::ByteAny,
                    PlanNode::LengthPrefixed {
                        prefix_width: 1,
                        endian: Endianness::Big,
                        max_length,
                        child: NodeId(0),
                    },
                ],
                1,
            )
        };
        let truncated = execute_bytes(
            &tlv(8),
            &[3, b'a'],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(truncated.status, PlanStatus::Failure);
        assert_eq!(truncated.diagnostics[0].code, "parse.binary.incomplete");

        let oversized = execute_bytes(
            &tlv(2),
            &[3, b'a', b'b', b'c'],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(oversized.status, PlanStatus::ResourceLimit);
        assert_eq!(
            oversized.diagnostics[0].code,
            "parse.binary.length_limit_exceeded"
        );

        let remaining = execute_bytes(
            &tlv(8),
            &[2, b'a', b'b'],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(remaining.status, PlanStatus::Failure);
        assert_eq!(
            remaining.diagnostics[0].code,
            "parse.binary.substream_remaining"
        );

        assert!(verify(
            &plan(vec![PlanNode::TakeBytes { length: u32::MAX }], 0),
            &VerifyLimits::default()
        )
        .is_ok());
        let incomplete = execute_bytes(
            &plan(vec![PlanNode::TakeBytes { length: u32::MAX }], 0),
            &[],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(incomplete.diagnostics[0].code, "parse.binary.incomplete");
    }

    #[test]
    fn signed_and_wide_unsigned_binary_values_are_canonical_without_truncation() {
        let signed = execute_bytes(
            &plan(
                vec![PlanNode::Signed {
                    width: 8,
                    endian: Endianness::Big,
                }],
                0,
            ),
            &u64::MAX.to_be_bytes(),
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(signed.value, Some(PlanValue::Int(-1)));
        let minimum = execute_bytes(
            &plan(
                vec![PlanNode::Signed {
                    width: 8,
                    endian: Endianness::Big,
                }],
                0,
            ),
            &i64::MIN.to_be_bytes(),
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(minimum.value, Some(PlanValue::Int(i64::MIN)));

        let wide = execute_bytes(
            &plan(
                vec![PlanNode::UnsignedWide {
                    width: 8,
                    endian: Endianness::Big,
                }],
                0,
            ),
            &u64::MAX.to_be_bytes(),
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            wide.value,
            Some(PlanValue::Record(BTreeMap::from([
                ("bit_width".into(), PlanValue::Int(64)),
                ("bytes_be".into(), PlanValue::Bytes(vec![0xff; 8])),
            ])))
        );
        let zero = execute_bytes(
            &plan(
                vec![PlanNode::UnsignedWide {
                    width: 8,
                    endian: Endianness::Big,
                }],
                0,
            ),
            &[0; 8],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            zero.value,
            Some(PlanValue::Record(BTreeMap::from([
                ("bit_width".into(), PlanValue::Int(0)),
                ("bytes_be".into(), PlanValue::Bytes(vec![0])),
            ])))
        );
    }

    #[test]
    fn binary_bit_cursor_tracks_fields_patterns_and_padding() {
        let fields = execute_bytes(
            &plan(
                vec![PlanNode::BitFields {
                    widths: vec![3, 5],
                    order: BitOrder::MsbFirst,
                    require_zero_padding: true,
                }],
                0,
            ),
            &[0b1011_0010],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            fields.value,
            Some(PlanValue::List(vec![PlanValue::Int(5), PlanValue::Int(18)]))
        );
        let lsb_fields = execute_bytes(
            &plan(
                vec![PlanNode::BitFields {
                    widths: vec![3, 5],
                    order: BitOrder::LsbFirst,
                    require_zero_padding: true,
                }],
                0,
            ),
            &[0x4d],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(lsb_fields.value, fields.value);
        let padding = execute_bytes(
            &plan(
                vec![PlanNode::BitFields {
                    widths: vec![3],
                    order: BitOrder::MsbFirst,
                    require_zero_padding: true,
                }],
                0,
            ),
            &[0b1011_0000],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(padding.diagnostics[0].code, "parse.binary.non_zero_padding");
        let mismatch = execute_bytes(
            &plan(
                vec![PlanNode::BitPattern {
                    bytes: vec![0xa0],
                    width: 4,
                    order: BitOrder::MsbFirst,
                }],
                0,
            ),
            &[0xb0],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            mismatch.diagnostics[0].code,
            "parse.binary.bit_pattern_mismatch"
        );
    }

    #[test]
    fn varint_and_zigzag_distinguish_canonical_encoding_limit_and_overflow() {
        let varint = |output| {
            plan(
                vec![PlanNode::Varint {
                    max_bytes: 10,
                    output,
                }],
                0,
            )
        };
        let value = execute_bytes(
            &varint(VarintOutput::Int),
            &[0xac, 0x02],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(value.value, Some(PlanValue::Int(300)));
        let non_canonical = execute_bytes(
            &varint(VarintOutput::Int),
            &[0x80, 0x00],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            non_canonical.diagnostics[0].code,
            "parse.binary.varint_non_canonical"
        );
        let incomplete = execute_bytes(
            &varint(VarintOutput::Int),
            &[0x80],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            incomplete.diagnostics[0].code,
            "parse.binary.varint_incomplete"
        );
        let too_long = execute_bytes(
            &plan(
                vec![PlanNode::Varint {
                    max_bytes: 1,
                    output: VarintOutput::Int,
                }],
                0,
            ),
            &[0x80],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(too_long.diagnostics[0].code, "parse.binary.varint_too_long");
        let overflow = execute_bytes(
            &varint(VarintOutput::Wide),
            &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(overflow.diagnostics[0].code, "parse.binary.varint_overflow");
        let zigzag = execute_bytes(
            &plan(vec![PlanNode::ZigZag { max_bytes: 10 }], 0),
            &[0x09],
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(zigzag.value, Some(PlanValue::Int(-5)));
    }

    #[test]
    fn binary_magic_and_crc32_report_stable_failures_and_return_payloads() {
        let magic = execute_bytes(
            &plan(
                vec![PlanNode::Magic {
                    bytes: b"REML".to_vec(),
                }],
                0,
            ),
            b"REMX",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(magic.diagnostics[0].code, "parse.binary.magic_mismatch");

        let mut input = b"123456789".to_vec();
        input.extend_from_slice(&0xcbf4_3926u32.to_be_bytes());
        let crc = execute_bytes(
            &plan(
                vec![PlanNode::Crc32 {
                    payload_length: 9,
                    endian: Endianness::Big,
                }],
                0,
            ),
            &input,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(crc.value, Some(PlanValue::Bytes(b"123456789".to_vec())));
        input[12] ^= 1;
        let mismatch = execute_bytes(
            &plan(
                vec![PlanNode::Crc32 {
                    payload_length: 9,
                    endian: Endianness::Big,
                }],
                0,
            ),
            &input,
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            mismatch.diagnostics[0].code,
            "parse.binary.checksum_mismatch"
        );
    }

    #[test]
    fn serialization_round_trip_is_deterministic() {
        let original = plan(
            vec![
                PlanNode::Integer {
                    radix: 10,
                    output: IntegerOutput::Int,
                },
                PlanNode::Map {
                    child: NodeId(0),
                    callback: CallbackRef::Named {
                        symbol: "increment".into(),
                        input: ValueKind::Int,
                        output: ValueKind::Int,
                    },
                },
            ],
            1,
        );
        let encoded = serde_json::to_vec(&original).expect("serialize");
        let decoded: ParserPlan = serde_json::from_slice(&encoded).expect("deserialize");
        assert_eq!(decoded, original);
        assert_eq!(serde_json::to_vec(&decoded).expect("reserialize"), encoded);
        assert_eq!(
            plan_cache_identity(&decoded).unwrap(),
            plan_cache_identity(&original).unwrap()
        );
        assert_eq!(plan_cache_scope(&original), PlanCacheScope::Persistent);

        let opaque = plan(
            vec![
                PlanNode::Map {
                    child: NodeId(1),
                    callback: CallbackRef::OpaqueClosure {
                        identity: "local-closure".into(),
                        capability: "parse.callback.opaque".into(),
                        input: ValueKind::Unit,
                        output: ValueKind::Unit,
                    },
                },
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
            ],
            0,
        );
        assert_eq!(plan_cache_scope(&opaque), PlanCacheScope::ProcessLocal);
    }

    #[test]
    fn fail_node_preserves_structured_message_and_extensions() {
        let diagnostic = PlanDiagnostic {
            code: "parser.number.invalid".into(),
            message: Some("invalid numeric literal: 1e9999".into()),
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Syntactic,
            unexpected: None,
            expected: SmallVec::new(),
            context: SmallVec::new(),
            secondary_spans: Vec::new(),
            primary_span: Some(ByteSpan { start: 0, end: 6 }),
            action: None,
            stage: Some("parser".into()),
            notes: vec!["numeric conversion failed".into()],
            extensions: BTreeMap::from([(
                "numeric".into(),
                serde_json::json!({"cause": "overflow"}),
            )]),
            fix: None,
        };
        let parser = plan(
            vec![PlanNode::Fail {
                diagnostic: Box::new(diagnostic.clone()),
            }],
            0,
        );
        let encoded = serde_json::to_vec(&parser).expect("serialize fail node");
        let decoded: ParserPlan = serde_json::from_slice(&encoded).expect("deserialize fail node");
        assert_eq!(decoded, parser);

        let result = execute(
            &decoded,
            "1e9999",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::Failure);
        assert_eq!(result.offset, 0);
        assert_eq!(result.diagnostics, vec![diagnostic]);
        assert_eq!(
            render_diagnostics_human(&result.diagnostics),
            "error[parser.number.invalid] at 0..6: invalid numeric literal: 1e9999"
        );
    }

    #[test]
    fn text_slice_nodes_preserve_utf8_and_terminator_lookahead() {
        let invalid_boundary = execute(
            &plan(vec![PlanNode::TakeText { bytes: 1 }], 0),
            "é",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(invalid_boundary.status, PlanStatus::Failure);
        assert_eq!(
            invalid_boundary.diagnostics[0].code,
            "parse.text.invalid_boundary"
        );

        let till = execute(
            &plan(
                vec![
                    PlanNode::Literal { text: "END".into() },
                    PlanNode::Till { end: NodeId(0) },
                ],
                1,
            ),
            "éaEND",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(till.status, PlanStatus::Success);
        assert_eq!(till.value, Some(PlanValue::Text("éa".into())));
        assert_eq!(till.offset, "éa".len());

        let take_while = execute(
            &plan(
                vec![PlanNode::TakeWhile {
                    callback: CallbackRef::Named {
                        symbol: "is_ascii_alpha".into(),
                        input: ValueKind::Char,
                        output: ValueKind::Bool,
                    },
                    min: 1,
                }],
                0,
            ),
            "abc1",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(take_while.value, Some(PlanValue::Text("abc".into())));
        assert_eq!(take_while.offset, 3);
    }

    #[test]
    fn unicode_nodes_use_canonical_tables_and_grapheme_boundaries() {
        let ranges = lexer_engine::canonical_unicode_ranges("general_category", "Lu")
            .expect("Unicode category must compile");
        let unicode = plan(
            vec![PlanNode::UnicodeClass {
                property: "general_category".into(),
                value: "Lu".into(),
                ranges: ranges.clone(),
            }],
            0,
        );
        assert_eq!(
            execute(
                &unicode,
                "A",
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            )
            .value,
            Some(PlanValue::Char('A'))
        );
        assert_eq!(
            execute(
                &unicode,
                "a",
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            )
            .status,
            PlanStatus::Failure
        );

        let mut drifted = unicode.clone();
        let PlanNode::UnicodeClass { ranges, .. } = &mut drifted.nodes[0] else {
            panic!("expected UnicodeClass");
        };
        ranges[0].start = ranges[0].start.saturating_add(1);
        assert_eq!(
            verify(&drifted, &VerifyLimits::default()).unwrap_err().code,
            "parse.plan.unicode_class_drift"
        );

        let grapheme = execute(
            &plan(vec![PlanNode::Grapheme], 0),
            "e\u{301}x",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(grapheme.value, Some(PlanValue::Text("e\u{301}".into())));
        assert_eq!(grapheme.offset, "e\u{301}".len());

        let bidi = execute(
            &plan(vec![PlanNode::ForbidBidiControls], 0),
            "a\u{202e}b",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(bidi.status, PlanStatus::Failure);
        assert_eq!(
            bidi.diagnostics[0].code,
            "parse.unicode.bidi_control_forbidden"
        );
        assert!(!bidi.consumed);
    }

    #[test]
    fn numeric_and_literal_nodes_preserve_values_and_diagnostics() {
        let execute_node = |node, input| {
            execute(
                &plan(vec![node], 0),
                input,
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            )
        };

        let integer = execute_node(PlanNode::IntegerAuto, "0xCA_FE!");
        assert_eq!(
            integer.value,
            Some(PlanValue::Tuple(vec![
                PlanValue::Int(16),
                PlanValue::Text("CA_FE".into()),
            ]))
        );
        assert_eq!(integer.offset, 7);

        let float = execute_node(PlanNode::Float, "-12.5e+2x");
        assert_eq!(float.value, Some(PlanValue::Text("-12.5e+2".into())));
        assert_eq!(float.offset, 8);

        let escaped = execute_node(
            PlanNode::StringLiteral {
                kind: StringLiteralKind::Escaped,
            },
            "\"a\\n\\u{41}\"x",
        );
        assert_eq!(escaped.value, Some(PlanValue::Text("a\nA".into())));

        let unterminated = execute_node(
            PlanNode::StringLiteral {
                kind: StringLiteralKind::Escaped,
            },
            "\"body",
        );
        assert_eq!(unterminated.status, PlanStatus::Failure);
        assert_eq!(unterminated.offset, 0);
        assert_eq!(
            unterminated.diagnostics[0].code,
            "parse.literal.string_unterminated"
        );
        assert_eq!(
            unterminated.diagnostics[0].primary_span,
            Some(ByteSpan { start: 0, end: 5 })
        );

        let raw = execute_node(
            PlanNode::StringLiteral {
                kind: StringLiteralKind::Raw { hashes: 1 },
            },
            "r#\"a\"b\"#x",
        );
        assert_eq!(raw.value, Some(PlanValue::Text("a\"b".into())));

        let multiline = execute_node(
            PlanNode::StringLiteral {
                kind: StringLiteralKind::Multiline { dedent: true },
            },
            "\"\"\"  a\n    b\"\"\"x",
        );
        assert_eq!(multiline.value, Some(PlanValue::Text("a\n  b".into())));

        let character = execute_node(PlanNode::CharLiteral, "'\\u{1F642}'x");
        assert_eq!(character.value, Some(PlanValue::Char('🙂')));

        let multiple = execute_node(PlanNode::CharLiteral, "'ab'");
        assert_eq!(multiple.status, PlanStatus::Failure);
        assert_eq!(multiple.diagnostics[0].code, "parse.literal.char_multiple");

        let invalid_hashes = plan(
            vec![PlanNode::StringLiteral {
                kind: StringLiteralKind::Raw { hashes: 256 },
            }],
            0,
        );
        assert_eq!(
            verify(&invalid_hashes, &VerifyLimits::default())
                .unwrap_err()
                .code,
            "parse.plan.literal_hash_limit_exceeded"
        );
    }

    #[test]
    fn many_till_sync_and_block_recovery_are_progress_safe() {
        let many_till = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "!".into() },
                PlanNode::ManyTill {
                    item: NodeId(0),
                    end: NodeId(1),
                },
            ],
            2,
        );
        let repeated = execute(
            &many_till,
            "aa!rest",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            repeated.value,
            Some(PlanValue::List(vec![
                PlanValue::Text("a".into()),
                PlanValue::Text("a".into()),
            ]))
        );
        assert_eq!(repeated.offset, 3);

        let empty_item = plan(
            vec![
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
                PlanNode::Literal { text: "!".into() },
                PlanNode::ManyTill {
                    item: NodeId(0),
                    end: NodeId(1),
                },
            ],
            2,
        );
        assert_eq!(
            execute(
                &empty_item,
                "x",
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            )
            .diagnostics[0]
                .code,
            "parse.repeat.empty_success"
        );

        let sync = plan(
            vec![
                PlanNode::Literal { text: ";".into() },
                PlanNode::SyncTo { sync: NodeId(0) },
            ],
            1,
        );
        let synchronized = execute(
            &sync,
            "abc;tail",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(synchronized.value, Some(PlanValue::Unit));
        assert_eq!(synchronized.offset, 4);

        let empty_sync = plan(
            vec![
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
                PlanNode::SyncTo { sync: NodeId(0) },
            ],
            1,
        );
        assert_eq!(
            execute(
                &empty_sync,
                "x",
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            )
            .diagnostics[0]
                .code,
            "parse.sync.empty_success"
        );

        let delayed_empty_sync = plan(
            vec![
                PlanNode::Literal { text: ";".into() },
                PlanNode::Lookahead { child: NodeId(0) },
                PlanNode::SyncTo { sync: NodeId(1) },
            ],
            2,
        );
        let scanned_empty_sync = execute(
            &delayed_empty_sync,
            "xy;",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(
            scanned_empty_sync.diagnostics[0].code,
            "parse.sync.empty_success"
        );

        let recover_block = plan(
            vec![
                PlanNode::Literal { text: "ok".into() },
                PlanNode::Literal { text: "(".into() },
                PlanNode::Literal { text: ")".into() },
                PlanNode::RecoverBlock {
                    child: NodeId(0),
                    open: NodeId(1),
                    close: NodeId(2),
                    value: PlanValue::Text("fallback".into()),
                    context: vec!["panic_block".into()],
                },
            ],
            3,
        );
        let recovered = execute(
            &recover_block,
            "(a(b)c)tail",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(recovered.status, PlanStatus::Recovered);
        assert_eq!(recovered.value, Some(PlanValue::Text("fallback".into())));
        assert_eq!(recovered.offset, 7);
        assert!(matches!(
            recovered.diagnostics[0].action,
            Some(RecoveryAction::Skip { .. })
        ));
    }

    #[test]
    fn indentation_and_layout_tokens_are_transactional() {
        let profile = LayoutProfile {
            indent_token: "<indent>".into(),
            dedent_token: "<dedent>".into(),
            newline_token: "<newline>".into(),
            offside: true,
            allow_mixed_tabs: false,
        };
        let layout = plan(
            vec![
                PlanNode::Layout {
                    profile: profile.clone(),
                },
                PlanNode::Literal {
                    text: "block".into(),
                },
                PlanNode::SkipLeft {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::LayoutToken {
                    profile: profile.clone(),
                    token: "<dedent>".into(),
                },
                PlanNode::LayoutToken {
                    profile: profile.clone(),
                    token: "<newline>".into(),
                },
                PlanNode::Choice {
                    alternatives: vec![NodeId(3), NodeId(4)],
                },
                PlanNode::SkipRight {
                    left: NodeId(2),
                    right: NodeId(5),
                },
                PlanNode::LayoutToken {
                    profile: profile.clone(),
                    token: "<indent>".into(),
                },
                PlanNode::SkipRight {
                    left: NodeId(6),
                    right: NodeId(7),
                },
                PlanNode::Literal {
                    text: "line".into(),
                },
                PlanNode::SkipRight {
                    left: NodeId(8),
                    right: NodeId(9),
                },
                PlanNode::LayoutToken {
                    profile: profile.clone(),
                    token: "<newline>".into(),
                },
                PlanNode::SkipRight {
                    left: NodeId(10),
                    right: NodeId(11),
                },
                PlanNode::LayoutToken {
                    profile,
                    token: "<dedent>".into(),
                },
                PlanNode::SkipRight {
                    left: NodeId(12),
                    right: NodeId(13),
                },
            ],
            14,
        );
        let result = execute(
            &layout,
            "block\n  line\nnext",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut RejectCallbacks,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.offset, 13);

        let indent = plan(
            vec![
                PlanNode::Literal { text: "  ".into() },
                PlanNode::Indent {
                    column: 2,
                    relation: IndentRelation::Greater,
                },
                PlanNode::SkipRight {
                    left: NodeId(0),
                    right: NodeId(1),
                },
            ],
            2,
        );
        let result = execute(
            &indent,
            "  x",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut RejectCallbacks,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.offset, 2);
    }

    #[test]
    fn chain_applies_dynamic_operator_with_requested_associativity() {
        #[derive(Default)]
        struct DynamicHost;
        impl CallbackHost for DynamicHost {
            fn invoke(
                &mut self,
                _callback: &CallbackRef,
                _value: PlanValue,
            ) -> Result<PlanValue, CallbackError> {
                unreachable!("chain test does not use static callbacks")
            }

            fn invoke_dynamic(
                &mut self,
                callable: PlanValue,
                arguments: Vec<PlanValue>,
            ) -> Result<PlanValue, CallbackError> {
                assert!(matches!(callable, PlanValue::Opaque { .. }));
                let [PlanValue::Int(left), PlanValue::Int(right)] = arguments.as_slice() else {
                    return Err(CallbackError {
                        code: "test.type".into(),
                        message: "expected two integers".into(),
                    });
                };
                Ok(PlanValue::Int(left - right))
            }
        }

        let nodes = vec![
            PlanNode::Integer {
                radix: 10,
                output: IntegerOutput::Int,
            },
            PlanNode::Literal { text: "+".into() },
            PlanNode::Value {
                value: PlanValue::Opaque {
                    identity: "subtract".into(),
                    capability: "test.dynamic".into(),
                },
            },
            PlanNode::SkipLeft {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::Chain {
                term: NodeId(0),
                operator: NodeId(3),
                associativity: ChainAssociativity::Left,
            },
        ];
        let mut limits = VerifyLimits::default();
        limits.capabilities.extend([
            "parse.callback.dynamic_closure".into(),
            "test.dynamic".into(),
        ]);
        let left = execute(
            &plan(nodes.clone(), 4),
            "10+3+2",
            &limits,
            &ExecutionLimits::default(),
            &mut DynamicHost,
        );
        assert_eq!(left.value, Some(PlanValue::Int(5)));

        let mut right_nodes = nodes;
        right_nodes[4] = PlanNode::Chain {
            term: NodeId(0),
            operator: NodeId(3),
            associativity: ChainAssociativity::Right,
        };
        let right = execute(
            &plan(right_nodes, 4),
            "10+3+2",
            &limits,
            &ExecutionLimits::default(),
            &mut DynamicHost,
        );
        assert_eq!(right.value, Some(PlanValue::Int(9)));
    }

    #[test]
    fn case_insensitive_literal_uses_nfkc_case_fold_and_preserves_input() {
        let parser = plan(
            vec![PlanNode::CaseInsensitiveLiteral {
                text: "Straße".into(),
            }],
            0,
        );
        let matched = execute(
            &parser,
            "STRASSE!",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(matched.status, PlanStatus::Success);
        assert_eq!(matched.value, Some(PlanValue::Text("STRASSE".into())));
        assert_eq!(matched.offset, 7);

        let rejected = execute(
            &parser,
            "STRASZE",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut Host,
        );
        assert_eq!(rejected.status, PlanStatus::Failure);
        assert_eq!(rejected.offset, 0);
    }

    #[test]
    fn nested_delimiters_report_depth_limit_with_byte_span() {
        let parser = plan(
            vec![PlanNode::NestedDelimited {
                open: "(".into(),
                close: ")".into(),
            }],
            0,
        );
        let result = execute(
            &parser,
            "((((()))))",
            &VerifyLimits::default(),
            &ExecutionLimits {
                max_call_depth: 4,
                ..ExecutionLimits::default()
            },
            &mut Host,
        );
        assert_eq!(result.status, PlanStatus::ResourceLimit);
        assert_eq!(result.offset, 4);
        assert_eq!(result.metrics.max_call_depth, 5);
        assert_eq!(result.metrics.steps, 5);
        assert_eq!(result.diagnostics[0].code, "parse.resource.depth_limit");
        assert_eq!(
            result.diagnostics[0].primary_span,
            Some(ByteSpan { start: 4, end: 5 })
        );
    }

    fn recursive_plan(nodes: Vec<PlanNode>, rules: Vec<ParserRule>, entry: u32) -> RuleParserPlan {
        RuleParserPlan {
            version: RULE_PLAN_FORMAT_VERSION,
            entry_rule: RuleId(entry),
            input_kind: InputKind::Text,
            plan: plan(nodes, 0),
            rules,
        }
    }

    fn parser_rule(id: u32, name: &str, root: Option<u32>) -> ParserRule {
        ParserRule {
            id: RuleId(id),
            name: name.into(),
            input_kind: InputKind::Text,
            root: root.map(NodeId),
            output: ValueKind::Any,
            callback: None,
        }
    }

    #[test]
    fn rule_plan_uses_finite_tables_for_consuming_direct_and_mutual_recursion() {
        let direct = recursive_plan(
            vec![
                PlanNode::Literal { text: "(".into() },
                PlanNode::RuleRef { rule: RuleId(1) },
                PlanNode::Then {
                    left: NodeId(0),
                    right: NodeId(1),
                },
            ],
            vec![parser_rule(1, "nested", Some(2))],
            1,
        );
        verify_rule_plan(&direct, &VerifyLimits::default()).expect("direct recursion");

        let mutual = recursive_plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::RuleRef { rule: RuleId(2) },
                PlanNode::Then {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::Literal { text: "b".into() },
                PlanNode::RuleRef { rule: RuleId(1) },
                PlanNode::Then {
                    left: NodeId(3),
                    right: NodeId(4),
                },
            ],
            vec![parser_rule(1, "a", Some(2)), parser_rule(2, "b", Some(5))],
            1,
        );
        verify_rule_plan(&mutual, &VerifyLimits::default()).expect("mutual recursion");
        let encoded = serde_json::to_vec(&mutual).expect("encode rule plan");
        let decoded: RuleParserPlan = serde_json::from_slice(&encoded).expect("decode rule plan");
        assert_eq!(decoded, mutual);
    }

    #[test]
    fn rule_plan_rejects_missing_duplicate_uninitialized_mismatched_and_zero_cycle_rules() {
        let cases = [
            (
                recursive_plan(
                    vec![PlanNode::RuleRef { rule: RuleId(9) }],
                    vec![parser_rule(1, "entry", Some(0))],
                    1,
                ),
                "parse.plan.rule_reference_missing",
            ),
            (
                recursive_plan(
                    vec![PlanNode::Value {
                        value: PlanValue::Unit,
                    }],
                    vec![
                        parser_rule(1, "first", Some(0)),
                        parser_rule(1, "second", Some(0)),
                    ],
                    1,
                ),
                "parse.plan.rule_id_duplicate",
            ),
            (
                recursive_plan(
                    vec![PlanNode::Value {
                        value: PlanValue::Unit,
                    }],
                    vec![parser_rule(1, "entry", None)],
                    1,
                ),
                "parse.plan.rule_uninitialized",
            ),
            (
                {
                    let mut value = recursive_plan(
                        vec![PlanNode::Value {
                            value: PlanValue::Unit,
                        }],
                        vec![parser_rule(1, "entry", Some(0))],
                        1,
                    );
                    value.rules[0].input_kind = InputKind::Bytes;
                    value
                },
                "parse.plan.rule_input_kind_mismatch",
            ),
            (
                recursive_plan(
                    vec![PlanNode::RuleRef { rule: RuleId(1) }],
                    vec![parser_rule(1, "entry", Some(0))],
                    1,
                ),
                "parse.plan.zero_consumption_rule_cycle",
            ),
        ];
        for (value, expected) in cases {
            let diagnostic = verify_rule_plan(&value, &VerifyLimits::default())
                .expect_err("invalid rule plan must fail closed");
            assert_eq!(diagnostic.code, expected);
        }
    }

    #[test]
    fn legacy_parser_plan_rejects_standalone_rule_references() {
        let legacy = plan(vec![PlanNode::RuleRef { rule: RuleId(1) }], 0);
        let diagnostic = verify(&legacy, &VerifyLimits::default()).expect_err("rule envelope");
        assert_eq!(diagnostic.code, "parse.plan.rule_context_required");
    }

    fn language_rule_plan() -> RuleParserPlan {
        let callback = |symbol: &str| {
            Some(CallbackRef::Named {
                symbol: symbol.into(),
                input: ValueKind::Any,
                output: ValueKind::Variant,
            })
        };
        let nodes = vec![
            PlanNode::Literal { text: "x".into() },
            PlanNode::Literal { text: "(".into() },
            PlanNode::RuleRef { rule: RuleId(2) },
            PlanNode::Literal { text: ")".into() },
            PlanNode::SkipLeft {
                left: NodeId(1),
                right: NodeId(2),
            },
            PlanNode::SkipRight {
                left: NodeId(4),
                right: NodeId(3),
            },
            PlanNode::Choice {
                alternatives: vec![NodeId(0), NodeId(5)],
            },
            PlanNode::Literal { text: "T".into() },
            PlanNode::Literal { text: "[".into() },
            PlanNode::RuleRef { rule: RuleId(1) },
            PlanNode::Literal { text: "]".into() },
            PlanNode::SkipLeft {
                left: NodeId(8),
                right: NodeId(9),
            },
            PlanNode::SkipRight {
                left: NodeId(11),
                right: NodeId(10),
            },
            PlanNode::Choice {
                alternatives: vec![NodeId(7), NodeId(12)],
            },
            PlanNode::Literal {
                text: "let ".into(),
            },
            PlanNode::RuleRef { rule: RuleId(1) },
            PlanNode::Literal { text: ":".into() },
            PlanNode::RuleRef { rule: RuleId(2) },
            PlanNode::SkipLeft {
                left: NodeId(14),
                right: NodeId(15),
            },
            PlanNode::SkipLeft {
                left: NodeId(16),
                right: NodeId(17),
            },
            PlanNode::Then {
                left: NodeId(18),
                right: NodeId(19),
            },
        ];
        let mut value = recursive_plan(
            nodes,
            vec![
                parser_rule(1, "expr", Some(6)),
                parser_rule(2, "type", Some(13)),
                parser_rule(3, "decl", Some(20)),
            ],
            3,
        );
        value.rules[0].output = ValueKind::Variant;
        value.rules[0].callback = callback("ast.expr");
        value.rules[1].output = ValueKind::Variant;
        value.rules[1].callback = callback("ast.type");
        value.rules[2].output = ValueKind::Variant;
        value.rules[2].callback = callback("ast.decl");
        value
    }

    #[test]
    fn recursive_rules_share_callbacks_and_budget_across_mutual_recursion() {
        #[derive(Default)]
        struct AstHost;
        impl CallbackHost for AstHost {
            fn invoke(
                &mut self,
                callback: &CallbackRef,
                value: PlanValue,
            ) -> Result<PlanValue, CallbackError> {
                let CallbackRef::Named { symbol, .. } = callback else {
                    unreachable!("fixture uses named callbacks")
                };
                Ok(PlanValue::Variant {
                    tag: symbol.clone(),
                    values: vec![value],
                })
            }
        }

        let parser = language_rule_plan();
        let analysis = analyze_rule_plan_fixed_point(&parser, &VerifyLimits::default())
            .expect("recursive fixed-point analysis");
        assert_eq!(analysis.rules.len(), 3);
        assert_eq!(
            analysis.rules[0].first_text_literals,
            ["(".to_string(), "x".to_string()]
        );
        assert_eq!(
            analysis.rules[1].first_text_literals,
            ["T".to_string(), "[".to_string()]
        );
        assert!(analysis.rules.iter().all(|rule| !rule.nullable));
        let result = execute_rule_plan(
            &parser,
            "let (T):[x]",
            &VerifyLimits::default(),
            &ExecutionLimits::default(),
            &mut AstHost,
        );
        assert_eq!(result.status, PlanStatus::Success);
        assert_eq!(result.offset, "let (T):[x]".len());
        assert_eq!(result.metrics.callback_count, 5);
        assert!(matches!(
            result.value,
            Some(PlanValue::Variant { ref tag, .. }) if tag == "ast.decl"
        ));

        let depth = execute_rule_plan(
            &parser,
            "let (T):[x]",
            &VerifyLimits::default(),
            &ExecutionLimits {
                max_call_depth: 4,
                ..ExecutionLimits::default()
            },
            &mut AstHost,
        );
        assert_eq!(depth.status, PlanStatus::ResourceLimit);
        assert_eq!(depth.diagnostics[0].code, "parse.resource.depth_limit");

        let steps = execute_rule_plan(
            &parser,
            "let (T):[x]",
            &VerifyLimits::default(),
            &ExecutionLimits {
                max_steps: 3,
                ..ExecutionLimits::default()
            },
            &mut AstHost,
        );
        assert_eq!(steps.status, PlanStatus::ResourceLimit);
        assert_eq!(steps.diagnostics[0].code, "parse.resource.step_limit");
    }

    #[test]
    fn recursive_rule_values_survive_repeated_construction_execution_and_disposal() {
        struct IdentityHost;
        impl CallbackHost for IdentityHost {
            fn invoke(
                &mut self,
                callback: &CallbackRef,
                value: PlanValue,
            ) -> Result<PlanValue, CallbackError> {
                let tag = match callback {
                    CallbackRef::Named { symbol, .. } => symbol.clone(),
                    CallbackRef::OpaqueClosure { identity, .. } => identity.clone(),
                };
                Ok(PlanValue::Variant {
                    tag,
                    values: vec![value],
                })
            }
        }
        let parser = language_rule_plan();
        let mut retained = None;
        for _ in 0..1_000 {
            let cloned = parser.clone();
            let result = execute_rule_plan(
                &cloned,
                "let x:T",
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut IdentityHost,
            );
            assert_eq!(result.status, PlanStatus::Success);
            retained = result.value;
        }
        drop(parser);
        assert!(matches!(
            retained,
            Some(PlanValue::Variant { ref tag, .. }) if tag == "ast.decl"
        ));
    }

    proptest! {
        #[test]
        fn literal_never_consumes_past_utf8_input(text in ".{0,32}", input in ".{0,64}") {
            let parser = plan(vec![PlanNode::Literal { text }], 0);
            let result = execute(
                &parser,
                &input,
                &VerifyLimits::default(),
                &ExecutionLimits::default(),
                &mut Host,
            );
            prop_assert!(result.offset <= input.len());
            prop_assert!(input.is_char_boundary(result.offset));
        }
    }
}

#[cfg(test)]
mod value_leaves_tests;
