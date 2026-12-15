//! Compares configuration rejection, projection for every fixity, and native callback ownership against the original implementation.
use super::super::{
    box_string_from_str, dec_ref, inc_ref, reml_box_i64, reml_closure_new, reml_parse_ok,
    reml_parse_parser_release, reml_record_from, reml_record_t,
    reml_source_metadata_register_record, reml_unbox_i64,
};
use super::*;
use crate::parse::{op_builder::OpLevel, run};
use crate::run_config::RunConfig;
use std::sync::atomic::{AtomicUsize, Ordering};
extern "C" fn before_reml_parse_precedence(
    _operand: *mut reml_parse_parser_t,
    _config: *mut c_void,
) -> *mut reml_parse_parser_t {
    let operand = match parser_from_ptr(_operand) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let mut config = ExprBuilderConfig {
        space: None,
        operand_label: None,
        commit_style: ExprCommit::CommitOperators,
    };
    if !_config.is_null() {
        if unsafe { reml_get_type_tag(_config) } != REML_TAG_RECORD {
            return std::ptr::null_mut();
        }
        let field_count = record_field_count(_config);
        if precedence_config_log_enabled() {
            eprintln!(
                "[DEBUG] precedence config: ptr={:?} field_count={}",
                _config, field_count
            );
        }
        let schema = source_metadata(_config, false).unwrap_or_default();
        match (field_count, schema.as_str()) {
            (0, "") => {}
            (1, "operand_label") => {
                let Some(operand_label) = string_from_value(field_ptr(_config, 0)) else {
                    return std::ptr::null_mut();
                };
                if !operand_label.is_empty() {
                    config.operand_label = Some(operand_label);
                }
            }
            (1, "space") => {
                let Some(space) = parser_from_ptr(field_ptr(_config, 0).cast()) else {
                    return std::ptr::null_mut();
                };
                config.space = Some(parser_as_unit(space));
            }
            (2, "operand_label\u{1f}space") => {
                let Some(operand_label) = string_from_value(field_ptr(_config, 0)) else {
                    return std::ptr::null_mut();
                };
                let Some(space) = parser_from_ptr(field_ptr(_config, 1).cast()) else {
                    return std::ptr::null_mut();
                };
                if !operand_label.is_empty() {
                    config.operand_label = Some(operand_label);
                }
                config.space = Some(parser_as_unit(space));
            }
            _ => return std::ptr::null_mut(),
        }
    }
    precedence_builder_into_ptr(PrecedenceBuilder {
        operand,
        levels: Vec::new(),
        config,
    })
}

fn before_legacy_expr_level(level: &crate::parse::op_builder::OpLevel) -> ExprOpLevel<ParseValue> {
    let mut result = ExprOpLevel::default();
    for operator in &level.operators {
        match (level.fixity, operator) {
            (LegacyFixity::Prefix, OperatorSpec::Token(token)) => {
                result.prefix.push(
                    legacy_unit_token(token)
                        .map(|_| Arc::new(|value: ParseValue| value) as UnaryOp<ParseValue>),
                );
            }
            (LegacyFixity::Postfix, OperatorSpec::Token(token)) => {
                result.postfix.push(
                    legacy_unit_token(token)
                        .map(|_| Arc::new(|value: ParseValue| value) as UnaryOp<ParseValue>),
                );
            }
            (LegacyFixity::InfixLeft, OperatorSpec::Token(token)) => {
                result.infixl.push(legacy_unit_token(token).map(|_| {
                    Arc::new(|_: ParseValue, _: ParseValue| unit_value()) as BinaryOp<ParseValue>
                }));
            }
            (LegacyFixity::InfixRight, OperatorSpec::Token(token)) => {
                result.infixr.push(legacy_unit_token(token).map(|_| {
                    Arc::new(|_: ParseValue, _: ParseValue| unit_value()) as BinaryOp<ParseValue>
                }));
            }
            (LegacyFixity::InfixNonassoc, OperatorSpec::Token(token)) => {
                result.infixn.push(legacy_unit_token(token).map(|_| {
                    Arc::new(|_: ParseValue, _: ParseValue| unit_value()) as BinaryOp<ParseValue>
                }));
            }
            (LegacyFixity::Ternary, OperatorSpec::Ternary { head, mid }) => {
                result.ternary.push(TernaryOp {
                    head: legacy_unit_token(head),
                    mid: legacy_unit_token(mid),
                    build: Arc::new(ternary_unit),
                });
            }
            _ => {}
        }
    }
    result
}

fn before_unary_call_from(func_ptr: *mut c_void) -> UnaryOp<ParseValue> {
    let callback = (!func_ptr.is_null()).then(|| OwnedClosurePtr::from_borrowed(func_ptr));
    Arc::new(move |value: ParseValue| unsafe {
        let Some(callback) = callback.as_ref() else {
            return unit_value();
        };
        let mut argv = [value.ptr()];
        let result = reml_call(callback.as_ptr(), 1, argv.as_mut_ptr());
        if result.is_null() {
            unit_value()
        } else {
            ParseValue(result)
        }
    })
}

fn before_binary_call_from(func_ptr: *mut c_void) -> BinaryOp<ParseValue> {
    let callback = (!func_ptr.is_null()).then(|| OwnedClosurePtr::from_borrowed(func_ptr));
    Arc::new(move |lhs: ParseValue, rhs: ParseValue| unsafe {
        let Some(callback) = callback.as_ref() else {
            return unit_value();
        };
        let mut argv = [lhs.ptr(), rhs.ptr()];
        let result = reml_call(callback.as_ptr(), 2, argv.as_mut_ptr());
        if result.is_null() {
            unit_value()
        } else {
            ParseValue(result)
        }
    })
}

fn before_ternary_build_from(
    build_ptr: *mut c_void,
) -> crate::parse::combinator::TernaryBuild<ParseValue> {
    if build_ptr.is_null() {
        Arc::new(ternary_unit) as crate::parse::combinator::TernaryBuild<ParseValue>
    } else {
        let build_ptr = TernaryBuildPtr::new(OwnedClosurePtr::from_borrowed(build_ptr));
        Arc::new(
            move |cond: ParseValue, t_val: ParseValue, f_val: ParseValue| unsafe {
                let cond_ptr = cond.ptr();
                let t_ptr = t_val.ptr();
                let f_ptr = f_val.ptr();
                let mut argv = [cond_ptr, t_ptr, f_ptr];
                let result = reml_call(build_ptr.as_ptr(), 3, argv.as_mut_ptr());
                if std::env::var("REML_TERNARY_DEBUG_TAG").is_ok() {
                    let cond_tag = if cond_ptr.is_null() {
                        0
                    } else {
                        reml_get_type_tag(cond_ptr)
                    };
                    let t_tag = if t_ptr.is_null() {
                        0
                    } else {
                        reml_get_type_tag(t_ptr)
                    };
                    let f_tag = if f_ptr.is_null() {
                        0
                    } else {
                        reml_get_type_tag(f_ptr)
                    };
                    let result_tag = if result.is_null() {
                        0
                    } else {
                        reml_get_type_tag(result)
                    };
                    eprintln!(
                    "[reml_op_level_add_ternary] cond={:?} t={:?} f={:?} result={:?} cond_tag={} t_tag={} f_tag={} result_tag={}",
                    cond_ptr, t_ptr, f_ptr, result, cond_tag, t_tag, f_tag, result_tag
                );
                }
                ParseValue(result)
            },
        )
    }
}

#[test]
fn precedence_config_shape_and_rejection_order_match_legacy() {
    let operand = reml_parse_ok();
    let space = reml_parse_ok();
    let label = box_string_from_str("expression").ptr();
    let wrong = unsafe { reml_box_i64(42) };
    for (schema, mut fields, space_index) in [
        ("", vec![], None),
        ("operand_label", vec![label], None),
        ("space", vec![std::ptr::null_mut()], Some(0)),
        (
            "operand_label\u{1f}space",
            vec![label, std::ptr::null_mut()],
            Some(1),
        ),
        ("operand_label", vec![wrong], None),
        ("space", vec![std::ptr::null_mut()], None),
        ("unknown", vec![label], None),
        ("", vec![label], None),
    ] {
        let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        unsafe {
            reml_source_metadata_register_record(record, schema.as_ptr(), schema.len() as i64);
        }
        // Parser handles are separate from native values, so set the borrowed field after constructing the record and clear it before dropping the record.
        if let Some(index) = space_index {
            unsafe {
                *(*(record.cast::<reml_record_t>())).values.add(index) = space.cast();
            }
        }
        let before = before_reml_parse_precedence(operand, record);
        let current = reml_parse_precedence(operand, record);
        assert_eq!(before.is_null(), current.is_null(), "schema {schema:?}");
        if !before.is_null() {
            let a = unsafe { precedence_builder_arc_from_ptr(before) }.unwrap();
            let b = unsafe { precedence_builder_arc_from_ptr(current) }.unwrap();
            assert_eq!(a.config.operand_label, b.config.operand_label);
            assert_eq!(a.config.space.is_some(), b.config.space.is_some());
            assert_eq!(
                format!("{:?}", a.config.commit_style),
                format!("{:?}", b.config.commit_style)
            );
            assert_eq!(a.levels.len(), b.levels.len());
            drop(a);
            drop(b);
            unsafe {
                reml_parse_precedence_builder_release(before);
                reml_parse_precedence_builder_release(current);
            }
        }
        if let Some(index) = space_index {
            unsafe {
                *(*(record.cast::<reml_record_t>())).values.add(index) = std::ptr::null_mut();
            }
        }
        unsafe {
            dec_ref(record);
        }
    }
    for record in [std::ptr::null_mut(), wrong] {
        let before = before_reml_parse_precedence(operand, record);
        let current = reml_parse_precedence(operand, record);
        assert_eq!(before.is_null(), current.is_null());
        unsafe {
            reml_parse_precedence_builder_release(before);
            reml_parse_precedence_builder_release(current);
        }
    }
    unsafe {
        dec_ref(label);
        dec_ref(wrong);
    }
    reml_parse_parser_release(operand);
    reml_parse_parser_release(space);
}

#[test]
fn all_fixities_match_legacy_token_acceptance_and_default_values() {
    let input = ParseValue(unsafe { reml_box_i64(42) });
    for fixity in [
        LegacyFixity::Prefix,
        LegacyFixity::Postfix,
        LegacyFixity::InfixLeft,
        LegacyFixity::InfixRight,
        LegacyFixity::InfixNonassoc,
        LegacyFixity::Ternary,
    ] {
        let level = OpLevel {
            priority: 10,
            fixity,
            operators: vec![
                OperatorSpec::Token("+".into()),
                OperatorSpec::Ternary {
                    head: "?".into(),
                    mid: ":".into(),
                },
            ],
        };
        let a = before_legacy_expr_level(&level);
        let b = legacy_expr_level(&level);
        assert_eq!(
            [
                a.prefix.len(),
                a.postfix.len(),
                a.infixl.len(),
                a.infixr.len(),
                a.infixn.len(),
                a.ternary.len()
            ],
            [
                b.prefix.len(),
                b.postfix.len(),
                b.infixl.len(),
                b.infixr.len(),
                b.infixn.len(),
                b.ternary.len()
            ]
        );
        for (x, y) in a
            .prefix
            .iter()
            .chain(&a.postfix)
            .zip(b.prefix.iter().chain(&b.postfix))
        {
            let x = run(x, "+", &RunConfig::default()).value.unwrap();
            let y = run(y, "+", &RunConfig::default()).value.unwrap();
            assert_eq!(x(input).ptr(), input.ptr());
            assert_eq!(y(input).ptr(), input.ptr());
        }
        for (x, y) in a
            .infixl
            .iter()
            .chain(&a.infixr)
            .chain(&a.infixn)
            .zip(b.infixl.iter().chain(&b.infixr).chain(&b.infixn))
        {
            let x = run(x, "+", &RunConfig::default()).value.unwrap();
            let y = run(y, "+", &RunConfig::default()).value.unwrap();
            assert_eq!(x(input, input), unit_value());
            assert_eq!(y(input, input), unit_value());
        }
        for (x, y) in a.ternary.iter().zip(&b.ternary) {
            assert!(run(&x.head, "?", &RunConfig::default()).value.is_some());
            assert!(run(&y.head, "?", &RunConfig::default()).value.is_some());
            assert!(run(&x.mid, ":", &RunConfig::default()).value.is_some());
            assert!(run(&y.mid, ":", &RunConfig::default()).value.is_some());
            assert_eq!((x.build)(input, input, input), unit_value());
            assert_eq!((y.build)(input, input, input), unit_value());
        }
    }
    unsafe {
        dec_ref(input.ptr());
    }
}

static CALLS: [AtomicUsize; 3] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];
unsafe extern "C" fn return_first(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert!((1..=3).contains(&argc));
    CALLS[argc as usize - 1].fetch_add(1, Ordering::SeqCst);
    let result = unsafe { *argv };
    unsafe {
        inc_ref(result);
    }
    result
}
#[test]
fn operator_callbacks_match_legacy_ownership_and_call_once() {
    let closure = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            return_first as *const () as *mut c_void,
        )
    };
    let old_unary = before_unary_call_from(closure);
    let new_unary = unary_call_from(closure);
    let old_binary = before_binary_call_from(closure);
    let new_binary = binary_call_from(closure);
    let old_ternary = before_ternary_build_from(closure);
    let new_ternary = ternary_build_from(closure);
    unsafe {
        dec_ref(closure);
    }
    let value = ParseValue(unsafe { reml_box_i64(42) });
    for result in [
        old_unary(value),
        new_unary(value),
        old_binary(value, value),
        new_binary(value, value),
        old_ternary(value, value, value),
        new_ternary(value, value, value),
    ] {
        unsafe {
            assert_eq!(reml_unbox_i64(result.ptr()), 42);
            dec_ref(result.ptr());
        }
    }
    assert_eq!(
        CALLS.each_ref().map(|count| count.load(Ordering::SeqCst)),
        [2, 2, 2]
    );
    assert_eq!(unary_call_from(std::ptr::null_mut())(value), unit_value());
    assert_eq!(
        binary_call_from(std::ptr::null_mut())(value, value),
        unit_value()
    );
    assert_eq!(
        ternary_build_from(std::ptr::null_mut())(value, value, value),
        unit_value()
    );
    drop(old_unary);
    drop(new_unary);
    drop(old_binary);
    drop(new_binary);
    drop(old_ternary);
    drop(new_ternary);
    unsafe {
        dec_ref(value.ptr());
    }
}

#[test]
fn precedence_construction_matches_legacy_count_and_records_timings() {
    use std::{hint::black_box, time::Instant};
    let operand = reml_parse_ok();
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut sums = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            for _ in 0..5000 {
                let p = if index == 0 {
                    before_reml_parse_precedence(operand, std::ptr::null_mut())
                } else {
                    reml_parse_precedence(operand, std::ptr::null_mut())
                };
                assert!(!p.is_null());
                sums[index] += black_box(1);
                unsafe {
                    reml_parse_precedence_builder_release(p);
                }
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(sums, [5000, 5000]);
        println!(
            "CMR_OPERATOR_BUILDER_PERF round={round} before_ns={} current_ns={}",
            times[0], times[1]
        );
    }
    reml_parse_parser_release(operand);
}

extern "C" fn before_reml_parse_chainl1(
    _term: *mut reml_parse_parser_t,
    _op: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let term = match parser_from_ptr(_term) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let op = match parser_from_ptr(_op) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let op_parser = op.map(|operator| binary_call_from(operator.ptr()));
    parser_into_ptr(term.chainl1(op_parser))
}

extern "C" fn before_reml_parse_chainr1(
    _term: *mut reml_parse_parser_t,
    _op: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let term = match parser_from_ptr(_term) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let op = match parser_from_ptr(_op) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let op_parser = op.map(|operator| binary_call_from(operator.ptr()));
    parser_into_ptr(term.chainr1(op_parser))
}
#[test]
fn chain_parsers_match_legacy_validation_order_and_single_term_results() {
    let null = std::ptr::null_mut();
    let unreadable = std::ptr::dangling_mut::<reml_parse_parser_t>();
    let term = super::super::reml_parse_char('あ' as u32);
    for (before, current) in [
        (
            before_reml_parse_chainl1
                as extern "C" fn(
                    *mut reml_parse_parser_t,
                    *mut reml_parse_parser_t,
                ) -> *mut reml_parse_parser_t,
            reml_parse_chainl1
                as extern "C" fn(
                    *mut reml_parse_parser_t,
                    *mut reml_parse_parser_t,
                ) -> *mut reml_parse_parser_t,
        ),
        (before_reml_parse_chainr1, reml_parse_chainr1),
    ] {
        assert!(before(null, unreadable).is_null());
        assert!(current(null, unreadable).is_null());
        assert!(before(term, null).is_null());
        assert!(current(term, null).is_null());
        let old = before(term, term);
        let new = current(term, term);
        // Compare single-term input without reading an operator and cases that reject the term. Check offsets, diagnostics, and the EOF policy.
        for input in ["", "あ", "x", "あx"] {
            for eof in [false, true] {
                let cfg = RunConfig {
                    require_eof: eof,
                    ..RunConfig::default()
                };
                let a = run(&parser_from_ptr(old).unwrap(), input, &cfg);
                let b = run(&parser_from_ptr(new).unwrap(), input, &cfg);
                assert_eq!(format!("{a:?}"), format!("{b:?}"));
                for result in [a, b] {
                    if let Some(value) = result.value {
                        if value.ptr() != unit_value().ptr() {
                            unsafe { dec_ref(value.ptr()) };
                        }
                    }
                }
            }
        }
        super::super::reml_parse_parser_release(old);
        super::super::reml_parse_parser_release(new);
    }
    super::super::reml_parse_parser_release(term);
}
