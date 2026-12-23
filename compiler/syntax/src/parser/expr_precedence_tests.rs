use super::*;
use chumsky::stream::Stream;
use std::ops::Range;

fn before_build_precedence<'src, C>(
    cast: &C,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    C: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let power = cast
        .clone()
        .then(
            just(TokenKind::Power)
                .to("**")
                .then(cast.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            if rest.is_empty() {
                return first;
            }
            let mut operands = Vec::with_capacity(rest.len() + 1);
            operands.push(first);
            for (_op, rhs) in rest {
                operands.push(rhs);
            }
            let mut rhs = operands.pop().expect("power operands");
            while let Some(lhs) = operands.pop() {
                let span = span_union(lhs.span(), rhs.span());
                rhs = Expr::binary("**", lhs, rhs, span);
            }
            rhs
        });

    let multiplicative = power
        .clone()
        .then(
            choice((
                just(TokenKind::Star).to("*"),
                just(TokenKind::Slash).to("/"),
                just(TokenKind::Percent).to("%"),
            ))
            .then(power.clone().cut())
            .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        });

    let additive = multiplicative
        .clone()
        .then(
            choice((
                just(TokenKind::Plus).to("+"),
                just(TokenKind::Minus).to("-"),
            ))
            .then(multiplicative.clone().cut())
            .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
        .boxed();

    let range_expr = additive
        .clone()
        .then(
            just(TokenKind::DotDot)
                .to("..")
                .then(additive.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (_op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary("..", lhs, rhs, span)
            })
        });

    let comparison = range_expr
        .clone()
        .then(
            choice((
                just(TokenKind::Gt).to(">"),
                just(TokenKind::Ge).to(">="),
                just(TokenKind::Lt).to("<"),
                just(TokenKind::Le).to("<="),
            ))
            .then(range_expr.clone().cut())
            .or_not(),
        )
        .map(|(first, rest)| match rest {
            Some((op, rhs)) => {
                let span = span_union(first.span(), rhs.span());
                Expr::binary(op, first, rhs, span)
            }
            None => first,
        });

    let equality = comparison
        .clone()
        .then(
            choice((
                just(TokenKind::EqEq).to("=="),
                just(TokenKind::NotEqual).to("!="),
            ))
            .then(comparison.clone().cut())
            .or_not(),
        )
        .map(|(first, rest)| match rest {
            Some((op, rhs)) => {
                let span = span_union(first.span(), rhs.span());
                Expr::binary(op, first, rhs, span)
            }
            None => first,
        })
        .boxed();

    let logical_and = equality
        .clone()
        .then(
            just(TokenKind::LogicalAnd)
                .to("&&")
                .then(equality.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        });

    let logical_or = logical_and
        .clone()
        .then(
            just(TokenKind::LogicalOr)
                .to("||")
                .then(logical_and.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::binary(op, lhs, rhs, span)
            })
        })
        .boxed();

    logical_or
        .clone()
        .then(
            just(TokenKind::PipeForward)
                .to("|>")
                .then(logical_or.clone().cut())
                .repeated(),
        )
        .map(|(first, rest)| {
            rest.into_iter().fold(first, |lhs, (_op, rhs)| {
                let span = span_union(lhs.span(), rhs.span());
                Expr::pipe(lhs, rhs, span)
            })
        })
}
fn before_fold_power(first: Expr, rest: Vec<(&'static str, Expr)>) -> Expr {
    if rest.is_empty() {
        return first;
    }
    let mut operands = Vec::with_capacity(rest.len() + 1);
    operands.push(first);
    for (_op, rhs) in rest {
        operands.push(rhs);
    }
    let mut rhs = operands.pop().expect("power operands");
    while let Some(lhs) = operands.pop() {
        let span = span_union(lhs.span(), rhs.span());
        rhs = Expr::binary("**", lhs, rhs, span);
    }
    rhs
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    recursive(move |expr| {
        let cast = choice((
            super::super::scalar_literals::build_int_literal(source),
            super::super::scalar_literals::build_bool_literal(),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
        .boxed();
        before_build_precedence(&cast)
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let pattern = super::super::pattern_grammar::build_pattern(source, ident, ident);
    let match_arm_start = super::super::expr_match::build_match_arm_start(ident, &pattern, &[]);
    recursive(move |expr| {
        let operand = choice((
            super::super::scalar_literals::build_int_literal(source),
            super::super::scalar_literals::build_bool_literal(),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
        .map(plain_power_operand)
        .boxed();
        build_precedence(&operand, &match_arm_start, &[])
    })
}

fn plain_power_operand(value: Expr) -> PowerOperand {
    PowerOperand {
        value,
        leading_minus: Vec::new(),
    }
}

#[test]
fn power_binds_before_the_leading_minus_of_an_unparenthesized_base() {
    fn erase_spans(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("span");
                fields.values_mut().for_each(erase_spans);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(erase_spans),
            _ => {}
        }
    }

    let parse_body = |body| {
        let source = format!("fn probe(value: int) -> int = {body}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let module = parsed.value.unwrap();
        let mut body = serde_json::to_value(&module.functions[0].body).unwrap();
        erase_spans(&mut body);
        body
    };
    for (input, grouping) in [
        ("-2 ** 2", "-(2 ** 2)"),
        ("(-2) ** 2", "((-2) ** 2)"),
        ("-(-2) ** 2", "-((-2) ** 2)"),
        ("--2 ** 2", "-(-(2 ** 2))"),
        ("-value ** 2", "-(value ** 2)"),
        ("-2 ** 3 ** 2", "-(2 ** (3 ** 2))"),
        ("2 ** -2 ** 2", "2 ** (-(2 ** 2))"),
        ("2 ** -3", "2 ** (-3)"),
        ("1 + -2 ** 2 * 3", "1 + (-(2 ** 2) * 3)"),
        ("-value as Int ** 2", "((-value) as Int) ** 2"),
        ("-2 ** 2 as Int", "-(2 ** (2 as Int))"),
        ("-2 **\n2", "-(2 ** 2)"),
    ] {
        assert_eq!(parse_body(input), parse_body(grouping), "{input}");
    }
    assert_ne!(parse_body("-2 ** 2"), parse_body("(-2) ** 2"));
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
            // 旧文法との照合では、新設の演算子が追加されたことを比較から除く。
            let mut expected: Vec<_> = error
                .expected()
                // 両パーサーに共通する構文の診断を比較する。
                .filter(|token| !matches!(**token, Some(TokenKind::PipeBackward | TokenKind::Ampersand | TokenKind::Bar | TokenKind::Caret)))
                .map(|token| format!("{token:?}"))
                .collect();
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

#[test]
fn operator_grammar_preserves_precedence_associativity_and_error_spans() {
    for input in [
        "1**2**3",
        "1*2/3%4",
        "1+2-3",
        "1..2..3",
        "1<2",
        "1>=2",
        "1<2<3",
        "1==2",
        "1!=2",
        "1==2==3",
        "true&&false&&true",
        "true||false||true",
        "x|>f|>g",
        "1+2*3**4<5==true&&false||true|>f",
        "(1+2)*3",
        "あ+い*う",
        "1**",
        "1+",
        "x|>",
        "1..",
    ] {
        let tokens = token_stream(input);
        assert_eq!(
            outcome(input, &tokens, false),
            outcome(input, &tokens, true),
            "{input}"
        );
        for n in 0..=tokens.len() {
            assert_eq!(
                outcome(input, &tokens[..n], false),
                outcome(input, &tokens[..n], true),
                "{input} prefix {n}"
            );
            for tag in [
                TokenKind::Identifier,
                TokenKind::Plus,
                TokenKind::Power,
                TokenKind::RParen,
                TokenKind::Unknown,
            ] {
                let mut altered = tokens[..n].to_vec();
                altered.push((tag, input.len()..input.len()));
                assert_eq!(
                    outcome(input, &altered, false),
                    outcome(input, &altered, true),
                    "{input} altered {n} {tag:?}"
                );
            }
        }
    }
}
#[test]
fn operator_ast_preserves_right_associative_power_left_folds_and_comparisons() {
    for input in [
        "1**2**3",
        "1*2/3%4",
        "1+2-3",
        "1..2..3",
        "1<2",
        "1==2",
        "true&&false&&true",
        "true||false||true",
        "x|>f|>g",
        "1+2*3**4<5==true&&false||true|>f",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty(), "{input}: {errors:?}");
        assert_eq!(
            ast.unwrap().span,
            super::super::Span::new(0, input.len() as u32)
        );
    }
    let value = Expr::identifier(super::super::Ident {
        name: "あ".to_string(),
        span: super::super::Span::new(1, 4),
    });
    for rest in [
        vec![],
        vec![("**", value.clone())],
        vec![("**", value.clone()), ("**", value.clone())],
    ] {
        let expected = before_fold_power(value.clone(), rest.clone());
        let current = fold_power(
            plain_power_operand(value.clone()),
            rest.into_iter()
                .map(|(_, value)| plain_power_operand(value))
                .collect(),
        );
        assert_eq!(
            serde_json::to_value(current).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
    for input in ["1<2<3", "1==2==3"] {
        let tokens = token_stream(input);
        let (a, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(
            a.is_none() || !errors.is_empty(),
            "{input} full入力は旧一回制限で拒否"
        );
    }
}
#[test]
fn recursive_operators_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "(".repeat(depth) + "1+2*3**4" + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected, "depth {depth}");
            }
            let input = "1+2*3**4<5==true&&false||true|>f";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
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
            eprintln!("precedence fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
