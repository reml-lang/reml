//! Compares JSON-RPC response values, bytes, and allocation counts with the reference implementation.
use reml_lsp::protocol::{JsonRpcError, JsonRpcId, JsonRpcResponse};
use serde_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
mod lsp {
    pub use reml_lsp::protocol;
}
#[path = "../src/server/rpc_responses.rs"]
mod current;
#[path = "lsp_rpc_responses/original.rs"]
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

#[test]
fn shutdown_unknown_response_values_bytes_allocations_match_original() {
    for id in [
        JsonRpcId::Number(-1),
        JsonRpcId::Number(i64::MAX),
        JsonRpcId::String("日本😀".into()),
    ] {
        for method in ["", "missing", "日本😀", "textDocument/unsupported"] {
            for _ in 0..5 {
                let (a, x) = measured(|| original::build_shutdown_response(id.clone()));
                let (b, y) = measured(|| current::build_shutdown_response(id.clone()));
                assert_eq!(a, b);
                assert_eq!(x, y);
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
                let (a, x) =
                    measured(|| original::build_method_not_found_response(id.clone(), method));
                let (b, y) =
                    measured(|| current::build_method_not_found_response(id.clone(), method));
                assert_eq!(a, b);
                assert_eq!(x, y);
                assert_eq!(a.error.as_ref().unwrap().code, -32601);
                let (a, x) = measured(|| original::response_to_value(a.clone()));
                let (b, y) = measured(|| current::response_to_value(b.clone()));
                assert_eq!(a, b);
                assert_eq!(x, y);
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
            }
        }
    }
    assert_eq!(
        current::response_to_value(current::build_shutdown_response(JsonRpcId::Number(1)))
            ["result"],
        Value::Null
    );
}
#[test]
fn parse_error_details_bytes_and_allocations_match_original() {
    for source in [
        "{",
        "",
        "null null",
        "{\"jsonrpc\":",
        "[",
        "{\"日本😀\":\n ",
        "true false",
    ] {
        let error = serde_json::from_str::<Value>(source).unwrap_err();
        for _ in 0..5 {
            let (a, x) = measured(|| original::build_parse_error_value(&error));
            let (b, y) = measured(|| current::build_parse_error_value(&error));
            assert_eq!(a, b);
            assert_eq!(x, y);
            assert_eq!(
                serde_json::to_vec(&a).unwrap(),
                serde_json::to_vec(&b).unwrap()
            );
            assert_eq!(b["error"]["code"], -32700);
            assert_eq!(b["id"], Value::Null);
            assert_eq!(b["error"]["data"]["detail"], error.to_string());
        }
    }
}
