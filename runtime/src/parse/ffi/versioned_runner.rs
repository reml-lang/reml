//! Versioned runner input validation and ABI envelope and status projection.
use super::{
    reml_parse_parser_t, reml_parse_result_t, reml_parse_result_v2_t, reml_parse_run,
    reml_parse_run_config_t, reml_parse_status_t, reml_string_t, string_from_ptr_checked,
    structured_diagnostic_count,
};
/// Runs the parser in a versioned envelope. The additive ABI preserves existing symbols.
#[export_name = "reml_std_parse_run_v2"]
pub extern "C" fn reml_parse_run_v2(
    parser: *mut reml_parse_parser_t,
    input: *const reml_string_t,
    config: *const reml_parse_run_config_t,
) -> reml_parse_result_v2_t {
    crate::callback::propagating(|| {
        if parser.is_null() {
            return invalid_envelope(reml_parse_status_t::InvalidParser);
        }
        if string_from_ptr_checked(input).is_err() {
            return invalid_envelope(reml_parse_status_t::InvalidInput);
        }
        let result = reml_parse_run(parser, input, config);
        result_envelope(result)
    })
}
fn invalid_envelope(status: reml_parse_status_t) -> reml_parse_result_v2_t {
    reml_parse_result_v2_t {
        abi_version: 2,
        status,
        value: std::ptr::null_mut(),
        diagnostics: std::ptr::null_mut(),
        diagnostic_count: 0,
    }
}
fn result_envelope(result: reml_parse_result_t) -> reml_parse_result_v2_t {
    let diagnostic_count = structured_diagnostic_count(result.diagnostics.cast());
    let status = if result.value.is_null() || diagnostic_count > 0 {
        reml_parse_status_t::ParseError
    } else {
        reml_parse_status_t::Ok
    };
    reml_parse_result_v2_t {
        abi_version: 2,
        status,
        value: result.value,
        diagnostics: result.diagnostics,
        diagnostic_count,
    }
}
