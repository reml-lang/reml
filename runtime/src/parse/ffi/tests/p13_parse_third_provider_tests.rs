use super::*;

fn boxed_string(value: &str) -> *mut c_void {
    box_string_from_str(value).ptr()
}

fn string_list(values: &[&str]) -> *mut c_void {
    let mut list = unsafe { List_u002Eempty() };
    for value in values {
        let value = boxed_string(value);
        list = unsafe { list_push_back_owned_local(list, value) };
        unsafe { dec_ref(value) };
    }
    list
}

#[test]
fn run_partial_returns_public_result_and_opaque_input_carrier() {
    let parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"a".as_ptr(),
        length: 1,
    });
    let input = reml_string_t {
        data: b"ab".as_ptr(),
        length: 2,
    };
    let partial = reml_parse_run_partial(parser, &input, std::ptr::null());
    assert_eq!(record_field_count(partial), 2);

    let rest = field_ptr(partial, 0);
    assert_eq!(record_field_count(rest), 4);
    assert_eq!(
        source_metadata(rest, false).as_deref(),
        Some("__byte_offset\u{1f}__column\u{1f}__line\u{1f}__source")
    );
    assert_eq!(unsafe { reml_unbox_i64(field_ptr(rest, 0)) }, 1);

    let result = field_ptr(partial, 1);
    assert_eq!(record_field_count(result), 5);
    assert!(list_nodes_from_value(field_ptr(result, 0))
        .unwrap()
        .is_empty());
    assert!(field_ptr(result, 1).is_null());
    assert!(!unsafe { reml_unbox_bool(field_ptr(result, 2)) });
    assert!(!field_ptr(result, 3).is_null());
    assert_eq!(
        string_from_value(field_ptr(result, 4)).as_deref(),
        Some("a")
    );

    unsafe { dec_ref(partial) };
    reml_parse_parser_release(parser);
}

#[test]
fn run_partial_failure_preserves_owned_diagnostic_and_legacy_error() {
    let message = reml_string_t {
        data: b"expected value".as_ptr(),
        length: 14,
    };
    let parser = reml_parse_fail(&message);
    let input = reml_string_t {
        data: b"x".as_ptr(),
        length: 1,
    };
    let partial = reml_parse_run_partial(parser, &input, std::ptr::null());
    assert!(field_ptr(partial, 0).is_null());

    let result = field_ptr(partial, 1);
    let diagnostics = list_nodes_from_value(field_ptr(result, 0)).unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        unsafe { reml_get_type_tag(diagnostics[0]) },
        REML_TAG_RECORD
    );
    assert_eq!(
        unsafe { reml_get_type_tag(field_ptr(result, 1)) },
        REML_TAG_RECORD
    );
    assert!(!unsafe { reml_unbox_bool(field_ptr(result, 2)) });
    assert!(field_ptr(result, 3).is_null());
    assert!(field_ptr(result, 4).is_null());

    unsafe { dec_ref(partial) };
    reml_parse_parser_release(parser);
}

#[test]
fn opbuilder_level_and_build_preserve_the_input_snapshot() {
    let original = reml_parse_opbuilder_new();
    unsafe { reml_parse_opbuilder_retain(original) };
    let fixity = boxed_string(":infix_left");
    let tokens = string_list(&["+"]);
    let configured = reml_parse_opbuilder_level(original, 10, fixity, tokens);
    assert_ne!(configured, original);
    unsafe {
        dec_ref(fixity);
        dec_ref(tokens);
    }

    let original_view = unsafe { legacy_op_builder_arc_from_ptr(original) }.unwrap();
    let configured_view = unsafe { legacy_op_builder_arc_from_ptr(configured) }.unwrap();
    assert_eq!(original_view.legacy_levels_len().unwrap(), 0);
    assert_eq!(configured_view.legacy_levels_len().unwrap(), 1);
    let conflicting_fixity = boxed_string(":postfix");
    let conflicting_tokens = string_list(&["!"]);
    assert!(
        reml_parse_opbuilder_level(configured, 10, conflicting_fixity, conflicting_tokens,)
            .is_null()
    );
    unsafe {
        dec_ref(conflicting_fixity);
        dec_ref(conflicting_tokens);
    }

    let atom = reml_parse_ok();
    let from_original = reml_parse_opbuilder_build(original, atom);
    let from_configured = reml_parse_opbuilder_build(configured, atom);
    assert!(!from_original.is_null());
    assert!(!from_configured.is_null());

    drop(original_view);
    drop(configured_view);
    unsafe {
        reml_parse_opbuilder_release(original);
        reml_parse_opbuilder_release(original);
        reml_parse_opbuilder_release(configured);
    }
    let stale_fixity = boxed_string(":prefix");
    let stale_tokens = string_list(&["-"]);
    assert!(reml_parse_opbuilder_level(configured, 20, stale_fixity, stale_tokens).is_null());
    unsafe {
        dec_ref(stale_fixity);
        dec_ref(stale_tokens);
        reml_parse_opbuilder_retain(configured);
        reml_parse_opbuilder_release(configured);
    }
    reml_parse_parser_release(from_original);
    reml_parse_parser_release(from_configured);
    reml_parse_parser_release(atom);
}
