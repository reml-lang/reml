use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "11-precedence-op-builder",
        &[
            "std.parse.chainl1",
            "std.parse.chainr1",
            "std.parse.do_notation",
            "std.parse.op.op_builder.new",
            "std.parse.op.precedence",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_builder_canonical_path_has_no_aliases() {
        let contract = contract();
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "std.parse.op.op_builder.new")
            .expect("op_builder canonical surface");
        assert!(surface.aliases.is_empty());
    }
}
