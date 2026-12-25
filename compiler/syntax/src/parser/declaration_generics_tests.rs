use super::*;

#[test]
fn where_clause_takes_one_typed_constraint_per_entry() {
    for source in [
        "trait Base {}\nimpl<T> Base for T where T: Base {}",
        "trait Base<T> {}\nimpl<T> Base<T> for T where T: Base<T> {}",
        "fn f<T, U>(x: T, y: U) -> i64 where T: Show, U: Show { 0 }",
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
    for source in [
        "fn f<T>(x: T) -> i64 where Show<T> { 0 }",
        "fn f<T>(x: T) -> i64 where Show { 0 }",
        "fn f<T>(x: T) -> i64 where T: Show, Eq { 0 }",
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}
