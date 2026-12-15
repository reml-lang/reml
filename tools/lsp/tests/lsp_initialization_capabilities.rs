//! Checks capability values, serialized bytes, allocations, and public initialization.
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use serde_json::{json, Value};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::Cursor;
mod lsp {
    pub use reml_lsp::canonical_profile;
}
mod source_format {
    pub use reml_fmt::FORMATTER_VERSION;
}
const COMMAND_FORMAT_DOCUMENT: &str = "reml.formatDocument";
const COMMAND_REFRESH_DIAGNOSTICS: &str = "reml.refreshDiagnostics";
const COMMAND_RUN_TEST: &str = "reml.runTest";
const COMMAND_DEBUG_TEST: &str = "reml.debugTest";
const LSP_SCHEMA_VERSION: &str = "4.0.0";
const METHOD_COMMAND_DRY_RUN: &str = "reml/commandDryRun";
const COMMAND_DRY_RUN_PROTOCOL: &str = "reml.ide.codeActionCommandDryRun.v1";
const METHOD_PARSE_ANALYZE: &str = "reml/parseAnalyze";
#[path = "lsp_initialization_capabilities/current.rs"]
mod current;
#[path = "lsp_initialization_capabilities/original.rs"]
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
fn measured(build: impl FnOnce() -> Value) -> (Value, (usize, usize)) {
    ALLOCATIONS.with(|counts| counts.set(Some((0, 0))));
    let value = build();
    let counts = ALLOCATIONS.with(|counts| counts.replace(None).unwrap());
    (value, counts)
}

#[test]
fn all_capability_values_bytes_and_allocations_match_original() {
    // Initialize the shared registry and availability data once before either measurement.
    original::build_initialize_result();
    current::build_initialize_result();
    for _ in 0..5 {
        let (before, old_counts) = measured(original::build_initialize_result);
        let (after, new_counts) = measured(current::build_initialize_result);
        assert_eq!(after, before);
        assert_eq!(
            serde_json::to_vec(&after).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
        assert_eq!(new_counts, old_counts, "helperの追加Value複製/割当てを拒否");
        assert_eq!(
            after["capabilities"]["experimental"]["reml"]["protocol"]["positionEncoding"],
            "utf-16"
        );
        assert_eq!(
            after["capabilities"]["executeCommandProvider"]["commands"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
    }
}

#[test]
fn public_initialize_preserves_params_refusal_and_exact_capabilities() {
    let cases = [
        None,
        Some(Value::Null),
        Some(json!([])),
        Some(json!({})),
        Some(json!({"initializationOptions":{"reml":{"incrementalCst":true}}})),
        Some(json!({"initializationOptions":{"reml":{"incrementalCst":false}}})),
        Some(json!({"initializationOptions":{"reml":{"incrementalCst":"true"}}})),
        Some(json!({"initializationOptions":{"reml":{"traitArtifacts":false}}})),
        Some(json!({"initializationOptions":{"reml":{"guaranteeManifests":false}}})),
        Some(
            json!({"initializationOptions":{"reml":{"traitArtifacts":false,"guaranteeManifests":false}}}),
        ),
    ];
    for (index, params) in cases.into_iter().enumerate() {
        let mut message = json!({"jsonrpc":"2.0","id":"init","method":"initialize"});
        if let Some(params) = params {
            message["params"] = params;
        }
        let mut input = Vec::new();
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
        write_lsp_frame(&mut input, br#"{"jsonrpc":"2.0","method":"exit"}"#).unwrap();
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let bytes = read_lsp_frame(&mut Cursor::new(output)).unwrap().unwrap();
        let response: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(response["id"], "init");
        if index != 7 && index != 9 {
            assert_eq!(response["result"], original::build_initialize_result());
        } else {
            assert_eq!(response["error"]["code"], -32602);
            assert_eq!(
                response["error"]["data"]["code"],
                "typeclass.lsp.artifact_invalid"
            );
        }
    }
}
