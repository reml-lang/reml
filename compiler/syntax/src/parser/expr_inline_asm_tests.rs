use super::*;
use chumsky::stream::Stream;

fn before_build_inline_asm<'src, I, S, E>(
    lower_ident: I,
    string_literal_value: S,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let inline_asm_ident = lower_ident.try_map(|ident, span| {
        if ident.name == "inline_asm" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    });

    let inline_asm_output = string_literal_value
        .then_ignore(just(TokenKind::Colon))
        .then(expr.clone())
        .map(|(constraint, target)| InlineAsmOutput { constraint, target });

    let inline_asm_input = string_literal_value
        .then_ignore(just(TokenKind::Colon))
        .then(expr.clone())
        .map(|(constraint, expr)| InlineAsmInput { constraint, expr });

    #[derive(Clone)]
    enum InlineAsmArg {
        Outputs(Vec<InlineAsmOutput>),
        Inputs(Vec<InlineAsmInput>),
        Clobbers(Vec<String>),
        Options(Vec<String>),
    }

    let inline_asm_outputs = lower_ident
        .try_map(|ident, span| {
            if ident.name == "outputs" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            inline_asm_output
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|outputs| outputs.unwrap_or_default()),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Outputs);

    let inline_asm_inputs = lower_ident
        .try_map(|ident, span| {
            if ident.name == "inputs" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            inline_asm_input
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|inputs| inputs.unwrap_or_default()),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Inputs);

    let inline_asm_clobbers = lower_ident
        .try_map(|ident, span| {
            if ident.name == "clobbers" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            string_literal_value
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Clobbers);

    let inline_asm_options = lower_ident
        .try_map(|ident, span| {
            if ident.name == "options" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            string_literal_value
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Options);

    let inline_asm_arg = choice((
        inline_asm_outputs,
        inline_asm_inputs,
        inline_asm_clobbers,
        inline_asm_options,
    ));

    inline_asm_ident
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(string_literal_value)
        .then(
            just(TokenKind::Comma)
                .ignore_then(
                    inline_asm_arg
                        .clone()
                        .separated_by(just(TokenKind::Comma))
                        .allow_trailing(),
                )
                .or_not(),
        )
        .then_ignore(just(TokenKind::RParen).cut())
        .map_with_span(|(template, args), span: Range<usize>| {
            let mut outputs = Vec::new();
            let mut inputs = Vec::new();
            let mut clobbers = Vec::new();
            let mut options = Vec::new();
            for arg in args.unwrap_or_default() {
                match arg {
                    InlineAsmArg::Outputs(items) => outputs.extend(items),
                    InlineAsmArg::Inputs(items) => inputs.extend(items),
                    InlineAsmArg::Clobbers(items) => clobbers.extend(items),
                    InlineAsmArg::Options(items) => options.extend(items),
                }
            }
            Expr {
                span: range_to_span(span),
                kind: ExprKind::InlineAsm(InlineAsmExpr {
                    template,
                    outputs,
                    inputs,
                    clobbers,
                    options,
                }),
            }
        })
}

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let lower = super::super::identifiers::build_lower_ident(source);
    let string = just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        super::super::parse_string_literal_value(source, span)
    });
    recursive(move |expr| {
        choice((
            before_build_inline_asm(lower, string, &expr),
            super::super::scalar_literals::build_int_literal(source),
            lower.map(Expr::identifier),
        ))
    })
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src {
    let lower = super::super::identifiers::build_lower_ident(source);
    let string = just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| {
        super::super::parse_string_literal_value(source, span)
    });
    recursive(move |expr| {
        choice((
            build_inline_asm(lower, string, &expr),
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
fn inline_asm_argument_grammar_preserves_group_order_and_error_spans() {
    for input in [
        r#"inline_asm("")"#,
        r#"inline_asm("命令\\n",)"#,
        r#"inline_asm("",outputs("=r":x),inputs("r":1),clobbers("memory"),options("volatile"))"#,
        r#"inline_asm("",inputs(),outputs(),options(),clobbers())"#,
        r#"inline_asm("",outputs("=r":x),outputs("=m":y),inputs("r":1),inputs("m":2),options("a"),options("b"))"#,
        r#"inline_asm("",clobbers("a","b",),options("x",))"#,
        r#"inline_asm("",inputs("r":inline_asm("inner")))"#,
        r#"inline_asm("",inputs("r":))"#,
        r#"inline_asm("",outputs("r" x))"#,
        r#"inline_asm("",input("r":1))"#,
        r#"inline_asm("",options(1))"#,
        r#"inline_asm("",inputs("r":9223372036854775808))"#,
        r#"inline_asm("",inputs("r":1),"#,
        r#"inline_asm("""#,
        r#"inline_wrong("")"#,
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
                TokenKind::Colon,
                TokenKind::Comma,
                TokenKind::RParen,
                TokenKind::StringLiteral,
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
fn inline_asm_groups_preserve_order_duplicates_and_owned_strings() {
    let input = r#"inline_asm("命令",options("あ"),inputs("r":1),clobbers("memory"),outputs("=r":x),options("い"),outputs("=m":y),inputs("m":2),clobbers("flags"))"#;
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
    let ExprKind::InlineAsm(value) = ast.unwrap().kind else {
        panic!("inline asm構文木")
    };
    assert_eq!(value.template, "命令");
    assert_eq!(value.options, vec!["あ", "い"]);
    assert_eq!(value.clobbers, vec!["memory", "flags"]);
    assert_eq!(
        value
            .outputs
            .iter()
            .map(|item| item.constraint.as_str())
            .collect::<Vec<_>>(),
        vec!["=r", "=m"]
    );
    assert_eq!(
        value
            .inputs
            .iter()
            .map(|item| item.constraint.as_str())
            .collect::<Vec<_>>(),
        vec!["r", "m"]
    );
    let value = make_inline_asm_expr("独立".to_string(), None, 2..5);
    let ExprKind::InlineAsm(value) = value.kind else {
        unreachable!()
    };
    assert!(
        value.inputs.is_empty()
            && value.outputs.is_empty()
            && value.clobbers.is_empty()
            && value.options.is_empty()
    );
    assert_eq!(value.template, "独立");
}
#[test]
fn recursive_inline_asm_matches_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new().stack_size(8*1024*1024).spawn(||{
  for depth in [1,2,4,6]{let input="inline_asm(\"\",inputs(\"r\":".repeat(depth)+"1"+&"))".repeat(depth);let tokens=token_stream(&input);assert_eq!(outcome(&input,&tokens,false),outcome(&input,&tokens,true),"depth {depth}");}
  let input=r#"inline_asm("",outputs("=r":x),inputs("r":1),clobbers("memory"),options("volatile"))"#;let tokens=token_stream(input);let expected=outcome(input,&tokens,true);assert!(expected.0);let mut a=Vec::new();let mut b=Vec::new();
  for round in 0..5{for before in [round%2==0,round%2!=0]{let start=std::time::Instant::now();for _ in 0..100{let result=outcome(input,&tokens,before);assert_eq!(result,expected);std::hint::black_box(result);}let nanos=start.elapsed().as_nanos();if before{a.push(nanos)}else{b.push(nanos)}}}
  eprintln!("inline asm fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
 }).unwrap().join().unwrap();
}
