use super::*;
use chumsky::stream::Stream;

fn before_build_llvm_ir<'src, I, S, T, E>(
    lower_ident: I,
    string_literal_value: S,
    type_parser_for_expr: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let llvm_ir_ident = lower_ident.try_map(|ident, span| {
        if ident.name == "llvm_ir" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    });

    let llvm_ir_inputs = lower_ident
        .try_map(|ident, span| {
            if ident.name == "inputs" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            expr.clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|inputs| inputs.unwrap_or_default()),
            TokenKind::RParen,
        ));

    llvm_ir_ident
        .then_ignore(just(TokenKind::Not))
        .then(delimited_with_cut(
            TokenKind::LParen,
            type_parser_for_expr.clone().cut(),
            TokenKind::RParen,
        ))
        .then(
            just(TokenKind::LBrace)
                .ignore_then(string_literal_value)
                .then(just(TokenKind::Comma).ignore_then(llvm_ir_inputs).or_not())
                .then_ignore(just(TokenKind::RBrace).cut()),
        )
        .map_with_span(
            |((_, result_type), (template, inputs)), span: Range<usize>| Expr {
                span: range_to_span(span),
                kind: ExprKind::LlvmIr(LlvmIrExpr {
                    result_type,
                    template,
                    inputs: inputs.unwrap_or_default(),
                }),
            },
        )
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let lower = super::super::identifiers::build_lower_ident(source);
    let ident = super::super::identifiers::build_ident(source);
    let string = just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        super::super::parse_string_literal_value(source, span)
    });
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    recursive(move |expr| {
        choice((
            before_build_llvm_ir(lower, string, &ty, &expr),
            super::super::scalar_literals::build_int_literal(source),
            lower.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let lower = super::super::identifiers::build_lower_ident(source);
    let ident = super::super::identifiers::build_ident(source);
    let string = just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        super::super::parse_string_literal_value(source, span)
    });
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    recursive(move |expr| {
        choice((
            build_llvm_ir(lower, string, &ty, &expr),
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
#[test]
fn llvm_ir_grammar_preserves_type_cuts_optional_inputs_and_error_spans() {
    for input in [
        r#"llvm_ir!(Int){"ret"}"#,
        r#"llvm_ir!(Int){"命令\\n",inputs()}"#,
        r#"llvm_ir!(Int){"ret",inputs(1,x,)}"#,
        r#"llvm_ir!(Int){"ret",inputs(llvm_ir!(Int){"inner"})}"#,
        r#"llvm_ir(Int){"ret"}"#,
        r#"llvm_ir!(Int){"ret",input(1)}"#,
        r#"llvm_ir!(Int){"ret",inputs(9223372036854775808)}"#,
        r#"llvm_ir!(){"ret"}"#,
        r#"llvm_ir!(Int{"ret"}"#,
        r#"llvm_ir!(Int){"ret",}"#,
        r#"llvm_ir!(Int){"ret",inputs(1),}"#,
        r#"llvm_ir!(Int){"ret",inputs(1)"#,
        r#"llvm_ir!(Int){"ret""#,
        r#"llvm_wrong!(Int){"ret"}"#,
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
                TokenKind::Not,
                TokenKind::Comma,
                TokenKind::RParen,
                TokenKind::RBrace,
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
fn llvm_ir_ast_preserves_type_template_operand_order_and_spans() {
    for input in [
        r#"llvm_ir!(Int){"命令"}"#,
        r#"llvm_ir!(Int){"命令",inputs(x,1,y)}"#,
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0);
        assert_eq!(outcome(input, &tokens, false), expected);
        let (ast, errors) = fixture_current(input)
            .then_ignore(just(TokenKind::EndOfFile))
            .then_ignore(end())
            .parse_recovery(Stream::from_iter(
                input.len()..input.len(),
                tokens.into_iter(),
            ));
        assert!(errors.is_empty());
        let ast = ast.unwrap();
        assert_eq!(ast.span, super::super::Span::new(0, input.len() as u32));
        let ExprKind::LlvmIr(value) = ast.kind else {
            panic!("LLVM IR構文木")
        };
        assert_eq!(value.template, "命令");
        if input.contains("inputs") {
            assert_eq!(value.inputs.len(), 3)
        } else {
            assert!(value.inputs.is_empty())
        }
    }
}
#[test]
fn recursive_llvm_ir_matches_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "llvm_ir!(Int){\"\",inputs(".repeat(depth) + "1" + &")}".repeat(depth);
                let tokens = token_stream(&input);
                assert_eq!(
                    outcome(&input, &tokens, false),
                    outcome(&input, &tokens, true),
                    "depth {depth}"
                );
            }
            let input = r#"llvm_ir!(Int){"ret",inputs(x,1,y,2)}"#;
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true);
            assert!(expected.0);
            assert_eq!(expected.1["kind"]["kind"], "llvm_ir");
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
            eprintln!("llvm ir fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
