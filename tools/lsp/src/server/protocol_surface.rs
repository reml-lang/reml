//! Canonical public LSP methods, commands, diagnostic schemas, and symbol kinds.

/// JSON-RPC error for invalid parameters.
pub(super) const JSONRPC_INVALID_PARAMS: i64 = -32602;

/// Server error indicating that Reml dependency source is unavailable.
pub(super) const JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE: i64 = -32004;

/// The LSP diagnostic JSON schema version.
pub(super) const LSP_SCHEMA_VERSION: &str = "4.0.0";

/// Reml command that returns a WorkspaceEdit for document formatting.
pub(super) const COMMAND_FORMAT_DOCUMENT: &str = "reml.formatDocument";

/// Reml command that fetches the current diagnostic JSON again.
pub(super) const COMMAND_REFRESH_DIAGNOSTICS: &str = "reml.refreshDiagnostics";

pub(super) const COMMAND_RUN_TEST: &str = "reml.runTest";

pub(super) const COMMAND_DEBUG_TEST: &str = "reml.debugTest";

/// Command action dry-run protocol.
pub(super) const COMMAND_DRY_RUN_PROTOCOL: &str = "reml.ide.codeActionCommandDryRun.v1";

/// Custom LSP method for previewing a command action.
pub(super) const METHOD_COMMAND_DRY_RUN: &str = "reml/commandDryRun";

/// Custom LSP method for grammar analysis of parser plans.
pub(super) const METHOD_PARSE_ANALYZE: &str = "reml/parseAnalyze";

pub(super) mod lsp_symbol_kind {
    pub const MODULE: u32 = 2;
    pub const NAMESPACE: u32 = 3;
    pub const CLASS: u32 = 5;
    pub const METHOD: u32 = 6;
    pub const FIELD: u32 = 8;
    pub const ENUM: u32 = 10;
    pub const INTERFACE: u32 = 11;
    pub const FUNCTION: u32 = 12;
    pub const VARIABLE: u32 = 13;
    pub const CONSTANT: u32 = 14;
    pub const ENUM_MEMBER: u32 = 22;
    pub const STRUCT: u32 = 23;
    pub const EVENT: u32 = 24;
    pub const TYPE_PARAMETER: u32 = 26;
}
