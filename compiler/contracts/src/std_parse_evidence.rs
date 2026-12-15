//! Versioned machine-readable contract for `std.parse` production evidence.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const STD_PARSE_EVIDENCE_SCHEMA_V1: &str = "reml.std-parse-evidence/1";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StdParseEvidence {
    pub schema: String,
    pub run_id: String,
    pub git_commit: String,
    pub contract_digest: String,
    pub fixture_digest: String,
    pub toolchain: String,
    pub environment: String,
    pub started_at: String,
    pub finished_at: String,
    pub status: RunStatus,
    pub commands: Vec<EvidenceCommand>,
    pub surface_evidence: Vec<SurfaceEvidence>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pass,
    Fail,
    Blocked,
    Stale,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EvidenceCommand {
    pub id: String,
    pub argv: Vec<String>,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub log_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SurfaceEvidence {
    pub surface_key: String,
    pub operation: String,
    pub engine: EvidenceEngine,
    pub stage: EvidenceStage,
    pub outcome: EvidenceOutcome,
    pub fixture_id: Option<String>,
    pub reason_code: Option<String>,
    pub owner: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceEngine {
    Frontend,
    SharedCore,
    Mir,
    NativeAot,
    Jit,
    WasmBrowser,
    WasmWasi,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceStage {
    Registration,
    SharedCoreUnit,
    Adapter,
    PublicE2e,
    ProductionCorpus,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceOutcome {
    Pass,
    Fail,
    Blocked,
    Unsupported,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceValidationError {
    pub code: &'static str,
    pub path: String,
}

impl EvidenceValidationError {
    fn new(code: &'static str, path: impl Into<String>) -> Self {
        Self {
            code,
            path: path.into(),
        }
    }
}

impl StdParseEvidence {
    pub fn decode_and_validate(input: &str) -> Result<Self, Vec<EvidenceValidationError>> {
        let decoded = serde_json::from_str::<Self>(input).map_err(|error| {
            vec![EvidenceValidationError::new(
                "parse.evidence.invalid_json",
                error.to_string(),
            )]
        })?;
        decoded.validate()?;
        Ok(decoded)
    }

    pub fn validate(&self) -> Result<(), Vec<EvidenceValidationError>> {
        let mut errors = Vec::new();
        require_exact(
            &mut errors,
            &self.schema,
            STD_PARSE_EVIDENCE_SCHEMA_V1,
            "$.schema",
            "parse.evidence.unknown_schema",
        );
        require_non_empty(&mut errors, &self.run_id, "$.runId");
        require_hex(&mut errors, &self.git_commit, &[40, 64], "$.gitCommit");
        require_hex(
            &mut errors,
            &self.contract_digest,
            &[64],
            "$.contractDigest",
        );
        require_hex(&mut errors, &self.fixture_digest, &[64], "$.fixtureDigest");
        require_non_empty(&mut errors, &self.toolchain, "$.toolchain");
        require_non_empty(&mut errors, &self.environment, "$.environment");
        require_non_empty(&mut errors, &self.started_at, "$.startedAt");
        require_non_empty(&mut errors, &self.finished_at, "$.finishedAt");
        if self.commands.is_empty() {
            errors.push(EvidenceValidationError::new(
                "parse.evidence.commands_empty",
                "$.commands",
            ));
        }
        if self.surface_evidence.is_empty() {
            errors.push(EvidenceValidationError::new(
                "parse.evidence.surface_empty",
                "$.surfaceEvidence",
            ));
        }

        let mut command_ids = BTreeSet::new();
        for (index, command) in self.commands.iter().enumerate() {
            let path = format!("$.commands[{index}]");
            require_non_empty(&mut errors, &command.id, &format!("{path}.id"));
            if !command_ids.insert(command.id.as_str()) {
                errors.push(EvidenceValidationError::new(
                    "parse.evidence.duplicate_command",
                    format!("{path}.id"),
                ));
            }
            if command.argv.is_empty() || command.argv.iter().any(|arg| arg.is_empty()) {
                errors.push(EvidenceValidationError::new(
                    "parse.evidence.argv_empty",
                    format!("{path}.argv"),
                ));
            }
            require_hex(
                &mut errors,
                &command.log_sha256,
                &[64],
                &format!("{path}.logSha256"),
            );
        }

        if self.status == RunStatus::Pass {
            for (index, command) in self.commands.iter().enumerate() {
                if command.timed_out || command.exit_code != Some(0) {
                    errors.push(EvidenceValidationError::new(
                        "parse.evidence.pass_with_failed_command",
                        format!("$.commands[{index}]"),
                    ));
                }
            }
        }

        let mut evidence_keys = BTreeSet::new();
        for (index, evidence) in self.surface_evidence.iter().enumerate() {
            let path = format!("$.surfaceEvidence[{index}]");
            require_non_empty(
                &mut errors,
                &evidence.surface_key,
                &format!("{path}.surfaceKey"),
            );
            require_non_empty(
                &mut errors,
                &evidence.operation,
                &format!("{path}.operation"),
            );
            require_non_empty(&mut errors, &evidence.owner, &format!("{path}.owner"));
            if evidence.surface_key != format!("value:{}", evidence.operation) {
                errors.push(EvidenceValidationError::new(
                    "parse.evidence.surface_operation_mismatch",
                    format!("{path}.surfaceKey"),
                ));
            }
            match evidence.outcome {
                EvidenceOutcome::Pass | EvidenceOutcome::Fail => {
                    if evidence.fixture_id.as_deref().is_none_or(str::is_empty) {
                        errors.push(EvidenceValidationError::new(
                            "parse.evidence.fixture_required",
                            format!("{path}.fixtureId"),
                        ));
                    }
                }
                EvidenceOutcome::Blocked | EvidenceOutcome::Unsupported => {
                    if evidence.reason_code.as_deref().is_none_or(str::is_empty) {
                        errors.push(EvidenceValidationError::new(
                            "parse.evidence.reason_required",
                            format!("{path}.reasonCode"),
                        ));
                    }
                }
            }
            let key = (
                evidence.surface_key.as_str(),
                evidence.engine,
                evidence.stage,
                evidence.fixture_id.as_deref().unwrap_or(""),
            );
            if !evidence_keys.insert(key) {
                errors.push(EvidenceValidationError::new(
                    "parse.evidence.duplicate_surface_evidence",
                    path,
                ));
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

fn require_non_empty(errors: &mut Vec<EvidenceValidationError>, value: &str, path: &str) {
    if value.is_empty() {
        errors.push(EvidenceValidationError::new(
            "parse.evidence.required_string_empty",
            path,
        ));
    }
}

fn require_exact(
    errors: &mut Vec<EvidenceValidationError>,
    value: &str,
    expected: &str,
    path: &str,
    code: &'static str,
) {
    if value != expected {
        errors.push(EvidenceValidationError::new(code, path));
    }
}

fn require_hex(
    errors: &mut Vec<EvidenceValidationError>,
    value: &str,
    lengths: &[usize],
    path: &str,
) {
    if !lengths.contains(&value.len()) || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        errors.push(EvidenceValidationError::new(
            "parse.evidence.invalid_digest",
            path,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::StdParseEvidence;

    #[test]
    fn valid_fixture_is_accepted() {
        let fixture = include_str!("../../../tests/examples/schema/std-parse-evidence-v1.json");
        StdParseEvidence::decode_and_validate(fixture).unwrap();
    }

    #[test]
    fn invalid_fixture_is_rejected_with_stable_codes() {
        let fixture =
            include_str!("../../../tests/examples/schema/std-parse-evidence-v1-invalid.json");
        let errors = StdParseEvidence::decode_and_validate(fixture).unwrap_err();
        let codes = errors.iter().map(|error| error.code).collect::<Vec<_>>();
        assert!(codes.contains(&"parse.evidence.pass_with_failed_command"));
        assert!(codes.contains(&"parse.evidence.reason_required"));
        assert!(codes.contains(&"parse.evidence.duplicate_surface_evidence"));
    }
}
