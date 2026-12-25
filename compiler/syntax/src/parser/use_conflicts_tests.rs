use super::*;

#[test]
fn repeated_single_segment_import_points_to_both_bindings_and_suggests_an_alias() {
    let parsed = crate::parser::ParserDriver::parse("use std\nuse std\nfn main() -> int = 0\n");
    let conflict = parsed
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code.as_deref() == Some("language.use.name_conflict"))
        .expect("the `std` namespace is bound by the first import");
    assert_eq!(conflict.primary_span(), Some(Span::new(12, 15)));
    assert_eq!(conflict.notes[0].span, Some(Span::new(4, 7)));
    assert!(conflict.notes[1].message.contains("`as`"));
}
