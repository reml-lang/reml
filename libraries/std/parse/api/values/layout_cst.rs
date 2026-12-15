use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "08-layout-cst",
        &[
            "std.parse.cst.run_with_cst",
            "std.parse.cst.run_with_cst_shared",
            "std.parse.indent_eq",
            "std.parse.indent_gt",
            "std.parse.layout",
            "std.parse.layout_token",
            "std.parse.leading",
        ],
    )
}
