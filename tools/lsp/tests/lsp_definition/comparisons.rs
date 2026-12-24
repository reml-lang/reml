//! Compares definition lookup branches, ordering, and responses with the reference implementation and public standard I/O.
use super::*;
use reml_syntax::parser::ast::*;
#[path = "original.rs"]
mod original;
macro_rules! compare {
    ($name:ident($($arg:expr),*)) => {{
        let (before,a)=measured(||original::$name($($arg),*));
        let (after,b)=measured(||symbol_lookup::$name($($arg),*));
        assert_eq!(after,before,stringify!($name));assert_eq!(a,b,stringify!($name));
        assert_eq!(serde_json::to_vec(&after).unwrap(),serde_json::to_vec(&before).unwrap());
    }};
}
fn ident(name: &str, offset: u32) -> Ident {
    Ident {
        name: name.into(),
        span: Span::new(offset, offset + 1),
    }
}
fn signature(name: &str, offset: u32) -> FunctionSignature {
    FunctionSignature {
        name: ident(name, offset),
        qualified_name: Some(QualifiedName {
            segments: vec![ident("Owner", 0), ident(name, offset)],
            span: Span::new(0, offset + 1),
        }),
        generics: vec![],
        params: vec![],
        varargs: false,
        ret_type: None,
        where_clause: vec![],
        effect: None,
        is_async: false,
        is_unsafe: false,
        is_prop: false,
        span: Span::new(offset, offset + 1),
    }
}
fn annotation() -> TypeAnnot {
    TypeAnnot {
        kind: TypeKind::Ident {
            name: ident("Int64", 0),
        },
        annotation_kind: None,
        span: Span::new(0, 0),
    }
}
fn declaration(kind: DeclKind) -> Decl {
    Decl {
        attrs: vec![],
        visibility: Visibility::Private,
        kind,
        span: Span::new(0, 100),
    }
}
fn module() -> Module {
    Module {
        inserted_delimiters: Vec::new(),
        cfg_exclusions: Vec::new(),
        header: None,
        uses: vec![],
        effects: vec![],
        functions: vec![],
        active_patterns: vec![],
        decls: vec![],
        exprs: vec![],
    }
}
#[test]
fn declaration_kinds_variants_items_and_precedence_match_original() {
    let pattern = |kind| Pattern {
        kind,
        span: Span::new(1, 2),
    };
    let value = || Expr::int(1, "1".into(), Span::new(0, 0));
    let mut decls = vec![
        declaration(DeclKind::Let {
            comptime: false,
            pattern: pattern(PatternKind::Var(ident("same", 1))),
            value: value(),
            type_annotation: None,
        }),
        declaration(DeclKind::Var {
            pattern: pattern(PatternKind::Var(ident("same", 2))),
            value: value(),
            type_annotation: None,
        }),
        declaration(DeclKind::Let {
            comptime: false,
            pattern: pattern(PatternKind::Wildcard),
            value: value(),
            type_annotation: None,
        }),
        declaration(DeclKind::Const {
            comptime: false,
            name: ident("same", 3),
            value: value(),
            type_annotation: annotation(),
        }),
        declaration(DeclKind::Fn {
            signature: signature("same", 4),
        }),
        declaration(DeclKind::Struct(StructDecl {
            name: ident("same", 5),
            generics: vec![],
            fields: vec![],
            span: Span::new(5, 6),
        })),
        declaration(DeclKind::Enum(EnumDecl {
            name: ident("same", 6),
            generics: vec![],
            variants: vec![
                EnumVariant {
                    name: ident("variant", 7),
                    payload: None,
                    span: Span::new(7, 8),
                },
                EnumVariant {
                    name: ident("variant", 8),
                    payload: None,
                    span: Span::new(8, 9),
                },
            ],
            span: Span::new(6, 9),
        })),
        declaration(DeclKind::Trait(TraitDecl {
            name: ident("same", 9),
            generics: vec![],
            where_clause: vec![],
            items: vec![
                TraitItem {
                    attrs: vec![],
                    kind: TraitItemKind::Function {
                        signature: Box::new(signature("method", 10)),
                        default_body: None,
                    },
                    span: Span::new(10, 11),
                },
                TraitItem {
                    attrs: vec![],
                    kind: TraitItemKind::AssociatedConst {
                        comptime: false,
                        name: ident("constant", 11),
                        type_annotation: annotation(),
                        default: None,
                    },
                    span: Span::new(11, 12),
                },
                TraitItem {
                    attrs: vec![],
                    kind: TraitItemKind::AssociatedType {
                        name: ident("associated", 12),
                        bounds: vec![],
                        default: None,
                    },
                    span: Span::new(12, 13),
                },
            ],
            span: Span::new(9, 13),
        })),
        declaration(DeclKind::Extern {
            abi: "C".into(),
            functions: vec![],
            span: Span::new(0, 0),
        }),
    ];
    for body in [
        None,
        Some(TypeDeclBody::Alias { ty: annotation() }),
        Some(TypeDeclBody::Newtype { ty: annotation() }),
        Some(TypeDeclBody::Sum {
            variants: vec![
                TypeDeclVariant {
                    name: ident("variant", 20),
                    payload: None,
                    span: Span::new(20, 21),
                },
                TypeDeclVariant {
                    name: ident("variant", 21),
                    payload: None,
                    span: Span::new(21, 22),
                },
            ],
        }),
    ] {
        decls.push(declaration(DeclKind::Type {
            decl: TypeDecl {
                name: ident("same", 19),
                generics: vec![],
                body,
                span: Span::new(19, 22),
                body_span: None,
            },
        }));
    }
    let parsed = ParserDriver::parse("fn same() = 1\n").value.unwrap();
    assert_eq!(parsed.functions.len(), 1);
    let qualified = signature("same", 4).binding_key();
    let mut cases = 0;
    for rotation in 0..decls.len() {
        for function_count in 0..=2 {
            let mut m = module();
            m.decls = decls.clone();
            m.decls.rotate_left(rotation);
            for offset in 0..function_count {
                let mut f = parsed.functions[0].clone();
                f.name.span = Span::new(50 + offset, 51 + offset);
                m.functions.push(f);
            }
            for query in [
                "same",
                "variant",
                "method",
                "constant",
                "associated",
                "unknown",
                qualified.as_str(),
            ] {
                compare!(find_definition_span(&m, query));
                cases += 1;
            }
            if function_count > 0 {
                assert_eq!(
                    symbol_lookup::find_definition_span(&m, "same"),
                    Some(Span::new(50, 51))
                );
            } else {
                let first = original::find_definition_span(&m, "same").unwrap();
                assert!(first.start < 50);
            }
            for decl in &m.decls {
                if let DeclKind::Trait(t) = &decl.kind {
                    for item in &t.items {
                        compare!(trait_item_name_span(item));
                        cases += 1;
                    }
                }
            }
        }
    }
    println!("全宣言分岐/重複順/trait項目 {cases} 構成");
}
#[test]
fn identifier_ranges_utf16_bytes_and_allocations_match_original() {
    let mut cases = 0;
    for source in [
        "",
        "a",
        "a b",
        "a::b",
        "_1 b2",
        "a\n",
        "。😀 name_12\r\n、",
        "a😀b",
        "😀",
        "\n\n",
        "foo()",
    ] {
        for offset in (0..=source.len() + 1).chain([usize::MAX]) {
            // 末尾の空行では、旧実装と違って前の行の単語を選ばない。
            if offset >= source.len() && source.ends_with('\n') {
                assert_eq!(
                    symbol_lookup::selected_identifier_range(source, offset),
                    None
                );
                continue;
            }
            assert_eq!(
                symbol_lookup::selected_identifier_range(source, offset),
                original::identifier_byte_range_at(
                    source,
                    offset.min(source.len().saturating_sub(1)),
                ),
            );
            cases += 1;
        }
        for line in [0, 1, 2, 3, u32::MAX] {
            for column in (0..=source.encode_utf16().count() as u32 + 2).chain([u32::MAX]) {
                if source.ends_with('\n')
                    && lsp_position_to_byte_offset(source, line, column) == Some(source.len())
                {
                    let current =
                        symbol_lookup::extract_identifier_at_position(source, line, column);
                    assert_eq!(current, None);
                    continue;
                }
                compare!(extract_identifier_at_position(source, line, column));
                cases += 1;
            }
        }
    }
    println!("識別子byte/UTF16 {cases} 構成");
}
fn response(state: &LspServerState, p: Option<Value>, old: bool) -> Value {
    let r = if old {
        original::build_definition_response(JsonRpcId::Number(81), p, state)
    } else {
        definition::build_definition_response(JsonRpcId::Number(81), p, &state.documents)
    };
    serde_json::to_value(r).unwrap()
}
#[test]
fn definition_location_response_and_public_route_match_original() {
    let uri = "file:///workspace/hover.reml";
    let mut cases = 0;
    for source in [
        "",
        "fn foo() = 1\nfn bar() = foo()",
        "let item = 1\nfn f() = item",
        "var item = 1\nfn f() = item",
        "const item: i64 = 1\nfn f() = item",
        "type Expr = Number | Symbol\nfn f() = Number",
        "struct Point { x: i64 }\nfn f() = Point",
        "trait Show<T> { fn show(value: T) -> i64; }\n",
        "日本😀\r\nfn foo() = 1",
        "fn broken(",
    ] {
        let state = state(source);
        let lines = source.split('\n').collect::<Vec<_>>();
        let mut inputs = vec![
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({"textDocument":{"uri":"missing"},"position":{"line":0,"character":0}})),
            params(0, u32::MAX),
            params(u32::MAX, 0),
        ];
        for (line, text) in lines.iter().enumerate() {
            for column in [0, text.encode_utf16().count() as u32] {
                inputs.push(params(line as u32, column));
            }
        }
        let mut input = Vec::new();
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":-8,"text":source}}})).unwrap()).unwrap();
        let mut expected = Vec::new();
        for p in inputs {
            let before = response(&state, p.clone(), true);
            let after = response(&state, p.clone(), false);
            assert_eq!(after, before);
            assert_eq!(
                serde_json::to_vec(&after).unwrap(),
                serde_json::to_vec(&before).unwrap()
            );
            cases += 1;
            if let Some(p) = p {
                let mut e = before;
                e["id"] = json!(expected.len() + 100);
                expected.push(e);
                write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","id":expected.len()-1+100,"method":"textDocument/definition","params":p})).unwrap()).unwrap();
            }
        }
        for query in ["foo", "item", "Number", "Point", "show", "unknown"] {
            let (before, a) = measured(|| original::find_definition_location(&state, uri, query));
            let (after, b) =
                measured(|| definition::find_definition_location(&state.documents, uri, query));
            assert_eq!(after, before);
            assert_eq!(a, b);
            cases += 1;
        }
        assert_eq!(
            definition::find_definition_location(&state.documents, "missing", "foo"),
            None
        );
        write_lsp_frame(
            &mut input,
            &serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"exit"})).unwrap(),
        )
        .unwrap();
        let mut output = Vec::new();
        let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let doc = public.documents().get(uri).unwrap();
        assert_eq!(doc.version, -8);
        assert_eq!(doc.text, source);
        let mut reader = Cursor::new(output);
        let mut actual = Vec::new();
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let v: Value = serde_json::from_slice(&bytes).unwrap();
            if v.get("id").is_some() {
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
    println!("定義Location/応答/public {cases} 構成");
}
