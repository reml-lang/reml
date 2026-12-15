//! MIRとネイティブテストで共有するファイルフィクスチャの契約。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TestIoFixture {
    #[serde(default)]
    pub files: BTreeMap<String, Vec<u8>>,
    #[serde(default)]
    pub operations: BTreeMap<TestIoOperation, TestIoBehavior>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestIoOperation {
    Open,
    Read,
    Write,
    Flush,
    Close,
}

impl TestIoOperation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Read => "read",
            Self::Write => "write",
            Self::Flush => "flush",
            Self::Close => "close",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TestIoBehavior {
    #[default]
    Allow,
    Unsupported,
    Fail,
}

impl TestIoBehavior {
    pub fn audit(
        self,
        operation: TestIoOperation,
        path: &str,
        mode: Option<&str>,
    ) -> serde_json::Value {
        let status = match self {
            Self::Allow => "allowed",
            Self::Unsupported => "unsupported",
            Self::Fail => "injected_failure",
        };
        serde_json::json!({
            "event": "test.io.operation",
            "provider": "memory",
            "operation": operation.name(),
            "path": path,
            "mode": mode,
            "status": status
        })
    }
}
