use reml_contracts::execution::{ExecutionEngineDescriptors, ExecutionOutcome};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ResponseEnvelope {
    pub id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EventEnvelope {
    pub kind: String,
    pub event: String,
    pub payload: serde_json::Value,
}

impl EventEnvelope {
    pub fn new(event: impl Into<String>, payload: serde_json::Value) -> Self {
        Self {
            kind: "event".to_string(),
            event: event.into(),
            payload,
        }
    }
}

impl ResponseEnvelope {
    pub fn ok(id: String, result: serde_json::Value) -> Self {
        Self {
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(id: String, message: String) -> Self {
        Self {
            id,
            ok: false,
            result: None,
            error: Some(message),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HealthResult {
    pub name: String,
    #[serde(rename = "protocolVersion")]
    pub protocol_version: u32,
    pub status: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSelection {
    pub root_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub children: Vec<WorkspaceTreeNode>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacePathResult {
    pub path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileSearchResult {
    pub path: String,
    pub name: String,
    pub score: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTextSearchResult {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub preview: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDocumentResult {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDocumentResult {
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskIssue {
    pub kind: String,
    pub severity: String,
    pub stage: String,
    pub summary: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_channel: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_line_start: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_line_end: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub target_path: String,
    pub exit_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub issues: Vec<TaskIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildStageResult {
    pub stage: String,
    pub command: String,
    pub args: Vec<String>,
    pub exit_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub issues: Vec<TaskIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteResult {
    pub exit_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub issues: Vec<TaskIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildRunResult {
    pub target_path: String,
    pub executable_path: String,
    pub success: bool,
    pub message: String,
    pub stages: Vec<BuildStageResult>,
    pub execution: Option<ExecuteResult>,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub issues: Vec<TaskIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionTaskResult {
    pub target_path: String,
    pub task_completed: bool,
    pub process_exit_code: Option<i32>,
    pub outcome: ExecutionOutcome,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub issues: Vec<TaskIssue>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInspectionResult {
    pub descriptors: ExecutionEngineDescriptors,
    pub duration_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugBuildResult {
    pub target_path: String,
    pub build_dir: String,
    pub mir_path: String,
    pub llvm_path: String,
    pub object_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assembly_path: Option<String>,
    pub executable_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_map_path: Option<String>,
    pub success: bool,
    pub message: String,
    pub stages: Vec<BuildStageResult>,
    pub duration_ms: u128,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub issues: Vec<TaskIssue>,
}
