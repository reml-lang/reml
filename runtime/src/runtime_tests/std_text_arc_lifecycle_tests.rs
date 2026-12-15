use super::*;

unsafe extern "C" {
    fn reml_ctor_payload_Err(value: *mut c_void) -> *mut c_void;
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
}

extern "C" fn text_all_alphabetic(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    if argc != 1 || argv.is_null() {
        return std::ptr::null_mut();
    }
    let value = unsafe { *argv };
    let scalar = runtime_text_char_from_value(value);
    unsafe { reml_box_bool(u8::from(scalar.is_some_and(char::is_alphabetic))) }
}

#[test]
fn split_whitespace_returns_strings_owned_independently_of_the_input() {
    transform::split_whitespace_returns_strings_owned_independently_of_the_input();
}

#[test]
fn ordinary_text_lists_and_iterators_own_the_same_unicode_sequence_independently() {
    transform::ordinary_text_lists_and_iterators_own_the_same_unicode_sequence_independently();
}

#[test]
fn ordinary_text_splitting_trimming_and_case_respect_unicode_boundaries() {
    transform::ordinary_text_splitting_trimming_and_case_respect_unicode_boundaries();
}

#[test]
fn portable_text_second_checks_owned_iteration_and_unicode_errors() {
    bytes::portable_text_second_checks_owned_iteration_and_unicode_errors();
}

#[test]
fn portable_text_test_only_first_checks_builders_and_byte_boundaries() {
    bytes::portable_text_test_only_first_checks_builders_and_byte_boundaries();
}

#[test]
fn portable_text_test_only_second_checks_byte_copies_and_unicode_categories() {
    bytes::portable_text_test_only_second_checks_byte_copies_and_unicode_categories();
}

#[test]
fn portable_text_third_preserves_chunk_and_terminal_boundaries() {
    stream_decode::portable_text_third_preserves_chunk_and_terminal_boundaries();
}

#[test]
fn portable_text_third_treats_invalid_sequences_and_limit_errors_as_terminal() {
    stream_decode::portable_text_third_treats_invalid_sequences_and_limit_errors_as_terminal();
}

#[test]
fn display_width_measures_unicode_columns_instead_of_utf8_bytes() {
    unicode::display_width_measures_unicode_columns_instead_of_utf8_bytes();
}

#[test]
fn portable_text_test_only_third_checks_scalar_width_and_document_ownership() {
    unicode::portable_text_test_only_third_checks_scalar_width_and_document_ownership();
}

#[test]
fn portable_text_test_only_fourth_checks_search_transform_documents_and_statistics() {
    transform::portable_text_test_only_fourth_checks_search_transform_documents_and_statistics();
}

#[test]
fn text_opaque_values_share_foreign_owners_and_release_on_last_drop() {
    ownership::text_opaque_values_share_foreign_owners_and_release_on_last_drop();
}

#[test]
fn pretty_bridge_returns_managed_doc_and_printer_owners() {
    pretty::pretty_bridge_returns_managed_doc_and_printer_owners();
}

#[test]
fn portable_text_test_only_fifth_checks_pretty_layout_and_borrowing() {
    pretty::portable_text_test_only_fifth_checks_pretty_layout_and_borrowing();
}

#[test]
fn portable_text_test_only_sixth_checks_string_results_and_predicate_short_circuiting() {
    transform::portable_text_test_only_sixth_checks_string_results_and_predicate_short_circuiting();
}

#[test]
fn portable_text_test_only_seventh_checks_scalar_case_and_registry_ownership() {
    unicode::portable_text_test_only_seventh_checks_scalar_case_and_registry_ownership();
}

#[test]
fn portable_text_test_only_eighth_checks_unicode_semantics_and_ownership() {
    unicode::portable_text_test_only_eighth_checks_unicode_semantics_and_ownership();
}

#[test]
fn pretty_bridge_rejects_mismatched_text_owners_without_reinterpreting_payloads() {
    pretty::pretty_bridge_rejects_mismatched_text_owners_without_reinterpreting_payloads();
}

#[test]
fn text_owned_graph_negative_paths_keep_codes_stable_and_release_all_owners() {
    ownership::text_owned_graph_negative_paths_keep_codes_stable_and_release_all_owners();
}

#[path = "std_text_arc_lifecycle_tests/bytes.rs"]
mod bytes;
#[path = "std_text_arc_lifecycle_tests/ownership.rs"]
mod ownership;
#[path = "std_text_arc_lifecycle_tests/pretty.rs"]
mod pretty;
#[path = "std_text_arc_lifecycle_tests/stream_decode.rs"]
mod stream_decode;
#[path = "std_text_arc_lifecycle_tests/transform.rs"]
mod transform;
#[path = "std_text_arc_lifecycle_tests/unicode.rs"]
mod unicode;
