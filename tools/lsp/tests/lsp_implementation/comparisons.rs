//! Compares seven reference implementation routines for queries, ranges, catalog output, and public multi-document requests.
use super::*;
use reml_syntax::parser::ast::*;
use std::collections::BTreeSet;
#[path = "original.rs"]
mod original;
// The reference entry point reads these two fields. The root review covers the full production state type and API.
struct LspServerState {
    documents: DocumentStore,
    dependency_traits: Vec<DependencyTraitCatalogEntry>,
}
macro_rules! compare {
    ($name:ident($($arg:expr),*)) => {{
        let (before,a)=measured(||original::$name($($arg),*));let (after,b)=measured(||implementation::$name($($arg),*));assert_eq!(after,before,stringify!($name));assert_eq!(a,b,stringify!($name));assert_eq!(serde_json::to_vec(&after).unwrap(),serde_json::to_vec(&before).unwrap());
    }};
}
fn artifact() -> reml_contracts::trait_environment::TraitEnvironmentArtifact {
    let source = "pub trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\n";
    let config = reml_syntax::parser::RunConfig::default();
    let module = ParserDriver::parse_with_options_and_run_config(
        source,
        reml_syntax::parser::ParserOptions::from_run_config(&config),
        config,
    )
    .value
    .unwrap();
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    reml_analysis::typeck::export_trait_environment(
        &module,
        &report.typed_module,
        reml_contracts::trait_environment::PackageIdentity {
            name: "dependency".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:test".into(),
            checksum_sha256: "1".repeat(64),
        },
        "dependency",
        reml_analysis::typeck::TraitArtifactFingerprints {
            compiler: "compiler:test".into(),
            stdlib: "stdlib:test".into(),
            source: "source:test".into(),
        },
    )
    .unwrap()
}
fn store(source: &str) -> LspServerState {
    LspServerState {
        documents: super::state(source).documents,
        dependency_traits: vec![],
    }
}
#[test]
fn trait_query_impl_items_spans_order_and_allocations_match_original() {
    let source="trait Show<T> { fn show(value: T) -> i64; }\nimpl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\n";
    let mut module = ParserDriver::parse(source).value.unwrap();
    assert!(module
        .decls
        .iter()
        .any(|d| matches!(d.kind, DeclKind::Trait(_))));
    assert!(module
        .decls
        .iter()
        .any(|d| matches!(d.kind, DeclKind::Impl(_))));
    let impl_decl = module
        .decls
        .iter()
        .find(|d| matches!(d.kind, DeclKind::Impl(_)))
        .unwrap()
        .clone();
    module.decls.push(impl_decl.clone());
    module.decls.reverse();
    let ident = |name: &str, pos| Ident {
        name: name.into(),
        span: Span::new(pos, pos + 1),
    };
    let annotation = || TypeAnnot {
        kind: TypeKind::Ident {
            name: ident("Int64", 0),
        },
        annotation_kind: None,
        span: Span::new(0, 0),
    };
    let decl = |kind| Decl {
        attrs: vec![],
        visibility: Visibility::Private,
        kind,
        span: Span::new(0, 0),
    };
    let mut items = vec![];
    if let DeclKind::Impl(i) = &impl_decl.kind {
        items.extend(i.items.clone());
        if let ImplItem::Function(f) = &i.items[0] {
            items.push(ImplItem::Decl(decl(DeclKind::Fn {
                signature: FunctionSignature {
                    name: f.name.clone(),
                    qualified_name: None,
                    generics: vec![],
                    params: vec![],
                    varargs: false,
                    ret_type: None,
                    where_clause: vec![],
                    effect: None,
                    is_async: false,
                    is_unsafe: false,
                    is_prop: false,
                    span: f.span,
                },
            })));
        }
    }
    items.push(ImplItem::Decl(decl(DeclKind::Const {
        comptime: false,
        name: ident("constant", 10),
        value: Expr::int(1, "1".into(), Span::new(0, 0)),
        type_annotation: annotation(),
    })));
    items.push(ImplItem::Decl(decl(DeclKind::Type {
        decl: TypeDecl {
            name: ident("associated", 11),
            generics: vec![],
            body: None,
            span: Span::new(11, 12),
            body_span: None,
        },
    })));
    items.push(ImplItem::Decl(decl(DeclKind::Let {
        comptime: false,
        pattern: Pattern {
            kind: PatternKind::Wildcard,
            span: Span::new(0, 0),
        },
        value: Expr::int(1, "1".into(), Span::new(0, 0)),
        type_annotation: None,
    })));
    for reference in [
        None,
        Some(TraitRef {
            name: ident("Other", 5),
            args: vec![],
            span: Span::new(5, 6),
        }),
        Some(TraitRef {
            name: ident("Show", 3),
            args: vec![],
            span: Span::new(3, 4),
        }),
    ] {
        module.decls.push(decl(DeclKind::Impl(ImplDecl {
            generics: vec![],
            trait_ref: reference,
            target: annotation(),
            where_clause: vec![],
            items: items.clone(),
            span: Span::new(0, 100),
        })));
    }
    if let DeclKind::Trait(t) = &mut module
        .decls
        .iter_mut()
        .find(|d| matches!(d.kind, DeclKind::Trait(_)))
        .unwrap()
        .kind
    {
        t.items.extend([
            TraitItem {
                attrs: vec![],
                kind: TraitItemKind::AssociatedType {
                    name: ident("Show", 40),
                    bounds: vec![],
                    default: None,
                },
                span: Span::new(40, 41),
            },
            TraitItem {
                attrs: vec![],
                kind: TraitItemKind::AssociatedConst {
                    comptime: false,
                    name: ident("constant", 41),
                    type_annotation: annotation(),
                    default: None,
                },
                span: Span::new(41, 42),
            },
        ]);
    }
    let mut cases = 0;
    for n in 0..module.decls.len() {
        let mut current = module.clone();
        current.decls.rotate_left(n);
        for symbol in ["Show", "show", "constant", "associated", "Other", "unknown"] {
            compare!(resolve_trait_implementation_query(&current, symbol));
            cases += 1;
        }
        for targets in [
            BTreeSet::new(),
            BTreeSet::from(["Show".into()]),
            BTreeSet::from(["Other".into()]),
            BTreeSet::from(["Show".into(), "Other".into()]),
        ] {
            for query in [
                None,
                Some("show"),
                Some("constant"),
                Some("associated"),
                Some("unknown"),
            ] {
                compare!(find_trait_implementation_spans_for(
                    &current, &targets, query
                ));
                cases += 1;
            }
        }
    }
    for item in &items {
        compare!(impl_item_name_span(item));
        cases += 1;
    }
    let spans = implementation::find_trait_implementation_spans_for(
        &module,
        &BTreeSet::from(["Show".into()]),
        None,
    );
    assert!(spans.len() >= 2);
    assert!(spans
        .windows(2)
        .all(|s| (s[0].start, s[0].end) < (s[1].start, s[1].end)));
    println!("trait query/impl item/span {cases} 構成");
}
#[test]
fn dependency_implementation_resolves_the_imported_path() {
    let artifact = artifact();
    let catalog = [DependencyTraitCatalogEntry {
        alias: "Dep".into(),
        artifact,
    }];
    for (import, expression, expected) in [
        (
            "use package(Dep).dependency.{Show as Display}",
            "Display.show(42)",
            true,
        ),
        (
            "use package(Dep).dependency as Api",
            "Api.Show.show(42)",
            true,
        ),
        ("use package(Dep).other as Api", "Api.Show.show(42)", false),
        (
            "use package(Unknown).dependency as Api",
            "Api.Show.show(42)",
            false,
        ),
        (
            "use package(Dep).dependency as Api",
            "Api.Show.missing()",
            false,
        ),
        ("", "Dep.Show.show(42)", false),
        ("", "Dep::Show::show(42)", false),
    ] {
        let source = format!("{import}\nfn main() -> i64 {{ {expression} }}\n");
        let parsed = ParserDriver::parse(&source);
        let line = source.lines().nth(1).unwrap();
        let character = line.rfind('(').unwrap() - 1;
        let result = implementation::dependency_implementation_at_position(
            &catalog,
            &source,
            &parsed,
            1,
            character as u32,
        );
        let result = result.and_then(|resolution| match resolution {
            implementation::DependencyImplementation::SourceUnavailable(data) => Some(data),
            implementation::DependencyImplementation::NoImplementation => None,
        });
        assert_eq!(result.is_some(), expected, "{source}");
        if let Some(result) = result {
            let owner = &catalog[0].artifact;
            assert_eq!(result["packageIdentity"], owner.package.canonical_id());
            assert_eq!(
                result["traitIdentity"],
                owner.traits[0].identity.canonical_id()
            );
            assert_eq!(
                result["implIdentities"],
                json!([owner.impls[0].impl_identity])
            );
        }
    }
}

fn response(state: &LspServerState, p: Option<Value>, old: bool) -> Value {
    let r = if old {
        original::build_implementation_response(JsonRpcId::Number(91), p, state)
    } else {
        implementation::build_implementation_response(
            JsonRpcId::Number(91),
            p,
            &state.documents,
            &state.dependency_traits,
        )
    };
    serde_json::to_value(r).unwrap()
}
#[test]
fn implementation_response_multi_documents_dependency_error_and_public_route_match_original() {
    let trait_source = "trait Show<T> { fn show(value: T) -> i64; }\n";
    let impl_source = "impl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\n";
    let dependency_source =
        "use package(Dep).dependency as Api\nfn main() -> i64 { Api.Show.show(42) }\n";
    let uri = "file:///workspace/hover.reml";
    let value = artifact();
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), value.to_canonical_json().unwrap()).unwrap();
    let mut cases = 0;
    for (source, dependency) in [(trait_source, false), (dependency_source, true)] {
        let mut state = store(source);
        if dependency {
            state.dependency_traits.push(DependencyTraitCatalogEntry {
                alias: "Dep".into(),
                artifact: value.clone(),
            });
        }
        let documents = [
            ("file:///z.reml", impl_source),
            ("file:///a.reml", impl_source),
            ("file:///broken.reml", "fn broken("),
        ];
        for (uri, text) in documents {
            state.documents.apply_did_open(DidOpenTextDocumentParams {
                text_document: TextDocumentItem {
                    uri: uri.into(),
                    language_id: "reml".into(),
                    version: -9,
                    text: text.into(),
                },
            });
        }
        let query_line = u32::from(dependency);
        let query_text = source.lines().nth(query_line as usize).unwrap();
        let selected = query_text.find("Show").unwrap() + 1;
        let inputs = [
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({"textDocument":{"uri":"missing"},"position":{"line":0,"character":0}})),
            params(0, u32::MAX),
            params(query_line, selected as u32),
            params(query_line, (query_text.find("show").unwrap() + 1) as u32),
        ];
        let mut input = vec![];
        if dependency {
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"initializationOptions":{"reml":{"traitArtifacts":[{"alias":"Dep","path":file.path().to_string_lossy()}]}}}})).unwrap()).unwrap();
        }
        for (u, text) in std::iter::once((uri, source)).chain(documents) {
            write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":u,"languageId":"reml","version":-9,"text":text}}})).unwrap()).unwrap();
        }
        let mut expected = vec![];
        for p in inputs {
            let after = response(&state, p.clone(), false);
            if !dependency {
                let before = response(&state, p.clone(), true);
                assert_eq!(after, before);
            }
            cases += 1;
            if let Some(p) = p {
                let mut e = after;
                e["id"] = json!(expected.len() + 100);
                expected.push(e);
                write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":expected.len()-1+100,"method":"textDocument/implementation","params":p})).unwrap()).unwrap();
            }
        }
        let selected = response(&state, params(query_line, selected as u32), false);
        if dependency {
            assert_eq!(
                selected["error"]["code"],
                JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE
            );
            assert!(selected.get("result").is_none());
        } else {
            assert_eq!(selected["result"].as_array().unwrap().len(), 2);
        }
        write_lsp_frame(
            &mut input,
            &serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"exit"})).unwrap(),
        )
        .unwrap();
        let mut output = vec![];
        let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        for (u, text) in std::iter::once((uri, source)).chain(documents) {
            let d = public.documents().get(u).unwrap();
            assert_eq!(d.text, text);
            assert_eq!(d.version, -9);
        }
        let mut reader = Cursor::new(output);
        let mut actual = vec![];
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            if v["id"].as_u64().is_some_and(|id| id >= 100) {
                actual.push(v);
            }
        }
        assert_eq!(actual, expected);
        assert_eq!(
            serde_json::to_vec(&actual).unwrap(),
            serde_json::to_vec(&expected).unwrap()
        );
        cases += 1;
    }
    println!("implementation多文書/public/error {cases} 構成");
}
