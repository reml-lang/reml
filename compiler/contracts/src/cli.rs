//! Transport-independent contract shared by the public `reml` command-line shell.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// フロントエンドが警告を報告し、生成物を出力したときの終了値。
pub const FRONTEND_WARNING_EXIT_CODE: i32 = 2;
pub const CLI_DIAGNOSTIC_ENVELOPE_SCHEMA: &str = "reml.cli-diagnostic-envelope/1";
pub const CLI_SUBSYSTEM_PROTOCOL_SCHEMA: &str = "reml.cli-subsystem/1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliOutputFormat {
    #[default]
    Human,
    Json,
    Ndjson,
    Lsp,
}

impl CliOutputFormat {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "human" => Ok(Self::Human),
            "json" => Ok(Self::Json),
            "ndjson" => Ok(Self::Ndjson),
            "lsp" => Ok(Self::Lsp),
            _ => Err("cli.option.output_invalid"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliColorMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl CliColorMode {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "auto" => Ok(Self::Auto),
            "always" => Ok(Self::Always),
            "never" => Ok(Self::Never),
            _ => Err("cli.option.color_invalid"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliSummaryMode {
    #[default]
    Auto,
    Always,
    Never,
}

impl CliSummaryMode {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "auto" => Ok(Self::Auto),
            "always" => Ok(Self::Always),
            "never" => Ok(Self::Never),
            _ => Err("cli.option.summary_invalid"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliGlobalOptions {
    pub output: CliOutputFormat,
    pub color: CliColorMode,
    pub summary: CliSummaryMode,
    pub locale: Option<String>,
    pub log_path: Option<String>,
    pub audit_log: Option<String>,
    pub fail_on_warning: bool,
}

/// Selects optimization and artifact settings for package or artifact builds.
/// `ExecutionProfileId` separately controls reproducibility and debugging during execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildProfileId {
    Dev,
    Release,
    Custom(String),
}

impl BuildProfileId {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "dev" => Ok(Self::Dev),
            "release" => Ok(Self::Release),
            "custom" => Ok(Self::Custom("custom".into())),
            value
                if value
                    .strip_prefix("custom:")
                    .is_some_and(|name| !name.is_empty()) =>
            {
                Ok(Self::Custom(value["custom:".len()..].into()))
            }
            _ => Err("cli.build.profile_invalid"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CanonicalTarget {
    #[serde(rename = "native")]
    Native,
    #[serde(rename = "wasm32-unknown-unknown")]
    Wasm32UnknownUnknown,
    #[serde(rename = "wasm32-wasip2")]
    Wasm32Wasip2,
}

impl CanonicalTarget {
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        match value {
            "native" => Ok(Self::Native),
            "wasm32-unknown-unknown" => Ok(Self::Wasm32UnknownUnknown),
            "wasm32-wasip2" => Ok(Self::Wasm32Wasip2),
            _ => Err("cli.target.canonical_unsupported"),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Wasm32UnknownUnknown => "wasm32-unknown-unknown",
            Self::Wasm32Wasip2 => "wasm32-wasip2",
        }
    }
}

/// Preserves the origin of a target specification. Diagnostics and metadata can
/// trace named profiles or JSON because canonical target resolution happens later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TargetSelector {
    Canonical(CanonicalTarget),
    NamedProfile(String),
    TargetJson(String),
}

impl TargetSelector {
    pub fn from_options(
        target: Option<&str>,
        target_json: Option<&str>,
    ) -> Result<Self, &'static str> {
        match (target, target_json) {
            (Some(_), Some(_)) => Err("cli.target.selector_conflict"),
            (None, Some("")) => Err("cli.target.json_path_empty"),
            (None, Some(path)) => Ok(Self::TargetJson(path.into())),
            (Some(value), None) => {
                CanonicalTarget::parse(value)
                    .map(Self::Canonical)
                    .or_else(|_| {
                        let name = value.strip_prefix("profile:").unwrap_or(value);
                        (!name.is_empty())
                            .then(|| Self::NamedProfile(name.into()))
                            .ok_or("cli.target.selector_invalid")
                    })
            }
            (None, None) => Ok(Self::Canonical(CanonicalTarget::Native)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliExitClass {
    Success,
    DiagnosticError,
    UsageError,
    InfrastructureError,
    ProgramExit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliExitStatus {
    pub class: CliExitClass,
    pub code: i32,
}

impl CliExitStatus {
    pub fn success() -> Self {
        Self {
            class: CliExitClass::Success,
            code: 0,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        match self.class {
            CliExitClass::Success if self.code == 0 => Ok(()),
            CliExitClass::DiagnosticError if self.code == 1 => Ok(()),
            CliExitClass::UsageError | CliExitClass::InfrastructureError if self.code == 2 => {
                Ok(())
            }
            CliExitClass::ProgramExit if (0..=255).contains(&self.code) => Ok(()),
            _ => Err("cli.exit.contract_invalid"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CliDiagnostic {
    pub code: String,
    pub severity: String,
    pub domain: String,
    pub phase: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CliDiagnosticEnvelope {
    pub schema: String,
    pub command_id: String,
    pub phase: String,
    pub run_id: String,
    pub diagnostics: Vec<CliDiagnostic>,
    pub summary: BTreeMap<String, Value>,
    pub exit: CliExitStatus,
}

impl CliDiagnosticEnvelope {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema != CLI_DIAGNOSTIC_ENVELOPE_SCHEMA {
            return Err("cli.envelope.schema_unsupported");
        }
        if self.command_id.is_empty() || self.phase.is_empty() || self.run_id.is_empty() {
            return Err("cli.envelope.identity_missing");
        }
        if self.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.is_empty()
                || diagnostic.severity.is_empty()
                || diagnostic.domain.is_empty()
                || diagnostic.phase.is_empty()
                || diagnostic.message.is_empty()
        }) {
            return Err("cli.envelope.diagnostic_invalid");
        }
        self.exit.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_format_is_closed() {
        assert_eq!(
            CliOutputFormat::parse("ndjson"),
            Ok(CliOutputFormat::Ndjson)
        );
        assert_eq!(
            CliOutputFormat::parse("yaml"),
            Err("cli.option.output_invalid")
        );
    }

    #[test]
    fn color_and_summary_modes_are_closed() {
        assert_eq!(CliColorMode::parse("never"), Ok(CliColorMode::Never));
        assert_eq!(CliSummaryMode::parse("always"), Ok(CliSummaryMode::Always));
        assert_eq!(CliColorMode::parse("ansi"), Err("cli.option.color_invalid"));
    }

    #[test]
    fn management_and_program_exit_contracts_are_distinct() {
        assert_eq!(CliExitStatus::success().validate(), Ok(()));
        assert_eq!(
            CliExitStatus {
                class: CliExitClass::ProgramExit,
                code: 42,
            }
            .validate(),
            Ok(())
        );
        assert_eq!(
            CliExitStatus {
                class: CliExitClass::DiagnosticError,
                code: 42,
            }
            .validate(),
            Err("cli.exit.contract_invalid")
        );
    }

    #[test]
    fn build_and_execution_profiles_have_disjoint_vocabulary() {
        assert_eq!(BuildProfileId::parse("dev"), Ok(BuildProfileId::Dev));
        assert_eq!(
            BuildProfileId::parse("custom:size"),
            Ok(BuildProfileId::Custom("size".into()))
        );
        assert_eq!(
            BuildProfileId::parse("deterministic"),
            Err("cli.build.profile_invalid")
        );
    }

    #[test]
    fn target_selector_preserves_origin_and_rejects_conflicts() {
        assert_eq!(
            TargetSelector::from_options(Some("wasm32-wasip2"), None),
            Ok(TargetSelector::Canonical(CanonicalTarget::Wasm32Wasip2))
        );
        assert_eq!(
            TargetSelector::from_options(Some("profile:edge"), None),
            Ok(TargetSelector::NamedProfile("edge".into()))
        );
        assert_eq!(
            TargetSelector::from_options(None, Some("targets/edge.json")),
            Ok(TargetSelector::TargetJson("targets/edge.json".into()))
        );
        assert_eq!(
            TargetSelector::from_options(Some("native"), Some("target.json")),
            Err("cli.target.selector_conflict")
        );
    }
}
