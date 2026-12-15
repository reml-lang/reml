use super::{
    dec_ref, field_ptr, reml_adt_t, reml_closure_new, reml_parse_lexer_output_observe,
    reml_parse_lexer_output_release, reml_parse_lexer_output_retain,
    reml_parse_lexer_output_to_json, reml_parse_lexer_spec_decode, reml_parse_parser_release,
    reml_parse_result_release, reml_parse_run_tokens, reml_parse_string_release,
    reml_parse_token_decode, reml_parse_token_kind, reml_parse_token_view_any, reml_parse_tokenize,
    reml_string_t, string_from_ptr_checked, string_from_value,
};

static TOKEN_DECODE_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn token_decode_identity(
    _environment: *mut std::ffi::c_void,
    argc: i64,
    argv: *mut *mut std::ffi::c_void,
) -> *mut std::ffi::c_void {
    assert_eq!(argc, 1);
    TOKEN_DECODE_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let value = unsafe { *argv };
    unsafe { super::inc_ref(value) };
    value
}

fn string_arg(value: &str) -> reml_string_t {
    reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}

#[test]
fn canonical_lexer_spec_projects_semantic_and_lossless_views_from_one_tokenization() {
    let specification = r#"{
          "version":1,
          "initial_mode":"default",
          "modes":["default"],
          "rules":[
            {"name":"if","token_kind":1,"pattern":{"kind":"literal","text":"if"},"priority":10,"channel":"main","active_modes":["default"],"mode_action":{"kind":"stay"}},
            {"name":"space","token_kind":2,"pattern":{"kind":"repeat","child":{"kind":"literal","text":" "},"min":1,"max":null},"priority":0,"channel":"trivia","active_modes":["default"],"mode_action":{"kind":"stay"}}
          ],
          "limits":{"max_mode_depth":8,"max_token_bytes":1024,"max_rules":8,"max_pattern_states":128}
        }"#;
    let compiled = reml_parse_lexer_spec_decode(string_arg(specification));
    assert!(!compiled.is_null());
    let result = unsafe { &*(compiled as *const reml_adt_t) };
    assert_eq!(result.tag, 0);
    assert!(!result.payload.is_null());

    let output = reml_parse_tokenize(result.payload, string_arg("fixture"), string_arg("if if"));
    assert!(!output.is_null());
    let semantic = reml_parse_lexer_output_to_json(output, false);
    let semantic_text = string_from_ptr_checked(&semantic).unwrap();
    let semantic_json: serde_json::Value = serde_json::from_str(&semantic_text).unwrap();
    assert_eq!(semantic_json["tokens"].as_array().unwrap().len(), 2);
    assert_eq!(semantic_json["complete"], true);
    assert!(reml_parse_string_release(semantic));

    let lossless = reml_parse_lexer_output_to_json(output, true);
    let lossless_text = string_from_ptr_checked(&lossless).unwrap();
    let lossless_json: serde_json::Value = serde_json::from_str(&lossless_text).unwrap();
    assert_eq!(lossless_json["tokens"].as_array().unwrap().len(), 3);
    assert!(reml_parse_string_release(lossless));

    let observation = reml_parse_lexer_output_observe(output);
    let observation_text = string_from_ptr_checked(&observation).unwrap();
    let observation_json: serde_json::Value = serde_json::from_str(&observation_text).unwrap();
    assert_eq!(observation_json["token_count"], 3);
    assert_eq!(observation_json["render_identical"], true);
    assert_eq!(observation_json["memory"]["token_count"], 3);
    assert!(observation_json["memory"]["token_vector_bytes"]
        .as_u64()
        .is_some_and(|bytes| bytes > 0));
    assert!(observation_json["memory"]["estimated_owned_bytes"]
        .as_u64()
        .is_some_and(|bytes| bytes > 0));
    assert!(reml_parse_string_release(observation));

    let parser = reml_parse_token_kind(1);
    assert!(!parser.is_null());
    let parsed = reml_parse_run_tokens(parser, output, std::ptr::null());
    assert!(parsed.diagnostics.is_null());
    assert_eq!(string_from_value(parsed.value), Some("if".into()));
    unsafe { dec_ref(parsed.value) };
    reml_parse_parser_release(parser);

    unsafe { reml_parse_lexer_output_retain(output) };
    assert!(reml_parse_lexer_output_release(output));
    assert!(reml_parse_lexer_output_release(output));
    assert!(!reml_parse_lexer_output_release(output));
    unsafe { dec_ref(compiled) };
}

#[test]
fn invalid_lexer_specs_and_stale_outputs_fail_closed() {
    let decoded = reml_parse_lexer_spec_decode(string_arg("{}"));
    assert!(!decoded.is_null());
    let result = unsafe { &*(decoded as *const reml_adt_t) };
    assert_eq!(result.tag, 1);
    let message = string_from_value(result.payload).expect("owned decode diagnostic");
    assert!(message.contains("parse.lexer.spec_decode"), "{message}");
    unsafe { dec_ref(decoded) };

    assert!(
        reml_parse_tokenize(std::ptr::null(), string_arg("fixture"), string_arg("text")).is_null()
    );
    assert!(!reml_parse_lexer_output_release(std::ptr::dangling_mut()));
}

#[test]
fn p50_parse_test_only_025_retains_token_decode_callback_and_nested_ownership() {
    let specification = r#"{
          "version":1,"initial_mode":"default","modes":["default"],
          "rules":[{"name":"name","token_kind":7,"pattern":{"kind":"literal","text":"name"},"priority":1,"channel":"main","active_modes":["default"],"mode_action":{"kind":"stay"}}],
          "limits":{"max_mode_depth":8,"max_token_bytes":1024,"max_rules":8,"max_pattern_states":128}
        }"#;
    let compiled = reml_parse_lexer_spec_decode(string_arg(specification));
    let specification = unsafe { &*(compiled as *const reml_adt_t) };
    assert_eq!(specification.tag, 0);
    let output = reml_parse_tokenize(
        specification.payload,
        string_arg("fixture"),
        string_arg("name"),
    );
    assert!(!output.is_null());

    TOKEN_DECODE_CALLS.store(0, std::sync::atomic::Ordering::SeqCst);
    let callback = unsafe {
        reml_closure_new(
            std::ptr::null_mut(),
            token_decode_identity as *mut std::ffi::c_void,
        )
    };
    let source = reml_parse_token_view_any();
    let decoded = reml_parse_token_decode(source, callback);
    assert!(!decoded.is_null());
    reml_parse_parser_release(source);
    unsafe { dec_ref(callback) };

    let parsed = reml_parse_run_tokens(decoded, output, std::ptr::null());
    assert!(parsed.diagnostics.is_null());
    assert!(!parsed.value.is_null());
    assert!(field_ptr(parsed.value, 0).is_null());
    assert!(!field_ptr(parsed.value, 1).is_null());
    assert!(!field_ptr(parsed.value, 2).is_null());
    assert_eq!(
        TOKEN_DECODE_CALLS.load(std::sync::atomic::Ordering::SeqCst),
        1
    );

    assert!(reml_parse_result_release(parsed));
    reml_parse_parser_release(decoded);
    assert!(reml_parse_lexer_output_release(output));
    unsafe { dec_ref(compiled) };
}
