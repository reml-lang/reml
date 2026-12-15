//! Compares shared document parsing and module name and URI decoding with the reference implementation.
use reml_syntax::parser::{ast::Module, ParserDriver, ParserOptions, RunConfig};
use serde_json::{json, Value};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
mod parser {
    pub use reml_syntax::parser::{ast, ParserDriver, ParserOptions, RunConfig};
}
#[path = "../src/server/document_source.rs"]
mod current;
#[path = "lsp_document_source/original.rs"]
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
fn parser_ast_and_module_names_bytes_allocations_match_original() {
    for source in [
        "",
        "fn main() = 1\n",
        "module Sample.Core\nfn main() = 1\n",
        "module ::Root.Sample\nfn main() = 1\n",
        "// 日本😀\r\nfn unicode()=1\r\n",
        "fn broken(",
    ] {
        for _ in 0..2 {
            ParserDriver::parse(source);
        }
        for _ in 0..5 {
            let (a, x) = measured(|| original::parse_lsp_module(source));
            let (b, y) = measured(|| current::parse_lsp_module(source));
            assert_eq!(
                serde_json::to_value(&a).unwrap(),
                serde_json::to_value(&b).unwrap()
            );
            assert_eq!(
                serde_json::to_vec(&a).unwrap(),
                serde_json::to_vec(&b).unwrap()
            );
            assert_eq!(x, y);
        }
        if let Some(mut module) = current::parse_lsp_module(source) {
            for uri in [
                "file:///workspace/main.reml",
                "file:///workspace/日本😀.reml",
                "file://host/main.reml",
                "",
                "relative/path.reml",
            ] {
                for _ in 0..5 {
                    let (a, x) = measured(|| original::document_module_name(&module, uri));
                    let (b, y) = measured(|| current::document_module_name(&module, uri));
                    assert_eq!(a, b);
                    assert_eq!(x, y);
                }
            }
            if let Some(header) = module.header.as_mut() {
                header.path = reml_syntax::parser::ast::ModulePath::Root {
                    segments: Vec::new(),
                };
                assert_eq!(
                    current::document_module_name(&module, "file:///fallback.reml"),
                    ""
                );
                assert_eq!(
                    current::document_module_name(&module, "file:///fallback.reml"),
                    original::document_module_name(&module, "file:///fallback.reml")
                );
            }
        }
    }
    let module =
        current::parse_lsp_module("module Sample.Core\nfn main()=1\n").expect("正のmodule");
    assert_eq!(
        current::document_module_name(&module, "file:///fallback.reml"),
        "Sample.Core"
    );
    assert!(current::parse_lsp_module("fn main()=1\n").is_some());
}
#[test]
fn logical_names_and_borrowed_uri_shapes_match_original() {
    for uri in [
        "file:///workspace/main.reml",
        "file:///workspace/日本😀.reml",
        "file://host/main.reml",
        "///a/b.reml",
        "",
        "relative/path.reml",
        "file:///main.reml.reml",
        "file:///Main.REML",
        "file:///a//b.reml",
    ] {
        for _ in 0..5 {
            let (a, x) = measured(|| original::logical_module_name_from_uri(uri));
            let (b, y) = measured(|| current::logical_module_name_from_uri(uri));
            assert_eq!(a, b);
            assert_eq!(x, y);
        }
    }
    assert_eq!(
        current::logical_module_name_from_uri("file:///workspace/main.reml"),
        "workspace.main"
    );
    for params in [
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"textDocument":null})),
        Some(json!({"textDocument":3})),
        Some(json!({"textDocument":{"uri":3}})),
        Some(json!({"textDocument":{"uri":null}})),
        Some(json!({"textDocument":{"uri":""}})),
        Some(json!({"textDocument":{"uri":"file:///日本😀.reml"}})),
    ] {
        for _ in 0..5 {
            let (a, x) = measured(|| original::document_uri_from_params(params.as_ref()));
            let (b, y) = measured(|| current::document_uri_from_params(params.as_ref()));
            assert_eq!(a, b);
            assert_eq!(x, y);
            if let Some(uri) = b {
                let actual = params.as_ref().unwrap()["textDocument"]["uri"]
                    .as_str()
                    .unwrap();
                assert_eq!(uri.as_ptr(), actual.as_ptr());
            }
        }
    }
}
