//! Keyword classification shared by rename and semantic tokens.
/// Checks whether a word is highlighted as a Reml keyword.
pub(super) fn is_reml_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "const"
            | "comptime"
            | "else"
            | "enum"
            | "false"
            | "fn"
            | "test"
            | "expect"
            | "require"
            | "if"
            | "import"
            | "let"
            | "match"
            | "module"
            | "mut"
            | "pub"
            | "return"
            | "struct"
            | "trait"
            | "true"
            | "type"
            | "use"
            | "var"
            | "where"
    )
}
