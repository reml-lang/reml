use super::*;
#[test]
fn lambda_grammar_supports_canonical_bodies_and_type_boundaries() {
    for body in [
        "fn(x: int) = x * 2",
        "fn(x: int) { x * 2 }",
        "fn(x: int) -> int { x * 2 }",
        "fn() -> () {}",
        "fn() -> () = {}",
        "fn() -> Unit {}",
        "|x, y| x + y",
        "|x,| x",
        "|(x, y)| x + y",
        "|| { 1 }",
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(source.as_str());
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        assert!(matches!(
            parsed.value.unwrap().functions[0].body.kind,
            ExprKind::Lambda { .. }
        ));
    }
}

#[test]
fn unadopted_lambda_syntax_is_rejected() {
    for body in [
        "fn(x: int = 1) = x",
        "fn(x = 1) => x",
        "|x = 1| x",
        "|x: int, y: int| x + y",
        "|(x, y): (int, int)| x + y",
        "|x| -> int { x }",
        "|| -> int { 1 }",
        "fn(x: int): int = x",
        "x => x",
        "fn(label x: int) = x",
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(source.as_str());
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn retired_arrow_diagnostic_repairs_only_lambda_bodies() {
    let test_expression = r#"test_parser(p) { case "x" => 42 }"#;
    for body in ["x * 2", "{ x * 2 }"] {
        let source =
            format!("fn check(p) = {{ let f = fn(x: int) -> int => {body}; {test_expression} }}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        let diagnostic = &parsed.diagnostics[0];
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("language.lambda.arrow_retired")
        );
        let arrow = source.find("=>").unwrap();
        let span = super::super::Span::new(arrow as u32, (arrow + 2) as u32);
        assert_eq!(diagnostic.primary_span(), Some(span));
        assert_eq!(diagnostic.fixits.len(), 1);
        assert_eq!(diagnostic.fixits[0].span(), span);
        assert_eq!(diagnostic.fixits[0].text(), Some("="));
        let repaired = source.replacen("=>", "=", 1);
        let parsed = super::super::ParserDriver::parse(&repaired);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    }
}
