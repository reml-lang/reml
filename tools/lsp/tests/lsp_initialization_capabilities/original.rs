use super::{
    COMMAND_DEBUG_TEST, COMMAND_DRY_RUN_PROTOCOL, COMMAND_FORMAT_DOCUMENT,
    COMMAND_REFRESH_DIAGNOSTICS, COMMAND_RUN_TEST, LSP_SCHEMA_VERSION, METHOD_COMMAND_DRY_RUN,
    METHOD_PARSE_ANALYZE,
};
use reml_contracts::dsl_export::DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION;
use reml_contracts::embedding_map::EMBEDDING_MAP_SCHEMA_VERSION;
use reml_contracts::std_parse_availability;
use serde_json::{json, Value};

pub(super) fn build_initialize_result() -> Value {
    let canonical_profile = crate::lsp::canonical_profile().profile();
    json!({
        "capabilities": {
            "positionEncoding": "utf-16",
            "textDocumentSync": {
                "openClose": true,
                "change": 2,
                "save": true
            },
            "hoverProvider": true,
            "completionProvider": {},
            "definitionProvider": true,
            "implementationProvider": true,
            "referencesProvider": true,
            "renameProvider": true,
            "documentFormattingProvider": true,
            "documentRangeFormattingProvider": true,
            "codeActionProvider": true,
            "signatureHelpProvider": {
                "triggerCharacters": ["(", ","],
                "retriggerCharacters": [","]
            },
            "executeCommandProvider": {
                "commands": [
                    COMMAND_FORMAT_DOCUMENT,
                    COMMAND_REFRESH_DIAGNOSTICS,
                    COMMAND_RUN_TEST,
                    COMMAND_DEBUG_TEST
                ]
            },
            "experimental": {
                "reml": {
                    "protocol": {
                        "diagnosticSchema": LSP_SCHEMA_VERSION,
                        "positionEncoding": "utf-16",
                        "formatterVersion": crate::source_format::FORMATTER_VERSION,
                        "canonicalLanguageProfile": {
                            "id": canonical_profile.profile_id,
                            "version": canonical_profile.version,
                            "edition": canonical_profile.edition
                        }
                    },
                    "commandDryRunProvider": {
                        "method": METHOD_COMMAND_DRY_RUN,
                        "protocol": COMMAND_DRY_RUN_PROTOCOL
                    },
                    "grammarAnalysisProvider": {
                        "method": METHOD_PARSE_ANALYZE,
                        "schema": reml_parse_plan::analysis::GRAMMAR_ANALYSIS_SCHEMA,
                        "lattice": ["yes", "no", "unknown"]
                    },
                    "dslExportDiscoveryProvider": {
                        "descriptorSchema": DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION,
                        "cliProjection": "summary.stats.dsl_exports",
                        "manifestProjection": "dsl.*.exports[*].signature"
                    },
                    "embeddedDslProjectionProvider": {
                        "mapSchema": EMBEDDING_MAP_SCHEMA_VERSION,
                        "positionEncoding": "utf-16",
                        "routing": "nested-deepest",
                        "generationRequired": true
                    },
                    "stdParseAvailabilityProvider": std_parse_availability_summary_json(),
                    "incrementalCstProvider": {
                        "availability": "experimental",
                        "optInOption": "initializationOptions.reml.incrementalCst",
                        "defaultEnabled": false,
                        "fallback": "full-reparse"
                    }
                }
            },
            "documentSymbolProvider": true,
            "codeLensProvider": { "resolveProvider": false },
            "workspaceSymbolProvider": true,
            "semanticTokensProvider": {
                "legend": {
                    "tokenTypes": [
                        "keyword", "function", "variable", "type", "parameter",
                        "staticMember", "valueMember"
                    ],
                    "tokenModifiers": ["declaration"]
                },
                "full": true
            },
            "inlayHintProvider": true
        },
        "serverInfo": {
            "name": "reml_frontend",
            "version": env!("CARGO_PKG_VERSION")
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
