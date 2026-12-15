use super::*;

fn generous_limits() -> *mut c_void {
    reml_parse_parse_limits_new(i64::MAX, i64::MAX, i64::MAX, i64::MAX, i64::MAX)
}

#[test]
fn default_limits_are_a_live_handle_with_no_run_config_overrides() {
    let limits = reml_parse_parse_limits_default();
    assert!(!limits.is_null());
    let config = reml_parse_run_config_with_limits(reml_parse_run_config_default(), limits);
    assert!(!config.is_null());
    for key in [
        "max_input_bytes",
        "max_depth",
        "max_backtracks",
        "max_memo_entries",
        "max_ast_nodes",
    ] {
        let snapshot = unsafe { &*config.cast::<crate::run_config::RunConfig>() };
        assert_eq!(configured_limit(snapshot, key), None, "{key}");
    }
    unsafe {
        assert!(reml_parse_parse_limits_release(limits));
        assert!(
            reml_parse_run_config_with_limits(reml_parse_run_config_default(), limits).is_null()
        );
        reml_parse_run_config_release(config);
    }
}

#[test]
fn parse_all_and_prefix_preserve_result_layout_and_consumption_boundaries() {
    let expected = reml_string_t {
        data: "é".as_ptr(),
        length: 2,
    };
    let input = reml_string_t {
        data: "é!".as_ptr(),
        length: 3,
    };
    let limits = generous_limits();

    let parser = reml_std_parse_string_v1(&expected);
    for result in [
        reml_parse_run(parser, &input, reml_parse_run_config_default()),
        reml_parse_parse_all_v1(parser, input, limits),
    ] {
        assert!(result.value.is_null());
        let error = parse_error_ref_from_ptr(result.diagnostics.cast()).expect("EOF diagnostic");
        assert_eq!(error.position.byte, 2);
        assert_eq!(error.position.column, 2);
        assert!(reml_parse_result_release(result));
    }

    for partial in [
        reml_parse_parse_prefix_v1(parser, input, limits),
        reml_parse_run_partial(parser, &input, reml_parse_run_config_default()),
    ] {
        assert_eq!(record_field_count(partial), 2);
        let rest = field_ptr(partial, 0);
        let offset = unsafe { reml_unbox_i64(field_ptr(rest, 0)) };
        let text = string_from_value(field_ptr(rest, 3)).expect("rest source");
        assert_eq!(offset, 2);
        assert_eq!(&text[offset as usize..], "!");
        assert!(!field_ptr(field_ptr(partial, 1), 4).is_null());
        unsafe { dec_ref(partial) };
    }
    unsafe {
        reml_parse_parser_release(parser);
        reml_parse_parse_limits_release(limits);
    }
}

#[test]
fn portable_runner_rejects_missing_limits_with_diagnostic() {
    let expected = reml_string_t {
        data: b"a".as_ptr(),
        length: 1,
    };
    let parser = reml_std_parse_string_v1(&expected);
    let result = reml_parse_parse_all_v1(parser, expected, std::ptr::null());
    assert!(result.value.is_null());
    assert!(!result.diagnostics.is_null());
    assert!(reml_parse_result_release(result));
    reml_parse_parser_release(parser);
}
