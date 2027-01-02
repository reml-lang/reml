use super::*;

unsafe fn payload(result: *mut c_void) -> *mut c_void {
    unsafe { crate::reml_adt_payload(result) }
}

#[test]
fn template_rejects_limit_violations_and_unsupported_syntax() {
    unsafe {
        let source = crate::runtime_box_string("{% if x %}");
        let limits = crate::runtime_owned_record(vec![
            crate::reml_box_i64(64),
            crate::reml_box_i64(8),
            crate::reml_box_i64(4),
        ]);
        let result = template_compile_v1(source, limits);
        assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
        crate::dec_ref(result);
        crate::dec_ref(source);
        crate::dec_ref(limits);
    }
}

#[test]
fn template_control_checks_limits_and_html_boundaries_of_both_branches() {
    let source = "雪{% if visible %}{% for value in rows %}{{ value }}{% endfor %}{% endif %}";
    assert!(Program::compile(source.into(), 4, 2).is_ok());
    let nodes = Program::compile(source.into(), 3, 2).unwrap_err();
    assert_eq!(nodes.code, "std.text.template.limit");
    assert_eq!(&source[nodes.template_span.unwrap()], "{{ value }}");
    let depth = Program::compile(source.into(), 4, 1).unwrap_err();
    assert_eq!(depth.code, "std.text.template.depth_limit");
    assert_eq!(
        &source[depth.template_span.unwrap()],
        "{% for value in rows %}"
    );

    for (source, marker) in [
        (
            "{% if visible %}<p>{{ value }}</p>{% else %}<script>{{ value }}</script>{% endif %}",
            "{{ value }}</script>",
        ),
        (
            "{% if visible %}<style>{% endif %}{{ value }}",
            "{% endif %}",
        ),
        (
            "<p title=\"{% if visible %}hi{% endif %}\">hi</p>",
            "{% if visible %}",
        ),
        (
            "{% for value in rows %}<script>{% endfor %}",
            "{% endfor %}",
        ),
    ] {
        let template = Program::compile(source.into(), 16, 4).unwrap();
        let error = template.check_html().unwrap_err();
        assert_eq!(
            error.template_span.unwrap().start,
            source.find(marker).unwrap(),
            "{source}"
        );
    }
    let allowed = "{% if visible %}<p>{{ value }}</p>{% else %}<script>staticText()</script>{% endif %}<p>{{ value }}</p>";
    assert!(Program::compile(allowed.into(), 16, 4)
        .unwrap()
        .check_html()
        .is_ok());

    for (source, marker) in [
        ("雪{% else %}", "{% else %}"),
        ("{% if visible %}{% else %}{% else %}", "{% else %}"),
        ("{% for value in rows %}{% endif %}", "{% endif %}"),
        ("雪{% if visible %}{% else %}", "{% if visible %}"),
    ] {
        let error = Program::compile(source.into(), 16, 4).unwrap_err();
        assert_eq!(error.code, "std.text.template.parse");
        assert_eq!(
            error.template_span.unwrap(),
            source.rfind(marker).unwrap()..source.rfind(marker).unwrap() + marker.len()
        );
    }
}

#[test]
fn template_control_executes_in_order_and_restores_shadowed_values() {
    unsafe {
        let wrap = |tag, payload| {
            let value = crate::reml_adt_new(tag, payload);
            crate::dec_ref(payload);
            value
        };
        let first = wrap(5, crate::runtime_box_string("<駅>"));
        let second = wrap(5, crate::runtime_box_string("&終"));
        let rows = wrap(6, crate::runtime_build_ptr_list_payload(&[first, second]));
        crate::dec_ref(first);
        crate::dec_ref(second);
        let outside = wrap(5, crate::runtime_box_string("outside"));
        let show = wrap(1, crate::reml_box_bool(1));
        let empty = wrap(6, crate::runtime_build_ptr_list_payload(&[]));
        let values = HashMap::from([
            ("item".to_owned(), outside),
            ("rows".to_owned(), rows),
            ("show".to_owned(), show),
            ("empty".to_owned(), empty),
        ]);
        let source = concat!(
            "{% if show %}{% for item in rows %}{{ item }}{% endfor %}",
            "{% else %}{{ missing }}{% endif %}",
            "{% for item in empty %}{{ missing }}{% endfor %}:{{ item }}"
        );
        let template = Program::compile(source.into(), 16, 4).unwrap();
        template.check_html().unwrap();
        let mut output = Output::new(true, 27);
        template.render(&values, &mut output).unwrap();
        assert_eq!(output.text(), Some("&lt;駅&gt;&amp;終:outside"));
        let mut short = Output::new(true, 26);
        assert_eq!(
            template.render(&values, &mut short).unwrap_err().code,
            "std.text.template.output_limit"
        );

        let wrong = "雪{% if rows %}…{% endif %}";
        let wrong = Program::compile(wrong.into(), 8, 2).unwrap();
        let mut scratch = Output::new(true, 27);
        let error = wrong.render(&values, &mut scratch).unwrap_err();
        let carrier = failure_value(error);
        let diagnostic = template_to_diagnostic_v1(carrier);
        let decoded =
            crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diagnostic)
                .expect("public diagnostic");
        assert_eq!(decoded.code, "template.control.type");
        assert_eq!(
            decoded.extensions["template.source_span"],
            serde_json::json!({
                "start": 3, "end": 16,
            })
        );
        crate::dec_ref(diagnostic);
        crate::dec_ref(carrier);
        for value in values.into_values() {
            crate::dec_ref(value);
        }
    }
}

#[test]
fn template_render_checks_lookup_escaping_and_output_limits() {
    unsafe {
        let source = crate::runtime_box_string("hello {{ name }}");
        let limits = crate::runtime_owned_record(vec![
            crate::reml_box_i64(64),
            crate::reml_box_i64(8),
            crate::reml_box_i64(4),
        ]);
        let compiled = template_compile_v1(source, limits);
        assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
        let template = payload(compiled);
        let key = crate::runtime_box_string("name");
        let raw = crate::runtime_box_string("<Reml>");
        let value = crate::reml_adt_new(5, raw);
        crate::dec_ref(raw);
        let map = crate::runtime_map_insert_owned_local(crate::Map_u002Eempty_map(), key, value);
        let options =
            crate::runtime_owned_record(vec![crate::reml_box_bool(1), crate::reml_box_i64(64)]);
        let rendered = template_render_v1(template, map, options);
        assert_eq!(
            string(payload(rendered)).as_deref(),
            Some("hello &lt;Reml&gt;")
        );

        let tiny =
            crate::runtime_owned_record(vec![crate::reml_box_bool(0), crate::reml_box_i64(4)]);
        let limited = template_render_v1(template, map, tiny);
        assert!(crate::reml_is_ctor_tag(limited, crate::RESULT_TAG_ERR));
        crate::inc_ref(template);
        crate::dec_ref(template);
        for result in [limited, rendered, compiled] {
            crate::dec_ref(result);
        }
        for input in [source, limits, map, options, tiny] {
            crate::dec_ref(input);
        }
    }
}

#[test]
fn template_sink_preserves_successful_chunks_and_stops_on_failure() {
    use std::cell::RefCell;

    thread_local! {
        static CHUNKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn record(
        _: *mut c_void,
        _: i64,
        arguments: *mut *mut c_void,
    ) -> *mut c_void {
        let chunk = unsafe { string(*arguments) }.expect("text chunk");
        if chunk == "&amp;" {
            let payload =
                unsafe { failure_value(Failure::new("fixture.sink", "sink rejected ampersand")) };
            let result = unsafe { crate::reml_adt_new(crate::RESULT_TAG_ERR, payload) };
            unsafe { crate::dec_ref(payload) };
            return result;
        }
        CHUNKS.with_borrow_mut(|chunks| chunks.push(chunk));
        unsafe { crate::reml_adt_new(crate::RESULT_TAG_OK, std::ptr::null_mut()) }
    }

    unsafe {
        let prefix = "駅".repeat(3000);
        let source = crate::runtime_box_string(&format!("{prefix}{{{{ value }}}}DONE"));
        let limits = crate::runtime_owned_record(vec![
            crate::reml_box_i64(10000),
            crate::reml_box_i64(8),
            crate::reml_box_i64(4),
        ]);
        let compiled = template_compile_v1(source, limits);
        assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
        let template = payload(compiled);
        let raw = crate::runtime_box_string("雪&");
        let value = crate::reml_adt_new(5, raw);
        crate::dec_ref(raw);
        let map = crate::runtime_map_insert_owned_local(
            crate::Map_u002Eempty_map(),
            crate::runtime_box_string("value"),
            value,
        );
        let sink = reml_closure_new(std::ptr::null_mut(), record as *mut c_void);
        for (escape, limit, code, expected) in [
            (0, 9008, None, format!("{prefix}雪&DONE")),
            (
                1,
                9012,
                Some("template.sink.failure"),
                format!("{prefix}雪"),
            ),
            (
                1,
                9007,
                Some("template.output.limit"),
                format!("{prefix}雪"),
            ),
        ] {
            let options = crate::runtime_owned_record(vec![
                crate::reml_box_bool(escape),
                crate::reml_box_i64(limit),
            ]);
            let rendered = template_render_to_sink_v1(template, map, options, sink);
            let chunks = CHUNKS.with_borrow_mut(std::mem::take);
            assert!(chunks.len() >= 3);
            assert_eq!(chunks.concat(), expected);
            if let Some(code) = code {
                assert!(crate::reml_is_ctor_tag(rendered, crate::RESULT_TAG_ERR));
                let diagnostic = template_to_diagnostic_v1(payload(rendered));
                let decoded =
                    crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diagnostic)
                        .expect("public diagnostic");
                assert_eq!(decoded.code, code);
                crate::dec_ref(diagnostic);
            } else {
                assert!(crate::reml_is_ctor_tag(rendered, crate::RESULT_TAG_OK));
            }
            crate::dec_ref(rendered);
            crate::dec_ref(options);
        }
        crate::dec_ref(compiled);
        for input in [source, limits, map, sink] {
            crate::dec_ref(input);
        }
    }
}

#[test]
fn template_html_accepts_text_and_rejects_unhandled_contexts_at_the_interpolation() {
    for source in [
        "<!DOCTYPE html><!-- 静的なメモ --><p title='>'>{{ name }}</p>",
        "<script>const label = '静的';</ScRiPt><p>{{ name }}</p>",
        "<script>const result = 1 < 2;</script><p>{{ name }}</p>",
        "<p>1 < 2 | {{ name }}</p>",
        "<p>{{ name }}</p><style>.title { color: red }</style><p>{{ name }}</p>",
        "<textarea>静的</textarea><p>{{ name }}</p>",
    ] {
        let template = Program::compile(source.to_owned(), 16, 4).unwrap();
        assert!(template.check_html().is_ok(), "{source}");
    }
    for source in [
        "雪<a href=\"{{ name }}\">駅</a>",
        "<div title={{ name }}>駅</div>",
        "<script>const label = '{{ name }}';</script>",
        "<style>.title { color: {{ name }} }</style>",
        "<textarea>{{ name }}</textarea>",
        "<!-- {{ name }} -->",
        "<{{ name }}>駅",
        "<plaintext></plaintext><p>{{ name }}</p>",
        "<svg></svg><p>{{ name }}</p>",
        "<script><!-- <script> </script> {{ name }}</script>",
        "<select><style><script></style>{{ name }}</script>",
        "<!--> <script> --> {{ name }}</script>",
    ] {
        let template = Program::compile(source.to_owned(), 16, 4).unwrap();
        let error = template.check_html().unwrap_err();
        assert_eq!(error.code, "std.text.template.html_context", "{source}");
        assert_eq!(&source[error.template_span.unwrap()], "{{ name }}");
    }
}

#[test]
fn template_compile_points_to_filter_names_and_distinguishes_literal_pipes() {
    let source = "雪 | {{ name | upper }}";
    let error = Program::compile(source.to_owned(), 16, 4).unwrap_err();
    assert_eq!(error.code, "std.text.template.unknown_filter");
    let start = source.find("upper").unwrap();
    assert_eq!(error.template_span, Some(start..start + 5));

    unsafe {
        let carrier = failure_value(error);
        let diagnostic = template_to_diagnostic_v1(carrier);
        let decoded =
            crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diagnostic)
                .expect("public diagnostic");
        assert_eq!(decoded.code, "template.filter.unknown");
        assert_eq!(
            decoded.extensions["template.source_span"],
            serde_json::json!({
                "start": start, "end": start + 5,
            })
        );
        crate::dec_ref(carrier);
        crate::dec_ref(diagnostic);
    }

    let literal = Program::compile("雪 | 駅".to_owned(), 1, 4).unwrap();
    let mut rendered = Output::new(false, 16);
    unsafe { literal.render(&HashMap::new(), &mut rendered) }.unwrap();
    assert_eq!(rendered.text(), Some("雪 | 駅"));
    let mismatched = Program::compile("}}{{ name".to_owned(), 8, 4).unwrap_err();
    assert_eq!(mismatched.template_span, Some(0..2));
}

#[test]
fn template_filter_registry_keeps_callbacks_and_escapes_after_the_pipeline() {
    extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn choose_argument(
        _env: *mut c_void,
        _argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        let argument = crate::reml_runtime_list_head(*argv.add(1));
        let result = crate::reml_adt_new(crate::RESULT_TAG_OK, argument);
        crate::dec_ref(argument);
        result
    }

    unsafe extern "C" fn wrap_value(
        _env: *mut c_void,
        _argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        let input = string(crate::reml_adt_payload(*argv)).unwrap();
        let text = crate::runtime_box_string(&format!("<{input}>"));
        let wrapped = crate::reml_adt_new(5, text);
        crate::dec_ref(text);
        let result = crate::reml_adt_new(crate::RESULT_TAG_OK, wrapped);
        crate::dec_ref(wrapped);
        result
    }

    unsafe {
        let empty = template_filters_empty_v1();
        let choose_name = crate::runtime_box_string("choose");
        let wrap_name = crate::runtime_box_string("wrap");
        let choose = reml_closure_new(std::ptr::null_mut(), choose_argument as *mut c_void);
        let wrap = reml_closure_new(std::ptr::null_mut(), wrap_value as *mut c_void);
        let chosen = template_filters_register_pure_v1(empty, choose_name, choose);
        assert!(crate::reml_is_ctor_tag(chosen, crate::RESULT_TAG_OK));
        let registry = template_filters_register_pure_v1(payload(chosen), wrap_name, wrap);
        assert!(crate::reml_is_ctor_tag(registry, crate::RESULT_TAG_OK));

        let duplicate = template_filters_register_pure_v1(payload(registry), wrap_name, wrap);
        assert!(crate::reml_is_ctor_tag(duplicate, crate::RESULT_TAG_ERR));
        let duplicate_diagnostic = template_to_diagnostic_v1(payload(duplicate));
        let decoded = crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(
            duplicate_diagnostic,
        )
        .expect("public diagnostic");
        assert_eq!(decoded.code, "template.filter.duplicate");

        let source = crate::runtime_box_string("{{ input | choose(別名) | wrap }}");
        let limits = crate::runtime_owned_record(vec![
            crate::reml_box_i64(64),
            crate::reml_box_i64(5),
            crate::reml_box_i64(2),
        ]);
        let absent = template_compile_with_filters_v1(source, limits, payload(chosen));
        assert!(crate::reml_is_ctor_tag(absent, crate::RESULT_TAG_ERR));
        let compiled = template_compile_with_filters_v1(source, limits, payload(registry));
        assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
        for tracked in [
            duplicate_diagnostic,
            duplicate,
            absent,
            registry,
            chosen,
            empty,
        ] {
            crate::dec_ref(tracked);
        }
        for ptr in [choose_name, wrap_name, choose, wrap, source, limits] {
            crate::dec_ref(ptr);
        }

        let mut values = crate::Map_u002Eempty_map();
        for (name, text) in [("input", "wrong"), ("別名", "駅&")] {
            let raw = crate::runtime_box_string(text);
            let val = crate::reml_adt_new(5, raw);
            crate::dec_ref(raw);
            values =
                crate::runtime_map_insert_owned_local(values, crate::runtime_box_string(name), val);
        }
        for (escape, limit, expected) in [
            (1, 16, Some("&lt;駅&amp;&gt;")),
            (0, 6, Some("<駅&>")),
            (1, 15, None),
        ] {
            let options = crate::runtime_owned_record(vec![
                crate::reml_box_bool(escape),
                crate::reml_box_i64(limit),
            ]);
            let output = template_render_v1(payload(compiled), values, options);
            if let Some(text) = expected {
                assert!(crate::reml_is_ctor_tag(output, crate::RESULT_TAG_OK));
                assert_eq!(string(payload(output)).as_deref(), Some(text));
            } else {
                assert!(crate::reml_is_ctor_tag(output, crate::RESULT_TAG_ERR));
            }
            crate::dec_ref(output);
            crate::dec_ref(options);
        }
        crate::dec_ref(values);
        crate::dec_ref(compiled);
    }
}

#[test]
fn template_bounded_output_counts_escaped_utf8_bytes() {
    let mut html = Output::new(true, 12);
    assert!(html.literal("<p>").is_ok());
    assert!(html.value("<駅>").is_err());
    assert!(html.text().unwrap().len() <= 12);

    let mut text = Output::new(false, 12);
    text.literal("<p>").unwrap();
    text.value("<駅>").unwrap();
    text.literal("</p>").unwrap();
    assert_eq!(text.text(), Some("<p><駅></p>"));
    assert_eq!(text.text().unwrap().len(), 12);
}
