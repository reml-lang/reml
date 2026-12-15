use super::*;
use chumsky::stream::Stream;

fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, EffectDecl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list = super::super::attribute_grammar::build_attribute_parser(expr, ident).repeated();
    let operation_keyword = super::super::identifiers::build_context_keyword(
        lower,
        "operation",
        TokenKind::KeywordOperation,
    );
    let thread_operation_keyword_ident =
        super::super::identifiers::build_thread_operation_keyword_ident;
    let effect_operation_name = ident.or(thread_operation_keyword_ident());
    let effect_operation = attr_list
        .clone()
        .then_ignore(operation_keyword)
        .then(effect_operation_name)
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser.clone().cut())
                .or_not(),
        )
        .map_with_span(
            |((attrs, name), signature), span: Range<usize>| OperationDecl {
                attrs,
                name,
                signature,
                span: range_to_span(span),
            },
        );

    let effect_body = delimited_with_cut(
        TokenKind::LBrace,
        effect_operation.repeated().at_least(1),
        TokenKind::RBrace,
    );

    let effect_decl_raw = just(TokenKind::KeywordEffect)
        .ignore_then(ident)
        .then(
            just(TokenKind::Colon)
                .ignore_then(ident)
                .then(effect_body.clone())
                .or_not(),
        )
        .map_with_span(|(name, detail), span: Range<usize>| {
            let (tag, operations) = match detail {
                Some((tag, operations)) => (Some(tag), operations),
                None => (None, Vec::new()),
            };
            EffectDecl {
                attrs: Vec::new(),
                span: range_to_span(span.clone()),
                name,
                tag,
                operations,
            }
        });
    attr_list
        .clone()
        .then(effect_decl_raw)
        .map(|(attrs, mut effect)| {
            effect.attrs = attrs;
            effect
        })
}
fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, EffectDecl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let type_parser =
        super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr);
    let attr_list = super::super::attribute_grammar::build_attribute_parser(expr, ident).repeated();
    let operation_keyword = super::super::identifiers::build_context_keyword(
        lower,
        "operation",
        TokenKind::KeywordOperation,
    );
    let thread_operation_keyword_ident =
        super::super::identifiers::build_thread_operation_keyword_ident;

    let effect_operation_name = build_operation_name(ident, thread_operation_keyword_ident());
    let effect_operation = build_operation(
        &attr_list,
        operation_keyword,
        effect_operation_name,
        &type_parser,
    );
    let effect_body = build_effect_body(effect_operation);
    let effect_decl_raw = build_effect_declaration(ident, &effect_body);
    build_attributed_effect(&attr_list, effect_decl_raw)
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
fn observe<P: ChumskyParser<TokenKind, EffectDecl, Error = Simple<TokenKind>>>(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    parser: P,
) -> Outcome {
    let (ast, errors) = parser.parse_recovery(Stream::from_iter(
        input.len()..input.len(),
        tokens.iter().cloned(),
    ));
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
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}

#[test]
fn effect_declaration_grammar_preserves_operation_names_cuts_and_optional_details() {
    for input in [
        "effect IO",
        "@tag effect IO",
        "effect IO:Tag{operation read}",
        "effect IO:Tag{operation read:Int}",
        "effect IO:Tag{@tag operation read:Int operation write:Int}",
        "effect IO:Tag{operation spawn operation join operation cancel}",
        "effect IO:Tag{operation read:Bag<Int>}",
        "effect IO:Tag{}",
        "effect IO:Tag",
        "effect IO:",
        "effect IO:Tag{operation}",
        "effect IO:Tag{operation read:}",
        "effect IO:Tag{operation read:Int;}",
        "effect IO:Tag{read:Int}",
        "effect IO{}",
        "effect 1",
        "effect",
        "@tag(1) effect IO:Tag{operation read}",
        "effect IO:Tag{operation read:(Int,Int)}",
        "effect IO:Tag{operation read:Int->Int}",
        "effect IO:Tag{operation read}",
        "effect あ:Tag{operation あ:Int}",
        "effect IO:Tag{operation read:Int",
        "pub effect IO",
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
                TokenKind::StringLiteral,
                TokenKind::LBrace,
                TokenKind::Semicolon,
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
fn effect_declaration_ast_preserves_metadata_tags_and_empty_operations() {
    for input in [
        "effect IO",
        "@tag effect IO",
        "effect IO:Tag{operation read}",
        "effect IO:Tag{operation read:Int}",
        "effect IO:Tag{@tag operation read:Int operation write:Int}",
        "effect IO:Tag{operation spawn operation join operation cancel}",
        "effect IO:Tag{operation read:Bag<Int>}",
        "@tag(1) effect IO:Tag{operation read}",
        "effect IO:Tag{operation read:(Int,Int)}",
        "effect IO:Tag{operation read:Int->Int}",
        "effect あ:Tag{operation あ:Int}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
    }
}
#[test]
fn recursive_effect_types_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "effect IO:Tag{operation read:".to_string()
                    + &"Bag<".repeat(depth)
                    + "Int"
                    + &">".repeat(depth)
                    + "}";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0, "{input}: {expected:?}");
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input = "@tag effect IO:Tag{@tag operation read:Bag<Int> operation write:Int}";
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
            eprintln!(
                "effect_declarations fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
