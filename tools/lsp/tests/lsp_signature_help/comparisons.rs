//! Compares the ten reference signature help routines with the production handler and public standard I/O.
use super::*;
use reml_syntax::parser::ast::{DeclKind, Ident, ImplItem};
#[path = "current.rs"]
mod current;
#[path = "original.rs"]
mod original;
const SOURCE: &str = "fn add(left: I32, right: I32) -> I32 = left\nfn main() = add(1, 2)\n";

#[test]
fn primitive_signature_display_uses_the_resolved_canonical_name() {
    for (declaration, expected) in [("", "i32"), ("type alias i32 = u8\n", "Int32")] {
        let source = format!(
            "{declaration}fn echo(value: Int32) -> Int32 = value\nfn entry() -> Int32 = echo(42)\n"
        );
        let uri = "file:///workspace/primitive_signature.reml";
        let line = (source.lines().count() - 1) as u32;
        let entry = source.lines().last().unwrap();
        let character = (entry.find("echo(").unwrap() + "echo(".len()) as u32;
        let requests = [
            json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
                "textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}
            }}),
            json!({"jsonrpc":"2.0","id":58,"method":"textDocument/signatureHelp","params":{
                "textDocument":{"uri":uri},"position":{"line":line,"character":character}
            }}),
        ];
        let mut input = Vec::new();
        for request in requests {
            write_lsp_frame(&mut input, &serde_json::to_vec(&request).unwrap()).unwrap();
        }
        let mut output = Vec::new();
        run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        let mut output = Cursor::new(output);
        read_lsp_frame(&mut output).unwrap().unwrap();
        let frame = read_lsp_frame(&mut output).unwrap().unwrap();
        let response: Value = serde_json::from_slice(&frame).unwrap();
        assert_eq!(
            response["result"]["signatures"][0]["label"],
            format!("fn echo(value: {expected}) -> {expected}")
        );
        assert_eq!(
            response["result"]["signatures"][0]["parameters"][0]["label"],
            format!("value: {expected}")
        );
    }
}

#[test]
fn caller_utf16_unbalanced_delimiters_and_depth_match_original() {
    let texts = [
        "",
        "add(",
        "add(1, nested(2, 3), [4,5], {6,7}",
        "x) add (1,2",
        "// add(\n\"nested(\"",
        "// 日本😀\r\nadd(1, 2)\r\n",
        "日本add(1,2)",
        "x(a,[b,{c}],d)",
    ];
    let mut cases = 0;
    for text in texts {
        for line in 0..=text.lines().count() as u32 + 1 {
            for column in [0, 1, 2, 3, 4, 7, 12, 30, u32::MAX] {
                for _ in 0..5 {
                    let (a, x) = measured(|| {
                        original::find_call_context_at_position(text, line, column)
                            .map(|c| (c.callee, c.active_parameter))
                    });
                    let (b, y) = measured(|| {
                        current::find_call_context_at_position(text, line, column)
                            .map(|c| (c.callee, c.active_parameter))
                    });
                    assert_eq!(b, a);
                    assert_eq!(x, y);
                }
                cases += 1;
            }
        }
    }
    for depth in [0, 1, 32, 512, 4096] {
        let text = format!("add({}1,2", "(".repeat(depth));
        let column = text.encode_utf16().count() as u32;
        let (a, x) = measured(|| {
            original::find_call_context_at_position(&text, 0, column)
                .map(|c| (c.callee, c.active_parameter))
        });
        let (b, y) = measured(|| {
            current::find_call_context_at_position(&text, 0, column)
                .map(|c| (c.callee, c.active_parameter))
        });
        assert_eq!(b, a);
        assert_eq!(x, y);
    }
    for text in [
        "",
        "1,2",
        "(1,2),3",
        "[1,2],3",
        "{1,2},3",
        "),1,2",
        "'a,b',c",
        "// a,b",
        "日本😀,x",
    ] {
        assert_eq!(
            current::active_parameter_index(text),
            original::active_parameter_index(text)
        );
    }
    for text in ["add(", "a.add (", "日本add(", "123_ (", "("] {
        let open = text.rfind('(').unwrap();
        let (a, x) = measured(|| original::extract_callee_before_open_paren(text, open));
        let (b, y) = measured(|| current::extract_callee_before_open_paren(text, open));
        assert_eq!(b, a);
        assert_eq!(x, y);
    }
    assert_eq!(current::active_parameter_index("1, nested(2,3), [4,5]"), 2);
    assert_eq!(current::active_parameter_index("),1,2"), 0);
    println!(
        "call位置 {cases}構成各5回/深さ4096/ASCII・コメント・文字列内も旧走査のまま、値alloc一致"
    );
}
#[test]
fn prepared_ast_signatures_labels_order_allocations_and_impl_recursion_match_original() {
    let sources=[SOURCE,"extern \"C\" {fn add(left:I32,right:I32)->I32;}\n","trait Add<T> { fn add(left:T,right:T)->T; }\n","trait Add<T> { fn add(left:T,right:T)->T; }\nimpl Add<I32> for I32 { fn add(left:I32,right:I32)->I32 = left }\n"];
    let mut families = std::collections::BTreeSet::new();
    let mut cases = 0;
    for source in sources {
        let module = ParserDriver::parse(source).value.expect("実AST");
        for d in &module.decls {
            match &d.kind {
                DeclKind::Extern { .. } => {
                    families.insert("extern");
                }
                DeclKind::Trait(_) => {
                    families.insert("trait");
                }
                DeclKind::Impl(_) => {
                    families.insert("impl");
                }
                _ => {}
            }
        }
        for callee in ["add", "main", "missing", "", "Add.add", "日本"] {
            for _ in 0..5 {
                let (a, x) = measured(|| original::build_signature_help_items(&module, callee));
                let (b, y) = measured(|| current::build_signature_help_items(&module, callee));
                assert_eq!(b, a);
                assert_eq!(x, y);
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
            }
            cases += 1;
        }
        if let Some(decl) = module
            .decls
            .iter()
            .find(|d| matches!(d.kind, DeclKind::Impl(_)))
        {
            for depth in [0, 1, 8, 32] {
                let mut nested = decl.clone();
                for _ in 0..depth {
                    let mut parent = decl.clone();
                    if let DeclKind::Impl(i) = &mut parent.kind {
                        i.items.push(ImplItem::Decl(nested));
                    }
                    nested = parent;
                }
                for _ in 0..5 {
                    let (a, x) = measured(|| {
                        let mut v = vec![];
                        original::collect_signature_help_items_from_decl(&nested, "add", &mut v);
                        v
                    });
                    let (b, y) = measured(|| {
                        let mut v = vec![];
                        current::collect_signature_help_items_from_decl(&nested, "add", &mut v);
                        v
                    });
                    assert_eq!(b, a);
                    assert_eq!(x, y);
                }
                cases += 1;
            }
        }
    }
    assert_eq!(families.len(), 3);
    let module = ParserDriver::parse(SOURCE).value.unwrap();
    let original_function = module
        .functions
        .iter()
        .find(|f| f.name.name == "add")
        .unwrap();
    for generic in [false, true] {
        for ret in [false, true] {
            for defaults in [false, true] {
                for asynchronous in [false, true] {
                    for unsafe_flag in [false, true] {
                        let mut f = original_function.clone();
                        if generic {
                            f.generics = vec![
                                Ident {
                                    name: "T".into(),
                                    span: Span::new(0, 0),
                                },
                                Ident {
                                    name: "U".into(),
                                    span: Span::new(0, 0),
                                },
                            ];
                        } else {
                            f.generics.clear();
                        }
                        if !ret {
                            f.ret_type = None;
                        }
                        if defaults {
                            for p in &mut f.params {
                                p.default = Some(f.body.clone());
                            }
                        }
                        f.is_async = asynchronous;
                        f.is_unsafe = unsafe_flag;
                        for _ in 0..5 {
                            let (a, x) =
                                measured(|| original::signature_help_item_from_function(&f));
                            let (b, y) =
                                measured(|| current::signature_help_item_from_function(&f));
                            assert_eq!(b, a);
                            assert_eq!(x, y);
                            for p in &f.params {
                                let (a, x) = measured(|| original::param_label(p));
                                let (b, y) = measured(|| current::param_label(p));
                                assert_eq!(b, a);
                                assert_eq!(x, y);
                            }
                        }
                        let (a, x) = measured(|| {
                            original::function_signature_label(
                                &f.name.name,
                                &f.generics,
                                &f.params,
                                f.ret_type.as_ref(),
                                f.is_async,
                                f.is_unsafe,
                            )
                        });
                        let (b, y) = measured(|| {
                            current::function_signature_label(
                                &f.name.name,
                                &f.generics,
                                &f.params,
                                f.ret_type.as_ref(),
                                f.is_async,
                                f.is_unsafe,
                            )
                        });
                        assert_eq!(b, a);
                        assert_eq!(x, y);
                        cases += 1;
                    }
                }
            }
        }
    }
    for d in &module.decls {
        if let DeclKind::Fn { signature } = &d.kind {
            let (a, x) = measured(|| original::signature_help_item_from_signature(signature));
            let (b, y) = measured(|| current::signature_help_item_from_signature(signature));
            assert_eq!(b, a);
            assert_eq!(x, y);
        }
    }
    println!("実AST3family/関数label/default/async/unsafe/generic/ret/impl再帰32・{cases}構成、値bytesalloc一致");
}
fn parameters(source: &str) -> Vec<Option<Value>> {
    let mut p = vec![
        None,
        Some(Value::Null),
        Some(json!({})),
        Some(json!({"textDocument":{"uri":7},"position":{"line":0,"character":0}})),
        Some(
            json!({"textDocument":{"uri":"file:///missing.reml"},"position":{"line":1,"character":19}}),
        ),
    ];
    for line in 0..=source.lines().count() as u32 + 1 {
        for character in [0, 1, 7, 12, 19, 22, u32::MAX] {
            p.push(Some(json!({"textDocument":{"uri":"file:///workspace/hover.reml"},"position":{"line":line,"character":character}})));
        }
    }
    p
}
#[test]
fn public_signature_help_positive_refusals_utf16_and_documents_match_original() {
    let mut cases = 0;
    let mut positive = 0;
    for source in [
        SOURCE,
        "// 日本😀\r\nfn add(left:I32,right:I32)->I32 = left\r\nfn main() = add(1, 2)\r\n",
        "fn broken( =\n",
    ] {
        let state = state(source);
        let params = parameters(source);
        let mut input = vec![];
        write_lsp_frame(&mut input,&serde_json::to_vec(&json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///workspace/hover.reml","languageId":"reml","version":7,"text":source}}})).unwrap()).unwrap();
        for (i, p) in params.iter().enumerate() {
            let mut request =
                json!({"jsonrpc":"2.0","id":i as i64,"method":"textDocument/signatureHelp"});
            if let Some(p) = p {
                request["params"] = p.clone();
            }
            write_lsp_frame(&mut input, &serde_json::to_vec(&request).unwrap()).unwrap();
        }
        write_lsp_frame(&mut input, br#"{"jsonrpc":"2.0","method":"exit"}"#).unwrap();
        let mut output = vec![];
        let public = run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
        assert_eq!(public.documents(), &state.documents);
        let mut reader = Cursor::new(output);
        let mut found = 0;
        while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
            let actual: Value = serde_json::from_slice(&bytes).unwrap();
            if let Some(i) = actual["id"].as_u64() {
                let p = params[i as usize].clone().filter(|v| !v.is_null());
                let expected = original::build_signature_help_response(
                    JsonRpcId::Number(i as i64),
                    p.clone(),
                    &state,
                );
                let current = current::build_signature_help_response(
                    JsonRpcId::Number(i as i64),
                    p,
                    &state.documents,
                );
                assert_eq!(current, expected);
                assert_eq!(actual, serde_json::to_value(expected).unwrap());
                positive += usize::from(!actual["result"].is_null());
                found += 1;
            }
        }
        assert_eq!(found, params.len());
        cases += found;
    }
    assert!(positive > 0);
    let state = state(SOURCE);
    let p = Some(
        json!({"textDocument":{"uri":"file:///workspace/hover.reml"},"position":{"line":1,"character":19}}),
    );
    let v = serde_json::to_value(current::build_signature_help_response(
        JsonRpcId::Number(7),
        p,
        &state.documents,
    ))
    .unwrap();
    assert_eq!(v["result"]["activeParameter"], 1);
    assert_eq!(v["result"]["activeSignature"], 0);
    assert!(v["result"]["signatures"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["label"]
            .as_str()
            .unwrap()
            .contains("fn add(left: I32, right: I32) -> I32")));
    println!("公開signatureHelp {cases}応答、positive {positive}・UTF16/範囲拒否/版・文書保持");
}
