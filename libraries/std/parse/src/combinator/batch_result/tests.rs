//! Compares batch results, early exit, drops, and public I/O with the original two runners and two field accessors.
use super::super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
fn string_parser() -> Parser<String> {
    Parser::with_id(ParserId::from_raw(0x5c00_0003), |state| {
        let input = state.input().clone();
        let rest = input.advance(2);
        state.set_input(rest.clone());
        if let Some(builder) = state.cst_builder.as_mut() {
            builder.push_token(CstToken {
                kind: TextString::from("識別"),
                text: TextString::from("β"),
                span: input.span_to(&rest),
            });
        }
        Reply::Ok {
            value: String::from("β"),
            span: input.span_to(&rest),
            consumed: true,
            committed: true,
            rest,
        }
    })
}
#[test]
fn four_public_runners_match_expected_cst_and_profile_outputs() {
    for flags in 0..8 {
        let cfg = RunConfig {
            require_eof: flags & 1 != 0,
            legacy_result: flags & 2 != 0,
            profile: flags & 4 != 0,
            ..RunConfig::default()
        };
        for entry in 0..4 {
            let parser = string_parser();
            let (result, cst) = match entry {
                0 => (run(&parser, "βx", &cfg), None),
                1 => (run_shared(&parser, Arc::from("βx"), &cfg), None),
                2 => {
                    let r = run_with_cst(&parser, "βx", &cfg);
                    let cst = r.value.as_ref().map(|v| v.cst.clone());
                    (
                        ParseResult {
                            value: r.value.map(|v| v.ast),
                            span: r.span,
                            diagnostics: r.diagnostics,
                            recovered: r.recovered,
                            legacy_error: r.legacy_error,
                            profile: r.profile,
                        },
                        cst,
                    )
                }
                _ => {
                    let r = run_with_cst_shared(&parser, Arc::from("βx"), &cfg);
                    let cst = r.value.as_ref().map(|v| v.cst.clone());
                    (
                        ParseResult {
                            value: r.value.map(|v| v.ast),
                            span: r.span,
                            diagnostics: r.diagnostics,
                            recovered: r.recovered,
                            legacy_error: r.legacy_error,
                            profile: r.profile,
                        },
                        cst,
                    )
                }
            };
            if cfg.require_eof {
                assert!(result.value.is_none());
                assert!(result.span.is_none());
                assert_eq!(result.diagnostics.len(), 1);
                assert_eq!(result.diagnostics[0].message, "未消費の入力が残っています");
                assert_eq!(result.diagnostics[0].position.byte, 2);
                assert_eq!(result.legacy_error.is_some(), cfg.legacy_result);
                assert!(cst.is_none());
            } else {
                assert_eq!(result.value.as_deref(), Some("β"));
                assert_eq!(result.span.unwrap().end.byte, 2);
                assert!(result.diagnostics.is_empty());
                assert!(result.legacy_error.is_none());
                if entry >= 2 {
                    let cst = cst.unwrap();
                    assert_eq!(cst.children.len(), 1);
                    assert_eq!(cst.span.end.byte, 2);
                }
            }
            assert!(!result.recovered);
            assert_eq!(result.profile.is_some(), cfg.profile);
            let mut budget_cfg = cfg.clone();
            budget_cfg.extensions.insert(
                "limits".into(),
                json!({"max_ast_nodes":0}).as_object().unwrap().clone(),
            );
            let error = if entry < 2 {
                if entry == 0 {
                    run(&parser, "βx", &budget_cfg)
                } else {
                    run_shared(&parser, Arc::from("βx"), &budget_cfg)
                }
            } else {
                let r = if entry == 2 {
                    run_with_cst(&parser, "βx", &budget_cfg)
                } else {
                    run_with_cst_shared(&parser, Arc::from("βx"), &budget_cfg)
                };
                ParseResult {
                    value: r.value.map(|v| v.ast),
                    span: r.span,
                    diagnostics: r.diagnostics,
                    recovered: r.recovered,
                    legacy_error: r.legacy_error,
                    profile: r.profile,
                }
            };
            assert!(error.value.is_none());
            assert!(error.profile.is_none());
            assert!(!error.recovered);
            assert_eq!(error.diagnostics.len(), 1);
            assert_eq!(error.diagnostics[0].code, Some("parser.budget.ast_nodes"));
            assert_eq!(error.legacy_error.is_some(), cfg.legacy_result);
        }
    }
    for cst in [false, true] {
        for enabled in [false, true] {
            let mut cfg = RunConfig {
                profile: true,
                ..RunConfig::default()
            };
            cfg.extensions.insert(
                "parse".into(),
                json!({"cst":cst}).as_object().unwrap().clone(),
            );
            let mut state = ParseState::new("βx", cfg);
            state.observer.as_mut().unwrap().enabled = enabled;
            state
                .memo
                .insert((ParserId::from_raw(9), 0), Box::new(1_u32));
            let node = state.take_cst();
            assert_eq!(node.is_some(), cst);
            assert!(state.cst_builder.is_none());
            assert!(state.take_cst().is_none());
            let profile = state.take_profile();
            assert_eq!(profile.is_some(), enabled);
            if let Some((profile, path)) = profile {
                assert_eq!(profile.memo_entries, 1);
                assert!(path.is_none());
            }
            assert!(state.observer.is_none());
            assert!(state.take_profile().is_none());
        }
    }
}
