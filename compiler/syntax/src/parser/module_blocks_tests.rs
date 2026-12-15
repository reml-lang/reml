use super::*;
use chumsky::stream::Stream;

fn before_build_module_block<'src, V, M, R>(
    visibility: &V,
    module_path: M,
    module_item: &R,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    M: ChumskyParser<TokenKind, (ModulePath, Span), Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(just(TokenKind::KeywordModule).ignore_then(module_path))
        .then(delimited_with_cut(
            TokenKind::LBrace,
            module_item.clone().repeated(),
            TokenKind::RBrace,
        ))
        .map_with_span(
            move |((visibility, (path, _)), items), span: Range<usize>| Decl {
                attrs: Vec::new(),
                visibility,
                span: range_to_span(span.clone()),
                kind: DeclKind::Module(ModuleDecl {
                    path,
                    body: collect_module_body(items),
                    span: range_to_span(span),
                }),
            },
        )
}
fn before_build_attributed_module_block<'src, A, D>(
    attr_list: &A,
    module_block_decl_raw: D,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    D: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(module_block_decl_raw)
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                decl.attrs = attrs;
            }
            decl
        })
        .map(ModuleItem::Decl)
}
fn fixture_before<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let segment = super::super::module_paths::build_module_path_segment(source);
    let root = super::super::module_paths::build_module_path_root(segment);
    let hself = super::super::module_paths::build_module_path_self();
    let hsuper = super::super::module_paths::build_module_path_super();
    let hid = super::super::module_paths::build_module_path_head_ident(source);
    let head = super::super::module_paths::build_module_path_head(hself, hsuper, hid);
    let relative = super::super::module_paths::build_module_path_relative(head, segment);
    let module_path = choice((root, relative));
    recursive(move |module_item| {
        let module_block_decl_raw =
            before_build_module_block(&visibility, module_path, &module_item);
        let module_block_decl =
            before_build_attributed_module_block(&attr_list, module_block_decl_raw);
        choice((module_block_decl, expr.clone().map(ModuleItem::Expr)))
    })
}
fn fixture_current<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let attr_list =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let visibility = super::super::declaration_leaves::build_visibility();
    let segment = super::super::module_paths::build_module_path_segment(source);
    let root = super::super::module_paths::build_module_path_root(segment);
    let hself = super::super::module_paths::build_module_path_self();
    let hsuper = super::super::module_paths::build_module_path_super();
    let hid = super::super::module_paths::build_module_path_head_ident(source);
    let head = super::super::module_paths::build_module_path_head(hself, hsuper, hid);
    let relative = super::super::module_paths::build_module_path_relative(head, segment);
    let module_path = choice((root, relative));
    recursive(move |module_item| {
        let module_block_decl_raw = build_module_block(&visibility, module_path, &module_item);
        let module_block_decl = build_attributed_module_block(&attr_list, module_block_decl_raw);
        choice((module_block_decl, expr.clone().map(ModuleItem::Expr)))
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
fn observe<P: ChumskyParser<TokenKind, ModuleItem, Error = Simple<TokenKind>>>(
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
    (
        ast.is_some(),
        serde_json::to_value(ast.map(|item| match item {
            ModuleItem::Decl(decl) => serde_json::to_value(decl).unwrap(),
            ModuleItem::Expr(expr) => serde_json::to_value(expr).unwrap(),
            _ => panic!("fixture外item"),
        }))
        .unwrap(),
        errors,
    )
}
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool) -> Outcome {
    if before {
        observe(input, tokens, fixture_before(input))
    } else {
        observe(input, tokens, fixture_current(input))
    }
}

#[test]
fn module_block_grammar_preserves_cuts_metadata_and_recursive_prefix_errors() {
    for input in [
        "module A{}",
        "pub module A.B{}",
        "@tag module A{1}",
        "module A{module B{2}3}",
        "module ::A.B{}",
        "module self.A{}",
        "module super.super.A{}",
        "module A",
        "module A{",
        "module A{module B{",
        "module A{1",
        "module A{{}",
        "module 1{}",
        "module A=1",
        "module A{};",
        "@tag pub module A{}",
        "module A{module B{} module C{1}}",
        "module A{module B}",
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
                TokenKind::KeywordModule,
                TokenKind::LBrace,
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
fn module_block_ast_preserves_fields_paths_item_membership_and_metadata() {
    for input in [
        "module A{}",
        "pub module A.B{}",
        "@tag module A{1}",
        "module A{module B{2}3}",
        "module ::A.B{}",
        "module self.A{}",
        "module super.super.A{}",
        "@tag pub module A{}",
        "module A{module B{} module C{1}}",
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false), expected);
    }
}
#[test]
fn recursive_module_blocks_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "module A{".repeat(depth) + "1" + &"}".repeat(depth);
                let tokens = token_stream(&input);
                let expected = outcome(&input, &tokens, true);
                assert!(expected.0, "{input}: {expected:?}");
                assert_eq!(outcome(&input, &tokens, false), expected);
            }
            let input = "@tag pub module A.B{module C{1}module D{2}3}";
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
            eprintln!("module_blocks fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
