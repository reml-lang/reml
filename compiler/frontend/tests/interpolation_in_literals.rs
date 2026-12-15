//! GUI のラベルや得点をレコードに直接書いても、通常の補間規則を適用する。
use reml_frontend::parser::{
    ast::{ExprKind, InterpolatedStringSegment, Literal, LiteralKind},
    ParserDriver,
};

#[test]
fn interpolated_record_field_and_raw_label() {
    let parsed = ParserDriver::parse(
        r##"fn ticket(n: int) = { label: "星の劇場　{n}枚　合計 {total(n)} 円", raw: r"{n}" }"##,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.unwrap();
    let ExprKind::Literal(Literal {
        value: LiteralKind::Record { fields, .. },
    }) = &module.functions[0].body.kind
    else {
        panic!("レコードが必要です")
    };
    let ExprKind::InterpolatedString { segments, .. } = &fields[0].value.kind else {
        panic!("ラベルの補間式が失われました")
    };
    assert_eq!(
        segments
            .iter()
            .filter(|part| matches!(part, InterpolatedStringSegment::Expr { .. }))
            .count(),
        2
    );
    assert!(matches!(&fields[1].value.kind, ExprKind::Literal(Literal {
        value: LiteralKind::String { value, .. }
    }) if value == "{n}"));
}

#[test]
fn unclosed_interpolation_in_nested_values_is_reported() {
    for literal in [
        r#"{ label: "得点 {score" }"#,
        r#"[{ label: "得点 {score" }]"#,
        r#"("得点 {score", 2)"#,
        r#"["得点 {score", *]"#,
        r#"{"得点 {score", "終了"}"#,
    ] {
        let parsed = ParserDriver::parse(&format!("fn item() = {literal}"));
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_deref()
                    == Some("language.string.interpolation_unclosed")),
            "{literal} {:?}",
            parsed.diagnostics
        );
    }
}
