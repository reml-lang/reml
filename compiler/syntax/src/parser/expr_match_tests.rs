use super::*;
use chumsky::stream::Stream;

fn before_build_match<'src, I, P, E>(
    lower_ident: I,
    pattern_for_expr: &P,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let match_tail = build_match_tail(lower_ident, expr);

    let match_arm = just(TokenKind::Bar)
        .or_not()
        .ignore_then(pattern_for_expr.clone())
        .then(match_tail)
        .then_ignore(just(TokenKind::Arrow))
        .then(expr.clone())
        .map_with_span(
            |((pattern, (guard, used_if, alias)), body), span: Range<usize>| {
                let guard_used_if = guard.as_ref().is_some() && used_if;
                MatchArm {
                    pattern,
                    guard,
                    guard_used_if,
                    alias,
                    body,
                    span: range_to_span(span),
                }
            },
        );

    just(TokenKind::KeywordMatch)
        .ignore_then(expr.clone())
        .then_ignore(just(TokenKind::KeywordWith))
        .then(match_arm.repeated().at_least(1))
        .map_with_span(|(target, arms), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Match {
                target: Box::new(target),
                arms,
            },
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern = lower.map(|name| Pattern {
        span: name.span,
        kind: super::super::PatternKind::Var(name),
    });
    recursive(move |expr| {
        choice((
            before_build_match(lower, &pattern, &expr),
            super::super::scalar_literals::build_int_literal(source),
            lower.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern = lower.map(|name| Pattern {
        span: name.span,
        kind: super::super::PatternKind::Var(name),
    });
    recursive(move |expr| {
        choice((
            build_match(lower, &pattern, &expr, SyntaxRecoveryMode::Collect),
            super::super::scalar_literals::build_int_literal(source),
            lower.map(Expr::identifier),
        ))
    })
}

type Outcome = (
    bool,
    serde_json::Value,
    Vec<(
        Range<usize>,
        String,
        Vec<String>,
        Option<TokenKind>,
        Option<&'static str>,
    )>,
);
fn token_stream(input: &str) -> Vec<(TokenKind, Range<usize>)> {
    crate::lexer::lex_source(input)
        .tokens
        .into_iter()
        .map(|token| {
            (
                token.kind,
                token.span.start as usize..token.span.end as usize,
            )
        })
        .collect()
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    let stream = Stream::from_iter(input.len()..input.len(), tokens.iter().cloned());
    let (ast, errors) = if before {
        fixture_before(input).parse_recovery(stream)
    } else {
        fixture_current(input).parse_recovery(stream)
    };
    let errors = errors
        .into_iter()
        .map(|error| {
            let mut expected: Vec<_> = error.expected().map(|token| format!("{token:?}")).collect();
            expected.sort();
            (
                error.span(),
                format!("{:?}", error.reason()),
                expected,
                error.found().copied(),
                error.label(),
            )
        })
        .collect();
    (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
}

fn assert_with_compatible(input: &str, tokens: &[(TokenKind, Range<usize>)]) {
    let (has_ast, ast, mut errors) = outcome(input, tokens, false);
    let before = outcome(input, tokens, true);
    for ((_, _, expected, _, _), (_, _, old_expected, _, _)) in errors.iter_mut().zip(&before.2) {
        if old_expected
            .iter()
            .any(|token| token == "Some(KeywordWith)")
        {
            expected.retain(|token| token != "Some(LBrace)" || old_expected.contains(token));
        }
    }
    assert_eq!((has_ast, ast, errors), before, "{input} {tokens:?}");
}

#[test]
fn match_grammar_preserves_guard_and_alias_precedence_and_optional_bars() {
    for input in [
        "match x with a -> 1",
        "match x with |a -> 1 |b -> 2",
        "match x with a when x -> 1",
        "match x with a as y -> y",
        "match x with a when x as y -> y",
        "match x with a as y when x -> y",
        "match あ with あ -> 1",
        "match x with a if x -> 1",
        "match x with a when -> 1",
        "match x with a as -> 1",
        "match x with a as y as z -> 1",
        "match x with a when x when y -> 1",
        "match x with a ->",
        "match x with",
        "match x a -> 1",
        "match x with a -> match y with b -> 2",
    ] {
        let tokens = token_stream(input);
        assert_with_compatible(input, &tokens);
        for n in 0..=tokens.len() {
            assert_with_compatible(input, &tokens[..n]);
            for tag in [
                TokenKind::Bar,
                TokenKind::Arrow,
                TokenKind::KeywordWhen,
                TokenKind::KeywordAs,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_with_compatible(input, &altered);
            }
        }
    }
}

#[test]
fn aliases_of_alternatives_require_parentheses() {
    use super::super::PatternKind;

    for (source, prefix) in [("(1 | 2) as whole", false), ("whole @ (1 | 2)", true)] {
        let expression = parse_main(&format!(
            "fn main() = match 2 with | {source} when whole > 0 -> whole | _ -> 0"
        ));
        let pattern = &arms(&expression)[0].pattern;
        let PatternKind::Binding { pattern: inner, .. } = &pattern.kind else {
            panic!("{source}: {pattern:?}");
        };
        assert!(matches!(inner.kind, PatternKind::Or { .. }), "{pattern:?}");
        let rendered = pattern.render();
        if prefix {
            assert!(rendered.starts_with("whole @ (") && rendered.ends_with(')'));
        } else {
            assert!(rendered.starts_with('(') && rendered.ends_with(") as whole"));
        }
    }
    for (source, bound) in [("1 | 2 as whole", 1), ("whole @ 1 | 2", 0)] {
        let expression = parse_main(&format!(
            "fn main() = match 2 with | {source} -> 1 | _ -> 0"
        ));
        let pattern = &arms(&expression)[0].pattern;
        let PatternKind::Or { variants } = &pattern.kind else {
            panic!("{source}: {pattern:?}");
        };
        assert_eq!(variants.len(), 2);
        assert!(matches!(variants[bound].kind, PatternKind::Binding { .. }));
        assert!(matches!(variants[1 - bound].kind, PatternKind::Literal(_)));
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
        let last = "| whole @ _ -> 0";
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
    assert_eq!(diagnostic.expected_tokens, ["|"]);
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
fn recursive_matches_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "match x with a -> ".repeat(depth) + "1";
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = "match x with |a as z when y -> 1 |b as q when y -> 2";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "match");
            let mut a = Vec::new();
            let mut b = Vec::new();
            for round in 0..5 {
                for before in [round % 2 == 0, round % 2 != 0] {
                    let start = std::time::Instant::now();
                    for _ in 0..100 {
                        let result = outcome(input, &tokens, before);
                        assert_eq!(result, expected);
                        std::hint::black_box(result);
                    }
                    let nanos = start.elapsed().as_nanos();
                    if before {
                        a.push(nanos)
                    } else {
                        b.push(nanos)
                    }
                }
            }
            eprintln!("match fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
