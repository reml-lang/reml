use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "04-repetition-separator-between",
        &[
            "std.parse.many",
            "std.parse.many1",
            "std.parse.many_till",
            "std.parse.repeat",
            "std.parse.sep_by",
            "std.parse.sep_by1",
            "std.parse.skip_many",
            "std.parse.till",
        ],
    )
}
