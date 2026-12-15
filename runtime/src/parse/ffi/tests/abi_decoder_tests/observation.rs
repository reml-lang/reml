//! Existing observation ABI outputs, rejection rules, and ownership.
use super::*;

pub(super) fn observe_abi_returns_bounded_text_and_bytes_reports() {
    let literal = reml_std_parse_string_v1(&reml_string_t {
        data: b"ab".as_ptr(),
        length: 2,
    });
    let text_report = reml_parse_observe(
        literal,
        reml_string_t {
            data: b"ab".as_ptr(),
            length: 2,
        },
        std::ptr::null(),
    );
    let text: serde_json::Value = serde_json::from_str(
        &string_from_ptr_checked(&text_report).expect("owned observation string"),
    )
    .expect("observation JSON");
    assert_eq!(text["schema"], "reml.std-parse-observation/1");
    assert_eq!(text["plan_valid"], true);
    assert_eq!(text["execution"]["status"], "success");
    assert!(text["execution"]["metrics"]["steps"].as_u64().unwrap() >= 1);
    assert!(text["trace"].as_array().unwrap().len() <= 10_000);
    assert!(text["plan_dump"].as_str().unwrap().contains("literal"));
    assert!(reml_parse_string_release(text_report));
    reml_parse_parser_release(literal);

    let binary = reml_parse_bytes_u16_be();
    let bytes = unsafe { crate::net_box_bytes(&[0x12, 0x34]) };
    let bytes_report = reml_parse_observe_bytes(binary, bytes, std::ptr::null());
    let bytes: serde_json::Value = serde_json::from_str(
        &string_from_ptr_checked(&bytes_report).expect("owned binary observation string"),
    )
    .expect("binary observation JSON");
    assert_eq!(bytes["schema"], "reml.std-parse-observation/1");
    assert_eq!(bytes["execution"]["status"], "success");
    assert_eq!(bytes["execution"]["value"]["kind"], "int");
    assert_eq!(bytes["execution"]["value"]["value"], 0x1234);
    assert!(reml_parse_string_release(bytes_report));
    reml_parse_parser_release(binary);
}

pub(super) fn observe_abi_preserves_composed_whitespace_and_discard_repeat_plans() {
    let open = reml_std_parse_string_v1(&string_arg("[0"));
    let separator = reml_std_parse_string_v1(&string_arg(",0"));
    let separators = reml_std_parse_skip_many_v1(separator);
    let prefix = reml_parse_then(open, separators);
    let spaces = reml_std_parse_spaces0_v1();
    let with_spaces = reml_parse_then(prefix, spaces);
    let close = reml_std_parse_string_v1(&string_arg("]"));
    let parser = reml_parse_then(with_spaces, close);

    let report = reml_parse_observe(parser, string_arg("[0,0,0 ]"), std::ptr::null());
    let observation: serde_json::Value =
        serde_json::from_str(&string_from_ptr_checked(&report).expect("owned observation string"))
            .expect("observation JSON");
    assert_eq!(observation["execution"]["status"], "success");
    assert_eq!(observation["execution"]["offset"], 8);
    let dump = observation["plan_dump"].as_str().expect("plan dump");
    assert!(dump.contains("whitespace"));
    assert!(dump.contains("\"discard\":true"));

    assert!(reml_parse_string_release(report));
    for handle in [
        open,
        separator,
        separators,
        prefix,
        spaces,
        with_spaces,
        close,
        parser,
    ] {
        reml_parse_parser_release(handle);
    }
}
