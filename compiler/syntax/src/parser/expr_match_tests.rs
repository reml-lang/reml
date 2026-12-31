use super::*;

#[test]
fn aliases_of_alternatives_require_parentheses() {
    use super::super::PatternKind;

    let expression =
        parse_main("fn main() = match 2 with | (1 | 2) as whole when whole > 0 -> whole | _ -> 0");
    let pattern = &arms(&expression)[0].pattern;
    let PatternKind::Binding { pattern: inner, .. } = &pattern.kind else {
        panic!("{pattern:?}");
    };
    assert!(matches!(inner.kind, PatternKind::Or { .. }), "{pattern:?}");
    let rendered = pattern.render();
    assert!(rendered.starts_with('(') && rendered.ends_with(") as whole"));

    let expression = parse_main("fn main() = match 2 with | 1 | 2 as whole -> 1 | _ -> 0");
    let pattern = &arms(&expression)[0].pattern;
    let PatternKind::Or { variants } = &pattern.kind else {
        panic!("{pattern:?}");
    };
    assert_eq!(variants.len(), 2);
    assert!(matches!(variants[0].kind, PatternKind::Literal(_)));
    assert!(matches!(variants[1].kind, PatternKind::Binding { .. }));

    for pattern in ["whole @ (1 | 2)", "whole @ 1 | 2", "whole @ _"] {
        let source = format!("fn main() = match 2 with | {pattern} -> 1 | _ -> 0");
        let parsed = super::super::ParserDriver::parse(&source);
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
    let source = "fn main() = match 2 with | _ when true as whole -> 42";
    let parsed = super::super::ParserDriver::parse(source);
    assert!(!parsed.diagnostics.is_empty(), "{source}");
}

fn parse_main(source: &str) -> Expr {
    let parsed = super::super::ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}\n{:?}",
        parsed.diagnostics
    );
    parsed.value.unwrap().functions.remove(0).body
}

fn arms(expr: &Expr) -> &[MatchArm] {
    let ExprKind::Match { arms, .. } = &expr.kind else {
        panic!("match 式を期待: {expr:?}");
    };
    arms
}

#[test]
fn braced_match_keeps_full_targets_and_arm_syntax() {
    for target in [
        "42",
        "answer()",
        "Answer",
        "{ x: 42 }",
        "Point { x: 42 }",
        "Point {}",
        "{ let n = 42; n }",
        "if true { 42 } else { 0 }",
    ] {
        let head = format!("fn main() = match {target}");
        let first = "| 40 | 42 when true -> { 42 }";
        let last = "| _ as whole -> 0";
        let braced = format!("{head} {{ /* アーム */ {first} {last} }}");
        let parsed = parse_main(&braced);
        let reference = parse_main(&format!("{head} with {first} {last}"));
        let (
            ExprKind::Match { target, .. },
            ExprKind::Match {
                target: expected, ..
            },
        ) = (&parsed.kind, &reference.kind)
        else {
            panic!("{braced}");
        };
        assert_eq!(
            serde_json::to_value(target).unwrap(),
            serde_json::to_value(expected).unwrap(),
            "{braced}"
        );
        assert_eq!(parsed.span.end as usize, braced.len());
        assert_eq!(arms(&parsed).len(), 2);
        let span = arms(&parsed)[0].span;
        assert_eq!(&braced[span.start as usize..span.end as usize], first);
        assert!(arms(&parsed)[0].guard.is_some());
        assert_eq!(
            serde_json::to_value(&arms(&parsed)[1].pattern.kind).unwrap()["kind"],
            "binding"
        );
    }
}

#[test]
fn braces_keep_nested_arms_with_inline_and_aligned_layouts() {
    for expression in [
        "match true { | true -> match false { | false -> 42 | true -> 0 } | false -> 1 }",
        "match true {\n| true -> match false {\n| false -> 42\n| true -> 0\n}\n| false -> 1\n}",
        "match true with\n| true -> match false {\n| false -> 42\n| true -> 0\n}\n| false -> 1",
        "match true {\n| true -> match false with\n    | false -> 42\n    | true -> 0\n| false -> 1\n}",
    ] {
        let parsed = parse_main(&format!("fn main() = {expression}"));
        let outer_arms = arms(&parsed);
        assert_eq!(outer_arms.len(), 2, "{expression}");
        let inner_arms = arms(&outer_arms[0].body);
        assert_eq!(inner_arms.len(), 2, "{expression}");
        assert!(inner_arms[1].span.end < outer_arms[1].span.start);
    }
}

#[test]
fn braced_match_rejects_invalid_arm_boundaries() {
    for expression in [
        "match 42 {}",
        "match 42 { n -> n }",
        "match 42 { | 42 -> 42 _ -> 0 }",
        "match 42 { | 42 -> 42, | _ -> 0 }",
        "match 42 { | 42 -> 42; | _ -> 0 }",
        "match 42 with { | n -> n }",
        "match 42 { | n when",
        "match 42 { | n ->",
        "match 42 { | n -> n",
    ] {
        let source = format!("fn main() = {expression}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_deref()
                    == Some("parser.syntax.expected_tokens")),
            "{source}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn braced_match_recovers_at_outer_delimiter_or_following_function() {
    for (source, insertion) in [
        (
            "fn main() = match 42 { | n -> n\nfn next() = 0",
            "\nfn next",
        ),
        ("fn main() = id((match 42 { | n -> n))\nfn next() = 0", "))"),
    ] {
        let parsed = super::super::ParserDriver::parse(source);
        let offset = source.find(insertion).unwrap() as u32;
        let span = crate::Span::new(offset, offset);
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        let diagnostic = &parsed.diagnostics[0];
        assert_eq!(diagnostic.primary_span(), Some(span));
        assert!(diagnostic.expected_tokens.iter().any(|token| token == "}"));
        assert_eq!(diagnostic.fixits[0].span(), span);
        assert_eq!(diagnostic.fixits[0].text(), Some("}"));
        assert!(!parsed.syntax_accepted());
        let module = parsed.value.unwrap();
        assert_eq!(module.inserted_delimiters[0].span, span);
        assert_eq!(module.inserted_delimiters[0].text, "}");
        assert_eq!(module.functions[1].name.name, "next");
    }
}

#[test]
fn arms_spilled_from_with_into_braces_still_require_their_leading_bar() {
    let source = "fn main() = match true {\n  | true -> match false with\n    | false -> 42\n    | true -> 0\n  false -> 1\n}";
    let parsed = super::super::ParserDriver::parse(source);
    assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
    let diagnostic = &parsed.diagnostics[0];
    assert_eq!(
        diagnostic.primary_span().unwrap().start as usize,
        source.find("false -> 1").unwrap()
    );
    assert!(diagnostic.expected_tokens.iter().any(|token| token == "|"));
}

#[test]
fn braced_match_parses_in_arguments_and_string_interpolations() {
    parse_main("fn main() = id((match 42 { | n -> n }))");
    parse_main(r#"fn main() = "値=${match 42 { | n -> n }}""#);
}

#[test]
fn braced_match_recovers_its_outer_arms_inside_collection_elements() {
    use super::super::ast::LiteralKind;

    let mixed = "match true {\n| true -> match false with\n    | false -> 42\n    | true -> 0\n| false -> 1\n}";
    for expression in [
        format!("[{mixed}]"),
        format!("({mixed}, 0)"),
        format!("{{ x: {mixed} }}"),
    ] {
        let parsed = parse_main(&format!("fn main() = {expression}"));
        let ExprKind::Literal(literal) = &parsed.kind else {
            panic!("{expression}");
        };
        let child = match &literal.value {
            LiteralKind::Tuple { elements } | LiteralKind::Array { elements } => &elements[0],
            LiteralKind::Record { fields, .. } => &fields[0].value,
            _ => panic!("{expression}"),
        };
        let outer = arms(child);
        assert_eq!(outer.len(), 2, "{expression}");
        assert_eq!(arms(&outer[0].body).len(), 2, "{expression}");
    }
}
#[test]
fn match_arm_ast_preserves_guard_form_alias_and_span() {
    let name = Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(0, 3),
    };
    let pattern = Pattern {
        span: name.span,
        kind: super::super::PatternKind::Var(name.clone()),
    };
    let expr = Expr::identifier(name.clone());
    for used_if in [false, true] {
        for guard in [None, Some(expr.clone())] {
            for alias in [None, Some(name.clone())] {
                let expected = {
                    let pattern = pattern.clone();
                    let guard = guard.clone();
                    let alias = alias.clone();
                    let body = expr.clone();
                    let span = 1..15;
                    let guard_used_if = guard.as_ref().is_some() && used_if;
                    MatchArm {
                        requires_exit: false,
                        pattern,
                        guard,
                        guard_used_if,
                        alias,
                        body,
                        span: range_to_span(span),
                    }
                };
                let current = make_match_arm(
                    pattern.clone(),
                    guard.clone(),
                    used_if,
                    alias,
                    expr.clone(),
                    1..15,
                );
                assert_eq!(
                    serde_json::to_value(current).unwrap(),
                    serde_json::to_value(expected).unwrap()
                );
            }
        }
    }
}

#[test]
fn outer_arms_after_a_nested_match_follow_indentation() {
    // 内側の `match` を、アームの本体のどの末尾に置いても、字下げで所属が決まる。
    for (before, after) in [
        ("", ""),
        ("if c then 0 else ", ""),
        ("if c then ", ""),
        ("if let Some(x) = c then x else ", ""),
        ("if c then 0 else if d then 1 else ", ""),
        ("1 + ", ""),
        ("x => ", ""),
        ("for x in xs do ", ""),
        ("while c do ", ""),
        ("while c do x = ", ""),
        ("return ", ""),
        ("scope do ", ""),
        ("scope jobs do if c then 0 else ", ""),
        ("{ g(); ", " }"),
        ("(", ")"),
        ("if c { 0 } else { ", " }"),
        ("g(", ")"),
    ] {
        let arms_of = |inner: &str| {
            let source = format!(
                "fn main() =\n  match a with\n  | 1 -> {before}{inner}{after}\n  | 3 -> 12\n  | _ -> 13\n"
            );
            arms(&parse_main(&source)).len()
        };
        let indented = "match b with\n    | 1 -> 10\n    | _ -> 11";
        assert_eq!(arms_of(indented), 3, "{before}…{after}");
        let braced = "match b {\n  | 1 -> 10\n  | _ -> 11 }";
        assert_eq!(arms_of(braced), 3, "{before}…{after}");
        // 括弧の中のアームは、字下げが浅くても外へ出ない。
        if !after.is_empty() {
            let shallow = "match b with\n| 1 -> 10\n| _ -> 11";
            assert_eq!(arms_of(shallow), 3, "{before}…{after}");
        }
    }
    let source = "fn main() =\n  match a with\n  | 1 -> if c then 0 else match b with\n    | 1 -> x => match d with\n      | 1 -> 1\n      | _ -> 2\n    | _ -> 3\n  | _ -> 4\n";
    let outer = parse_main(source);
    let ExprKind::IfElse {
        else_branch: Some(middle),
        ..
    } = &arms(&outer)[0].body.kind
    else {
        panic!("{outer:?}");
    };
    let ExprKind::Lambda { body: inner, .. } = &arms(middle)[0].body.kind else {
        panic!("{middle:?}");
    };
    assert_eq!(
        [arms(&outer).len(), arms(middle).len(), arms(inner).len()],
        [2, 2, 2]
    );
}
