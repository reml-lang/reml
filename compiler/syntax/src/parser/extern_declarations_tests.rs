use super::super::TypeAnnot;
use super::*;
use chumsky::stream::Stream;

fn before_build_extern_item<'src, A, V, S>(
    attr_list: &A,
    visibility: &V,
    extern_fn_signature: &S,
) -> impl ChumskyParser<TokenKind, ExternItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(visibility.clone())
        .then(extern_fn_signature.clone())
        .then_ignore(just(TokenKind::Semicolon))
        .map_with_span(
            |((attrs, visibility), signature), span: Range<usize>| ExternItem {
                attrs,
                visibility,
                signature,
                span: range_to_span(span),
            },
        )
}
fn before_build_extern_block<'src, F>(
    extern_fn_decl: &F,
) -> impl ChumskyParser<TokenKind, Vec<ExternItem>, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, ExternItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        extern_fn_decl.clone().cut().repeated().at_least(1),
        TokenKind::RBrace,
    )
}
fn before_build_extern_declaration<'src, V, A, B, F>(
    visibility: &V,
    abi_literal: A,
    extern_block: &B,
    extern_fn_decl: &F,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    A: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Vec<ExternItem>, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, ExternItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(
            just(TokenKind::KeywordExtern)
                .ignore_then(abi_literal)
                .then(choice((
                    extern_block.clone(),
                    extern_fn_decl.clone().map(|item| vec![item]),
                ))),
        )
        .map_with_span(|(visibility, (abi, functions)), span: Range<usize>| Decl {
            attrs: Vec::new(),
            visibility,
            span: range_to_span(span.clone()),
            kind: DeclKind::Extern {
                abi,
                functions,
                span: range_to_span(span),
            },
        })
}
fn before_build_abi_literal(
    source: &str,
) -> impl ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Clone + '_ {
    just(TokenKind::StringLiteral)
        .map_with_span(move |_, span: Range<usize>| parse_string_literal_value(source, span))
}
fn fixture_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr)
}
fn fixture_extern_signature<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let qualified_name = super::super::name_paths::build_qualified_name(ident, separator, tail);
    let type_parser = fixture_type(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let pattern = choice((
        super::super::declaration_leaves::build_receiver_pattern(),
        super::super::pattern_grammar::build_variable_pattern(lower),
    ));
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params_with_varargs = super::super::declaration_parameters::build_extern_parameters(&param);
    let generic = super::super::declaration_generics::build_generic_parameter(ident, &type_parser);
    let generic = super::super::declaration_generics::build_generic_parameters(generic);
    let parse_function_generics =
        super::super::declaration_generics::build_function_generics(&generic);
    let reference = super::super::declaration_generics::build_trait_reference(&type_parser);
    let bound = super::super::declaration_generics::build_type_bound(&type_parser, &reference);
    let predicate = super::super::declaration_generics::build_where_predicate(bound, &reference);
    let where_clause = super::super::declaration_generics::build_where_clause(&predicate);
    let effect_annotation = super::super::declaration_leaves::build_effect_annotation(ident);
    let async_flag = super::super::declaration_leaves::build_async_flag();
    let unsafe_flag = super::super::declaration_leaves::build_unsafe_flag();
    let prefix = super::super::declaration_signatures::build_function_prefix(
        async_flag,
        unsafe_flag,
        qualified_name,
    );
    super::super::declaration_signatures::build_function_signature(
        prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let attrs = super::super::attribute_grammar::build_attribute_parser(expr, ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let signature = fixture_extern_signature(source);
    let item = before_build_extern_item(&attrs, &visibility, &signature);
    let block = before_build_extern_block(&item);
    let abi = before_build_abi_literal(source);
    let raw = before_build_extern_declaration(&visibility, abi, &block, &item);
    super::super::value_declarations::build_attributed_declaration(&attrs, &raw)
}

fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let attrs = super::super::attribute_grammar::build_attribute_parser(expr, ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let signature = fixture_extern_signature(source);
    let item = build_extern_item(&attrs, &visibility, &signature);
    let block = build_extern_block(&item);
    let abi = build_abi_literal(source);
    let raw = build_extern_declaration(&visibility, abi, &block, &item);
    super::super::value_declarations::build_attributed_declaration(&attrs, &raw)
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
fn observe<P: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>>>(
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
fn extern_grammar_preserves_single_and_block_forms_semicolons_and_errors() {
    for input in [
        "extern \"C\" fn f();",
        "pub extern \"C\" pub fn f(x:Int)->Int;",
        "extern \"C\" {fn a();fn b(x:Int,...)->Int;}",
        "@tag extern \"C\" { @mark pub unsafe fn f();}",
        "extern \"\" fn f();",
        "extern \"日\\n本\" fn あ();",
        "extern",
        "extern \"C\"",
        "extern \"C\" {}",
        "extern \"C\" {",
        "extern \"C\" {fn f()}",
        "extern \"C\" fn f()",
        "extern \"C\" fn f(x:);",
        "extern \"C\" fn f(x,);",
        "extern \"C\" fn f(...);",
        "extern \"C\" fn f(x:Int,...);",
        "extern \"C\" {fn f();};",
        "extern \"C\" { fn f(); fn }",
        "extern 1 fn f();",
        "extern \"C\" fn A.new();",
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
                TokenKind::Semicolon,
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
fn extern_ast_preserves_abi_metadata_visibility_and_varargs() {
    for input in [
        "extern \"C\" fn f();",
        "pub extern \"C\" pub fn f(x:Int)->Int;",
        "extern \"C\" {fn a();fn b(x:Int,...)->Int;}",
        "@tag extern \"C\" { @mark pub unsafe fn f();}",
        "extern \"日\\n本\" fn あ();",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
    }
}
#[test]
fn recursive_extern_types_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let ty = "Ptr<".repeat(depth) + "Int" + &"> ".repeat(depth);
                let input = "extern \"C\" fn f(x:".to_string() + &ty + ")->" + &ty + ";";
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0, "{input}: {expected:?}");
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input =
                "@tag pub extern \"C\" {@mark pub unsafe fn f(x:Ptr<Int>,y:Int,...)->Int;fn g();}";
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
                "extern_declarations fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}
