//! Tests completion and hover for canonical names and rejection of retired names.
use super::*;

#[test]
fn canonical_type_completion_and_hover_never_generate_alias_spelling() {
    let items = build_canonical_type_completion_items("i");
    let labels = items
        .iter()
        .filter_map(|item| item.get("label").and_then(Value::as_str))
        .collect::<Vec<_>>();
    assert!(labels.contains(&"i8"));
    assert!(labels.contains(&"i64"));
    assert!(!labels.contains(&"Int8"));
    assert!(!labels.contains(&"I8"));

    let canonical =
        build_canonical_profile_hover("fn f(x: string) = x", 0, 9).expect("canonical type hover");
    assert!(canonical["contents"]["value"]
        .as_str()
        .expect("hover markdown")
        .contains("Canonical `string`"));
    let all_items = build_canonical_type_completion_items("");
    let labels = all_items
        .iter()
        .filter_map(|item| item["label"].as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"string"));
    assert!(labels.contains(&"bool"));
    assert!(labels.contains(&"char"));
    assert!(labels.contains(&"bytes"));
    assert!(!labels.contains(&"Str"));
    for old in ["String", "Text", "I64"] {
        assert!(!labels.contains(&old), "廃止補完: {old}");
        let source = format!("fn f(x: {old}) = x");
        assert!(
            build_canonical_profile_hover(&source, 0, 9).is_none(),
            "廃止hover: {old}"
        );
    }
}

#[test]
fn retired_type_spellings_are_rejected_without_compatibility_quick_fix() {
    let document = OpenDocument {
        uri: "file:///workspace/canonical.reml".into(),
        language_id: Some("reml".into()),
        version: 7,
        text: "module workspace.canonical\nfn identity(value: String) = value\n".into(),
        last_saved_version: None,
        syntax_limits: Default::default(),
    };
    for old in ["String", "Text", "I64"] {
        let mut retired = document.clone();
        retired.text = retired.text.replacen("String", old, 1);
        let module = super::super::parse_lsp_module(&retired.text).expect("識別子構文は有効");
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert!(!report.is_success(), "廃止型の受理: {old}");
        let violation = report
            .violations
            .iter()
            .find(|v| v.code == "type.unresolved_ident")
            .unwrap_or_else(|| panic!("{old}: {:?}", report.violations));
        assert!(violation
            .notes
            .iter()
            .any(|note| note.message.contains(old)));
        let diagnostic = serde_json::to_value(violation).expect("型診断JSON");
        assert!(build_canonical_compatibility_code_actions(&retired, &diagnostic).is_empty());
        assert!(collect_parser_diagnostics_json(&retired)
            .iter()
            .all(|diagnostic| diagnostic["code"] != "language.canonical.compatibility_spelling"));
    }
    for source in [
        "module workspace.canonical\nfn identity(value: string) = value\n",
        "module workspace.canonical\ntype String = i64\nfn identity(value: String) -> i64 = value\n",
        "module workspace.canonical\ntype Text = i64\nfn identity(value: Text) -> i64 = value\n",
    ] {
        let module = super::super::parse_lsp_module(source).expect("正準型または利用者宣言型");
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert!(report.is_success(), "{:?}", report.violations);
        assert!(report.violations.is_empty());
    }
}

#[test]
fn attribute_completion_and_hover_are_registry_driven() {
    assert_eq!(
        attribute_completion_prefix("@cal", 0, 4).as_deref(),
        Some("cal")
    );
    let items = build_attribute_completion_items("cal");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["label"], "@callconv");
    assert_eq!(items[0]["data"]["canonicalAttribute"], "callconv");
    let public_items = build_attribute_completion_items("");
    assert!(!public_items.iter().any(|item| {
        matches!(
            item["label"].as_str(),
            Some("@no_audit" | "@reentrant" | "@calling_convention")
        )
    }));

    let canonical_hover = build_attribute_hover("@callconv(\"c\")", 0, 5).expect("正準属性hover");
    let markdown = canonical_hover["contents"]["value"]
        .as_str()
        .expect("attribute hover markdown");
    assert!(markdown.contains("**`@callconv`**"));
    assert!(!markdown.contains("`@calling_convention`"));
    assert!(build_attribute_hover("@calling_convention(\"c\")", 0, 5).is_none());
    for (attribute, rejected) in [("callconv", false), ("calling_convention", true)] {
        let document = OpenDocument {
            uri: "file:///workspace/attributes.reml".into(),
            language_id: Some("reml".into()),
            version: 1,
            text: format!("extern \"C\" {{ @{attribute}(\"c\") fn foreign() -> i64; }}\n"),
            last_saved_version: None,
            syntax_limits: Default::default(),
        };
        let diagnostics = collect_parser_diagnostics_json(&document);
        if rejected {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d["code"] == "language.attribute.unknown"),
                "{diagnostics:?}"
            );
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        }
    }

    let dsl_hover =
        build_attribute_hover("@dsl_export(name: \"Demo\")", 0, 5).expect("dsl_export hover");
    let dsl_markdown = dsl_hover["contents"]["value"]
        .as_str()
        .expect("dsl_export hover markdown");
    assert!(dsl_markdown.contains("name: non_empty_string (optional)"));
    assert!(dsl_markdown.contains("requires_capabilities: string_list"));
    assert!(!dsl_markdown.contains("aliases=capabilities"));
    assert!(!dsl_markdown.contains("arguments: `custom`"));
    for (argument, rejected) in [("requires_capabilities", false), ("capabilities", true)] {
        let document = OpenDocument {
            uri: "file:///workspace/dsl.reml".into(),
            language_id: Some("reml".into()),
            version: 1,
            text: format!("@dsl_export(name: \"Demo\", {argument}: [\"fs\"])\nfn main() = 1\n"),
            last_saved_version: None,
            syntax_limits: Default::default(),
        };
        let diagnostics = collect_parser_diagnostics_json(&document);
        if rejected {
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d["code"] == "language.attribute.invalid_arguments"),
                "{diagnostics:?}"
            );
        } else {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        }
    }

    let ownership_hover =
        build_attribute_hover("@ownership(parameter: \"value\", mode: \"borrowed\")", 0, 5)
            .expect("ownership hover");
    let ownership_markdown = ownership_hover["contents"]["value"]
        .as_str()
        .expect("ownership markdown");
    assert!(ownership_markdown.contains("parameter: non_empty_string"));
    assert!(ownership_markdown.contains("result: bool"));
    assert!(ownership_markdown.contains("nullable: bool"));

    let unsupported = build_attribute_hover("@no_audit\nfn main() = 0", 0, 4)
        .expect("unsupported attribute remains documented");
    assert!(unsupported["contents"]["value"]
        .as_str()
        .expect("unsupported hover markdown")
        .contains("stability: `unsupported`"));
}

#[test]
fn stdio_server_returns_completion_items_from_diagnostics() {
    let did_open = br#"{
            "jsonrpc":"2.0",
            "method":"textDocument/didOpen",
            "params":{
                "textDocument":{
                    "uri":"file:///workspace/completion.reml",
                    "languageId":"reml",
                    "version":1,
                    "text":"fn broken( ="
                }
            }
        }"#;
    let completion = br#"{
            "jsonrpc":"2.0",
            "id":11,
            "method":"textDocument/completion",
            "params":{
                "textDocument":{"uri":"file:///workspace/completion.reml"},
                "position":{"line":0,"character":0}
            }
        }"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit","params":{}}"#;
    let mut input = Vec::new();
    write_lsp_frame(&mut input, did_open).expect("didOpen frame should be writable");
    write_lsp_frame(&mut input, completion).expect("completion frame should be writable");
    write_lsp_frame(&mut input, exit).expect("exit frame should be writable");

    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    let state = run_stdio_server(&mut reader, &mut output).expect("server loop should succeed");

    let mut out_reader = Cursor::new(output);
    let _publish = read_lsp_frame(&mut out_reader)
        .expect("publishDiagnostics should be readable")
        .expect("publishDiagnostics should exist");
    let completion_response = read_lsp_frame(&mut out_reader)
        .expect("completion response should be readable")
        .expect("completion response should exist");
    let payload: Value =
        serde_json::from_slice(&completion_response).expect("completion response must be json");
    assert_eq!(payload.get("id"), Some(&json!(11)));
    let items = payload
        .get("result")
        .and_then(Value::as_array)
        .expect("completion result must be array");
    assert!(
        !items.is_empty(),
        "completion must return at least one item"
    );
    assert_eq!(state.session(), LspSessionState::Exited);
}

#[test]
fn std_math_completion_items_match_shared_contract() {
    let items = build_std_math_completion_items("std.math.");
    let actual = items
        .iter()
        .filter_map(|item| item.get("label").and_then(Value::as_str))
        .map(str::to_string)
        .collect::<std::collections::BTreeSet<_>>();
    let contract = stdlib::v3::math_values_catalog_contract();
    let generated = contract
        .frontend
        .iter()
        .filter(|entry| entry.binding == stdlib::FrontendBinding::Generated)
        .map(|entry| &entry.surface_key)
        .collect::<std::collections::BTreeSet<_>>();
    let expected = contract
        .surfaces
        .into_iter()
        .filter(|entry| generated.contains(&entry.key))
        .map(|entry| entry.canonical_path)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), 36);
}

#[test]
fn std_math_completion_requires_qualified_prefix() {
    assert!(build_std_math_completion_items("math.").is_empty());
    assert!(build_std_math_completion_items("std.text.").is_empty());
}

#[test]
fn std_parse_completion_and_hover_expose_generated_availability() {
    let items = build_std_parse_completion_items("std.parse.");
    assert_eq!(items.len(), 209);
    let run = items
        .iter()
        .find(|item| item["label"] == "std.parse.run")
        .expect("std.parse.run completion");
    assert_eq!(run["data"]["engines"].as_array().map(Vec::len), Some(4));
    let signature = stdlib::v3::parse_value_signature("std.parse.run").unwrap();
    let generated: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../libraries/std/parse/api/declarations.json"
    ))
    .unwrap();
    assert_eq!(
        generated["value:std.parse.run"]["signature"],
        serde_json::to_value(signature).unwrap()
    );
    let reference = include_str!("../../../../../libraries/std/parse/reference.md");
    let declaration = reference
        .lines()
        .find(|line| line.starts_with("fn run<"))
        .unwrap();
    assert_eq!(
        run["detail"].as_str().unwrap().lines().next(),
        Some(declaration)
    );
    assert!(build_std_parse_completion_items("parse.").is_empty());

    let source = "fn main() = std.parse.run(parser, input, config)";
    let column = source.find("std.parse.run").expect("operation") as u32 + 4;
    let hover = build_std_parse_availability_hover(source, 0, column)
        .expect("std.parse availability hover");
    let markdown = hover["contents"]["value"].as_str().expect("hover markdown");
    assert!(markdown.contains("native_aot"));
    assert!(markdown.contains("llvm_jit"));
    assert!(markdown.contains("`wasm`: **supported**"));

    let unsupported_source = "fn main() = std.parse.run_bytes(parser, input, config)";
    let unsupported_column = unsupported_source
        .find("std.parse.run_bytes")
        .expect("unsupported wasm operation") as u32
        + 4;
    let unsupported_hover =
        build_std_parse_availability_hover(unsupported_source, 0, unsupported_column)
            .expect("unsupported wasm availability hover");
    let unsupported_markdown = unsupported_hover["contents"]["value"]
        .as_str()
        .expect("unsupported hover markdown");
    assert!(unsupported_markdown.contains("`wasm`: **unsupported**"));
    assert!(unsupported_markdown.contains("target.wasm.partial_provider_coverage"));
}

#[test]
fn execution_graph_completion_and_hover_use_the_current_schema() {
    let items = build_execution_graph_completion_items("std.concurrency.plan.");
    let labels = items
        .iter()
        .filter_map(|item| item["label"].as_str())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"std.concurrency.plan.flow"));
    assert!(labels.contains(&"std.concurrency.plan.run"));

    let source = "fn graph() = std.concurrency.plan.flow(source)";
    let column = source.find("plan.flow").unwrap() as u32 + 6;
    let hover = build_execution_graph_api_hover(source, 0, column).expect("plan hover");
    let markdown = hover["contents"]["value"].as_str().unwrap();
    assert!(markdown.contains("reml.execution-graph/1"));
    assert!(markdown.contains("reml.execution-graph-abi/1"));
}

#[test]
fn function_pointer_hover_marks_only_converted_names() {
    use super::super::{hover::build_hover_response, project::ProjectContext};
    use crate::lsp::session::DocumentStore;

    let root = json!({ "rootUri": "file:///workspace" });
    let main = "file:///workspace/src/main.reml";
    let source = concat!(
        "module Workspace.Main\n",
        "use package.Workspace.Tools.{twice as double}\n",
        "use package.Workspace.Tools as Tools\n",
        "use std.interop.c.function.FnPtr\n",
        "extern \"C\" fn apply(f: FnPtr<(i64,), i64>) -> i64;\n",
        "fn next(value: i64) -> i64 = value + 1\n",
        "fn named() -> i64 = unsafe apply(next)\n",
        "fn aliased() -> i64 = unsafe apply(double)\n",
        "fn qualified() -> i64 = unsafe apply(Tools.twice)\n",
        "fn stored() -> Option<FnPtr<(i64,), i64>> = Some(next)\n",
        "fn called() -> i64 = next(1)\n",
        "fn plain() = next\n",
    );
    let mut documents = DocumentStore::new();
    for (uri, text) in [
        (main, source),
        (
            "file:///workspace/lib/tools.reml",
            "module Workspace.Tools\npub fn twice(value: i64) -> i64 = value * 2\n",
        ),
    ] {
        documents.apply_did_open(
            serde_json::from_value(json!({
                "textDocument": { "uri": uri, "languageId": "reml", "version": 1, "text": text }
            }))
            .unwrap(),
        );
    }
    let project = ProjectContext::initialize(Some(&root), &[]).unwrap();
    let hover = |line: usize, name: &str| {
        let text = source.lines().nth(line).unwrap();
        let character = text.rfind(name).unwrap();
        build_hover_response(
            JsonRpcId::Number(1),
            Some(json!({
                "textDocument": { "uri": main },
                "position": { "line": line, "character": character }
            })),
            &documents,
            &project,
        )
        .result
        .unwrap()
    };
    for (line, name, origin) in [
        (6, "next", None),
        (7, "double", Some("Workspace.Tools.twice")),
        (8, "twice", None),
        (9, "next", None),
    ] {
        let hover = hover(line, name);
        let value = hover["contents"]["value"].as_str().unwrap_or_default();
        assert!(
            value.contains(&format!("`{name}` を C の関数ポインタに変換"))
                && value.contains("`FnPtr<(int,), int>`")
                && value.contains("プロセスを終了"),
            "{line}: {hover:?}"
        );
        assert!(
            origin.is_none_or(|origin| value.contains(origin)),
            "{line}: {hover:?}"
        );
        let end = hover["range"]["end"]["character"].as_u64().unwrap()
            - hover["range"]["start"]["character"].as_u64().unwrap();
        assert_eq!(end as usize, name.len(), "{line}");
    }
    for (line, name) in [(10, "next"), (11, "next"), (5, "next")] {
        let hover = hover(line, name);
        assert!(
            !hover.to_string().contains("関数ポインタ"),
            "{line}: {hover:?}"
        );
    }
}
