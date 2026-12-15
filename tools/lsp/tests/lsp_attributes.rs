//! Compares attribute registry output with the original implementation and the public standard I/O responses.
use reml_syntax::attribute_registry::{AttributePhase, AttributeStability, ATTRIBUTE_SPECS};
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::protocol::{JsonRpcId, JsonRpcResponse};
use reml_lsp::server::run_stdio_server;
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::Cursor;
mod attribute_registry {
    pub use reml_syntax::attribute_registry::{
        lookup_attribute, AttributeArgumentSchema, AttributeNamedArgumentSpec, AttributePhase,
        AttributeSpec, AttributeStability, ATTRIBUTE_SPECS,
    };
}
#[path = "../src/server/attributes.rs"]
mod current;
#[path = "lsp_attributes/original.rs"]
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

#[test]
fn registry_hover_prefix_items_bytes_and_allocations_match_original() {
    let mut cases = 0;
    for name in ATTRIBUTE_SPECS
        .iter()
        .flat_map(|spec| std::iter::once(spec.name).chain(spec.aliases.iter().copied()))
        .chain([
            "unknown",
            "",
            "_",
            "日本😀",
            "calling_convention",
            "ffi_link_name",
        ])
    {
        let source = format!("日本😀 @{name}(x = 1)\r\n@\n");
        for (line, character) in (0..=source.lines().next().unwrap().encode_utf16().count() as u32
            + 2)
            .map(|c| (0, c))
            .chain([(1, 0), (1, 1), (2, 0), (99, 0), (0, u32::MAX)])
        {
            let (before, a) =
                measured(|| original::build_attribute_hover(&source, line, character));
            let (after, b) = measured(|| current::build_attribute_hover(&source, line, character));
            assert_eq!(after, before, "hover {name}:{line}:{character}");
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            assert_eq!(b, a);
            let (before, a) =
                measured(|| original::attribute_completion_prefix(&source, line, character));
            let (after, b) =
                measured(|| current::attribute_completion_prefix(&source, line, character));
            assert_eq!(after, before, "prefix {name}:{line}:{character}");
            assert_eq!(b, a);
            cases += 1;
        }
        for end in name.char_indices().map(|(i, _)| i).chain([name.len()]) {
            let prefix = &name[..end];
            let (before, a) = measured(|| original::build_attribute_completion_items(prefix));
            let (after, b) = measured(|| current::build_attribute_completion_items(prefix));
            assert_eq!(after, before, "items {prefix}");
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            assert_eq!(b, a);
            cases += 1;
        }
    }
    for phase in [
        AttributePhase::Parse,
        AttributePhase::CfgExpansion,
        AttributePhase::Discovery,
        AttributePhase::TypeEffect,
        AttributePhase::Mir,
        AttributePhase::Backend,
        AttributePhase::Runtime,
    ] {
        assert!(!original::attribute_phase_label(phase).is_empty());
    }
    for stability in [
        AttributeStability::Stable,
        AttributeStability::Experimental,
        AttributeStability::Deprecated,
        AttributeStability::Internal,
        AttributeStability::Unsupported,
    ] {
        assert!(!original::attribute_stability_label(stability).is_empty());
    }
    assert!(cases > 1000, "全registry/alias境界の実比較: {cases}");
    eprintln!("attributes compared {cases} registry/prefix/UTF16 cases");
}

#[test]
fn public_hover_and_attribute_completion_routes_match_original() {
    for source in [
        "@callconv(\"c\")\nfn main() = 1\n",
        "@dsl_export(name: \"Demo\")\nfn main() = 1\n",
        "@no_audit\nfn main() = 1\n",
        "@pure\nfn main() = 1\n",
    ] {
        let uri = "file:///workspace/attributes.reml";
        let character = 3;
        let expected_hover = serde_json::to_value(JsonRpcResponse::success(
            JsonRpcId::Number(17),
            original::build_attribute_hover(source, 0, character).expect("既存registryのhover"),
        ))
        .unwrap();
        let prefix = original::attribute_completion_prefix(source, 0, character).unwrap();
        let mut expected_items = original::build_attribute_completion_items(&prefix);
        for item in &mut expected_items {
            item["textEdit"] =
                json!({"range": expected_hover["result"]["range"], "newText": item["insertText"]});
        }
        let mut input = Vec::new();
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-3,"text":source}}})).unwrap()).unwrap();
        for (method, id) in [("textDocument/hover", 17), ("textDocument/completion", 18)] {
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":0,"character":character}}})).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(state.documents().get(uri).unwrap().version, -3);
        assert_eq!(state.documents().get(uri).unwrap().text, source);
        let mut reader = Cursor::new(output);
        read_lsp_frame(&mut reader).unwrap().unwrap();
        let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            expected_hover
        );
        let bytes = read_lsp_frame(&mut reader).unwrap().unwrap();
        let actual: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(actual["id"], 18);
        assert_eq!(actual["jsonrpc"], "2.0");
        let items = actual["result"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item.pointer("/data/canonicalAttribute").is_some())
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(items, expected_items);
        assert!(read_lsp_frame(&mut reader).unwrap().is_none());
    }
}

#[test]
fn group_items_have_local_edits_and_hover_only_in_attribute_positions() {
    fn request(marked: &str, method: &str) -> Value {
        let (prefix, suffix) = marked.split_once('§').unwrap();
        let source = format!("{prefix}{suffix}");
        let uri = "file:///workspace/groups.reml";
        let line = prefix.matches('\n').count();
        let character = prefix.rsplit('\n').next().unwrap().encode_utf16().count();
        let mut input = Vec::new();
        for message in [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
            json!({"jsonrpc":"2.0","id":71,"method":method,"params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}),
        ] {
            write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let mut reader = Cursor::new(output);
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let value = serde_json::from_slice::<Value>(&bytes).unwrap();
            if value["id"] == 71 {
                return value["result"].clone();
            }
        }
        panic!("応答がありません");
    }
    let complete = |source: &str| {
        request(source, "textDocument/completion")
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["data"]["canonicalAttribute"] == "inline")
            .cloned()
    };
    let item = complete("@[pure, inl§").unwrap();
    assert_eq!(item["label"], "inline");
    assert_eq!(
        item["textEdit"],
        json!({"newText":"inline","range":{"start":{"line":0,"character":8},"end":{"line":0,"character":11}}})
    );
    let hover = request("@[pure,\n  inl§ine]\nfn f() = 1", "textDocument/hover");
    assert_eq!(
        hover["range"],
        json!({"start":{"line":1,"character":2},"end":{"line":1,"character":8}})
    );
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("@inline"));
    assert!(complete("@[§").is_some());
    assert!(complete("@[tag(\"😀,]\", \"b\"), §").is_some());
    assert!(
        complete("@[dsl_export(requires_capabilities: [\"parse\", \"core.lsp\"]), inl§").is_some()
    );
    for source in [
        "@[tag(\"a\", inl§ine)]",
        "@[tag(\"@[inl§ine]\")]",
        "@[pure, // inl§ine\n]",
        "// @inl§ine",
        "fn f() = \"@inl§ine\"",
        "fn f() = match [1, 2] with | pair@[pure, inl§ine] -> pure | _ -> 0",
    ] {
        assert!(complete(source).is_none(), "{source}");
        let hover = request(source, "textDocument/hover");
        assert!(!hover.to_string().contains("**`@inline`**"), "{source}");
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
