use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "03-composition",
        &[
            "std.parse.and_then",
            "std.parse.between",
            "std.parse.choice",
            "std.parse.label",
            "std.parse.lookahead",
            "std.parse.map",
            "std.parse.not_followed_by",
            "std.parse.opt",
            "std.parse.or",
            "std.parse.peek",
            "std.parse.recursive",
            "std.parse.rule",
            "std.parse.skip_l",
            "std.parse.skip_r",
            "std.parse.then",
        ],
    )
}
