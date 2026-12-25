//! Regression tests grouped by language server responsibility.

use std::fs;
use std::io::Cursor;

use reml_contracts::trait_environment::PackageIdentity;
use reml_parse_plan::{
    analysis::{analyze_grammar, AnalysisLimits},
    ParserPlan,
};
use serde_json::{json, Value};

use crate::lsp::frame::{read_lsp_frame, write_lsp_frame};
use crate::lsp::incremental_probe::IncrementalLspRoute;
use crate::lsp::protocol::{JsonRpcId, JsonRpcResponse};
use crate::lsp::session::OpenDocument;
use crate::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};
use crate::{diagnostic::DiagnosticFixIt, Span};
use reml_contracts::stdlib;

use super::{
    attribute_completion_prefix, build_attribute_completion_items, build_attribute_hover,
    build_canonical_compatibility_code_actions, build_canonical_profile_hover,
    build_canonical_type_completion_items, build_execution_graph_api_hover,
    build_execution_graph_completion_items, build_semantic_token_data, build_standard_import_hover,
    build_standard_import_rename_edit, build_static_item_completion_items,
    build_std_math_completion_items, build_std_parse_availability_hover,
    build_std_parse_completion_items, build_use_conflict_alias_code_actions,
    collect_parser_diagnostics_json, grammar_analysis_lsp_projection, rename_namespace_at_offset,
    run_stdio_server, static_item_completion_context, validated_fixit_workspace_edit,
    LspSessionState, RenameNamespace, COMMAND_DEBUG_TEST, COMMAND_DRY_RUN_PROTOCOL,
    COMMAND_FORMAT_DOCUMENT, COMMAND_REFRESH_DIAGNOSTICS, COMMAND_RUN_TEST,
};

mod definition;

mod imports_rename_actions;

mod completion_hover;

mod semantic_display;

mod lifecycle_documents;

mod parse_analysis_diagnostics;

mod symbols_signature;

mod formatting_commands;

mod proof_traits;

mod internal_functions;
