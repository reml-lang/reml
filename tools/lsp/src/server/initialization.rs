//! Initializes server state and declares capabilities.
use super::dependency_catalog::load_dependency_trait_catalog;
use super::project::ProjectContext;
use super::{
    DependencyTraitCatalogEntry, COMMAND_DEBUG_TEST, COMMAND_DRY_RUN_PROTOCOL,
    COMMAND_FORMAT_DOCUMENT, COMMAND_REFRESH_DIAGNOSTICS, COMMAND_RUN_TEST, JSONRPC_INVALID_PARAMS,
    LSP_SCHEMA_VERSION, METHOD_COMMAND_DRY_RUN, METHOD_PARSE_ANALYZE,
};
use crate::lsp::incremental_probe::IncrementalLspStore;
use crate::lsp::protocol::{JsonRpcError, JsonRpcResponse};
use crate::lsp::session::DocumentStore;
use crate::parser::SyntaxRecoveryLimits;
use reml_contracts::dsl_export::DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION;
use reml_contracts::embedding_map::EMBEDDING_MAP_SCHEMA_VERSION;
use reml_contracts::std_parse_availability;
use serde::Deserialize;
use serde_json::{json, Map, Value};

/// Builds the response to an `initialize` request.
pub(super) fn build_initialize_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    incremental: &mut IncrementalLspStore,
    dependency_traits: &mut Vec<DependencyTraitCatalogEntry>,
    project: &mut ProjectContext,
    documents: &mut DocumentStore,
) -> JsonRpcResponse {
    let limits = match params
        .as_ref()
        .and_then(|value| value.pointer("/initializationOptions/reml/syntaxLimits"))
    {
        Some(value) => match SyntaxRecoveryLimits::deserialize(value) {
            Ok(limits) => limits,
            Err(error) => {
                return JsonRpcResponse::failure(
                    id,
                    JsonRpcError::new(
                        JSONRPC_INVALID_PARAMS,
                        format!("initializationOptions.reml.syntaxLimits: {error}"),
                        None,
                    ),
                )
            }
        },
        None => SyntaxRecoveryLimits::default(),
    };
    let incremental_enabled = params
        .as_ref()
        .and_then(|value| value.pointer("/initializationOptions/reml/incrementalCst"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    incremental.set_enabled(incremental_enabled);
    let catalog = match load_dependency_trait_catalog(params.as_ref()) {
        Ok(catalog) => catalog,
        Err(error) => return JsonRpcResponse::failure(id, error),
    };
    let resolved = match ProjectContext::initialize(params.as_ref(), &catalog) {
        Ok(resolved) => resolved,
        Err(error) => return JsonRpcResponse::failure(id, error),
    };
    *dependency_traits = catalog;
    *project = resolved;
    documents.set_syntax_limits(limits);
    JsonRpcResponse::success(id, build_initialize_result())
}

// Move the helper's Value into the map once to avoid extra cloning through json!.
/// Builds the `initialize` result payload.
pub(super) fn build_initialize_result() -> Value {
    let canonical_profile = crate::lsp::canonical_profile().profile();
    let mut result = Map::new();
    result.insert(
        "capabilities".into(),
        build_capabilities(
            &canonical_profile.profile_id,
            canonical_profile.version,
            &canonical_profile.edition,
        ),
    );
    result.insert(
        "serverInfo".into(),
        json!({
            "name": "reml_frontend",
            "version": env!("CARGO_PKG_VERSION")
        }),
    );
    Value::Object(result)
}

fn build_capabilities(profile_id: &str, version: u32, edition: &str) -> Value {
    let mut capabilities = Map::new();
    insert_document_capabilities(&mut capabilities);
    capabilities.insert(
        "experimental".into(),
        build_experimental(profile_id, version, edition),
    );
    insert_discovery_capabilities(&mut capabilities);
    Value::Object(capabilities)
}

fn insert_document_capabilities(capabilities: &mut Map<String, Value>) {
    capabilities.insert("positionEncoding".into(), json!("utf-16"));
    capabilities.insert(
        "textDocumentSync".into(),
        json!({
            "openClose": true,
            "change": 2,
            "save": true
        }),
    );
    capabilities.insert("hoverProvider".into(), json!(true));
    capabilities.insert("completionProvider".into(), json!({}));
    capabilities.insert("definitionProvider".into(), json!(true));
    capabilities.insert("implementationProvider".into(), json!(true));
    capabilities.insert("referencesProvider".into(), json!(true));
    capabilities.insert("renameProvider".into(), json!(true));
    capabilities.insert("documentFormattingProvider".into(), json!(true));
    capabilities.insert("documentRangeFormattingProvider".into(), json!(true));
    capabilities.insert("codeActionProvider".into(), json!(true));
    capabilities.insert(
        "signatureHelpProvider".into(),
        json!({
            "triggerCharacters": ["(", ","],
            "retriggerCharacters": [","]
        }),
    );
    capabilities.insert(
        "executeCommandProvider".into(),
        json!({
            "commands": [
                COMMAND_FORMAT_DOCUMENT,
                COMMAND_REFRESH_DIAGNOSTICS,
                COMMAND_RUN_TEST,
                COMMAND_DEBUG_TEST
            ]
        }),
    );
}

fn insert_discovery_capabilities(capabilities: &mut Map<String, Value>) {
    capabilities.insert("documentSymbolProvider".into(), json!(true));
    capabilities.insert(
        "codeLensProvider".into(),
        json!({ "resolveProvider": false }),
    );
    capabilities.insert("workspaceSymbolProvider".into(), json!(true));
    capabilities.insert(
        "semanticTokensProvider".into(),
        json!({
            "legend": {
                "tokenTypes": [
                    "keyword", "function", "variable", "type", "parameter",
                    "staticMember", "valueMember"
                ],
                "tokenModifiers": ["declaration"]
            },
            "full": true
        }),
    );
    capabilities.insert("inlayHintProvider".into(), json!(true));
}

fn build_experimental(profile_id: &str, version: u32, edition: &str) -> Value {
    let mut experimental = Map::new();
    experimental.insert(
        "reml".into(),
        build_reml_experimental(profile_id, version, edition),
    );
    Value::Object(experimental)
}

fn build_reml_experimental(profile_id: &str, version: u32, edition: &str) -> Value {
    let mut reml = Map::new();
    reml.insert(
        "protocol".into(),
        build_protocol(profile_id, version, edition),
    );
    reml.insert(
        "commandDryRunProvider".into(),
        json!({
            "method": METHOD_COMMAND_DRY_RUN,
            "protocol": COMMAND_DRY_RUN_PROTOCOL
        }),
    );
    reml.insert(
        "grammarAnalysisProvider".into(),
        json!({
            "method": METHOD_PARSE_ANALYZE,
            "schema": reml_parse_plan::analysis::GRAMMAR_ANALYSIS_SCHEMA,
            "lattice": ["yes", "no", "unknown"]
        }),
    );
    reml.insert(
        "dslExportDiscoveryProvider".into(),
        json!({
            "descriptorSchema": DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION,
            "cliProjection": "summary.stats.dsl_exports",
            "manifestProjection": "dsl.*.exports[*].signature"
        }),
    );
    reml.insert(
        "embeddedDslProjectionProvider".into(),
        json!({
            "mapSchema": EMBEDDING_MAP_SCHEMA_VERSION,
            "positionEncoding": "utf-16",
            "routing": "nested-deepest",
            "generationRequired": true
        }),
    );
    reml.insert(
        "stdParseAvailabilityProvider".into(),
        json!(std_parse_availability_summary_json()),
    );
    reml.insert(
        "incrementalCstProvider".into(),
        json!({
            "availability": "experimental",
            "optInOption": "initializationOptions.reml.incrementalCst",
            "defaultEnabled": false,
            "fallback": "full-reparse"
        }),
    );
    Value::Object(reml)
}

fn build_protocol(profile_id: &str, version: u32, edition: &str) -> Value {
    json!({
        "diagnosticSchema": LSP_SCHEMA_VERSION,
        "positionEncoding": "utf-16",
        "formatterVersion": crate::source_format::FORMATTER_VERSION,
        "canonicalLanguageProfile": {
            "id": profile_id,
            "version": version,
            "edition": edition
        }
    })
}

fn std_parse_availability_summary_json() -> Value {
    let projection = std_parse_availability::projection()
        .expect("checked-in std.parse availability matrix must be valid");
    json!({
        "schema": projection.schema,
        "source": projection.source,
        "sourceSha256": projection.source_sha256,
        "operationCount": projection.operation_count,
        "engines": projection.engines,
        "completionData": "CompletionItem.data.engines",
        "hoverProvider": true,
    })
}
