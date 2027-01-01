use super::*;
pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "06-lexer-base-whitespace-comment",
        &[
            "std.parse.comment_block",
            "std.parse.comment_line",
            "std.parse.expect_keyword",
            "std.parse.expect_symbol",
            "std.parse.hspace0",
            "std.parse.hspace1",
            "std.parse.identifier",
            "std.parse.keyword",
            "std.parse.lexeme",
            "std.parse.lexer_output.to_json",
            "std.parse.lexer_spec.decode",
            "std.parse.line_ending",
            "std.parse.spaces0",
            "std.parse.symbol",
            "std.parse.tokenize",
            "std.parse.trim",
            "std.parse.vspace0",
            "std.parse.whitespace",
        ],
    )
}
