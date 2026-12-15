use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "01-core-result-error-span-location",
        &[
            "std.parse.column",
            "std.parse.diagnostics_first_message",
            "std.parse.fail",
            "std.parse.fail_error",
            "std.parse.fail_with_expectations",
            "std.parse.located",
            "std.parse.location.map",
            "std.parse.location.merge",
            "std.parse.numeric_overflow_error",
            "std.parse.numeric_parse_error",
            "std.parse.ok",
            "std.parse.position",
            "std.parse.span",
            "std.parse.span.empty",
            "std.parse.spanned",
            "std.parse.trace",
        ],
    )
}
