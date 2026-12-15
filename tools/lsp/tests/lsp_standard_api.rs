//! Compares standard API contract displays with the reference implementation and public responses.
use reml_contracts::{std_parse_availability, stdlib};
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::protocol::{JsonRpcId, JsonRpcResponse};
use reml_lsp::server::run_stdio_server;
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::io::Cursor;
#[path = "../src/server/standard_api.rs"]
mod current;
#[path = "lsp_standard_api/original.rs"]
mod original;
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

fn lsp_position_to_byte_offset(text: &str, line: u32, character: u32) -> Option<usize> {
    let line_start = line_start_offset(text, line)?;
    let line_end = text[line_start..]
        .find('\n')
        .map(|offset| line_start + offset)
        .unwrap_or(text.len());
    let line_slice = &text[line_start..line_end];
    utf16_column_to_byte_offset(line_slice, character).map(|offset| line_start + offset)
}

fn line_start_offset(text: &str, line: u32) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    let mut current_line = 0_u32;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            current_line += 1;
            if current_line == line {
                return Some(idx + ch.len_utf8());
            }
        }
    }
    None
}

fn utf16_column_to_byte_offset(line: &str, column: u32) -> Option<usize> {
    if column == 0 {
        return Some(0);
    }
    let mut units = 0_u32;
    for (byte_idx, ch) in line.char_indices() {
        if units == column {
            return Some(byte_idx);
        }
        units = units.checked_add(ch.len_utf16() as u32)?;
        if units > column {
            return None;
        }
    }
    if units == column {
        Some(line.len())
    } else {
        None
    }
}
const GRAPH_PATHS: &[(&str, &str)] = &[
    ("std.concurrency.plan.flow", "fn (() -> O) -> ExecutionGraph<Unit, O>"),
    ("std.concurrency.plan.then_step", "fn (ExecutionGraph<I, A>, (A -> O)) -> ExecutionGraph<I, O>"),
    ("std.concurrency.plan.fail_on_error", "fn ExecutionGraph<I, Result<O, E>> -> ExecutionGraph<I, O>"),
    ("std.concurrency.plan.validate", "fn ExecutionGraph<I, O> -> Result<ExecutionGraph<I, O>, ExecutionGraphDefinitionError>"),
    ("std.concurrency.plan.run", "fn (ExecutionGraph<I, O>, I, PlanRunOptions) -> Result<O, ExecutionGraphError>"),
    ("std.concurrency.plan.builder.create", "fn () -> (PlanBuilder<Unit>, OutputPort<Unit>)"),
    ("std.concurrency.plan.builder.add_source", "fn (PlanBuilder<I>, (() -> O)) -> (PlanBuilder<I>, NodeHandle, OutputPort<O>)"),
    ("std.concurrency.plan.builder.add_step", "fn (PlanBuilder<I>, (A -> O)) -> (PlanBuilder<I>, NodeHandle, InputPort<A>, OutputPort<O>)"),
    ("std.concurrency.plan.builder.connect", "fn (PlanBuilder<I>, OutputPort<T>, InputPort<T>) -> Result<PlanBuilder<I>, ExecutionGraphDefinitionError>"),
    ("std.concurrency.plan.builder.order_before", "fn (PlanBuilder<I>, NodeHandle, NodeHandle) -> Result<PlanBuilder<I>, ExecutionGraphDefinitionError>"),
    ("std.concurrency.plan.builder.finish", "fn (PlanBuilder<I>, OutputPort<O>) -> Result<ExecutionGraph<I, O>, ExecutionGraphDefinitionError>"),
];

fn paths() -> Vec<String> {
    let contract = stdlib::v3::math_values_catalog_contract();
    let generated = contract
        .frontend
        .iter()
        .filter(|entry| entry.binding == stdlib::FrontendBinding::Generated)
        .map(|entry| entry.surface_key.clone())
        .collect::<BTreeSet<_>>();
    contract
        .surfaces
        .into_iter()
        .filter(|surface| generated.contains(&surface.key))
        .map(|surface| surface.canonical_path)
        .chain(
            std_parse_availability::projection()
                .unwrap()
                .operations
                .into_iter()
                .map(|entry| entry.operation),
        )
        .chain(GRAPH_PATHS.iter().map(|(path, _)| path.to_string()))
        .chain(
            [
                "std.math.unknown",
                "std.parse.unknown",
                "std.parse.text.literal",
                "std.concurrency.plan.unknown",
                "Core.Parser",
                "日本😀",
                "",
            ]
            .map(str::to_string),
        )
        .collect()
}
#[test]
fn parse_completion_signatures_follow_public_declarations() {
    let items = current::build_std_parse_completion_items("std.parse");
    let reference = include_str!("../../../libraries/std/parse/reference.md");
    let run = reference.lines().find(|s| s.starts_with("fn run<")).unwrap();
    for (operation, expected) in [
        ("std.parse.run", run),
        ("std.parse.attempt", "fn attempt<T>(parser: Parser<T>) -> Parser<T>"),
    ] {
        let entry = items.iter().find(|item| item["label"] == operation).unwrap();
        let (declaration, availability) = entry["detail"].as_str().unwrap().split_once('\n').unwrap();
        assert_eq!(declaration, expected);
        assert!(availability.contains("mir="));
    }
}

#[test]
fn all_contract_prefix_items_bytes_allocations_match_original() {
    let mut prefixes = BTreeSet::new();
    for path in paths() {
        for end in path.char_indices().map(|(i, _)| i).chain([path.len()]) {
            prefixes.insert(path[..end].to_string());
        }
    }
    for prefix in &prefixes {
        let (before, a) = measured(|| {
            (
                original::build_std_math_completion_items(prefix),
                original::build_std_parse_completion_items(prefix),
                original::build_execution_graph_completion_items(prefix),
            )
        });
        let (after, b) = measured(|| {
            (
                current::build_std_math_completion_items(prefix),
                current::build_std_parse_completion_items(prefix),
                current::build_execution_graph_completion_items(prefix),
            )
        });
        assert_eq!(after, before, "items {prefix}");
        assert_eq!(
            serde_json::to_vec(&after).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
        assert_eq!(b, a, "allocation {prefix}");
    }
    assert!(prefixes.len() > 100);
    eprintln!("standard API compared {} contract prefixes", prefixes.len());
}
#[test]
fn all_paths_utf16_hover_bytes_and_allocations_match_original() {
    let mut cases = 0;
    for path in paths() {
        let source = format!("日本😀 {path}\r\nnext\n");
        for (line, character) in (0..=source.lines().next().unwrap().encode_utf16().count() as u32
            + 2)
            .map(|c| (0, c))
            .chain([(1, 0), (2, 0), (99, 0), (0, u32::MAX)])
        {
            let (before, a) = measured(|| {
                (
                    original::build_std_parse_availability_hover(&source, line, character),
                    original::build_execution_graph_api_hover(&source, line, character),
                    original::completion_path_prefix(&source, line, character),
                )
            });
            let (after, b) = measured(|| {
                (
                    current::build_std_parse_availability_hover(&source, line, character),
                    current::build_execution_graph_api_hover(&source, line, character),
                    current::completion_path_prefix(&source, line, character),
                )
            });
            assert_eq!(after, before, "hover/path {path}:{line}:{character}");
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            assert_eq!(b, a);
            cases += 1;
        }
    }
    assert!(cases > 1000);
    eprintln!("standard API compared {cases} contract/path/UTF16 cases");
}
#[test]
fn public_standard_hover_and_completion_routes_match_original() {
    let parse = std_parse_availability::projection().unwrap();
    let selected = [
        parse.operations.first().unwrap().operation.as_str(),
        parse.operations.last().unwrap().operation.as_str(),
        GRAPH_PATHS[0].0,
        GRAPH_PATHS[4].0,
    ];
    for path in selected {
        let source = format!("{path}\n");
        let character = path.len() as u32 - 1;
        let uri = "file:///workspace/standard.reml";
        let hover = original::build_std_parse_availability_hover(&source, 0, character)
            .or_else(|| original::build_execution_graph_api_hover(&source, 0, character))
            .expect("実contract/graph宣言のhover");
        let expected =
            serde_json::to_value(JsonRpcResponse::success(JsonRpcId::Number(17), hover)).unwrap();
        let prefix = original::completion_path_prefix(&source, 0, character).unwrap();
        let mut items = original::build_std_math_completion_items(&prefix);
        items.extend(original::build_std_parse_completion_items(&prefix));
        items.extend(original::build_execution_graph_completion_items(&prefix));
        let mut input = Vec::new();
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-2,"text":source}}})).unwrap()).unwrap();
        for (method, id) in [("textDocument/hover", 17), ("textDocument/completion", 18)] {
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":0,"character":character}}})).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(state.documents().get(uri).unwrap().version, -2);
        assert_eq!(state.documents().get(uri).unwrap().text, source);
        let mut reader = Cursor::new(output);
        read_lsp_frame(&mut reader).unwrap().unwrap();
        let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), expected);
        let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
        let response: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(response["id"], 18);
        assert_eq!(response["jsonrpc"], "2.0");
        let actual = response["result"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| {
                item["label"].as_str().is_some_and(|label| {
                    label.starts_with("std.math")
                        || label.starts_with("std.parse")
                        || label.starts_with("std.concurrency.plan")
                })
            })
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(actual, items);
        assert!(read_lsp_frame(&mut reader).unwrap().is_none());
    }
}

#[test]
fn public_storage_api_completion_and_hover_use_the_catalog() {
    let uri = "file:///workspace/storage.reml";
    let source = "fn shared(slot: Slot<Int>) -> Slot<Int> = std.collections.slot.share(slot)";
    let character = source.find("share(").unwrap();
    let mut input = Vec::new();
    for message in [
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
        json!({"jsonrpc":"2.0","id":17,"method":"textDocument/completion","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":character}}}),
        json!({"jsonrpc":"2.0","id":18,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":0,"character":character+1}}}),
    ] {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut frames = Cursor::new(output);
    let responses = std::iter::from_fn(|| read_lsp_frame(&mut frames).unwrap())
        .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        .collect::<Vec<_>>();
    let item = responses
        .iter()
        .find(|response| response["id"] == 17)
        .unwrap()["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == reml_contracts::stdlib::v3::SLOT_SHARE)
        .unwrap();
    assert_eq!(item["insertText"], "share");
    assert_eq!(item["detail"], "effect {rc, panic}");
    let hover = responses
        .iter()
        .find(|response| response["id"] == 18)
        .unwrap()["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(hover.contains(reml_contracts::stdlib::v3::SLOT_SHARE));
    assert!(hover.contains("effect {rc, panic}"));
}

#[test]
fn public_api_discovery_proposes_only_callable_members_and_inserts_a_canonical_import() {
    let document = "module Fixture.Main\nuse std.text as Text\nfn main() { Text. }";
    let import = "module Fixture.Normalize\nfn main() { 正規化 }";
    for (source, needle, expected) in [
        (document, "Text.", "std.text.find"),
        (import, "正規化", "std.text.unicode.normalize"),
    ] {
        let uri = "file:///workspace/discovery.reml";
        let cursor = source.find(needle).unwrap() + needle.len();
        let (line, character) = positions::byte_offset_to_lsp_position(source, cursor).unwrap();
        let mut input = Vec::new();
        for message in [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
            json!({"jsonrpc":"2.0","id":27,"method":"textDocument/completion","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}),
        ] {
            write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let mut frames = Cursor::new(output);
        let response = std::iter::from_fn(|| read_lsp_frame(&mut frames).unwrap())
            .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
            .find(|message| message["id"] == 27)
            .unwrap();
        let candidates = response["result"].as_array().unwrap();
        let item = candidates
            .iter()
            .find(|candidate| candidate["data"]["canonicalPath"] == expected)
            .unwrap();
        if needle == "Text." {
            assert!(candidates
                .iter()
                .all(|candidate| candidate["data"]["importKind"] == "api_member"));
            assert_eq!(item["textEdit"]["newText"], "Text.find");
            assert!(!candidates
                .iter()
                .any(|candidate| candidate["label"] == "normalize"));
        } else {
            assert_eq!(item["textEdit"]["newText"], "Unicode.normalize");
            assert_eq!(
                item["additionalTextEdits"][0]["newText"],
                "use std.text.unicode as Unicode\n"
            );
            assert_eq!(item["additionalTextEdits"][0]["range"]["start"]["line"], 1);
        }
    }
}

use reml_syntax::Span;
mod diagnostic {
    pub use reml_syntax::diagnostic::json;
}
#[path = "lsp_positions/boundaries.rs"]
mod position_boundaries;
#[path = "../src/server/positions.rs"]
mod positions;
