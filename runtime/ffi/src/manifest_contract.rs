//! Reads the capability contract from `reml.toml` and normalizes it for validation.
//!
//! Converts manifest syntax into stable Rust types that execution plans and the runtime
//! can share. Use [`ManifestCapabilities::load`] to read the
//! `run.target.capabilities` section.

use std::{
    collections::HashMap,
    fmt, fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use crate::{CapabilityId, StageRequirement};
use serde::{Deserialize, Serialize};
use toml::Value;

/// Source span of a capability requirement in the manifest.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityContractSpan {
    /// Start offset of the requirement.
    pub start: u32,
    /// End offset of the requirement.
    pub end: u32,
}

impl CapabilityContractSpan {
    /// Clamps the end to `start` when `end < start`.
    ///
    /// # Notes
    ///
    /// - Ownership of the result transfers to the caller.
    /// - The result retains no borrowed data.
    /// - The function is pure and thread-safe.
    pub const fn new(start: u32, end: u32) -> Self {
        if end < start {
            Self { start, end: start }
        } else {
            Self { start, end }
        }
    }

    /// Returns the length in bytes.
    ///
    /// [`CapabilityContractSpan::new`] corrects an end offset smaller than the start.
    pub const fn len(&self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns whether the range is empty.
    pub const fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

/// Single requirement shared by execution plans, the DSL, and the manifest.
#[derive(Debug, Clone)]
pub struct CapabilityRequirement {
    /// Required capability ID.
    pub id: CapabilityId,
    /// Allowed stage requirement.
    pub stage: StageRequirement,
    /// Declared effect scope.
    pub declared_effects: Vec<String>,
    /// Range in the original source.
    pub source_span: Option<CapabilityContractSpan>,
}

/// Full contract supplied by the DSL or execution plan.
#[derive(Debug, Clone)]
pub struct CapabilityRequirementSet {
    /// Capability requirements to validate.
    pub requirements: Vec<CapabilityRequirement>,
    /// Path of the referenced manifest.
    pub manifest_path: Option<PathBuf>,
}

impl CapabilityRequirementSet {
    /// Creates a contract with the given requirements.
    ///
    /// # Notes
    ///
    /// - The contract takes ownership of `requirements`.
    /// - `manifest_path` starts unset (`None`).
    /// - The result contains only value types, so reads through shared references are thread-safe.
    pub fn new(requirements: Vec<CapabilityRequirement>) -> Self {
        Self {
            requirements,
            manifest_path: None,
        }
    }

    /// Adds the path of the manifest referenced by the contract.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns the updated contract.
    /// - Converts `path` into an owned `PathBuf`.
    /// - The result contains only value types, so reads through shared references are thread-safe.
    pub fn with_manifest_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.manifest_path = Some(path.into());
        self
    }
}

/// Registrations read from `run.target.capabilities` in `reml.toml`.
#[derive(Debug, Clone)]
pub struct ManifestCapabilities {
    entries: HashMap<CapabilityId, ManifestCapabilityEntry>,
}

impl ManifestCapabilities {
    /// Reads the file at the given path and returns structured capability data.
    ///
    /// # Errors
    ///
    /// - Returns [`ManifestError::Io`] if reading the file fails.
    /// - Returns [`ManifestError::Parse`] if parsing TOML fails.
    /// - Returns the corresponding [`ManifestError`] if a required section or capability entry is invalid.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ManifestError> {
        let text = fs::read_to_string(path.as_ref()).map_err(ManifestError::from)?;
        let value: Value = toml::from_str(&text).map_err(ManifestError::from)?;
        Self::from_toml(value)
    }

    /// Extracts and normalizes `run.target.capabilities` from a TOML value.
    fn from_toml(value: Value) -> Result<Self, ManifestError> {
        let capabilities = value
            .get("run")
            .and_then(|run| run.get("target"))
            .and_then(|target| target.get("capabilities"))
            .and_then(|caps| caps.as_array())
            .ok_or(ManifestError::MissingCapabilities)?;

        let mut entries = HashMap::new();
        for entry in capabilities {
            let table = entry.as_table().ok_or_else(|| {
                ManifestError::InvalidCapabilityEntry("テーブルではありません".into())
            })?;

            let id = table
                .get("id")
                .and_then(|value| value.as_str())
                .ok_or_else(|| ManifestError::InvalidCapabilityEntry("id".into()))?
                .to_string();

            let stage_str = table
                .get("stage")
                .and_then(|value| value.as_str())
                .ok_or_else(|| ManifestError::InvalidCapabilityEntry("stage".into()))?;
            let stage = StageRequirement::from_str(stage_str)
                .map_err(|err| ManifestError::InvalidStage(err.to_string()))?;

            let declared_effects = table
                .get("declared_effects")
                .and_then(|value| value.as_array())
                .map(|array| {
                    array
                        .iter()
                        .filter_map(|item| item.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();

            let source_span = table.get("source_span").and_then(parse_span);

            if entries.contains_key(&id) {
                return Err(ManifestError::DuplicateCapability(id));
            }

            entries.insert(
                id,
                ManifestCapabilityEntry {
                    stage,
                    declared_effects,
                    source_span,
                },
            );
        }

        Ok(Self { entries })
    }

    /// Looks up an entry by ID.
    ///
    /// Returns `None` if the entry is absent.
    pub fn get(&self, id: &CapabilityId) -> Option<&ManifestCapabilityEntry> {
        self.entries.get(id)
    }
}

/// Manifest information for one capability.
#[derive(Debug, Clone)]
pub struct ManifestCapabilityEntry {
    /// Required stage.
    pub stage: StageRequirement,
    /// Declared effect scope.
    pub declared_effects: Vec<String>,
    /// Range in the original source.
    pub source_span: Option<CapabilityContractSpan>,
}

/// Error reading or parsing a manifest.
#[derive(Debug, Clone)]
pub enum ManifestError {
    /// I/O failure.
    Io(String),
    /// TOML parse failure.
    Parse(String),
    /// Missing `run.target.capabilities` section.
    MissingCapabilities,
    /// Invalid capability entry.
    InvalidCapabilityEntry(String),
    /// Duplicate capability ID.
    DuplicateCapability(CapabilityId),
    /// Invalid stage requirement.
    InvalidStage(String),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Io(err) => write!(f, "マニフェスト読み込みエラー: {}", err),
            ManifestError::Parse(err) => write!(f, "TOML 解析エラー: {}", err),
            ManifestError::MissingCapabilities => {
                write!(f, "run.target.capabilities セクションが見つかりません")
            }
            ManifestError::InvalidCapabilityEntry(field) => {
                write!(f, "Capability エントリが不正 ({})", field)
            }
            ManifestError::DuplicateCapability(id) => {
                write!(f, "Capability が重複しています: {}", id)
            }
            ManifestError::InvalidStage(reason) => {
                write!(f, "Stage 要件の解析に失敗: {}", reason)
            }
        }
    }
}

impl std::error::Error for ManifestError {}

impl From<std::io::Error> for ManifestError {
    fn from(value: std::io::Error) -> Self {
        ManifestError::Io(value.to_string())
    }
}

impl From<toml::de::Error> for ManifestError {
    fn from(value: toml::de::Error) -> Self {
        ManifestError::Parse(value.to_string())
    }
}

/// Converts a `source_span` table into a `CapabilityContractSpan`.
fn parse_span(value: &Value) -> Option<CapabilityContractSpan> {
    let table = value.as_table()?;
    let start = table.get("start")?.as_integer()?;
    let end = table
        .get("end")
        .and_then(|value| value.as_integer())
        .or_else(|| {
            table
                .get("length")
                .and_then(|value| value.as_integer())
                .map(|len| start + len)
        })?;
    let start = to_u32(start)?;
    let end = to_u32(end)?;
    Some(CapabilityContractSpan::new(start, end))
}

/// Safely converts an `i64` value to `u32`.
fn to_u32(value: i64) -> Option<u32> {
    if value < 0 || value > u32::MAX as i64 {
        return None;
    }
    Some(value as u32)
}
