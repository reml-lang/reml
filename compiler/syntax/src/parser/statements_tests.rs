use super::*;
use chumsky::stream::Stream;

fn before_build_stmt_parser<P, Q, R, S, T, U>(
    expr: P,
    pattern_var: Q,
    lower_ident: T,
    params: U,
    type_parser: R,
    assign_target: S,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone
where
    P: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    Q: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone,
    S: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone,
    T: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone,
    U: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone,
{
    let let_stmt_parser = build_let_decl_parser(
        pattern_var.clone(),
        lower_ident,
        params.clone(),
        type_parser.clone(),
        expr.clone(),
    );

    let var_stmt_parser =
        build_var_decl_parser(pattern_var.clone(), type_parser.clone(), expr.clone());

    let decl_stmt = choice((
        let_stmt_parser.map(|decl| {
            let span = decl.span;
            Stmt {
                terminated_with_semicolon: false,
                kind: StmtKind::Decl {
                    decl: Box::new(decl),
                },
                span,
            }
        }),
        var_stmt_parser.map(|decl| {
            let span = decl.span;
            Stmt {
                terminated_with_semicolon: false,
                kind: StmtKind::Decl {
                    decl: Box::new(decl),
                },
                span,
            }
        }),
    ));

    let assign_stmt = assign_target
        .clone()
        .then_ignore(choice((
            just(TokenKind::Assign),
            just(TokenKind::ColonAssign),
        )))
        .then(expr.clone().cut())
        .map_with_span(|(target, value), span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Assign {
                target: Box::new(target),
                value: Box::new(value),
            },
            span: range_to_span(span),
        });

    let defer_assignment = assign_target
        .clone()
        .then_ignore(choice((
            just(TokenKind::Assign),
            just(TokenKind::ColonAssign),
        )))
        .then(expr.clone().cut())
        .map_with_span(|(target, value), span: Range<usize>| {
            Expr::assign(target, value, range_to_span(span))
        });

    let defer_stmt = just(TokenKind::KeywordDefer)
        .ignore_then(defer_assignment.or(expr.clone()).cut())
        .map_with_span(|expression, span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Defer {
                expr: Box::new(expression),
            },
            span: range_to_span(span),
        });

    let expect_stmt = just(TokenKind::KeywordExpect)
        .ignore_then(expr.clone().cut())
        .map_with_span(|condition, span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Expect {
                condition: Box::new(condition),
            },
            span: range_to_span(span),
        });

    let require_stmt = just(TokenKind::KeywordRequire)
        .ignore_then(expr.clone().cut())
        .map_with_span(|condition, span: Range<usize>| Stmt {
            terminated_with_semicolon: false,
            kind: StmtKind::Require {
                condition: Box::new(condition),
            },
            span: range_to_span(span),
        });

    let expr_stmt = expr.map_with_span(|expression, span: Range<usize>| Stmt {
        terminated_with_semicolon: false,
        kind: StmtKind::Expr {
            expr: Box::new(expression),
        },
        span: range_to_span(span),
    });

    choice((
        decl_stmt,
        expect_stmt,
        require_stmt,
        defer_stmt,
        assign_stmt,
        expr_stmt,
    ))
}
fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern_var = super::super::pattern_grammar::build_variable_pattern(lower);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let params = super::super::delimited_with_cut(
        TokenKind::LParen,
        empty().to(Vec::<Param>::new()),
        TokenKind::RParen,
    );
    let assign_target = ident.map(Expr::identifier);
    before_build_stmt_parser(expr, pattern_var, lower, params, ty, assign_target)
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Stmt, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let pattern_var = super::super::pattern_grammar::build_variable_pattern(lower);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let ty = ident.map(|name| TypeAnnot {
        span: name.span,
        kind: super::super::TypeKind::Ident { name },
        annotation_kind: None,
    });
    let params = super::super::delimited_with_cut(
        TokenKind::LParen,
        empty().to(Vec::<Param>::new()),
        TokenKind::RParen,
    );
    let assign_target = ident.map(Expr::identifier);
    build_stmt_parser(expr, pattern_var, lower, params, ty, assign_target, &[])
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
            // 旧文法で let と var が同時に候補になる位置には try 宣言も加わる。
            if before
                && expected.iter().any(|t| t == "Some(KeywordLet)")
                && expected.iter().any(|t| t == "Some(KeywordVar)")
            {
                expected.push("Some(KeywordTry)".into());
            }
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
fn statement_grammar_preserves_all_branches_defer_assignment_and_error_spans() {
    for input in [
        "let x = 1",
        "var x = 1",
        "let x: int = 1",
        "var x: Int = 1",
        "let f() = 1",
        "x =  1",
        "defer x =  1",
        "defer (x)",
        "expect x",
        "require x",
        "x",
        "あ =  1",
        "defer あ =  1",
        "let = 1",
        "var",
        "x = ",
        "defer x = ",
        "expect",
        "require",
        "defer",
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
                TokenKind::ColonAssign,
                TokenKind::Assign,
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
fn statement_ast_preserves_declarations_assignments_defer_and_spans() {
    for input in [
        "let x = 1",
        "var x = 1",
        "let x: int = 1",
        "var x: Int = 1",
        "let f() = 1",
        "x =  1",
        "defer x =  1",
        "defer (x)",
        "expect x",
        "require x",
        "x",
        "あ =  1",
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
        assert_eq!(serde_json::to_value(ast.unwrap()).unwrap(), expected.1);
    }
}
#[test]
fn recursive_statements_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "defer ".to_string() + &"(".repeat(depth) + "あ" + &")".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0);
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input = "defer x =  (1)";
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
                    let n = start.elapsed().as_nanos();
                    if before {
                        a.push(n)
                    } else {
                        b.push(n)
                    }
                }
            }
            eprintln!("statements fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn statement_branches_match_baseline_ast_and_construction_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let tokenize = |input: &str| {
                let mut tokens = token_stream(input);
                assert_eq!(tokens.last().map(|token| token.0), Some(TokenKind::EndOfFile));
                tokens.pop();
                tokens
            };
            // End adapters belong only to this extra harness. Original grammar/tests stay intact.
            let parse_raw = |input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool| {
                let stream = Stream::from_iter(input.len()..input.len(), tokens.iter().cloned());
                if before {
                    fixture_before(input).then_ignore(end()).parse_recovery(stream)
                } else {
                    fixture_current(input).then_ignore(end()).parse_recovery(stream)
                }
            };
            let parse = |input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool| {
                let (ast, errors) = parse_raw(input, tokens, before);
                let errors: Vec<_> = errors.into_iter().map(|error| {
                    let mut expected: Vec<_> = error.expected().map(|token| format!("{token:?}")).collect();
                    expected.sort();
                    (error.span(), format!("{:?}", error.reason()), expected, error.found().copied(), error.label())
                }).collect();
                (ast.is_some(), serde_json::to_value(ast).unwrap(), errors)
            };
            let controls: serde_json::Value = serde_json::from_str(r####"[{"label":"let","source":"let x=1","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":4,"end":5}},"span":{"start":4,"end":5}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":6,"end":7}},"type_annotation":null},"span":{"start":0,"end":7}}},"span":{"start":0,"end":7}}},{"label":"var","source":"var y=2","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":4,"end":5}},"span":{"start":4,"end":5}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":6,"end":7}},"type_annotation":null},"span":{"start":0,"end":7}}},"span":{"start":0,"end":7}}},{"label":"typed-let","source":"let x:Int=1","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"x","span":{"start":4,"end":5}},"span":{"start":4,"end":5}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":10,"end":11}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":6,"end":9}}},"span":{"start":6,"end":9}}},"span":{"start":0,"end":11}}},"span":{"start":0,"end":11}}},{"label":"typed-var","source":"var y:Int=2","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"var","pattern":{"kind":{"kind":"var","name":"y","span":{"start":4,"end":5}},"span":{"start":4,"end":5}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}},"span":{"start":10,"end":11}},"type_annotation":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":6,"end":9}}},"span":{"start":6,"end":9}}},"span":{"start":0,"end":11}}},"span":{"start":0,"end":11}}},{"label":"local-function","source":"let f()=1","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":4,"end":5}},"span":{"start":4,"end":5}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":null,"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":8,"end":9}}},"span":{"start":4,"end":9}},"type_annotation":null},"span":{"start":0,"end":9}}},"span":{"start":0,"end":9}}},{"label":"typed-local-function","source":"let f()->Int=1","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"f","span":{"start":4,"end":5}},"span":{"start":4,"end":5}},"value":{"kind":{"kind":"lambda","params":[],"ret_type":{"kind":{"kind":"ident","name":{"name":"Int","span":{"start":9,"end":12}}},"span":{"start":9,"end":12}},"body":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":13,"end":14}}},"span":{"start":4,"end":14}},"type_annotation":null},"span":{"start":0,"end":14}}},"span":{"start":0,"end":14}}},{"label":"expect","source":"expect 1","expected_ast":{"kind":{"kind":"expect","condition":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":7,"end":8}}},"span":{"start":0,"end":8}}},{"label":"require","source":"require 値","expected_ast":{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":8,"end":11}},"span":{"start":8,"end":11}}},"span":{"start":0,"end":11}}},{"label":"defer-assignment","source":"defer x= 1","expected_ast":{"kind":{"kind":"defer","expr":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":6,"end":7}},"span":{"start":6,"end":7}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":9,"end":10}}},"span":{"start":6,"end":10}}},"span":{"start":0,"end":10}}},{"label":"defer-expression","source":"defer 値","expected_ast":{"kind":{"kind":"defer","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":6,"end":9}},"span":{"start":6,"end":9}}},"span":{"start":0,"end":9}}},{"label":"assignment","source":"x= 1","expected_ast":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"x","span":{"start":0,"end":1}},"span":{"start":0,"end":1}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":3,"end":4}}},"span":{"start":0,"end":4}}},{"label":"expression","source":"値","expected_ast":{"kind":{"kind":"expr","expr":{"kind":{"kind":"identifier","name":"値","span":{"start":0,"end":3}},"span":{"start":0,"end":3}}},"span":{"start":0,"end":3}}},{"label":"unicode-let","source":"let 値=1","expected_ast":{"kind":{"kind":"decl","decl":{"attrs":[],"visibility":"private","kind":{"kind":"let","pattern":{"kind":{"kind":"var","name":"値","span":{"start":4,"end":7}},"span":{"start":4,"end":7}},"value":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}},"span":{"start":8,"end":9}},"type_annotation":null},"span":{"start":0,"end":9}}},"span":{"start":0,"end":9}}},{"label":"unicode-assignment","source":"値= 次","expected_ast":{"kind":{"kind":"assign","target":{"kind":{"kind":"identifier","name":"値","span":{"start":0,"end":3}},"span":{"start":0,"end":3}},"value":{"kind":{"kind":"identifier","name":"次","span":{"start":5,"end":8}},"span":{"start":5,"end":8}}},"span":{"start":0,"end":8}}},{"label":"recursive-1","source":"expect (値)","expected_ast":{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":8,"end":11}},"span":{"start":8,"end":11}}},"span":{"start":0,"end":12}}},{"label":"recursive-2","source":"expect ((値))","expected_ast":{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":9,"end":12}},"span":{"start":9,"end":12}}},"span":{"start":0,"end":14}}},{"label":"recursive-4","source":"expect ((((値))))","expected_ast":{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":11,"end":14}},"span":{"start":11,"end":14}}},"span":{"start":0,"end":18}}},{"label":"recursive-8","source":"expect ((((((((値))))))))","expected_ast":{"kind":{"kind":"expect","condition":{"kind":{"kind":"identifier","name":"値","span":{"start":15,"end":18}},"span":{"start":15,"end":18}}},"span":{"start":0,"end":26}}},{"label":"long-identifier-recursive-8","source":"require ((((((((値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値))))))))","expected_ast":{"kind":{"kind":"require","condition":{"kind":{"kind":"identifier","name":"値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値","span":{"start":16,"end":784}},"span":{"start":16,"end":784}}},"span":{"start":0,"end":792}}}]"####).unwrap();
            for control in controls.as_array().unwrap() {
                let input = control["source"].as_str().unwrap();
                let tokens = tokenize(input);
                let old = parse(input, &tokens, true);
                let current = parse(input, &tokens, false);
                assert!(old.0 && old.2.is_empty(), "{}: {old:?}", control["label"]);
                assert_eq!(old.1, control["expected_ast"], "{}", control["label"]);
                assert_eq!(current, old, "{}", control["label"]);
                eprintln!("PTSR_AFFECTED_CONTROL {}", serde_json::json!({"fixture":"current-statement","label":control["label"],"old":old.1,"current":current.1,"errors":old.2}));
            }
            let input = controls[0]["source"].as_str().unwrap();
            let original_tokens = token_stream(input);
            let original_old = outcome(input, &original_tokens, true);
            let original_current = outcome(input, &original_tokens, false);
            assert_eq!(original_old, original_current);
            eprintln!("PTSR_AFFECTED_EOF {}", serde_json::json!({"fixture":"current-statement","old":original_old,"current":original_current}));
            let mut extra = tokenize(input);
            extra.push((TokenKind::Unknown, input.len()..input.len()));
            let rejected = parse(input, &extra, true);
            assert!(!rejected.2.is_empty());
            // `let` の後は `else` も続けられるため、期待されるトークンに増えた分だけを除く。
            let mut current_rejected = parse(input, &extra, false);
            for error in &mut current_rejected.2 {
                assert!(error.2.iter().any(|token| token == "Some(KeywordElse)"), "{error:?}");
                error.2.retain(|token| token != "Some(KeywordElse)");
            }
            assert_eq!(current_rejected, rejected);
            eprintln!("PTSR_AFFECTED_EXTRA {}", serde_json::json!({"fixture":"current-statement","old":rejected}));
            let cases: serde_json::Value = serde_json::from_str(r####"[{"case":"normal","source":"let f()->Int=1","valid":true},{"case":"invalid","source":"defer x= ","valid":false},{"case":"long","source":"require ((((((((値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値値))))))))","valid":true}]"####).unwrap();
            for case in cases.as_array().unwrap() {
                let label = case["case"].as_str().unwrap();
                let input = case["source"].as_str().unwrap();
                let valid = case["valid"].as_bool().unwrap();
                let tokens = tokenize(input);
                let expected = parse(input, &tokens, true);
                assert_eq!(parse(input, &tokens, false), expected, "{label}");
                if valid { assert!(expected.0 && expected.2.is_empty(), "{label}: {expected:?}"); }
                else { assert!(!expected.2.is_empty(), "{label}"); }
                let mut before_ns = Vec::new();
                let mut current_ns = Vec::new();
                let mut before_checksum = 0usize;
                let mut current_checksum = 0usize;
                let mut before_parse_count = 0usize;
                let mut current_parse_count = 0usize;
                for before in [true, false] { std::hint::black_box(parse_raw(input, &tokens, before)); }
                for round in 0..5 {
                    for before in [round % 2 == 0, round % 2 != 0] {
                        let start = std::time::Instant::now();
                        let mut checksum = 0usize;
                        for _ in 0..20 {
                            let (ast, errors) = parse_raw(input, &tokens, before);
                            checksum += 1 + errors.len() + ast.as_ref().map_or(0, |ast| 1 + ast.span.end as usize);
                            std::hint::black_box((ast, errors));
                        }
                        let nanos = start.elapsed().as_nanos();
                        if before { before_ns.push(nanos); before_checksum += checksum; before_parse_count += 20; }
                        else { current_ns.push(nanos); current_checksum += checksum; current_parse_count += 20; }
                    }
                }
                assert_eq!(before_checksum, current_checksum);
                assert!(before_checksum > 0);
                eprintln!("PTSR_AFFECTED_TIMING {}", serde_json::json!({"fixture":"current-statement","case":label,"iterations":20,"rounds":5,"before_ns":before_ns,"current_ns":current_ns,"before_parse_count":before_parse_count,"current_parse_count":current_parse_count,"before_checksum":before_checksum,"current_checksum":current_checksum,"has_ast":expected.0,"errors":expected.2.len(),"input_bytes":input.len(),"input_tokens":tokens.len(),"json_and_full_assertions_outside_clock":true,"affected_measurement":"current_ns"}));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
