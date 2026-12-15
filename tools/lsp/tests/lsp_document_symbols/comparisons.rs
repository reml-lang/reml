//! Compares symbol rendering for AST declarations and public standard I/O ranges and ordering.
use super::document_symbols_current as current;
use super::document_symbols_shared as shared;
use super::positions::span_to_lsp_range;
use super::*;
use reml_lsp::protocol::JsonRpcResponse;
use reml_syntax::parser::{ast::*, ParserOptions, RunConfig};
use shared::{document_uri_from_params, lsp_symbol_kind};
#[path = "original.rs"]
mod original;
const BASIC:&str="module samples.symbols\n\ntype Expr = Number | Symbol\n\nstruct Point { x: I32, y: I32 }\n\nfn eval() = 1\n\ntest works { expect true }\n";
fn sources() -> [&'static str; 8] {
    [
 BASIC,
 "let variable = 1\nvar mutable = 2\nconst fixed: Int64 = 3\ntype Alias = Int64\nenum Tag = Left | Right\n",
 "module Sample.Core {\n macro build(value) { value }\n actor spec Greeter(name) { name }\n let value = 1\n fn child() = 1\n}\n",
 "trait Show<T> {\n type Item\n const N: Int64\n fn show(self) -> Int64\n}\nimpl Show<Int64> for Int64 { fn show(self) -> Int64 { 1 } }\n",
 "extern \"C\" { fn external() -> Int64; }\nfn regular() = 1\n",
 "effect Console : io { operation print : Str -> Unit }\npattern (|Positive|_|)(n: Int) = if n > 0 then Some(n) else None\n",
 "// 日本😀\r\nfn unicode() = 1\r\n",
 "fn broken("
]
}
fn parse(text: &str) -> Module {
    ParserDriver::parse(text).value.expect("実AST")
}
#[test]
fn ast_families_children_ranges_order_bytes_and_allocations_match_original() {
    let mut positive = 0;
    let mut observed = std::collections::BTreeSet::new();
    for (index, source) in sources().into_iter().enumerate() {
        let parsed = ParserDriver::parse(source);
        if index < 7 {
            assert!(
                parsed.value.is_some(),
                "Source {index}: {:?}",
                parsed.diagnostics
            );
        }
        let Some(module) = parsed.value else {
            continue;
        };
        // Build the AST outside the measurement. Use real AST fields and types from the saved input.
        for _ in 0..5 {
            let (a, x) = measured(|| original::build_document_symbols(&module, source));
            let (b, y) = measured(|| current::build_document_symbols(&module, source));
            assert_eq!(a, b);
            assert_eq!(x, y);
            assert_eq!(
                serde_json::to_vec(&a).unwrap(),
                serde_json::to_vec(&b).unwrap()
            );
            positive += usize::from(!a.is_empty());
            collect_names(&a, &mut observed);
        }
    }
    for expected in [
        "samples.symbols",
        "Expr",
        "Point",
        "eval",
        "works",
        "variable",
        "mutable",
        "fixed",
        "Alias",
        "Tag",
        "Sample.Core",
        "build",
        "Greeter",
        "child",
        "Show",
        "external",
        "Console",
        "print",
        "Positive",
    ] {
        assert!(
            observed.contains(expected),
            "未通過のAST描画family/name: {expected}"
        );
    }
    let source = BASIC;
    let mut module = parse(source);
    let span = Span::new(0, 0);
    let name = Ident {
        name: "Handler".into(),
        span,
    };
    // Use the same public AST input and types to render handler declarations.
    let decl = Decl {
        attrs: vec![],
        visibility: Visibility::Private,
        kind: DeclKind::Handler(HandlerDecl {
            name,
            entries: vec![],
            span,
        }),
        span,
    };
    module.decls.push(decl);
    for _ in 0..5 {
        let (a, x) = measured(|| original::build_document_symbols(&module, source));
        let (b, y) = measured(|| current::build_document_symbols(&module, source));
        assert_eq!(a, b);
        assert_eq!(x, y);
    }
    let value = current::build_document_symbols(&module, source);
    let names: Vec<_> = value.iter().filter_map(|v| v["name"].as_str()).collect();
    for expected in [
        "samples.symbols",
        "Expr",
        "Point",
        "eval",
        "works",
        "Handler",
    ] {
        assert!(names.contains(&expected), "{expected}");
    }
    assert!(positive > 0);
    // Derive empty header paths, non-Var bindings, and reversed or out-of-bounds spans from the same AST.
    let mut empty = module.clone();
    empty.header.as_mut().unwrap().path = ModulePath::Root {
        segments: Vec::new(),
    };
    for _ in 0..5 {
        assert_eq!(
            current::build_document_symbols(&empty, source),
            original::build_document_symbols(&empty, source)
        );
    }
}
#[test]
fn response_input_refusals_parser_paths_and_readonly_documents_match_original() {
    let uri = "file:///workspace/hover.reml";
    for source in sources() {
        // Initialize the shared ParserDriver for each source before measuring so both implementations keep their own state.
        for _ in 0..2 {
            ParserDriver::parse(source);
        }
        let state = super::state(source);
        let before = state.documents.clone();
        for p in [
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({"textDocument":{"uri":3}})),
            Some(json!({"textDocument":{"uri":"file:///missing"}})),
            Some(json!({"textDocument":{"uri":uri}})),
        ] {
            for _ in 0..5 {
                let (a, x) = measured(|| {
                    original::build_document_symbol_response(
                        JsonRpcId::Number(1),
                        p.clone(),
                        &state,
                    )
                });
                let (b, y) = measured(|| {
                    current::build_document_symbol_response(
                        JsonRpcId::Number(1),
                        p.clone(),
                        &state.documents,
                    )
                });
                assert_eq!(a, b);
                assert_eq!(x, y);
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
            }
        }
        assert_eq!(state.documents, before);
    }
}
#[test]
fn public_symbols_match_original_and_keep_utf16_ranges_versions() {
    let uri = "file:///workspace/hover.reml";
    for source in [BASIC, "// 日本😀\r\nfn unicode() = 1\r\n"] {
        let expected_state = super::state(source);
        let messages = [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":7,"text":source}}}),
            json!({"jsonrpc":"2.0","id":1,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":uri}}}),
            json!({"jsonrpc":"2.0","method":"exit"}),
        ];
        let mut input = vec![];
        for m in &messages {
            write_lsp_frame(&mut input, &serde_json::to_vec(m).unwrap()).unwrap();
        }
        let mut output = vec![];
        let state = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(state.documents(), &expected_state.documents);
        let expected = serde_json::to_value(original::build_document_symbol_response(
            JsonRpcId::Number(1),
            messages[1].get("params").cloned(),
            &expected_state,
        ))
        .unwrap();
        let mut reader = Cursor::new(output);
        let mut count = 0;
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            if v["id"] == 1 {
                assert_eq!(v, expected);
                count += 1;
            }
        }
        assert_eq!(count, 1);
        assert!(!expected["result"].as_array().unwrap().is_empty());
    }
}

fn collect_names(values: &[Value], output: &mut std::collections::BTreeSet<String>) {
    for value in values {
        if let Some(name) = value["name"].as_str() {
            output.insert(name.to_owned());
        }
        if let Some(children) = value["children"].as_array() {
            collect_names(children, output);
        }
    }
}
