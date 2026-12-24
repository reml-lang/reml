use super::*;

mod before {
    use super::*;
    pub(super) fn rule_plan_contract_manifest(
    ) -> Result<RulePlanContractManifest, serde_json::Error> {
        serde_json::from_str(RULE_PLAN_CONTRACT_JSON)
    }

    pub(super) fn validate_rule_plan_contract_manifest(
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

    pub(super) fn plan_contract_manifest() -> Result<PlanContractManifest, serde_json::Error> {
        serde_json::from_str(PLAN_CONTRACT_JSON)
    }

    pub(super) fn validate_plan_contract_manifest(
        manifest: &PlanContractManifest,
    ) -> Result<(), String> {
        if manifest.schema != PLAN_CONTRACT_SCHEMA || manifest.format_version != PLAN_FORMAT_VERSION
        {
            return Err("parse.plan.contract.version_drift".into());
        }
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
        if manifest.node_operations != expected_nodes {
            return Err("parse.plan.contract.node_drift".into());
        }
        let expected_plan_fields = [
            "version",
            "root",
            "nodes",
            "constants",
            "source_map",
            "declared_limits",
            "metadata",
        ];
        if manifest.plan_fields != expected_plan_fields {
            return Err("parse.plan.contract.field_drift".into());
        }
        if manifest.diagnostic_schema != REPORT_SCHEMA
            || manifest.diagnostic_fields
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
            || manifest.diagnostic_severities != ["error", "warning", "info"]
            || manifest.diagnostic_causes
                != ["lexical", "syntactic", "resource", "contract", "callback"]
            || manifest.recovery_actions != ["default", "insert", "delete", "skip"]
        {
            return Err("parse.plan.contract.diagnostic_drift".into());
        }
        let mut paths = BTreeSet::new();
        for lowering in &manifest.public_lowerings {
            if !paths.insert(&lowering.source_path) {
                return Err("parse.plan.contract.duplicate_lowering".into());
            }
            if !manifest.node_operations.contains(&lowering.node_operation) {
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
}

#[test]
fn canonical_contract_data_and_public_paths_remain_identical() {
    let current = crate::plan_contract_manifest().unwrap();
    let original = before::plan_contract_manifest().unwrap();
    assert_eq!(current, original);
    assert_eq!(
        serde_json::to_vec(&current).unwrap(),
        serde_json::to_vec(&original).unwrap()
    );
    assert_eq!(crate::validate_plan_contract_manifest(&current), Ok(()));
    let rule = crate::rule_plan_contract_manifest().unwrap();
    assert_eq!(rule, before::rule_plan_contract_manifest().unwrap());
    assert_eq!(
        crate::validate_rule_plan_contract_manifest(&rule),
        before::validate_rule_plan_contract_manifest(&rule)
    );
}

#[test]
fn all_contract_failures_and_combined_priority_match_original() {
    let original = plan_contract_manifest().unwrap();
    let mut cases = Vec::new();
    for which in 0..16 {
        let mut m = original.clone();
        match which {
            0 => m.schema = "不正".into(),
            1 => m.format_version = u16::MAX,
            2 => m.node_operations.reverse(),
            3 => m.plan_fields.reverse(),
            4 => m.diagnostic_schema = "不正".into(),
            5 => m.diagnostic_fields.reverse(),
            6 => m.diagnostic_severities.reverse(),
            7 => m.diagnostic_causes.reverse(),
            8 => m.recovery_actions.reverse(),
            9 => m.public_lowerings.push(m.public_lowerings[0].clone()),
            10 => m.public_lowerings[0].node_operation = "不正".into(),
            11 => m.public_lowerings[0].input_kind = "不正".into(),
            12 => m.public_lowerings[0].stage = "不正".into(),
            13 => {
                m.schema = "不正".into();
                m.node_operations.reverse();
                m.plan_fields.reverse();
            }
            14 => {
                m.node_operations.reverse();
                m.diagnostic_fields.reverse();
            }
            15 => {
                m.public_lowerings[0].node_operation = "不正".into();
                m.public_lowerings[0].input_kind = "不正".into();
                m.public_lowerings[0].stage = "不正".into();
            }
            _ => unreachable!(),
        }
        cases.push(m);
    }
    for m in cases {
        let expected = before::validate_plan_contract_manifest(&m);
        assert!(expected.is_err());
        assert_eq!(validate_plan_contract_manifest(&m), expected);
    }
    for version in [0, 1, u16::MAX] {
        let mut r = rule_plan_contract_manifest().unwrap();
        r.format_version = version;
        assert_eq!(
            validate_rule_plan_contract_manifest(&r),
            before::validate_rule_plan_contract_manifest(&r)
        );
    }
}

#[test]
fn lowering_order_membership_and_allowed_stages_match_original() {
    let original = plan_contract_manifest().unwrap();
    for stage in [
        "g3_migration",
        "g6_token_input",
        "production_hardening_s1",
        "internal",
    ] {
        for kind in ["text", "bytes", "tokens"] {
            let mut m = original.clone();
            m.public_lowerings[0].stage = stage.into();
            m.public_lowerings[0].input_kind = kind.into();
            assert_eq!(validate_plan_contract_manifest(&m), Ok(()));
            assert_eq!(
                validate_plan_contract_manifest(&m),
                before::validate_plan_contract_manifest(&m)
            );
        }
    }
    let mut reversed = original.clone();
    reversed.public_lowerings.reverse();
    assert_eq!(
        validate_plan_contract_manifest(&reversed),
        before::validate_plan_contract_manifest(&reversed)
    );
}
