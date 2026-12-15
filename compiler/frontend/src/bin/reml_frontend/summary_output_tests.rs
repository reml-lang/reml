//! Pins summary fields, clones, actual arguments, binding replacement order, and embedding argument overrides and modes.
use super::{
    build_cli_summary, collect_cli_dsl_embeddings, extract_embedded_mode, CliSummaryInput,
};
use crate::cli_state::CliArgs;
use crate::diagnostic_pipeline::FilterStats;
use reml_frontend::{
    output::cli::CliSummary,
    parser::{
        ast::{
            DeclKind, ExprKind, Ident, Module, ModuleBody, ModuleDecl, ModulePath, RelativeHead,
        },
        ParserDriver,
    },
};
use serde_json::{json, Value};
use std::path::Path;
fn module(source: &str) -> Module {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    parsed.value.unwrap()
}
fn summary(
    args: &CliArgs,
    runconfig: &Value,
    parse: &Value,
    stream: &Value,
    filters: &FilterStats,
) -> CliSummary {
    build_cli_summary(CliSummaryInput {
        program_name: &args.program_name,
        raw_args: &args.raw_args,
        input_path: Path::new("logical.reml"),
        module: None,
        started_at: "2026-01-01T00:00:00Z",
        finished_at: "2026-01-01T00:00:01Z",
        runconfig_top_level: runconfig,
        parse_result: parse,
        stream_meta: stream,
        diagnostic_count: 7,
        filter_stats: filters,
    })
}
#[test]
fn summary_keeps_raw_command_filter_counts_and_detached_values() {
    let args = crate::parse_args_from_cli(
        "prog name".into(),
        vec!["--output".into(), "json".into(), "日本 空間.reml".into()],
    )
    .unwrap();
    let mut runconfig = json!({"a":7});
    let parse = json!({"errors":2});
    let stream = json!({"flow":{"await":4}});
    let filters = FilterStats {
        suppressed_by_filter: 2,
        audit_dropped: 3,
        audit_anonymized: 1,
    };
    let summary = summary(&args, &runconfig, &parse, &stream, &filters);
    assert_eq!(summary.inputs, ["logical.reml"]);
    assert!(summary.artifact.is_none());
    assert!(summary.dsl_embeddings.is_empty());
    assert_eq!(summary.started_at, "2026-01-01T00:00:00Z");
    assert_eq!(summary.finished_at, "2026-01-01T00:00:01Z");
    assert_eq!(
        summary.stats["cli_command"],
        "prog name --output json 日本 空間.reml"
    );
    assert_eq!(summary.stats["diagnostic_count"], 7);
    assert_eq!(
        summary.stats["filtering"],
        json!({"suppressed":2,"audit_policy_dropped":3,"audit_policy_anonymized":1})
    );
    assert_eq!(summary.stats["parse_result"], parse);
    assert_eq!(summary.stats["stream_meta"], stream);
    assert_eq!(summary.stats["dsl_exports"], json!([]));
    runconfig["a"] = json!(99);
    assert_eq!(summary.stats["run_config"], json!({"a":7}));
}
#[test]
fn nested_binding_replacement_keeps_initial_order_and_ignores_function_bodies() {
    let mut module = module("let one = embedded_dsl(dsl_id = \"old\")\nlet two = embedded_dsl(dsl_id = \"two\")\nfn ignored() { embedded_dsl(dsl_id = \"function-body\") }");
    let nested = self::module("module Inner\nlet one = embedded_dsl(dsl_id = \"replacement\", lsp = Some(server))\nlet three = embedded_dsl(dsl_id = \"three\")");
    // Use a hand-built AST to pin nested module search boundaries independently of parsing.
    let mut wrapper = module.decls[0].clone();
    wrapper.kind = DeclKind::Module(ModuleDecl {
        path: nested.header.unwrap().path,
        span: wrapper.span,
        body: ModuleBody {
            effects: nested.effects,
            functions: nested.functions,
            active_patterns: nested.active_patterns,
            decls: nested.decls,
            exprs: nested.exprs,
        },
    });
    module.decls.push(wrapper);
    let embeddings = collect_cli_dsl_embeddings(Some(&module));
    assert_eq!(
        embeddings
            .iter()
            .map(|e| e.dsl_id.as_str())
            .collect::<Vec<_>>(),
        ["replacement", "two", "three"]
    );
    assert!(embeddings[0].has_lsp);
    assert_eq!(embeddings[0].root_id, "replacement");
    assert_eq!(embeddings[0].path, ["replacement"]);
    assert_eq!(embeddings[0].depth, 0);
    assert!(embeddings[0].edges.is_empty());
    assert!(embeddings[0].parent_id.is_none());
    assert!(embeddings[0].span.is_some());
    assert!(collect_cli_dsl_embeddings(None).is_empty());
}
#[test]
fn repeated_arguments_replace_values_and_invalid_last_id_rejects_record() {
    let module=module("let valid = embedded_dsl(dsl_id = \"first\", dsl_id = \"last\", mode = EmbeddedMode::Safe, mode = 1, lsp = Some(server), lsp = None)\nlet invalid = embedded_dsl(dsl_id = \"first\", dsl_id = 7)\nlet missing = embedded_dsl(mode = Plain)\nlet other = other(dsl_id = \"ignored\")");
    let embeddings = collect_cli_dsl_embeddings(Some(&module));
    assert_eq!(embeddings.len(), 1);
    assert_eq!(embeddings[0].dsl_id, "last");
    assert!(embeddings[0].mode.is_none());
    assert!(!embeddings[0].has_lsp);
}
#[test]
fn mode_forms_keep_field_static_chain_identifier_and_rejection_rules() {
    for (expression, expected) in [
        ("EmbeddedMode.Inline", Some("Inline")),
        ("EmbeddedMode::ParallelSafe", Some("ParallelSafe")),
        ("Plain", Some("Plain")),
        ("Other.Field", None),
        ("1", None),
        ("self.EmbeddedMode::Safe", None),
    ] {
        let module = module(&format!(
            "let one = embedded_dsl(dsl_id = \"x\", mode = {expression})"
        ));
        let embeddings = collect_cli_dsl_embeddings(Some(&module));
        assert_eq!(embeddings.len(), 1);
        assert_eq!(embeddings[0].mode.as_deref(), expected, "{expression}");
    }
    let parsed = module("let mode = Plain");
    let DeclKind::Let { value, .. } = &parsed.decls[0].kind else {
        panic!("let")
    };
    let mut expression = value.clone();
    let names = ["EmbeddedMode", "Nested", "Safe"].map(|name| Ident {
        name: name.into(),
        span: value.span,
    });
    expression.kind = ExprKind::ModulePath(ModulePath::Root {
        segments: names.to_vec(),
    });
    assert_eq!(extract_embedded_mode(&expression).as_deref(), Some("Safe"));
    expression.kind = ExprKind::ModulePath(ModulePath::Relative {
        head: RelativeHead::Self_,
        segments: names.to_vec(),
    });
    assert_eq!(extract_embedded_mode(&expression).as_deref(), Some("Safe"));
    expression.kind = ExprKind::ModulePath(ModulePath::Relative {
        head: RelativeHead::PlainIdent(names[0].clone()),
        segments: names[1..].to_vec(),
    });
    assert_eq!(extract_embedded_mode(&expression).as_deref(), Some("Safe"));
}
