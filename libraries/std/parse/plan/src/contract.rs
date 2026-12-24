//! Loads the plan serialization contract and checks for drift. Defines rejection order for schemas, tables, diagnostics, and lowering.

use crate::{
    PLAN_CONTRACT_SCHEMA, PLAN_FORMAT_VERSION, REPORT_SCHEMA, RULE_PLAN_CONTRACT_SCHEMA,
    RULE_PLAN_FORMAT_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const PLAN_CONTRACT_JSON: &str = include_str!("../data/parse_plan_contract_v1.json");
const RULE_PLAN_CONTRACT_JSON: &str = include_str!("../data/parse_rule_plan_contract_v1.json");

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PlanContractManifest {
    pub schema: String,
    pub format_version: u16,
    pub semantics_owner: String,
    pub plan_fields: Vec<String>,
    pub node_operations: Vec<String>,
    pub value_kinds: Vec<String>,
    pub callback_kinds: Vec<String>,
    pub result_statuses: Vec<String>,
    pub resource_limits: Vec<String>,
    pub verifier_diagnostics: Vec<String>,
    pub diagnostic_schema: String,
    pub diagnostic_fields: Vec<String>,
    pub diagnostic_severities: Vec<String>,
    pub diagnostic_causes: Vec<String>,
    pub recovery_actions: Vec<String>,
    pub public_lowerings: Vec<PublicPlanLowering>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PublicPlanLowering {
    pub source_path: String,
    pub node_operation: String,
    pub input_kind: String,
    pub stage: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RulePlanContractManifest {
    pub schema: String,
    pub format_version: u16,
    pub legacy_plan_version: u16,
    pub envelope_fields: Vec<String>,
    pub rule_fields: Vec<String>,
    pub reference_operation: String,
    pub verifier_diagnostics: Vec<String>,
}

pub fn rule_plan_contract_manifest() -> Result<RulePlanContractManifest, serde_json::Error> {
    serde_json::from_str(RULE_PLAN_CONTRACT_JSON)
}

pub fn validate_rule_plan_contract_manifest(
    manifest: &RulePlanContractManifest,
) -> Result<(), String> {
    if manifest.schema != RULE_PLAN_CONTRACT_SCHEMA
        || manifest.format_version != RULE_PLAN_FORMAT_VERSION
        || manifest.legacy_plan_version != PLAN_FORMAT_VERSION
    {
        return Err("parse.plan.rule_contract.version_drift".into());
    }
    if manifest.envelope_fields != ["version", "entry_rule", "input_kind", "plan", "rules"]
        || manifest.rule_fields != ["id", "name", "input_kind", "root", "output", "callback"]
        || manifest.reference_operation != "rule_ref"
    {
        return Err("parse.plan.rule_contract.field_drift".into());
    }
    Ok(())
}

pub fn plan_contract_manifest() -> Result<PlanContractManifest, serde_json::Error> {
    serde_json::from_str(PLAN_CONTRACT_JSON)
}

pub fn validate_plan_contract_manifest(manifest: &PlanContractManifest) -> Result<(), String> {
    validate_contract_version(&manifest.schema, manifest.format_version)?;
    validate_node_operations(&manifest.node_operations)?;
    validate_plan_fields(&manifest.plan_fields)?;
    validate_diagnostic_contract(
        &manifest.diagnostic_schema,
        &manifest.diagnostic_fields,
        &manifest.diagnostic_severities,
        &manifest.diagnostic_causes,
        &manifest.recovery_actions,
    )?;
    validate_public_lowerings(&manifest.public_lowerings, &manifest.node_operations)?;
    Ok(())
}

fn validate_contract_version(schema: &str, version: u16) -> Result<(), String> {
    if schema != PLAN_CONTRACT_SCHEMA || version != PLAN_FORMAT_VERSION {
        return Err("parse.plan.contract.version_drift".into());
    }
    Ok(())
}

fn validate_node_operations(node_operations: &[String]) -> Result<(), String> {
    let expected_nodes = [
        "attempt",
        "byte_any",
        "byte_literal",
        "byte_range",
        "bit_fields",
        "bit_pattern",
        "boundary",
        "case_insensitive_literal",
        "char_literal",
        "char_set",
        "chain",
        "unary_operators",
        "ternary_operators",
        "choice",
        "column",
        "commit",
        "constant",
        "context",
        "crc32",
        "cut",
        "eof",
        "fail",
        "float",
        "forbid_bidi_controls",
        "grapheme",
        "identifier",
        "line_comment",
        "block_comment",
        "indent",
        "integer",
        "integer_auto",
        "item",
        "label",
        "literal",
        "length_prefixed",
        "line_ending",
        "layout",
        "layout_token",
        "lookahead",
        "map",
        "magic",
        "many_till",
        "not_followed_by",
        "optional",
        "peek",
        "position",
        "recover_default",
        "recover_block",
        "repeat",
        "satisfy",
        "signed",
        "separated",
        "skip_left",
        "skip_right",
        "string_literal",
        "sync_to",
        "then",
        "take_bytes",
        "take_codepoints",
        "take_text",
        "take_while",
        "till",
        "token_any",
        "token_decode",
        "token_kind",
        "token_lexeme",
        "token_position",
        "token_view_any",
        "token_view_kind",
        "token_view_lexeme",
        "unicode_class",
        "unsigned",
        "unsigned_wide",
        "value",
        "varint",
        "whitespace",
        "remaining_bytes",
        "zig_zag",
    ];
    if node_operations != expected_nodes.as_slice() {
        return Err("parse.plan.contract.node_drift".into());
    }
    Ok(())
}

fn validate_plan_fields(plan_fields: &[String]) -> Result<(), String> {
    let expected_plan_fields = [
        "version",
        "root",
        "nodes",
        "constants",
        "source_map",
        "declared_limits",
        "metadata",
    ];
    if plan_fields != expected_plan_fields.as_slice() {
        return Err("parse.plan.contract.field_drift".into());
    }
    Ok(())
}

fn validate_diagnostic_contract(
    schema: &str,
    fields: &[String],
    severities: &[String],
    causes: &[String],
    actions: &[String],
) -> Result<(), String> {
    if schema != REPORT_SCHEMA
        || fields
            != [
                "code",
                "message",
                "severity",
                "cause",
                "unexpected",
                "expected",
                "context",
                "primary_span",
                "secondary_spans",
                "action",
                "stage",
                "notes",
                "extensions",
                "fix",
            ]
        || severities != ["error", "warning", "info"]
        || causes != ["lexical", "syntactic", "resource", "contract", "callback"]
        || actions != ["default", "insert", "delete", "skip"]
    {
        return Err("parse.plan.contract.diagnostic_drift".into());
    }
    Ok(())
}

fn validate_public_lowerings(
    lowerings: &[PublicPlanLowering],
    node_operations: &[String],
) -> Result<(), String> {
    let mut paths = BTreeSet::new();
    for lowering in lowerings {
        if !paths.insert(&lowering.source_path) {
            return Err("parse.plan.contract.duplicate_lowering".into());
        }
        if !node_operations.contains(&lowering.node_operation) {
            return Err("parse.plan.contract.unknown_lowering_node".into());
        }
        if !matches!(lowering.input_kind.as_str(), "text" | "bytes" | "tokens") {
            return Err("parse.plan.contract.input_kind_invalid".into());
        }
        if lowering.stage != "g3_migration"
            && lowering.stage != "g6_token_input"
            && lowering.stage != "production_hardening_s1"
            && lowering.stage != "internal"
        {
            return Err("parse.plan.contract.lowering_stage_invalid".into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "contract_tests.rs"]
mod tests;
