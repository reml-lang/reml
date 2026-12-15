use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "05-recovery-cut-sync",
        &[
            "std.parse.attempt",
            "std.parse.cut",
            "std.parse.cut_here",
            "std.parse.recover",
            "std.parse.recover_until",
            "std.parse.recover_with_context",
            "std.parse.recover_with_default",
            "std.parse.recover_with_insert",
            "std.parse.recovery.panic_block",
            "std.parse.recovery.panic_until",
            "std.parse.recovery.recover_missing",
            "std.parse.recovery.sync_to",
        ],
    )
}
