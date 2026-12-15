//! Existing callback parser outputs, rejection cases, and ownership.
use super::*;

fn run_prefix(
    parser: *mut super::super::reml_parse_parser_t,
    input: &str,
) -> super::super::reml_parse_result_t {
    super::super::partial_runner::run_partial_success(parser, &string_arg(input), std::ptr::null())
}

pub(super) fn p50_parse_test_only_001_and_then_retains_callback_and_invokes_it_once() {
    let first = reml_std_parse_string_v1(&string_arg("a"));
    let callback = unsafe {
        super::super::reml_closure_new(
            std::ptr::null_mut(),
            p50_bind_callback as *mut std::ffi::c_void,
        )
    };
    P50_BIND_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let parser = super::super::reml_parse_and_then(first, callback);
    assert!(!parser.is_null());

    // The constructed parser retains both borrowed inputs, so the caller can release its owners first.
    reml_parse_parser_release(first);
    unsafe { dec_ref(callback) };

    let success = run(
        &parser_from_ptr(parser).expect("and_then parser"),
        "ab",
        &RunConfig::default(),
    );
    assert_eq!(P50_BIND_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(
        success
            .value
            .and_then(|value| string_from_value(value.ptr())),
        Some("b".into())
    );

    let failure = run(
        &parser_from_ptr(parser).expect("and_then parser remains alive"),
        "x",
        &RunConfig::default(),
    );
    assert!(failure.value.is_none());
    assert_eq!(P50_BIND_CALLS.load(std::sync::atomic::Ordering::SeqCst), 1);
    reml_parse_parser_release(parser);
}

pub(super) fn p50_parse_test_only_004_preserves_callback_carriers_and_failures() {
    use std::ffi::c_void;

    static PREDICATE_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    unsafe extern "C" fn subtract(
        _environment: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 2);
        let args = unsafe { std::slice::from_raw_parts(argv, 2) };
        let left = unsafe { super::super::reml_unbox_i64(args[0]) };
        let right = unsafe { super::super::reml_unbox_i64(args[1]) };
        unsafe { super::super::reml_box_i64(left - right) }
    }

    unsafe extern "C" fn is_a(
        _environment: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        PREDICATE_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let value = unsafe { super::super::reml_unbox_char(*argv) };
        unsafe { super::super::reml_box_bool(u8::from(value == 'a' as u32)) }
    }

    unsafe extern "C" fn constant_10(
        _environment: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        unsafe { super::super::reml_box_i64(10) }
    }

    unsafe extern "C" fn constant_3(
        _environment: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        unsafe { super::super::reml_box_i64(3) }
    }

    unsafe extern "C" fn constant_2(
        _environment: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        unsafe { super::super::reml_box_i64(2) }
    }

    unsafe extern "C" fn subtract_closure(
        _environment: *mut c_void,
        _argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        unsafe { super::super::reml_closure_new(std::ptr::null_mut(), subtract as *mut c_void) }
    }

    fn run_text(
        parser: *mut super::super::reml_parse_parser_t,
        input: &str,
    ) -> super::super::reml_parse_result_t {
        let input = string_arg(input);
        super::super::reml_parse_run(parser, &input, std::ptr::null())
    }

    fn run_bytes(
        parser: *mut super::super::reml_parse_parser_t,
        input: &[u8],
    ) -> super::super::reml_parse_result_t {
        let bytes = unsafe { crate::net_box_bytes(input) };
        let result = super::super::reml_parse_run_bytes(parser, bytes, std::ptr::null());
        unsafe { dec_ref(bytes) };
        result
    }

    fn error_code(result: &super::super::reml_parse_result_t) -> Option<&'static str> {
        parse_error_ref_from_ptr(result.diagnostics.cast()).and_then(|error| error.code)
    }

    fn digit_parser() -> *mut super::super::reml_parse_parser_t {
        super::super::parser_into_ptr(super::super::Parser::new(move |state| {
            let start = state.input().clone();
            let Some(ch) = start.remaining().chars().next() else {
                return super::super::Reply::Err {
                    error: super::super::ParseError::new("expected digit", start.position()),
                    consumed: false,
                    committed: false,
                };
            };
            let Some(digit) = ch.to_digit(10) else {
                return super::super::Reply::Err {
                    error: super::super::ParseError::new("expected digit", start.position()),
                    consumed: false,
                    committed: false,
                };
            };
            let rest = start.advance(ch.len_utf8());
            let span = start.span_to(&rest);
            state.set_input(rest.clone());
            super::super::Reply::Ok {
                value: super::super::ParseValue(unsafe {
                    super::super::reml_box_i64(i64::from(digit))
                }),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        }))
    }

    fn operator_parser(callback: *mut c_void) -> *mut super::super::reml_parse_parser_t {
        let callback = super::super::OwnedClosurePtr::from_borrowed(callback);
        super::super::parser_into_ptr(super::super::Parser::new(move |state| {
            let start = state.input().clone();
            if !start.remaining().starts_with('-') {
                return super::super::Reply::Err {
                    error: super::super::ParseError::new("expected operator", start.position()),
                    consumed: false,
                    committed: false,
                };
            }
            let rest = start.advance(1);
            let span = start.span_to(&rest);
            state.set_input(rest.clone());
            super::super::Reply::Ok {
                value: super::super::ParseValue(callback.as_ptr()),
                span,
                consumed: true,
                committed: false,
                rest,
            }
        }))
    }

    let wide = super::super::reml_parse_bytes_varint_wide(10);
    let wide_ok = run_bytes(wide, &[0xac, 0x02]);
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(field_ptr(wide_ok.value, 0)) },
        9
    );
    let wide_bytes = field_ptr(wide_ok.value, 1);
    unsafe { inc_ref(wide_bytes) };
    assert!(super::super::reml_parse_result_release(wide_ok));
    assert_eq!(
        unsafe { crate::net_bytes_from_value(wide_bytes) }.unwrap(),
        vec![0x01, 0x2c]
    );
    unsafe { dec_ref(wide_bytes) };
    let wide_noncanonical = run_bytes(wide, &[0x80, 0x00]);
    assert_eq!(
        error_code(&wide_noncanonical),
        Some("parse.binary.varint_non_canonical")
    );
    assert!(super::super::reml_parse_result_release(wide_noncanonical));
    assert!(super::super::reml_parse_bytes_varint_wide(0).is_null());
    assert!(super::super::reml_parse_bytes_varint_wide(11).is_null());

    let zigzag = super::super::reml_parse_bytes_zigzag(10);
    for (encoded, decoded) in [(1_u8, -1_i64), (2, 1)] {
        let result = run_bytes(zigzag, &[encoded]);
        assert_eq!(
            unsafe { super::super::reml_unbox_i64(result.value) },
            decoded
        );
        assert!(super::super::reml_parse_result_release(result));
    }
    let zigzag_incomplete = run_bytes(zigzag, &[0x80]);
    assert_eq!(
        error_code(&zigzag_incomplete),
        Some("parse.binary.varint_incomplete")
    );
    assert!(super::super::reml_parse_result_release(zigzag_incomplete));
    assert!(super::super::reml_parse_bytes_zigzag(0).is_null());
    assert!(super::super::reml_parse_bytes_zigzag(11).is_null());

    let callback =
        unsafe { super::super::reml_closure_new(std::ptr::null_mut(), subtract as *mut c_void) };
    let left_term = digit_parser();
    let left_op = operator_parser(callback);
    let left = super::super::reml_parse_chainl1(left_term, left_op);
    let right_term = digit_parser();
    let right_op = operator_parser(callback);
    let right = super::super::reml_parse_chainr1(right_term, right_op);
    for parser in [left_term, left_op, right_term, right_op] {
        reml_parse_parser_release(parser);
    }
    unsafe { dec_ref(callback) };
    let left_result = run_text(left, "8-3-2");
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(left_result.value) },
        3
    );
    assert!(super::super::reml_parse_result_release(left_result));
    let right_result = run_text(right, "8-3-2");
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(right_result.value) },
        7
    );
    assert!(super::super::reml_parse_result_release(right_result));
    let chain_failure = run_text(left, "x");
    assert!(chain_failure.value.is_null());
    assert!(super::super::reml_parse_result_release(chain_failure));

    fn mapped_string(
        literal: &str,
        mapper: unsafe extern "C" fn(*mut c_void, i64, *mut *mut c_void) -> *mut c_void,
    ) -> *mut super::super::reml_parse_parser_t {
        let source = reml_std_parse_string_v1(&string_arg(literal));
        let callback =
            unsafe { super::super::reml_closure_new(std::ptr::null_mut(), mapper as *mut c_void) };
        let mapped = super::super::reml_parse_map(source, callback);
        reml_parse_parser_release(source);
        unsafe { dec_ref(callback) };
        mapped
    }
    let term_a = mapped_string("a", constant_10);
    let term_b = mapped_string("b", constant_3);
    let term_c = mapped_string("c", constant_2);
    let term_bc = super::super::reml_parse_or(term_b, term_c);
    let ffi_term = super::super::reml_parse_or(term_a, term_bc);
    let ffi_op = mapped_string("-", subtract_closure);
    let ffi_chain = super::super::reml_parse_chainl1(ffi_term, ffi_op);
    for parser in [term_a, term_b, term_c, term_bc, ffi_term, ffi_op] {
        reml_parse_parser_release(parser);
    }
    let ffi_chain_result = run_text(ffi_chain, "a-b-c");
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(ffi_chain_result.value) },
        5
    );
    assert!(super::super::reml_parse_result_release(ffi_chain_result));

    let unicode = super::super::reml_parse_char('あ' as u32);
    let unicode_ok = run_text(unicode, "あ");
    assert_eq!(
        unsafe { super::super::reml_unbox_char(unicode_ok.value) },
        'あ' as u32
    );
    assert!(super::super::reml_parse_result_release(unicode_ok));
    let unicode_mismatch = run_text(unicode, "い");
    assert!(unicode_mismatch.value.is_null());
    assert!(super::super::reml_parse_result_release(unicode_mismatch));
    assert!(super::super::reml_parse_char(0x11_0000).is_null());

    let literal = super::super::reml_std_parse_char_lit_v1();
    let escaped = run_text(literal, r#"'\n'"#);
    assert_eq!(
        unsafe { super::super::reml_unbox_char(escaped.value) },
        '\n' as u32
    );
    assert!(super::super::reml_parse_result_release(escaped));
    for invalid in ["'ab'", "'a"] {
        let result = run_text(literal, invalid);
        assert!(result.value.is_null(), "{invalid:?}");
        assert!(super::super::reml_parse_result_release(result));
    }

    let predicate =
        unsafe { super::super::reml_closure_new(std::ptr::null_mut(), is_a as *mut c_void) };
    PREDICATE_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let filtered = super::super::reml_std_parse_satisfy_v1(predicate);
    unsafe { dec_ref(predicate) };
    let filtered_ok = run_text(filtered, "a");
    assert_eq!(
        unsafe { super::super::reml_unbox_char(filtered_ok.value) },
        'a' as u32
    );
    assert!(super::super::reml_parse_result_release(filtered_ok));
    let filtered_false = run_text(filtered, "b");
    assert!(filtered_false.value.is_null());
    assert!(super::super::reml_parse_result_release(filtered_false));
    let filtered_empty = run_text(filtered, "");
    assert!(filtered_empty.value.is_null());
    assert!(super::super::reml_parse_result_release(filtered_empty));
    assert_eq!(PREDICATE_CALLS.load(std::sync::atomic::Ordering::SeqCst), 2);

    let first = reml_std_parse_string_v1(&string_arg("a"));
    let second = reml_std_parse_string_v1(&string_arg("ab"));
    let mut items = vec![first.cast::<c_void>(), second.cast::<c_void>()];
    let mut carrier = super::super::reml_array_t {
        len: items.len() as i64,
        items: items.as_mut_ptr(),
    };
    let choice = unsafe { super::super::reml_parse_choice(&mut carrier) };
    reml_parse_parser_release(first);
    reml_parse_parser_release(second);
    drop(items);
    let ordered = run_prefix(choice, "ab");
    assert_eq!(string_from_value(ordered.value), Some("a".into()));
    assert!(super::super::reml_parse_result_release(ordered));
    let mut empty = super::super::reml_array_t {
        len: 0,
        items: std::ptr::null_mut(),
    };
    let no_choice = unsafe { super::super::reml_parse_choice(&mut empty) };
    let no_choice_result = run_text(no_choice, "a");
    assert!(no_choice_result.value.is_null());
    assert!(super::super::reml_parse_result_release(no_choice_result));

    for parser in [
        wide, zigzag, left, right, ffi_chain, unicode, literal, filtered, choice, no_choice,
    ] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_024_take_while_and_till_retain_callbacks_and_shared_plans() {
    use std::ffi::c_void;

    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    unsafe extern "C" fn is_hiragana(
        _environment: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let scalar = unsafe { super::super::reml_unbox_char(*argv) };
        let matches = matches!(char::from_u32(scalar), Some('\u{3040}'..='\u{309f}'));
        unsafe { super::super::reml_box_bool(u8::from(matches)) }
    }

    let callback =
        unsafe { super::super::reml_closure_new(std::ptr::null_mut(), is_hiragana as *mut c_void) };
    let zero_or_more = super::super::reml_std_parse_take_while_v1(callback);
    let one_or_more = super::super::reml_std_parse_take_while1_v1(callback);
    unsafe { dec_ref(callback) };

    CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let matched = run_registered_plan(zero_or_more, "あいA", &RunConfig::default())
        .expect("take_while shared plan");
    assert_eq!(string_from_value(matched.value), Some("あい".into()));
    assert!(matched.diagnostics.is_null());
    unsafe { dec_ref(matched.value) };
    assert_eq!(CALLS.load(std::sync::atomic::Ordering::SeqCst), 3);

    let empty = run_registered_plan(zero_or_more, "A", &RunConfig::default())
        .expect("take_while zero-width success");
    assert_eq!(string_from_value(empty.value), Some(String::new()));
    unsafe { dec_ref(empty.value) };

    let required = run_registered_plan(one_or_more, "A", &RunConfig::default())
        .expect("take_while1 shared plan");
    assert!(required.value.is_null());
    assert!(!required.diagnostics.is_null());
    reml_parse_error_release(required.diagnostics.cast());

    let terminator = reml_std_parse_string_v1(&string_arg("終"));
    let till = super::super::reml_std_parse_till_v1(terminator);
    reml_parse_parser_release(terminator);
    let scanned =
        run_registered_plan(till, "あい終tail", &RunConfig::default()).expect("till shared plan");
    assert_eq!(string_from_value(scanned.value), Some("あい".into()));
    unsafe { dec_ref(scanned.value) };

    let missing =
        run_registered_plan(till, "あい", &RunConfig::default()).expect("till missing terminator");
    assert!(missing.value.is_null());
    assert!(!missing.diagnostics.is_null());
    reml_parse_error_release(missing.diagnostics.cast());

    for parser in [zero_or_more, one_or_more, till] {
        reml_parse_parser_release(parser);
    }
}
