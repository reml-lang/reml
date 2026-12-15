use super::*;
use crate::parser::ast::{Expr, ExprKind, Ident, ModulePath, RelativeHead, UseDecl, UseTree};
mod original {
    use super::*;
    /// Builds a parse result from a parsed module.
    pub(super) fn parse_result_from_module(
        parsed: ParsedModule,
        mut run_config: RunConfig,
        legacy_error: Option<ParseError>,
    ) -> ParseResult<Module> {
        let ParsedModule {
            tokens,
            interpolation_tokens: _,
            mut diagnostics,
            recovered,
            mut ast,
            packrat_stats,
            packrat_snapshot,
            stream_metrics,
            span_trace,
            packrat_cache,
            stream_flow_state,
            trace_events,
            path_syntax,
            compatibility_syntax,
        } = parsed;

        if let (Some(module), Some(environment)) = (
            ast.as_mut(),
            crate::cfg::CfgEnvironment::from_run_config(&run_config),
        ) {
            let (cfg_errors, provenance) =
                crate::cfg::prune_module_with_provenance(module, &environment);
            run_config = run_config.insert_extension(
                "cfg_provenance",
                serde_json::to_value(provenance).expect("CfgProvenance must serialize"),
            );
            for error in cfg_errors {
                diagnostics.push(
                    FrontendDiagnostic::new(error.message)
                        .with_code(error.code)
                        .with_severity(DiagnosticSeverity::Error)
                        .with_domain(DiagnosticDomain::Parser)
                        .with_span(error.span)
                        .with_recoverability(Recoverability::Fatal),
                );
            }
        }

        if let Some(module) = ast.as_ref() {
            collect_use_diagnostics(module, &mut diagnostics);
            collect_rec_lambda_diagnostics(module, &mut diagnostics);
        }

        let farthest_error_offset = diagnostics
            .iter()
            .filter_map(|diag| diag.primary_span().map(|span| span.end))
            .max();

        ParseResult::new(ParseResultInput {
            value: ast,
            span: None,
            diagnostics,
            recovered,
            legacy_error,
            farthest_error_offset,
            packrat_cache,
            tokens,
            packrat_stats,
            packrat_snapshot,
            stream_metrics,
            span_trace,
            stream_flow_state,
            run_config,
            trace_events,
            path_syntax,
            compatibility_syntax,
        })
    }

    /// Builds a reply for the legacy API.
    pub(super) fn build_parser_reply(
        source: &str,
        parsed: &ParsedModule,
        legacy_error: Option<&ParseError>,
    ) -> Reply<Module> {
        if let Some(module) = &parsed.ast {
            let span_end = source.len().min(u32::MAX as usize) as u32;
            let span = Span::new(0, span_end);
            Reply::Ok {
                value: module.clone(),
                span,
                consumed: true,
            }
        } else if let Some(error) = legacy_error {
            Reply::Err {
                error: Box::new(error.clone()),
                consumed: true,
                committed: error.committed,
            }
        } else {
            Reply::Err {
                error: Box::new(ParseError::new(Span::new(0, 0), Vec::new())),
                consumed: false,
                committed: false,
            }
        }
    }
}
fn copy_parsed(value: &ParsedModule) -> ParsedModule {
    ParsedModule {
        tokens: value.tokens.clone(),
        interpolation_tokens: value.interpolation_tokens.clone(),
        diagnostics: value.diagnostics.clone(),
        recovered: value.recovered,
        ast: value.ast.clone(),
        packrat_stats: value.packrat_stats,
        packrat_snapshot: value.packrat_snapshot,
        stream_metrics: value.stream_metrics,
        span_trace: value.span_trace.clone(),
        packrat_cache: value.packrat_cache.clone(),
        stream_flow_state: value.stream_flow_state.clone(),
        trace_events: value.trace_events.clone(),
        path_syntax: value.path_syntax.clone(),
        compatibility_syntax: value.compatibility_syntax.clone(),
    }
}
fn error(committed: bool) -> ParseError {
    let mut error = ParseError::new(Span::new(20, 21), Vec::new());
    error.committed = committed;
    error.context = vec!["context".into()];
    error.notes = vec!["note".into()];
    error.span_trace = vec![Span::new(1, 2)];
    error
}
fn config() -> RunConfig {
    RunConfig::default().insert_extension(
        "cfg",
        serde_json::json!({"values":{"target_os":"linux"},"features":[],"capabilities":[]}),
    )
}
fn check(
    parsed: &ParsedModule,
    config: RunConfig,
    legacy: Option<ParseError>,
) -> ParseResult<Module> {
    let before =
        original::parse_result_from_module(copy_parsed(parsed), config.clone(), legacy.clone());
    let after = parse_result_from_module(
        copy_parsed(parsed),
        config,
        legacy,
        SyntaxRecoveryMode::Collect,
        SyntaxRecoveryLimits::default(),
    );
    assert_eq!(
        format!("{before:?}"),
        format!("{after:?}"),
        "公開結果全field/metadata/診断順を保持"
    );
    assert_eq!(
        before.value.as_ref().map(Module::render),
        after.ast_render()
    );
    after
}
#[test]
fn all_result_fields_keep_raw_parser_metadata_and_farthest_diagnostic_span() {
    let (mut parsed, _) = crate::parser::ParserDriver::parse_with_options(
        "fn value() = 1",
        crate::parser::ParserOptions::default(),
    );
    assert!(parsed.ast.is_some());
    parsed.recovered = true;
    parsed.diagnostics = vec![
        FrontendDiagnostic::new("no span"),
        FrontendDiagnostic::new("later").with_span(Span::new(8, 10)),
        FrontendDiagnostic::new("earlier").with_span(Span::new(2, 3)),
    ];
    for run_config in [RunConfig::default(), config()] {
        let after = check(&parsed, run_config, Some(error(true)));
        assert_eq!(after.farthest_error_offset, Some(10));
        assert!(after.recovered);
        assert!(after.span.is_none());
        assert!(!after.tokens.is_empty());
        assert_eq!(after.legacy_error.unwrap().at, Span::new(20, 21));
    }
}

#[test]
fn cfg_adopts_requested_platform_when_it_differs_from_detected_host() {
    let (parsed, _) = crate::parser::ParserDriver::parse_with_options(
        r#"@cfg(all(target_os: "linux", target_family: "unix", target_arch: "x86_64", target_abi: "gnu"))
fn requested() = 42
@cfg(target_os: "macos")
fn detected() = 40"#,
        crate::parser::ParserOptions::default(),
    );
    let config = RunConfig::default().insert_extension(
        "target",
        serde_json::json!({
            "profile_id":"linux-x86_64",
            "triple":"x86_64-unknown-linux-gnu",
            "requested":{"os":"linux","family":"unix","arch":"x86_64","abi":"gnu"},
            "detected":{"os":"macos","family":"unix","arch":"aarch64","triple":"aarch64-apple-darwin"},
        }),
    );
    let result = parse_result_from_module(
        parsed,
        config,
        None,
        SyntaxRecoveryMode::Collect,
        SyntaxRecoveryLimits::default(),
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let functions = result.value.unwrap().functions;
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].name.name, "requested");
    let values = &result.run_config.extension("cfg_provenance").unwrap()["environment"]["values"];
    assert_eq!(values["target_os"], "linux");
    assert_eq!(values["target_family"], "unix");
    assert_eq!(values["target_arch"], "x86_64");
    assert_eq!(values["target_abi"], "gnu");
    assert_eq!(values["triple"], "x86_64-unknown-linux-gnu");
}

#[test]
fn cfg_provenance_precedes_use_and_rec_diagnostics_without_replacing_metadata() {
    let (mut parsed, _) = crate::parser::ParserDriver::parse_with_options(
        "fn value() = 1",
        crate::parser::ParserOptions::default(),
    );
    let span = Span::new(4, 5);
    let ident = |name: &str| Ident {
        name: name.into(),
        span,
    };
    let module = parsed.ast.as_mut().unwrap();
    module.uses = vec![
        UseDecl {
            is_pub: false,
            tree: UseTree::Path {
                path: ModulePath::Relative {
                    head: RelativeHead::Super(1),
                    segments: vec![ident("same")],
                },
                alias: None,
            },
            span,
        },
        UseDecl {
            is_pub: false,
            tree: UseTree::Item {
                path: ModulePath::Relative {
                    head: RelativeHead::Super(2),
                    segments: vec![ident("M")],
                },
                item: ident("same"),
                alias: None,
            },
            span: Span::new(5, 6),
        },
    ];
    module.functions[0].body = Expr {
        span: Span::new(8, 9),
        kind: ExprKind::Rec {
            expr: Box::new(Expr::int(1, "1".into(), Span::new(8, 9))),
        },
    };
    let after = check(&parsed, config(), None);
    assert!(after.run_config.extension("cfg_provenance").is_some());
    assert_eq!(
        after
            .diagnostics
            .iter()
            .filter_map(|d| d.code.as_deref())
            .collect::<Vec<_>>(),
        vec![
            "language.use.invalid_super",
            "language.use.invalid_super",
            "language.use.name_conflict",
            "parser.rec.invalid_form"
        ]
    );
    assert_eq!(after.farthest_error_offset, Some(9));
    let mut absent = copy_parsed(&parsed);
    absent.ast = None;
    let after = check(&absent, config(), None);
    assert!(after.run_config.extension("cfg_provenance").is_none());
    assert!(after.value.is_none());
}
#[test]
fn legacy_reply_module_priority_errors_and_default_keep_all_fields_and_byte_span() {
    let (seed, _) = crate::parser::ParserDriver::parse_with_options(
        "fn value() = 1",
        crate::parser::ParserOptions::default(),
    );
    for ast_present in [false, true] {
        for committed in [false, true] {
            for has_error in [false, true] {
                for source in ["", "text", "日本語"] {
                    let mut parsed = copy_parsed(&seed);
                    if !ast_present {
                        parsed.ast = None;
                    }
                    let error = has_error.then(|| error(committed));
                    let ast = serde_json::to_value(&parsed.ast).unwrap();
                    let before = original::build_parser_reply(source, &parsed, error.as_ref());
                    let after = build_parser_reply(source, &parsed, error.as_ref());
                    assert_eq!(format!("{before:?}"), format!("{after:?}"));
                    assert_eq!(ast, serde_json::to_value(&parsed.ast).unwrap());
                    match after {
                        Reply::Ok { span, consumed, .. } => {
                            assert!(ast_present);
                            assert_eq!(span, Span::new(0, source.len() as u32));
                            assert!(consumed);
                        }
                        Reply::Err {
                            consumed,
                            committed: actual,
                            ..
                        } => {
                            assert!(!ast_present);
                            assert_eq!(consumed, has_error);
                            assert_eq!(actual, has_error && committed);
                        }
                    }
                }
            }
        }
    }
}
