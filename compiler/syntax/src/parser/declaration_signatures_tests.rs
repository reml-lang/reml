use super::*;
use chumsky::stream::Stream;

fn before_function_signature<'src, A, U, Q, G, R, T, E, W>(
    prefix: (A, U, Q),
    parse_function_generics: &G,
    params_with_varargs: &R,
    type_parser: &T,
    effect_annotation: &E,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    U: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    Q: ChumskyParser<TokenKind, QualifiedName, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    G: ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    R: ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
{
    let (async_flag, unsafe_flag, qualified_name) = prefix;
    async_flag
        .then(unsafe_flag)
        .then(
            just(TokenKind::KeywordFn)
                .map_with_span(move |_, span: Range<usize>| range_to_span(span)),
        )
        .then(qualified_name)
        .then(parse_function_generics.clone())
        .then(params_with_varargs.clone())
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser.clone())
                .or_not(),
        )
        .then(effect_annotation.clone().or_not())
        .then(where_clause.clone())
        .then(effect_annotation.clone().or_not())
        .map_with_span(|value, span: Range<usize>| {
            let (value, effect_after_where) = value;
            let (value, mut where_clause) = value;
            let (value, effect_before_where) = value;
            let (value, ret_type) = value;
            let (value, params_varargs) = value;
            let (value, (generics, mut inline_bounds)) = value;
            inline_bounds.append(&mut where_clause);
            let where_clause = inline_bounds;
            let (value, qualified_name) = value;
            let ((is_async, is_unsafe), fn_span) = value;
            let (params, varargs) = params_varargs;
            let effect = effect_after_where.or(effect_before_where);
            let signature_span = range_to_span(span);
            let is_qualified = qualified_name.segments.len() > 1;
            let name = qualified_name.to_ident();
            let qualified_name = if is_qualified {
                Some(qualified_name)
            } else {
                None
            };
            FunctionSignature {
                name,
                qualified_name,
                generics,
                params,
                varargs,
                ret_type,
                where_clause,
                effect,
                is_async,
                is_unsafe,
                span: Span::new(fn_span.start.min(signature_span.start), signature_span.end),
            }
        })
}
fn before_method_signature<'src, A, U, M, S, I, G, R, T, E, W>(
    prefix: (A, U, M, S, I),
    parse_function_generics: &G,
    params_with_varargs: &R,
    type_parser: &T,
    effect_annotation: &E,
    where_clause: &W,
) -> impl ChumskyParser<TokenKind, (TypeAnnot, FunctionSignature), Error = Simple<TokenKind>>
       + Clone
       + 'src
where
    A: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    U: ChumskyParser<TokenKind, bool, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    M: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone + Copy + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    G: ChumskyParser<TokenKind, (Vec<Ident>, Vec<WherePredicate>), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    R: ChumskyParser<TokenKind, (Vec<Param>, bool), Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, EffectAnnotation, Error = Simple<TokenKind>> + Clone + 'src,
    W: ChumskyParser<TokenKind, Vec<WherePredicate>, Error = Simple<TokenKind>> + Clone + 'src,
{
    let (async_flag, unsafe_flag, receiver_type, separator, ident) = prefix;
    async_flag
        .then(unsafe_flag)
        .then(
            just(TokenKind::KeywordFn)
                .map_with_span(move |_, span: Range<usize>| range_to_span(span)),
        )
        .then(receiver_type)
        .then_ignore(separator)
        .then(ident)
        .then(parse_function_generics.clone())
        .then(params_with_varargs.clone())
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser.clone())
                .or_not(),
        )
        .then(effect_annotation.clone().or_not())
        .then(where_clause.clone())
        .then(effect_annotation.clone().or_not())
        .map_with_span(|value, span: Range<usize>| {
            let (value, effect_after_where) = value;
            let (value, mut where_clause) = value;
            let (value, effect_before_where) = value;
            let (value, ret_type) = value;
            let (value, params_varargs) = value;
            let (value, (generics, mut inline_bounds)) = value;
            inline_bounds.append(&mut where_clause);
            let where_clause = inline_bounds;
            let (value, name) = value;
            let (value, receiver) = value;
            let ((is_async, is_unsafe), fn_span) = value;
            let (params, varargs) = params_varargs;
            let effect = effect_after_where.or(effect_before_where);
            let signature_span = range_to_span(span);
            let signature = FunctionSignature {
                name,
                qualified_name: None,
                generics,
                params,
                varargs,
                ret_type,
                where_clause,
                effect,
                is_async,
                is_unsafe,
                span: Span::new(fn_span.start.min(signature_span.start), signature_span.end),
            };
            (receiver, signature)
        })
}
fn before_receiver_type<'src, D, T>(
    dotted_ident: D,
    type_parser: &T,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    D: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    dotted_ident
        .then(
            type_parser
                .clone()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt))
                .or_not(),
        )
        .map_with_span(|(callee, args), span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: if let Some(args) = args {
                TypeKind::App { callee, args }
            } else {
                TypeKind::Ident { name: callee }
            },
            annotation_kind: None,
        })
}
fn before_make_function_signature(
    value: SignatureParts<FunctionPrefix>,
    span: Range<usize>,
) -> FunctionSignature {
    let (value, effect_after_where) = value;
    let (value, mut where_clause) = value;
    let (value, effect_before_where) = value;
    let (value, ret_type) = value;
    let (value, params_varargs) = value;
    let (value, (generics, mut inline_bounds)) = value;
    inline_bounds.append(&mut where_clause);
    let where_clause = inline_bounds;
    let (value, qualified_name) = value;
    let ((is_async, is_unsafe), fn_span) = value;
    let (params, varargs) = params_varargs;
    let effect = effect_after_where.or(effect_before_where);
    let signature_span = range_to_span(span);
    let is_qualified = qualified_name.segments.len() > 1;
    let name = qualified_name.to_ident();
    let qualified_name = if is_qualified {
        Some(qualified_name)
    } else {
        None
    };
    FunctionSignature {
        name,
        qualified_name,
        generics,
        params,
        varargs,
        ret_type,
        where_clause,
        effect,
        is_async,
        is_unsafe,
        span: Span::new(fn_span.start.min(signature_span.start), signature_span.end),
    }
}
fn before_make_method_signature(
    value: SignatureParts<MethodPrefix>,
    span: Range<usize>,
) -> (TypeAnnot, FunctionSignature) {
    let (value, effect_after_where) = value;
    let (value, mut where_clause) = value;
    let (value, effect_before_where) = value;
    let (value, ret_type) = value;
    let (value, params_varargs) = value;
    let (value, (generics, mut inline_bounds)) = value;
    inline_bounds.append(&mut where_clause);
    let where_clause = inline_bounds;
    let (value, name) = value;
    let (value, receiver) = value;
    let ((is_async, is_unsafe), fn_span) = value;
    let (params, varargs) = params_varargs;
    let effect = effect_after_where.or(effect_before_where);
    let signature_span = range_to_span(span);
    let signature = FunctionSignature {
        name,
        qualified_name: None,
        generics,
        params,
        varargs,
        ret_type,
        where_clause,
        effect,
        is_async,
        is_unsafe,
        span: Span::new(fn_span.start.min(signature_span.start), signature_span.end),
    };
    (receiver, signature)
}

fn fixture_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr)
}
fn fixture_before_0<'src>(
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
    let params = super::super::declaration_parameters::build_parameters(&param);
    let params_with_varargs =
        super::super::declaration_parameters::build_params_with_varargs(&params);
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
    before_function_signature(
        (async_flag, unsafe_flag, qualified_name),
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn fixture_before_1<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, (TypeAnnot, FunctionSignature), Error = Simple<TokenKind>>
       + Clone
       + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let dotted_ident = super::super::name_paths::build_dotted_ident(ident, tail);
    let type_parser = fixture_type(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let pattern = choice((
        super::super::declaration_leaves::build_receiver_pattern(),
        super::super::pattern_grammar::build_variable_pattern(lower),
    ));
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let params_with_varargs =
        super::super::declaration_parameters::build_params_with_varargs(&params);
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
    let receiver_type = before_receiver_type(dotted_ident, &type_parser);
    before_method_signature(
        (async_flag, unsafe_flag, receiver_type, separator, ident),
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn fixture_before_2<'src>(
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
    before_function_signature(
        (async_flag, unsafe_flag, qualified_name),
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn fixture_current_0<'src>(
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
    let params = super::super::declaration_parameters::build_parameters(&param);
    let params_with_varargs =
        super::super::declaration_parameters::build_params_with_varargs(&params);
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
    let prefix = build_function_prefix(async_flag, unsafe_flag, qualified_name);
    build_function_signature(
        prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn fixture_current_1<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, (TypeAnnot, FunctionSignature), Error = Simple<TokenKind>>
       + Clone
       + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let tail = super::super::identifiers::build_qualified_tail_ident(ident);
    let separator = choice((
        just(TokenKind::Dot).to(()),
        just(TokenKind::ColonColon).to(()),
    ));
    let dotted_ident = super::super::name_paths::build_dotted_ident(ident, tail);
    let type_parser = fixture_type(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    let pattern = choice((
        super::super::declaration_leaves::build_receiver_pattern(),
        super::super::pattern_grammar::build_variable_pattern(lower),
    ));
    let param =
        super::super::declaration_parameters::build_parameter(&pattern, &type_parser, &expr);
    let params = super::super::declaration_parameters::build_parameters(&param);
    let params_with_varargs =
        super::super::declaration_parameters::build_params_with_varargs(&params);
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
    let receiver_type = build_receiver_type(dotted_ident, &type_parser);
    let prefix = build_method_prefix(async_flag, unsafe_flag, receiver_type, separator, ident);
    build_method_signature(
        prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
}
fn fixture_current_2<'src>(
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
    let prefix = build_function_prefix(async_flag, unsafe_flag, qualified_name);
    build_function_signature(
        prefix,
        &parse_function_generics,
        &params_with_varargs,
        &type_parser,
        &effect_annotation,
        &where_clause,
    )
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
fn observe<O: serde::Serialize, P: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>>>(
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
fn outcome(input: &str, tokens: &[(TokenKind, Range<usize>)], before: bool, mode: u8) -> Outcome {
    match (before, mode) {
        (true, 0) => observe(input, tokens, fixture_before_0(input)),
        (true, 1) => observe(input, tokens, fixture_before_1(input)),
        (true, _) => observe(input, tokens, fixture_before_2(input)),
        (false, 0) => observe(input, tokens, fixture_current_0(input)),
        (false, 1) => observe(input, tokens, fixture_current_1(input)),
        (false, _) => observe(input, tokens, fixture_current_2(input)),
    }
}
#[test]
fn function_method_and_extern_signatures_preserve_ast_and_error_spans() {
    for mode in 0..=2 {
        let inputs = if mode == 1 {
            vec![
                "fn Int::run()",
                "fn Bag<T>::get(self)",
                "async unsafe fn Bag<T>::get(self, x:Int)->Int !{io} where T:Show !{mut}",
                "fn 整数::実行()",
                "fn Int::",
                "fn Bag<>::get()",
                "fn Int.get()",
                "fn Int::run(x:)",
                "fn Int::run(,)",
                "fn Bag<T>::get<T:Show>() where T: Eq",
                "fn Bag<T>::get() !{io}",
            ]
        } else {
            vec![
                "fn run()",
                "fn Foo::run()",
                "fn あ()",
                "async unsafe fn run<T:Show>(x:Int=1)->Int !{io} where T:Eq !{mut}",
                "fn run<T>() where T:Show",
                "fn run() !{io}",
                "fn run() where Show !{mut}",
                "fn run(...)",
                "fn run(x:Int,...)",
                "fn run(x,)",
                "fn run(x,y,)",
                "fn run<T:()>()",
                "fn run<T:",
                "fn run(",
                "fn run(x:)",
                "fn run()->",
                "fn run() !{",
                "fn run() where T:",
                "fn run::",
                "unsafe async fn run()",
            ]
        };
        for input in inputs {
            let tokens = token_stream(input);
            assert_eq!(
                outcome(input, &tokens, false, mode),
                outcome(input, &tokens, true, mode),
                "{mode} {input}"
            );
            for n in 0..=tokens.len() {
                assert_eq!(
                    outcome(input, &tokens[..n], false, mode),
                    outcome(input, &tokens[..n], true, mode),
                    "{mode} {input} prefix {n}"
                );
                for tag in [
                    TokenKind::Identifier,
                    TokenKind::Arrow,
                    TokenKind::ColonColon,
                    TokenKind::RParen,
                    TokenKind::Unknown,
                ] {
                    let mut altered = tokens[..n].to_vec();
                    altered.push((tag, input.len()..input.len()));
                    assert_eq!(
                        outcome(input, &altered, false, mode),
                        outcome(input, &altered, true, mode),
                        "{mode} {input} altered {n} {tag:?}"
                    );
                }
            }
        }
    }
}
#[test]
fn signature_ast_preserves_bound_order_effect_precedence_and_spans() {
    let name = Ident {
        name: "実行".into(),
        span: Span::new(6, 12),
    };
    let qualified = QualifiedName {
        segments: vec![
            Ident {
                name: "場所".into(),
                span: Span::new(1, 5),
            },
            name.clone(),
        ],
        span: Span::new(1, 12),
    };
    let ty = TypeAnnot {
        kind: TypeKind::Ident { name: name.clone() },
        span: name.span,
        annotation_kind: None,
    };
    let inline = WherePredicate::Trait {
        trait_ref: super::super::TraitRef::from_type_annotation(&ty).unwrap(),
    };
    let extra = WherePredicate::TypeBound {
        target: ty.clone(),
        bounds: vec![super::super::TraitRef::from_type_annotation(&ty).unwrap()],
        span: Span::new(14, 22),
    };
    let before = EffectAnnotation {
        tags: vec![Ident {
            name: "io".into(),
            span: Span::new(20, 22),
        }],
        span: Span::new(18, 23),
    };
    let after = EffectAnnotation {
        tags: vec![Ident {
            name: "mut".into(),
            span: Span::new(31, 34),
        }],
        span: Span::new(29, 35),
    };
    for is_qualified in [false, true] {
        for effects in [
            (None, None),
            (Some(before.clone()), None),
            (None, Some(after.clone())),
            (Some(before.clone()), Some(after.clone())),
        ] {
            let qual = if is_qualified {
                qualified.clone()
            } else {
                QualifiedName {
                    segments: vec![name.clone()],
                    span: name.span,
                }
            };
            let value = (((true, false), Span::new(4, 6)), qual);
            let value = (value, (vec![name.clone()], vec![inline.clone()]));
            let value = (value, (vec![], false));
            let value = (value, Some(ty.clone()));
            let value = (value, effects.0.clone());
            let value = (value, vec![extra.clone()]);
            let value = (value, effects.1.clone());
            let expected = before_make_function_signature(value.clone(), 0..40);
            let current = make_function_signature(value, 0..40);
            assert_eq!(current.span, Span::new(0, 40));
            assert_eq!(current.qualified_name.is_some(), is_qualified);
            assert_eq!(current.where_clause.len(), 2);
            assert_eq!(
                serde_json::to_value(&current).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
            let value = ((((true, false), Span::new(4, 6)), ty.clone()), name.clone());
            let value = (value, (vec![name.clone()], vec![inline.clone()]));
            let value = (value, (vec![], false));
            let value = (value, Some(ty.clone()));
            let value = (value, effects.0.clone());
            let value = (value, vec![extra.clone()]);
            let value = (value, effects.1.clone());
            assert_eq!(
                serde_json::to_value(make_method_signature(value.clone(), 0..40)).unwrap(),
                serde_json::to_value(before_make_method_signature(value, 0..40)).unwrap()
            );
        }
    }
    for (mode, input) in [
        (0, "fn run<T:Show>(x:Int)->Int !{io} where T:Eq !{mut}"),
        (1, "fn Bag<T>::get(self)"),
        (2, "fn run(x:Int,...)"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true, mode);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false, mode), expected);
    }
}
#[test]
fn recursive_signatures_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 2, 4, 6] {
                let input = "fn run(x:".to_string()
                    + &"Bag<".repeat(depth)
                    + "Int"
                    + &"> ".repeat(depth)
                    + ")->Int";
                let tokens = token_stream(&input);
                for mode in [0, 2] {
                    let expected = outcome(&input, &tokens, true, mode);
                    assert!(expected.0);
                    assert_eq!(outcome(&input, &tokens, false, mode), expected);
                }
            }
            let input = "fn run<T:Show>(x:Int)->Int !{io} where T:Eq";
            let tokens = token_stream(input);
            let expected = outcome(input, &tokens, true, 0);
            assert!(expected.0);
            let mut a = Vec::new();
            let mut b = Vec::new();
            for round in 0..5 {
                for before in [round % 2 == 0, round % 2 != 0] {
                    let start = std::time::Instant::now();
                    for _ in 0..100 {
                        let result = outcome(input, &tokens, before, 0);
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
            eprintln!("signatures fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");
        })
        .unwrap()
        .join()
        .unwrap();
}
