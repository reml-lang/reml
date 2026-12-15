use super::*;

#[test]
fn precedence_builder_level_and_build_share_ownership_and_preserve_original_snapshot() {
    let operand = reml_parse_ok();
    let original = reml_parse_precedence(operand, std::ptr::null_mut());
    assert!(!original.is_null());

    let configured = unsafe { reml_parse_precedence_level(original, std::ptr::null_mut()) };
    assert!(!configured.is_null());
    assert_ne!(configured, original, "levelは新しいsnapshotを返す");

    let original_view =
        unsafe { precedence_builder_arc_from_ptr(original) }.expect("original precedence builder");
    let configured_view = unsafe { precedence_builder_arc_from_ptr(configured) }
        .expect("configured precedence builder");
    assert!(original_view.levels_len() == 0);
    assert_eq!(configured_view.levels_len(), 1);
    drop(original_view);
    drop(configured_view);

    unsafe { reml_parse_precedence_builder_retain(original) };
    let retained_view =
        unsafe { precedence_builder_arc_from_ptr(original) }.expect("retained precedence builder");
    assert_eq!(retained_view.strong_count(), 3);
    drop(retained_view);

    let parser_from_original = reml_parse_precedence_build(original);
    let parser_from_configured = reml_parse_precedence_build(configured);
    assert!(!parser_from_original.is_null());
    assert!(!parser_from_configured.is_null());

    unsafe {
        reml_parse_precedence_builder_release(original);
        reml_parse_precedence_builder_release(original);
        reml_parse_precedence_builder_release(configured);
        assert!(precedence_builder_arc_from_ptr(configured).is_none());
        assert!(reml_parse_precedence_level(configured, std::ptr::null_mut()).is_null());
        assert!(reml_parse_precedence_build(configured).is_null());
        reml_parse_precedence_builder_retain(std::ptr::null_mut());
        reml_parse_precedence_builder_release(std::ptr::null_mut());
    }
    reml_parse_parser_release(parser_from_original);
    reml_parse_parser_release(parser_from_configured);
    reml_parse_parser_release(operand);
}

#[test]
fn precedence_validates_config_schema_and_keeps_operand_label_distinct_from_parser() {
    let operand = reml_parse_ok();
    let label = box_string_from_str("expression").ptr();
    let mut fields = [label];
    let config = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    const SCHEMA: &[u8] = b"operand_label";
    unsafe {
        reml_source_metadata_register_record(config, SCHEMA.as_ptr(), SCHEMA.len() as i64);
        dec_ref(label);
    }

    let builder = reml_parse_precedence(operand, config);
    assert!(!builder.is_null());
    let view = unsafe { precedence_builder_arc_from_ptr(builder) }.expect("precedence builder");
    assert_eq!(view.operand_label(), Some("expression"));
    assert!(!view.has_space());
    drop(view);

    let unknown = box_string_from_str("not-a-record").ptr();
    assert!(reml_parse_precedence(operand, unknown).is_null());

    unsafe {
        reml_parse_precedence_builder_release(builder);
        dec_ref(config);
        dec_ref(unknown);
    }
    reml_parse_parser_release(operand);
}
