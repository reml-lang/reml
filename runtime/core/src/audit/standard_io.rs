//! 標準 `Io` の実行監査。MIRとネイティブで同じ項目と表現を使う。

use serde::{Deserialize, Serialize};

pub const PATH_ENV: &str = "REML_STANDARD_IO_AUDIT_V1";
pub const LIMIT_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum Severity {
    Debug,
    Info,
    Warn,
    Error,
}

impl Severity {
    pub const ALL: [Self; 4] = [Self::Debug, Self::Info, Self::Warn, Self::Error];

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Debug" => Some(Self::Debug),
            "Info" => Some(Self::Info),
            "Warn" => Some(Self::Warn),
            "Error" => Some(Self::Error),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct LogMetadata {
    pub operation: String,
    pub path: Option<String>,
    pub bytes: Option<u64>,
    pub capability: Option<String>,
    pub severity: Severity,
    pub message: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "event")]
pub enum Event {
    #[serde(rename = "io.effect.log")]
    Log {
        capability: String,
        blocking: bool,
        metadata: LogMetadata,
    },
    #[serde(rename = "io.effect.operation")]
    FileOperation {
        provider: String,
        operation: String,
        path: String,
        capability: String,
        required_stage: String,
        status: String,
        blocking: bool,
    },
    #[serde(rename = "execution.standard_io_audit_truncated")]
    Truncated { limit_bytes: usize },
}

impl Event {
    pub fn log(metadata: LogMetadata) -> Self {
        Self::Log {
            capability: "audit.emit".into(),
            blocking: false,
            metadata,
        }
    }

    pub fn file(operation: &str, path: &str, capability: &str, allowed: bool) -> Self {
        Self::FileOperation {
            provider: "filesystem".into(),
            operation: operation.into(),
            path: path.into(),
            capability: capability.into(),
            required_stage: "stable".into(),
            status: if allowed { "allowed" } else { "denied" }.into(),
            blocking: allowed && capability != "fs.permissions.modify",
        }
    }
}
