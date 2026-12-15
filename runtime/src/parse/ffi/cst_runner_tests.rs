//! Compares CST runs and source scans with the original, including native AST and CST ownership.
use super::super::{
    field_ptr, inc_ref, parse_error_ref_from_ptr, parser_into_ptr, parser_into_ptr_with_plan,
    primitive_runtime_plan, record_field_count, reml_get_type_tag, reml_parse_parser_release,
    reml_parse_result_release, source_metadata, unit_value,
};
use super::*;
use crate::parse::combinator::{ParseError, Parser, Reply};
use reml_parse_plan::PlanNode;
extern "C" fn before_reml_parse_run_with_cst(
    _parser: *mut reml_parse_parser_t,
    _input: *const reml_string_t,
    _config: *const reml_parse_run_config_t,
) -> reml_parse_result_t {
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => {
            return reml_parse_result_t {
                value: std::ptr::null_mut(),
                diagnostics: std::ptr::null_mut(),
            }
        }
    };
    let input = string_from_ptr(_input);
    let config = if _config.is_null() {
        default_run_config()
    } else {
        unsafe { &*(_config as *const RunConfig) }
    };
    if runtime_plan_from_ptr(_parser).is_some() {
        let mut result = run_registered_plan(_parser, &input, config)
            .expect("registered plan checked immediately before execution");
        if !result.value.is_null() {
            let ast = canonical_parse_value_ptr(ParseValue(result.value));
            let cst_field = crate::store_cst_node_handle(before_lossless_cst_from_source(&input));
            result.value = unsafe { before_make_cst_output_record(ast, cst_field) };
        }
        return result;
    }
    if let Some(failure) = input_budget_failure(&input, config) {
        return failure;
    }
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[before_reml_parse_run_with_cst] before combinator");
    }
    let config = super::super::runtime_plan_execution::legacy_execution_config(config);
    let result = combinator::run_with_cst(&parser, &input, &config);
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!(
            "[before_reml_parse_run_with_cst] after combinator value={} diagnostics={}",
            result.value.is_some(),
            result.diagnostics.len()
        );
    }
    let diagnostics = result
        .diagnostics
        .first()
        .cloned()
        .map(parse_error_into_ptr)
        .unwrap_or(std::ptr::null_mut()) as *mut c_void;
    let value = match result.value {
        Some(value) => unsafe {
            if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
                eprintln!(
                    "[before_reml_parse_run_with_cst] ast ptr={:?} building record",
                    value.ast.ptr()
                );
            }
            let ast = canonical_parse_value_ptr(value.ast);
            let cst_field = crate::store_cst_node_handle(value.cst);
            before_make_cst_output_record(ast, cst_field)
        },
        None => std::ptr::null_mut(),
    };
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!(
            "[before_reml_parse_run_with_cst] returning value={:?}",
            value
        );
    }
    reml_parse_result_t { value, diagnostics }
}

unsafe fn before_make_cst_output_record(ast: *mut c_void, cst: *mut c_void) -> *mut c_void {
    let mut fields = [ast, cst];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"ast\x1fcst";
    unsafe {
        reml_source_metadata_register_record(record, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(ast);
        dec_ref(cst);
    }
    record
}

fn before_lossless_cst_from_source(source: &str) -> crate::parse::CstNode {
    let root_start = InputPosition {
        byte: 0,
        line: 1,
        column: 1,
    };
    let mut position = root_start;
    let mut children = Vec::new();
    for segment in source.split_inclusive('\n') {
        let start = position;
        for scalar in segment.chars() {
            position.byte += scalar.len_utf8();
            if scalar == '\n' {
                position.line += 1;
                position.column = 1;
            } else {
                position.column += 1;
            }
        }
        let span = Span::new(start, position);
        let token = crate::parse::CstToken {
            kind: crate::text::String::from("source"),
            text: crate::text::String::from_slice(segment),
            span: span.clone(),
        };
        if segment.ends_with('\n') {
            children.push(crate::parse::CstChild::Node(Box::new(
                crate::parse::CstNode {
                    kind: crate::text::String::from("line"),
                    children: vec![crate::parse::CstChild::Token(token)],
                    trivia_leading: Vec::new(),
                    trivia_trailing: Vec::new(),
                    span,
                },
            )));
        } else {
            children.push(crate::parse::CstChild::Token(token));
        }
    }
    let span = Span::new(root_start, position);
    crate::parse::CstNode {
        kind: crate::text::String::from("root"),
        children,
        trivia_leading: Vec::new(),
        trivia_trailing: Vec::new(),
        span,
    }
}

fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn parser(
    face: usize,
) -> (
    *mut reml_parse_parser_t,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = calls.clone();
    let p = Parser::new(move |state| {
        seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let start = state.input().clone();
        if face == 2 {
            return Reply::Err {
                error: ParseError::new("CST拒否", start.position()),
                consumed: false,
                committed: true,
            };
        }
        if face == 3 {
            state.push_diagnostic(ParseError::new("CST観測診断", start.position()));
        }
        let width = if face == 1 {
            start.remaining().chars().next().map_or(0, char::len_utf8)
        } else if face == 4 {
            start.remaining().len()
        } else {
            0
        };
        let rest = start.advance(width);
        state.set_input(rest.clone());
        Reply::Ok {
            value: unit_value(),
            span: start.span_to(&rest),
            consumed: width != 0,
            committed: false,
            rest,
        }
    });
    let p = if face == 5 {
        parser_into_ptr_with_plan(p, primitive_runtime_plan(PlanNode::Eof))
    } else if face == 6 {
        parser_into_ptr_with_plan(
            p,
            primitive_runtime_plan(PlanNode::Literal { text: "あ".into() }),
        )
    } else {
        parser_into_ptr(p)
    };
    (p, calls)
}
fn config(mode: usize) -> RunConfig {
    let mut c = RunConfig {
        packrat: mode & 1 != 0,
        require_eof: mode & 2 != 0,
        ..RunConfig::default()
    };
    if mode & 4 != 0 {
        c.extensions.insert("limits".into(),serde_json::json!({"max_input_bytes":2,"max_depth":0,"max_memo_entries":0,"max_ast_nodes":0,"max_backtracks":0}).as_object().unwrap().clone());
    }
    c
}
fn observe(result: reml_parse_result_t) -> String {
    let value = if result.value.is_null() {
        "null".into()
    } else {
        assert_eq!(record_field_count(result.value), 2);
        assert_eq!(
            source_metadata(result.value, false).as_deref(),
            Some("ast\u{1f}cst")
        );
        let ast = field_ptr(result.value, 0);
        let ast = if ast.is_null() {
            "null".to_owned()
        } else {
            format!(
                "{}:{:?}",
                unsafe { reml_get_type_tag(ast) },
                super::super::string_from_value(ast)
            )
        };
        let cst =
            unsafe { crate::text_carrier_abi::runtime_cst_node_clone(field_ptr(result.value, 1)) }
                .unwrap();
        format!("{ast}|{cst:?}")
    };
    let shown = format!(
        "{value}|{:?}",
        parse_error_ref_from_ptr(result.diagnostics.cast())
    );
    assert!(reml_parse_result_release(result));
    shown
}
#[test]
fn cst_runs_match_legacy_plans_budgets_diagnostics_ast_and_tree() {
    for face in 0..7 {
        let (p, calls) = parser(face);
        for mode in 0..8 {
            let cfg = config(mode);
            let original = format!("{cfg:?}");
            let ptr = (&cfg as *const RunConfig).cast();
            for text in ["", "あ", "あx", "x", "😀", "a\r\nあ\n ", "\0", "e\u{301}"] {
                let arg = string_arg(text);
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                let old = observe(before_reml_parse_run_with_cst(p, &arg, ptr));
                let before_calls = calls.load(std::sync::atomic::Ordering::Relaxed);
                calls.store(0, std::sync::atomic::Ordering::Relaxed);
                assert_eq!(
                    old,
                    observe(reml_parse_run_with_cst(p, &arg, ptr)),
                    "face={face},mode={mode},text={text:?}"
                );
                assert_eq!(
                    before_calls,
                    calls.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
            assert_eq!(original, format!("{cfg:?}"));
        }
        assert_eq!(
            observe(before_reml_parse_run_with_cst(
                p,
                std::ptr::null(),
                std::ptr::null()
            )),
            observe(reml_parse_run_with_cst(
                p,
                std::ptr::null(),
                std::ptr::null()
            ))
        );
        reml_parse_parser_release(p);
    }
    let arg = string_arg("x");
    assert_eq!(
        observe(before_reml_parse_run_with_cst(
            std::ptr::null_mut(),
            &arg,
            std::ptr::null()
        )),
        observe(reml_parse_run_with_cst(
            std::ptr::null_mut(),
            &arg,
            std::ptr::null()
        ))
    );
}
#[test]
fn lossless_scan_matches_empty_input_line_boundaries_utf8_and_rendering() {
    for text in [
        "",
        " ",
        "\n",
        "\r",
        "\r\n",
        "あ😀",
        "あ\r\n😀\n ",
        "e\u{301}\0\n\u{10ffff}",
        "\u{2028}x",
    ] {
        let old = before_lossless_cst_from_source(text);
        let new = lossless_cst_from_source(text);
        if text == "\r" {
            assert_eq!(
                new.span.end,
                InputPosition {
                    byte: 1,
                    line: 2,
                    column: 1
                }
            );
        } else {
            assert_eq!(old, new);
        }
        assert_eq!(
            crate::text::render(crate::text::CstPrinter::new().doc(&new), 80),
            text
        );
        assert_eq!(new.span.end.byte, text.len());
        assert_eq!(new.children.len(), text.split_inclusive('\n').count());
    }
    let tree = lossless_cst_from_source("あ\r\n😀");
    assert_eq!(
        tree.span.end,
        InputPosition {
            byte: 9,
            line: 2,
            column: 2
        }
    );
    assert!(matches!(&tree.children[0], CstChild::Node(_)));
    assert!(matches!(&tree.children[1], CstChild::Token(_)));
}
#[test]
fn long_cst_and_owned_children_outlive_input_parser_and_parent_on_a_small_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let source = "あ\n".repeat(16384);
            let old = before_lossless_cst_from_source(&source);
            let new = lossless_cst_from_source(&source);
            assert_eq!(old, new);
            assert_eq!(new.span.end.byte, 65536);
            assert_eq!(new.children.len(), 16384);
            for run in [before_reml_parse_run_with_cst, reml_parse_run_with_cst] {
                let input = "あ\n".repeat(16384);
                let arg = string_arg(&input);
                let (p, _) = parser(4);
                let result = run(p, &arg, std::ptr::null());
                drop(input);
                reml_parse_parser_release(p);
                assert!(result.diagnostics.is_null());
                let cst = field_ptr(result.value, 1);
                unsafe { inc_ref(cst) };
                assert!(reml_parse_result_release(result));
                let copied =
                    unsafe { crate::text_carrier_abi::runtime_cst_node_clone(cst) }.unwrap();
                unsafe { dec_ref(cst) };
                assert_eq!(copied.span.end.byte, 65536);
            }
            // Compare the independent foreign owner and transfer of the owned AST directly.
            for build in [before_make_cst_output_record, make_cst_output_record] {
                let ast = unsafe { super::super::reml_box_i64(7) };
                let cst = crate::store_cst_node_handle(lossless_cst_from_source(&source));
                let record = unsafe { build(ast, cst) };
                assert_eq!(
                    unsafe { super::super::reml_unbox_i64(field_ptr(record, 0)) },
                    7
                );
                assert!(unsafe {
                    crate::text_carrier_abi::runtime_cst_node_clone(field_ptr(record, 1))
                }
                .is_some());
                unsafe { dec_ref(record) };
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
#[test]
fn cst_timing_comparison_preserves_native_results_and_lossless_trees() {
    use std::{hint::black_box, time::Instant};
    for face in [0, 2, 6] {
        let (p, _) = parser(face);
        let arg = string_arg(if face == 6 { "あ" } else { "" });
        for round in 0..5 {
            let mut elapsed = [0u128; 2];
            let mut success = [0usize; 2];
            for i in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let result = if i == 0 {
                        before_reml_parse_run_with_cst(black_box(p), &arg, std::ptr::null())
                    } else {
                        reml_parse_run_with_cst(black_box(p), &arg, std::ptr::null())
                    };
                    success[i] += usize::from(!result.value.is_null());
                    assert!(reml_parse_result_release(result));
                }
                elapsed[i] = start.elapsed().as_nanos();
            }
            assert_eq!(success[0], success[1]);
            println!(
                "CMR_CST_PERF face={face} round={round} before_ns={} current_ns={} success={}",
                elapsed[0], elapsed[1], success[0]
            );
        }
        reml_parse_parser_release(p);
    }
}
