//! Language server loop over standard I/O.
//!
//! Dispatches JSON-RPC messages and manages the LSP session lifecycle beginning with `initialize`.

#[path = "server/protocol_surface.rs"]
mod protocol_surface;
use protocol_surface::{
    lsp_symbol_kind, COMMAND_DEBUG_TEST, COMMAND_DRY_RUN_PROTOCOL, COMMAND_FORMAT_DOCUMENT,
    COMMAND_REFRESH_DIAGNOSTICS, COMMAND_RUN_TEST, JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE,
    JSONRPC_INVALID_PARAMS, LSP_SCHEMA_VERSION, METHOD_COMMAND_DRY_RUN, METHOD_PARSE_ANALYZE,
};

#[path = "server/rpc_responses.rs"]
mod rpc_responses;
use rpc_responses::{
    build_method_not_found_response, build_parse_error_value, build_shutdown_response,
    response_to_value,
};

#[path = "server/document_source.rs"]
mod document_source;
#[cfg(test)]
use document_source::parse_lsp_module;
use document_source::{document_module_name, document_uri_from_params};

#[path = "server/workspace_symbols.rs"]
mod workspace_symbols;
use workspace_symbols::build_workspace_symbol_response;

#[path = "server/document_symbols.rs"]
mod document_symbols;
use document_symbols::build_document_symbol_response;

#[path = "server/source_keywords.rs"]
mod source_keywords;
use source_keywords::is_reml_keyword;

#[path = "server/collection_hints.rs"]
mod collection_hints;
#[path = "server/semantic_display.rs"]
mod semantic_display;
#[cfg(test)]
use semantic_display::build_semantic_token_data;
use semantic_display::{build_inlay_hint_response, build_semantic_tokens_response};

#[path = "server/test_lenses.rs"]
mod test_lenses;
use test_lenses::build_code_lens_response;

#[path = "server/parse_analysis.rs"]
mod parse_analysis;
use parse_analysis::build_parse_analyze_response;
#[cfg(test)]
use parse_analysis::grammar_analysis_lsp_projection;

#[path = "server/signature_help.rs"]
mod signature_help;
use signature_help::build_signature_help_response;

#[path = "server/command_dry_run.rs"]
mod command_dry_run;
use command_dry_run::build_command_dry_run_response;

#[path = "server/execute_command.rs"]
mod execute_command;
use execute_command::build_execute_command_response;

#[path = "server/code_action_edits.rs"]
mod code_action_edits;
#[path = "server/code_actions.rs"]
mod code_actions;

#[cfg(test)]
use code_action_edits::validated_fixit_workspace_edit;
#[cfg(test)]
use code_actions::{
    build_canonical_compatibility_code_actions, build_use_conflict_alias_code_actions,
};

#[path = "server/formatting.rs"]
mod formatting;

mod local_rename;
mod reexport_rename;
#[path = "server/rename.rs"]
mod rename;
#[cfg(test)]
use rename::{build_standard_import_rename_edit, rename_namespace_at_offset, RenameNamespace};

#[path = "server/imports.rs"]
mod imports;

#[path = "server/references.rs"]
mod references;

#[path = "server/implementation.rs"]
mod implementation;

#[path = "server/definition.rs"]
mod definition;
#[path = "server/symbol_lookup.rs"]
mod symbol_lookup;

#[path = "server/api_discovery.rs"]
mod api_discovery;
#[path = "server/completion.rs"]
mod completion;
#[cfg(test)]
use completion::{
    build_canonical_type_completion_items, build_static_item_completion_items,
    static_item_completion_context,
};

#[path = "server/positions.rs"]
mod positions;
mod propagation;

#[path = "server/standard_api.rs"]
mod standard_api;
#[cfg(test)]
use standard_api::{build_execution_graph_api_hover, build_std_parse_availability_hover};
#[cfg(test)]
use standard_api::{
    build_execution_graph_completion_items, build_std_math_completion_items,
    build_std_parse_completion_items,
};

#[path = "server/attributes.rs"]
mod attributes;
#[cfg(test)]
use attributes::build_attribute_hover;
#[cfg(test)]
use attributes::{attribute_completion_prefix, build_attribute_completion_items};

#[path = "server/source_hover.rs"]
mod source_hover;
#[cfg(test)]
use source_hover::build_canonical_profile_hover;

#[path = "server/hover.rs"]
mod hover;
#[cfg(test)]
use hover::build_standard_import_hover;

mod architecture_diagnostics;
#[path = "server/diagnostics.rs"]
mod diagnostics;
mod dsl_diagnostics;
use diagnostics::build_publish_diagnostics_notification;
#[cfg(test)]
use diagnostics::collect_parser_diagnostics_json;

#[path = "server/dispatch.rs"]
mod dispatch;
use dispatch::dispatch_message;

#[path = "server/document_updates.rs"]
mod document_updates;

#[path = "server/initialization.rs"]
mod initialization;

#[path = "server/dependency_catalog.rs"]
mod dependency_catalog;

#[path = "server/project.rs"]
mod project;

use std::io::{self, BufRead, Write};

use serde_json::Value;
use thiserror::Error;

use reml_contracts::trait_environment::TraitEnvironmentArtifact;

use crate::lsp::frame::{read_lsp_frame, write_lsp_frame, LspFrameReadError};
use crate::lsp::incremental_probe::IncrementalLspStore;
use crate::lsp::protocol::JsonRpcMessage;
use crate::lsp::session::DocumentStore;

/// Lifecycle state of an LSP session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LspSessionState {
    /// Replied to `initialize` and waiting for the `initialized` notification.
    WaitingInitialized,
    /// Received the `initialized` notification.
    Initialized,
    /// Replied to the `shutdown` request.
    ShutdownRequested,
    /// Received the `exit` notification and stopped the loop.
    Exited,
}

/// State retained by the language server loop.
#[derive(Clone)]
pub struct LspServerState {
    session: LspSessionState,
    documents: DocumentStore,
    incremental: IncrementalLspStore,
    dependency_traits: Vec<DependencyTraitCatalogEntry>,
    project: project::ProjectContext,
}

/// A verified dependency trait artifact supplied through initialization options.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DependencyTraitCatalogEntry {
    alias: String,
    artifact: TraitEnvironmentArtifact,
}

impl LspServerState {
    /// Creates the initial server state.
    pub fn new() -> Self {
        Self {
            session: LspSessionState::WaitingInitialized,
            documents: DocumentStore::new(),
            incremental: IncrementalLspStore::default(),
            dependency_traits: Vec::new(),
            project: project::ProjectContext::default(),
        }
    }

    /// Returns the current session state.
    pub fn session(&self) -> LspSessionState {
        self.session
    }

    /// Returns the current document store.
    pub fn documents(&self) -> &DocumentStore {
        &self.documents
    }
}

impl Default for LspServerState {
    fn default() -> Self {
        Self::new()
    }
}

/// An error from the language server loop.
#[derive(Debug, Error)]
pub enum LspServerError {
    /// Reading a frame failed.
    #[error("LSP フレームの読取りに失敗しました: {0}")]
    FrameRead(#[from] LspFrameReadError),
    /// Decoding a JSON-RPC message failed.
    #[error("JSON-RPC メッセージをデコードできません: {0}")]
    Decode(#[from] serde_json::Error),
    /// Serializing the response failed.
    #[error("JSON-RPC レスポンスをシリアライズできません: {0}")]
    Encode(serde_json::Error),
    /// Writing a frame failed with an I/O error.
    #[error("LSP フレームの書込みで I/O エラーが発生しました: {0}")]
    FrameWrite(#[from] io::Error),
}

/// Runs the language server loop over standard I/O.
///
/// Reads `Content-Length` frames until EOF or a session exit and dispatches each message.
pub fn run_stdio_server<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
) -> Result<LspServerState, LspServerError> {
    let mut state = LspServerState::new();
    while let Some(payload) = read_lsp_frame(reader)? {
        let message: JsonRpcMessage = match serde_json::from_slice(&payload) {
            Ok(message) => message,
            Err(error) => {
                let response = build_parse_error_value(&error);
                let response_payload =
                    serde_json::to_vec(&response).map_err(LspServerError::Encode)?;
                write_lsp_frame(writer, &response_payload)?;
                continue;
            }
        };
        match dispatch_message(message, &mut state) {
            DispatchOutcome::Outbound(messages) => {
                for message in messages {
                    let response_payload =
                        serde_json::to_vec(&message).map_err(LspServerError::Encode)?;
                    write_lsp_frame(writer, &response_payload)?;
                }
            }
            DispatchOutcome::Continue => {}
            DispatchOutcome::Exit => break,
        }
    }
    Ok(state)
}

/// Result of dispatching a message.
enum DispatchOutcome {
    /// Send this JSON-RPC message.
    Outbound(Vec<Value>),
    /// Continue without sending a message.
    Continue,
    /// Stop the loop.
    Exit,
}

#[cfg(test)]
#[path = "server/tests/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "server/transport_tests.rs"]
mod transport_tests;

#[cfg(test)]
#[path = "server/state_boundary_tests.rs"]
mod state_boundary_tests;
