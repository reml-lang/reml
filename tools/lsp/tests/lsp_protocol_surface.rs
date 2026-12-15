//! Checks every value in the fixed public protocol set. Separate suites cover capability and handler wiring.
#[path = "../src/server/protocol_surface.rs"]
mod current;
#[test]
fn methods_commands_errors_schema_and_symbol_kinds_are_unchanged() {
    use current::*;
    assert_eq!(JSONRPC_INVALID_PARAMS, -32602);
    assert_eq!(JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE, -32004);
    assert_eq!(LSP_SCHEMA_VERSION, "4.0.0");
    assert_eq!(COMMAND_FORMAT_DOCUMENT, "reml.formatDocument");
    assert_eq!(COMMAND_REFRESH_DIAGNOSTICS, "reml.refreshDiagnostics");
    assert_eq!(COMMAND_RUN_TEST, "reml.runTest");
    assert_eq!(COMMAND_DEBUG_TEST, "reml.debugTest");
    assert_eq!(
        COMMAND_DRY_RUN_PROTOCOL,
        "reml.ide.codeActionCommandDryRun.v1"
    );
    assert_eq!(METHOD_COMMAND_DRY_RUN, "reml/commandDryRun");
    assert_eq!(METHOD_PARSE_ANALYZE, "reml/parseAnalyze");
    use lsp_symbol_kind::*;
    assert_eq!(
        [
            MODULE,
            NAMESPACE,
            CLASS,
            METHOD,
            FIELD,
            ENUM,
            INTERFACE,
            FUNCTION,
            VARIABLE,
            CONSTANT,
            ENUM_MEMBER,
            STRUCT,
            EVENT,
            TYPE_PARAMETER
        ],
        [2, 3, 5, 6, 8, 10, 11, 12, 13, 14, 22, 23, 24, 26]
    );
}
