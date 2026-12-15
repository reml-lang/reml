//! Compares hover with the reference implementation through public standard I/O.
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use reml_lsp::{
    protocol::JsonRpcId,
    session::{DidOpenTextDocumentParams, DocumentStore, OpenDocument, TextDocumentItem},
};
use reml_syntax::parser::ParserDriver;
use reml_analysis::typeck::{TypecheckConfig, TypecheckDriver};
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::Cursor;
#[path = "../../src/server/imports.rs"]
mod imports;
#[path = "../../src/server/project.rs"]
mod project;
#[path = "../../src/server/reexport_rename.rs"]
mod reexport_rename;
use reml_fmt as source_format;
use reml_syntax::Span;
const LSP_SCHEMA_VERSION: &str = "4.0.0";
// Review server field types, ownership, and attributes at the root. Check public state transitions separately through standard I/O.
struct LspServerState {
    documents: DocumentStore,
}
#[path = "../lsp_hover/shared.rs"]
mod shared;
use shared::{
    build_attribute_hover, build_canonical_profile_hover, build_execution_graph_api_hover,
    build_std_parse_availability_hover, byte_offset_to_lsp_character, document_module_name,
    identifier_byte_range_at, lsp_position_to_byte_offset, parse_lsp_module, span_to_lsp_range,
};
#[path = "../../src/server/attributes.rs"]
mod attributes;
#[path = "../../src/server/hover.rs"]
mod current;
#[path = "../../src/server/diagnostics.rs"]
mod diagnostics;
#[path = "../lsp_hover/original.rs"]
mod original;
#[path = "../../src/server/source_hover.rs"]
mod source_hover;
#[path = "../../src/server/standard_api.rs"]
mod standard_api;
thread_local! { static ALLOCATIONS: Cell<Option<(usize, usize)>> = const { Cell::new(None) }; }
struct CountingAllocator;
fn count(size: usize) {
    let _ = ALLOCATIONS.try_with(|counts| {
        if let Some((calls, bytes)) = counts.get() {
            counts.set(Some((calls + 1, bytes + size)));
        }
    });
}
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let result = System.alloc(layout);
        count(layout.size());
        result
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let result = System.alloc_zeroed(layout);
        count(layout.size());
        result
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let result = System.realloc(ptr, layout, size);
        count(size);
        result
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }
}
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;
fn measured<T>(build: impl FnOnce() -> T) -> (T, (usize, usize)) {
    ALLOCATIONS.with(|counts| counts.set(Some((0, 0))));
    let value = build();
    let counts = ALLOCATIONS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

fn state(source: &str) -> LspServerState {
    let mut documents = DocumentStore::new();
    documents.apply_did_open(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: "file:///workspace/hover.reml".into(),
            language_id: "reml".into(),
            version: 7,
            text: source.into(),
        },
    });
    LspServerState { documents }
}
fn params(line: u32, character: u32) -> Option<Value> {
    Some(
        json!({"textDocument":{"uri":"file:///workspace/hover.reml"},"position":{"line":line,"character":character}}),
    )
}
fn old_response(state: &LspServerState, params: Option<Value>) -> Value {
    serde_json::to_value(original::build_hover_response(
        JsonRpcId::Number(17),
        params,
        state,
    ))
    .unwrap()
}
fn new_response(state: &LspServerState, params: Option<Value>) -> Value {
    serde_json::to_value(current::build_hover_response(
        JsonRpcId::Number(17),
        params,
        &state.documents,
        &project::ProjectContext::default(),
    ))
    .unwrap()
}
#[test]
fn hover_selection_and_public_stdio_agree() {
    let sources = [
        "@pure\nfn value() = 3\n",
        "fn f(x: Int64) = x\n",
        "fn f(x: i64) = x\n",
        "use std.collections.list.{push_back as append}\nfn f(xs: List<Int>) = append(xs, 1)\n",
        "use std.collections.list.push_back\nfn f(xs: List<Int>) = push_back(xs, 1)\n",
        "std.parse.text.literal\n",
        "std.concurrency.plan.run\n",
        "fn mismatch() -> Int64 = true\n",
        "fn broken( = \"日本😀\"\n",
        "// 日本😀\r\nfn normal() = 3\n",
        "",
        "@no_audit\nfn x() = 0\n",
    ];
    let mut comparisons = 0;
    for source in sources {
        let state = state(source);
        let positions = source
            .split('\n')
            .enumerate()
            .flat_map(|(line, text)| {
                (0..=text.encode_utf16().count() as u32 + 1)
                    .map(move |character| (line as u32, character))
            })
            .chain([(99, 0), (0, u32::MAX)])
            .collect::<Vec<_>>();
        let mut input = Vec::new();
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///workspace/hover.reml","languageId":"reml","version":7,"text":source}}})).unwrap()).unwrap();
        let mut expected = Vec::new();
        for (line, character) in positions {
            let p = params(line, character);
            let new = new_response(&state, p.clone());
            if !source.starts_with("use std.") {
                let old = old_response(&state, p.clone());
                let unresolved_primitive = source.starts_with("fn mismatch()")
                    && old["result"]["contents"]["value"]
                        .as_str()
                        .is_some_and(|text| text.contains("BuiltinTypeName"));
                if unresolved_primitive {
                    assert!(!new["result"]["contents"]["value"]
                        .as_str()
                        .is_some_and(|text| text.contains("BuiltinTypeName")));
                } else {
                    assert_eq!(new, old, "{source:?}:{line}:{character}");
                    assert_eq!(
                        serde_json::to_vec(&new).unwrap(),
                        serde_json::to_vec(&old).unwrap()
                    );
                }
            }
            expected.push(new);
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":17,"method":"textDocument/hover","params":p.unwrap()})).unwrap()).unwrap();
            comparisons += 1;
        }
        let mut output = Vec::new();
        let actual_state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(
            actual_state
                .documents()
                .get("file:///workspace/hover.reml")
                .unwrap()
                .text,
            source
        );
        let mut reader = Cursor::new(output);
        read_lsp_frame(&mut reader).unwrap().unwrap();
        for expected in expected {
            let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
            let actual: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(actual, expected);
        }
        assert!(read_lsp_frame(&mut reader).unwrap().is_none());
        for p in [
            None,
            Some(Value::Null),
            Some(json!([])),
            Some(json!({})),
            Some(json!({"textDocument":{"uri":"missing"},"position":{"line":0,"character":0}})),
        ] {
            assert_eq!(new_response(&state, p.clone()), old_response(&state, p));
            comparisons += 1;
        }
    }
    assert!(
        comparisons > 400,
        "全UTF16位置と不正位置/paramsを実際に検証する"
    );
}
#[test]
fn diagnostic_range_priority_fallback_bytes_and_allocations_match_original() {
    let state = state("fn stable() = 3\n");
    let document = state.documents.get("file:///workspace/hover.reml").unwrap();
    let notification =
        diagnostics::build_publish_diagnostics_notification(document, Vec::new(), |_| Vec::new());
    assert_eq!(notification["params"]["uri"], document.uri);
    assert_eq!(notification["params"]["version"], document.version);
    assert!(notification["params"]["diagnostics"].is_array());
    for primary in [
        Value::Null,
        json!({}),
        json!({"start_line":0,"start_col":0}),
        json!({"start_line":1,"start_col":2,"end_line":2,"end_col":8}),
        json!({"start_line":-3,"start_col":-2,"end_line":-1,"end_col":-1}),
        json!({"start_line":"invalid","start_col":false}),
    ] {
        for message in [Value::Null, json!("日本😀"), json!(false)] {
            for code in [Value::Null, json!("parser.test"), json!(3)] {
                let diagnostics = vec![
                    json!({"primary":primary,"message":message,"code":code}),
                    json!({"primary":{"start_line":1,"start_col":1},"message":"後続"}),
                ];
                for line in [0, 1, 2, 99, u32::MAX] {
                    for character in [0, 1, 8, 99, u32::MAX] {
                        let (old, a) = measured(|| {
                            serde_json::to_value(original::build_hover_result_from_diagnostics(
                                &diagnostics,
                                line,
                                character,
                            ))
                            .unwrap()
                        });
                        let (new, b) = measured(|| {
                            serde_json::to_value(current::build_hover_result_from_diagnostics(
                                &diagnostics,
                                line,
                                character,
                            ))
                            .unwrap()
                        });
                        assert_eq!(new, old);
                        assert_eq!(
                            serde_json::to_vec(&new).unwrap(),
                            serde_json::to_vec(&old).unwrap()
                        );
                        assert_eq!(b, a);
                    }
                }
            }
        }
    }
    assert_eq!(
        current::build_hover_result_from_diagnostics(&[], 0, 0),
        None
    );
    assert_eq!(
        current::build_hover_result_without_range_from_diagnostic(&json!({})),
        original::build_hover_result_without_range_from_diagnostic(&json!({}))
    );
}
#[test]
fn real_trait_and_violation_hover_match_original() {
    let source="trait Show<T> { fn show(value: T) -> Int64; }\nimpl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }\nfn main() -> Int64 { Show.show(42) }\n";
    let module = ParserDriver::parse(source).value.unwrap();
    let mut report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    let index = report
        .typed_module
        .dict_refs
        .iter()
        .position(|entry| entry.witness.is_some())
        .expect("実canonical solverのwitnessを表示する");
    let mut base = report.typed_module.dict_refs[index]
        .witness
        .as_ref()
        .unwrap()
        .clone();
    base.associated_type_slots
        .push(reml_analysis::semantics::typed::TraitWitnessSlot {
            id: "slot".into(),
            name: "Output".into(),
            implementation: "Int64".into(),
        });
    for depth in [0, 1, 8, 32, 64] {
        let mut witness = base.clone();
        for _ in 0..depth {
            let mut parent = base.clone();
            parent.nested_witnesses = vec![witness];
            witness = parent;
        }
        report.typed_module.dict_refs[index].witness = Some(witness);
        for character in 0..=source.lines().nth(2).unwrap().encode_utf16().count() as u32 + 1 {
            let (old, a) = measured(|| {
                serde_json::to_value(original::build_trait_proof_hover(
                    &report, source, 2, character,
                ))
                .unwrap()
            });
            let (new, b) = measured(|| {
                serde_json::to_value(current::build_trait_proof_hover(
                    &report, source, 2, character,
                ))
                .unwrap()
            });
            assert_eq!(new, old);
            assert_eq!(b, a);
        }
    }
    let mut a = Vec::new();
    let mut b = Vec::new();
    let witnesses = &report.typed_module.dict_refs[index]
        .witness
        .as_ref()
        .unwrap()
        .nested_witnesses;
    original::append_nested_trait_proofs(&mut a, witnesses, 1);
    current::append_nested_trait_proofs(&mut b, witnesses, 1);
    assert_eq!(a, b);
    let bad = "fn bad() -> Int64 = true\n";
    let module = ParserDriver::parse(bad).value.unwrap();
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(!report.violations.is_empty());
    for character in 0..=bad.encode_utf16().count() as u32 {
        assert_eq!(
            current::build_typecheck_violation_hover(&report, bad, 0, character),
            original::build_typecheck_violation_hover(&report, bad, 0, character)
        );
    }
}

#[test]
fn canonical_hover_entries_aliases_utf16_bytes_allocations_and_public_routes_match_original() {
    let profile = reml_lsp::canonical_profile().profile();
    let spellings = profile
        .entries
        .iter()
        .map(|entry| entry.canonical_spelling.as_str())
        .chain(profile.aliases.iter().map(|alias| alias.spelling.as_str()))
        .chain(["unknown", "", "_", "123", "日本😀"]);
    let mut comparisons = 0;
    for spelling in spellings {
        let source = format!("日本😀 {spelling}\r\nnext\n");
        for (line, character) in (0..=source.lines().next().unwrap().encode_utf16().count() as u32
            + 2)
            .map(|character| (0, character))
            .chain([(1, 0), (2, 0), (99, 0), (0, u32::MAX)])
        {
            let (before, a) =
                measured(|| shared::build_canonical_profile_hover(&source, line, character));
            let (after, b) =
                measured(|| source_hover::build_canonical_profile_hover(&source, line, character));
            assert_eq!(after, before, "{spelling}:{line}:{character}");
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            assert_eq!(b, a, "{spelling}:{line}:{character}");
            comparisons += 1;
        }
    }
    for (source, character) in [("fn f(x: Str) = x\n", 9), ("fn f(x: Int64) = x\n", 10)] {
        let state = state(source);
        let expected = old_response(&state, params(0, character));
        assert_eq!(new_response(&state, params(0, character)), expected);
        assert!(!expected["result"].is_null());
        let mut input = Vec::new();
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///workspace/hover.reml","languageId":"reml","version":7,"text":source}}})).unwrap()).unwrap();
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":17,"method":"textDocument/hover","params":params(0,character).unwrap()})).unwrap()).unwrap();
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let mut reader = Cursor::new(output);
        read_lsp_frame(&mut reader).unwrap().unwrap();
        let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), expected);
        assert!(read_lsp_frame(&mut reader).unwrap().is_none());
    }
    assert!(
        comparisons > 1000,
        "全profile entry/aliasと境界を確認: {comparisons}"
    );
    eprintln!("canonical hover compared {comparisons} profile/UTF16 cases and 2 public routes");
}

#[test]
fn primitive_hover_requires_a_resolved_builtin_type_reference() {
    for (source, spelling, expected) in [
        (
            "fn f(x: string) = x\n",
            "string",
            Some("Canonical `string`"),
        ),
        (
            "type alias i32 = u8\nfn f(x: Int32) = x\n",
            "Int32",
            Some("このスコープで正準表記は別の宣言を指します"),
        ),
        (
            "type alias string = u8\nfn f(x: string) = x\n",
            "string",
            None,
        ),
        ("fn f(string: u8) = string\n", "string", None),
        ("fn f<i32>(x: i32) = x\n", "i32", None),
    ] {
        let (line, row) = source.lines().enumerate().last().unwrap();
        let character = row[..row.rfind(spelling).unwrap()].encode_utf16().count() as u32;
        let response = new_response(&state(source), params(line as u32, character));
        let actual = response["result"]["contents"]["value"].as_str();
        match expected {
            Some(message) => assert!(
                actual.is_some_and(|text| text.contains(message)),
                "{response}"
            ),
            None => assert!(
                !actual.is_some_and(|text| text.contains("BuiltinTypeName")),
                "{response}"
            ),
        }
    }
}

#[test]
fn attribute_hover_and_completion_share_registry_documentation() {
    let prefix = attributes::attribute_completion_prefix("@pure", 0, 5).unwrap();
    assert_eq!(prefix, "pure");
    let items = attributes::build_attribute_completion_items(&prefix);
    let item = items
        .iter()
        .find(|item| item["data"]["canonicalAttribute"] == "pure")
        .unwrap();
    let hover = attributes::build_attribute_hover("@pure", 0, 3).unwrap();
    assert_eq!(item["documentation"], hover["contents"]);
}

#[test]
fn standard_hover_and_completion_expose_the_same_contract_path() {
    let projection = reml_contracts::std_parse_availability::projection().unwrap();
    let parse_path = projection.operations.first().unwrap().operation.as_str();
    for path in ["std.concurrency.plan.run", parse_path] {
        let prefix = standard_api::completion_path_prefix(path, 0, path.len() as u32).unwrap();
        let mut items = standard_api::build_std_math_completion_items(&prefix);
        items.extend(standard_api::build_std_parse_completion_items(&prefix));
        items.extend(standard_api::build_execution_graph_completion_items(
            &prefix,
        ));
        assert!(items.iter().any(|item| item["label"] == path));
        let hover = standard_api::build_std_parse_availability_hover(path, 0, 3)
            .or_else(|| standard_api::build_execution_graph_api_hover(path, 0, 3))
            .unwrap();
        assert!(hover["contents"]["value"].as_str().unwrap().contains(path));
    }
}

#[path = "../lsp_positions/boundaries.rs"]
mod position_boundaries;
#[path = "../../src/server/positions.rs"]
mod positions;
#[path = "../../src/server/propagation.rs"]
mod propagation;

#[path = "../../src/server/api_discovery.rs"]
mod api_discovery;
#[path = "../../src/server/completion.rs"]
mod completion;
#[path = "../lsp_completion/comparisons.rs"]
mod completion_comparisons;

#[path = "../../src/server/definition.rs"]
mod definition;
#[path = "../lsp_definition/comparisons.rs"]
mod definition_comparisons;
#[path = "../../src/server/symbol_lookup.rs"]
mod symbol_lookup;

const JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE: i64 = -32004;
#[derive(Debug, Clone, PartialEq, Eq)]
struct DependencyTraitCatalogEntry {
    alias: String,
    artifact: reml_contracts::trait_environment::TraitEnvironmentArtifact,
}
#[path = "../../src/server/implementation.rs"]
mod implementation;
#[path = "../lsp_implementation/comparisons.rs"]
mod implementation_comparisons;

#[path = "../../src/server/references.rs"]
mod references;
#[path = "../lsp_references/comparisons.rs"]
mod references_comparisons;

fn is_reml_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "const"
            | "else"
            | "enum"
            | "false"
            | "fn"
            | "test"
            | "expect"
            | "require"
            | "if"
            | "import"
            | "let"
            | "match"
            | "module"
            | "mut"
            | "pub"
            | "return"
            | "struct"
            | "trait"
            | "true"
            | "type"
            | "use"
            | "var"
            | "where"
    )
}
#[path = "../../src/server/local_rename.rs"]
mod local_rename;
#[path = "../../src/server/rename.rs"]
mod rename;
#[path = "../lsp_rename/comparisons.rs"]
mod rename_comparisons;

const COMMAND_FORMAT_DOCUMENT: &str = "reml.formatDocument";
#[path = "../lsp_code_action_entry/shared.rs"]
mod code_action_shared;
use code_action_shared::{
    build_canonical_compatibility_code_actions, build_expected_token_code_actions,
    build_missing_trait_item_code_actions, build_single_text_workspace_edit,
    build_use_conflict_alias_code_actions, diagnostic_intersects_lsp_range,
};
#[path = "../lsp_code_action_entry/comparisons.rs"]
mod code_action_entry_comparisons;
#[path = "../../src/server/code_actions.rs"]
mod code_actions;
#[path = "../lsp_code_action_entry/formatting_shared.rs"]
mod formatting;

use code_action_shared::{
    convert_to_lsp_diagnostic_for_action, diagnostic_lsp_range, validated_fixit_workspace_edit,
};
#[path = "../lsp_code_action_alias/comparisons.rs"]
mod code_action_alias_comparisons;

#[path = "../../src/server/code_action_edits.rs"]
mod code_action_edits;
#[path = "../lsp_code_action_edits/comparisons.rs"]
mod code_action_edits_comparisons;

#[path = "../lsp_code_action_canonical/comparisons.rs"]
mod code_action_canonical_comparisons;

#[path = "../lsp_code_action_expected/comparisons.rs"]
mod code_action_expected_comparisons;

#[path = "../lsp_code_action_trait/comparisons.rs"]
mod code_action_trait_comparisons;

#[path = "../lsp_execute_command/comparisons.rs"]
mod execute_command_comparisons;

#[path = "../../src/server/execute_command.rs"]
mod execute_command;
const COMMAND_REFRESH_DIAGNOSTICS: &str = "reml.refreshDiagnostics";
const COMMAND_RUN_TEST: &str = "reml.runTest";
const COMMAND_DEBUG_TEST: &str = "reml.debugTest";
const JSONRPC_INVALID_PARAMS: i64 = -32602;
#[path = "../lsp_command_dry_run/comparisons.rs"]
mod command_dry_run_comparisons;

#[path = "../lsp_signature_help/comparisons.rs"]
mod signature_help_comparisons;

#[path = "../lsp_parse_analysis/comparisons.rs"]
mod parse_analysis_comparisons;

#[path = "../lsp_test_lenses/comparisons.rs"]
mod test_lenses_comparisons;

#[path = "../lsp_document_symbols/comparisons.rs"]
mod document_symbols_comparisons;

#[path = "../../src/server/document_symbols.rs"]
mod document_symbols_current;
#[path = "../lsp_document_symbols/shared.rs"]
mod document_symbols_shared;
use document_symbols_shared::{document_uri_from_params, lsp_symbol_kind};

#[path = "../lsp_workspace_symbols/comparisons.rs"]
mod workspace_symbols_comparisons;
