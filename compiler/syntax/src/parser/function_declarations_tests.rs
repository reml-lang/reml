use super::*;
use chumsky::stream::Stream;

type FixtureGrammars<F, D, M> = (F, D, M);

trait FixtureParser<O>: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>> + Clone {}
impl<P, O> FixtureParser<O> for P where
    P: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>> + Clone
{
}

fn before_build_function_core<'src, V, S, B>(
    visibility: &V,
    fn_signature: &S,
    fn_body: &B,
    streaming_state_success_fn: StreamingState,
) -> impl ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(fn_signature.clone())
        .then(fn_body.clone())
        .map(move |((visibility, signature), body)| {
            let function_span = Span::new(signature.span.start, body.span().end);
            record_streaming_success(&streaming_state_success_fn, function_span);
            Function {
                name: signature.name.clone(),
                qualified_name: signature.qualified_name.clone(),
                visibility,
                generics: signature.generics.clone(),
                params: signature.params.clone(),
                body,
                ret_type: signature.ret_type.clone(),
                where_clause: signature.where_clause.clone(),
                effect: signature.effect.clone(),
                is_async: signature.is_async,
                is_unsafe: signature.is_unsafe,
                span: function_span,
                attrs: Vec::new(),
            }
        })
}
fn before_build_attributed_function<'src, A, F>(
    attr_list: &A,
    fn_core: &F,
) -> impl ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    F: ChumskyParser<TokenKind, Function, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(fn_core.clone())
        .map(|(attrs, mut function)| {
            if !attrs.is_empty() {
                function.attrs = attrs;
            }
            function
        })
}
fn before_build_function_declaration<'src, V, S>(
    visibility: &V,
    fn_signature: &S,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, FunctionSignature, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(fn_signature.clone())
        .then_ignore(just(TokenKind::Semicolon).or_not())
        .map_with_span(|(visibility, signature), span: Range<usize>| Decl {
            attrs: Vec::new(),
            visibility,
            span: range_to_span(span),
            kind: DeclKind::Fn { signature },
        })
}
fn before_build_method_core<'src, V, S, B>(
    visibility: &V,
    method_signature: &S,
    fn_body: B,
    streaming_state_success_method: StreamingState,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    V: ChumskyParser<TokenKind, Visibility, Error = Simple<TokenKind>> + Clone + 'src,
    S: ChumskyParser<TokenKind, (TypeAnnot, FunctionSignature), Error = Simple<TokenKind>>
        + Clone
        + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    visibility
        .clone()
        .then(method_signature.clone())
        .then(fn_body)
        .map_with_span(
            move |((visibility, (receiver, signature)), body), span: Range<usize>| {
                let function_span = Span::new(signature.span.start, body.span().end);
                record_streaming_success(&streaming_state_success_method, function_span);
                let function = Function {
                    name: signature.name.clone(),
                    qualified_name: signature.qualified_name.clone(),
                    visibility,
                    generics: signature.generics.clone(),
                    params: signature.params.clone(),
                    body,
                    ret_type: signature.ret_type.clone(),
                    where_clause: signature.where_clause.clone(),
                    effect: signature.effect.clone(),
                    is_async: signature.is_async,
                    is_unsafe: signature.is_unsafe,
                    span: function_span,
                    attrs: Vec::new(),
                };
                Decl {
                    attrs: Vec::new(),
                    visibility: Visibility::Private,
                    span: range_to_span(span.clone()),
                    kind: DeclKind::Impl(ImplDecl {
                        generics: Vec::new(),
                        trait_ref: None,
                        target: receiver,
                        where_clause: Vec::new(),
                        items: vec![ImplItem::Function(function)],
                        span: range_to_span(span),
                    }),
                }
            },
        )
}
fn before_build_attributed_method<'src, A, M>(
    attr_list: &A,
    method_core: &M,
) -> impl ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, Vec<Attribute>, Error = Simple<TokenKind>> + Clone + 'src,
    M: ChumskyParser<TokenKind, Decl, Error = Simple<TokenKind>> + Clone + 'src,
{
    attr_list
        .clone()
        .then(method_core.clone())
        .map(|(attrs, mut decl)| {
            if !attrs.is_empty() {
                if let DeclKind::Impl(impl_decl) = &mut decl.kind {
                    if let Some(ImplItem::Function(function)) = impl_decl.items.first_mut() {
                        function.attrs = attrs;
                    }
                }
            }
            decl
        })
}
fn fixture_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    let ident = super::super::identifiers::build_ident(source);
    let lower = super::super::identifiers::build_lower_ident(source);
    let expr = super::super::scalar_literals::build_int_literal(source);
    super::super::type_grammar::build_type_definition(source, ident, lower, ident, &expr)
}
fn fixture_function_signature<'src>(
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
fn fixture_method_signature<'src>(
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
    let receiver_type =
        super::super::declaration_signatures::build_receiver_type(dotted_ident, &type_parser);
    let prefix = super::super::declaration_signatures::build_method_prefix(
        async_flag,
        unsafe_flag,
        receiver_type,
        separator,
        ident,
    );
    super::super::declaration_signatures::build_method_signature(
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
    state: &StreamingState,
) -> FixtureGrammars<
    impl FixtureParser<Function> + 'src,
    impl FixtureParser<Decl> + 'src,
    impl FixtureParser<Decl> + 'src,
> {
    let ident = super::super::identifiers::build_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let block = just(TokenKind::LBrace)
        .ignore_then(
            expr.clone()
                .then_ignore(just(TokenKind::Semicolon).repeated())
                .repeated(),
        )
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|expressions, span: Range<usize>| {
            Expr::block(
                expressions
                    .into_iter()
                    .map(|expression| {
                        let span = expression.span();
                        super::super::ast::Stmt {
                            terminated_with_semicolon: false,
                            kind: super::super::ast::StmtKind::Expr {
                                expr: Box::new(expression),
                            },
                            span,
                        }
                    })
                    .collect(),
                range_to_span(span),
            )
        });
    let body = super::super::function_bodies::build_function_body(&expr, &block);
    let visibility = super::super::declaration_leaves::build_visibility();
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let fn_signature = fixture_function_signature(source);
    let method_signature = fixture_method_signature(source);
    let function_core =
        before_build_function_core(&visibility, &fn_signature, &body, state.clone());
    let function = before_build_attributed_function(&attrs, &function_core);
    let raw = before_build_function_declaration(&visibility, &fn_signature);
    let declaration = super::super::value_declarations::build_attributed_declaration(&attrs, &raw);
    let method_core = before_build_method_core(&visibility, &method_signature, body, state.clone());
    let method = before_build_attributed_method(&attrs, &method_core);
    (function, declaration, method)
}

fn fixture_current<'src>(
    source: &'src str,
    state: &StreamingState,
) -> FixtureGrammars<
    impl FixtureParser<Function> + 'src,
    impl FixtureParser<Decl> + 'src,
    impl FixtureParser<Decl> + 'src,
> {
    let ident = super::super::identifiers::build_ident(source);
    let expr = recursive(move |expr| {
        choice((
            super::super::scalar_literals::build_int_literal(source),
            ident.map(Expr::identifier),
            super::super::delimited_with_cut(TokenKind::LParen, expr, TokenKind::RParen),
        ))
    });
    let block = just(TokenKind::LBrace)
        .ignore_then(
            expr.clone()
                .then_ignore(just(TokenKind::Semicolon).repeated())
                .repeated(),
        )
        .then_ignore(just(TokenKind::RBrace))
        .map_with_span(|expressions, span: Range<usize>| {
            Expr::block(
                expressions
                    .into_iter()
                    .map(|expression| {
                        let span = expression.span();
                        super::super::ast::Stmt {
                            terminated_with_semicolon: false,
                            kind: super::super::ast::StmtKind::Expr {
                                expr: Box::new(expression),
                            },
                            span,
                        }
                    })
                    .collect(),
                range_to_span(span),
            )
        });
    let body = super::super::function_bodies::build_function_body(&expr, &block);
    let visibility = super::super::declaration_leaves::build_visibility();
    let attrs =
        super::super::attribute_grammar::build_attribute_parser(expr.clone(), ident).repeated();
    let fn_signature = fixture_function_signature(source);
    let method_signature = fixture_method_signature(source);
    let function_core = build_function_core(&visibility, &fn_signature, &body, state.clone());
    let function = build_attributed_function(&attrs, &function_core);
    let raw = build_function_declaration(&visibility, &fn_signature);
    let declaration = super::super::value_declarations::build_attributed_declaration(&attrs, &raw);
    let method_core = build_method_core(&visibility, &method_signature, body, state.clone());
    let method = build_attributed_method(&attrs, &method_core);
    (function, declaration, method)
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
    serde_json::Value,
    serde_json::Value,
    serde_json::Value,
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
fn observe<P, O>(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    parser: P,
    state: &StreamingState,
) -> Outcome
where
    P: ChumskyParser<TokenKind, O, Error = Simple<TokenKind>>,
    O: serde::Serialize,
{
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
        serde_json::to_value(ast).unwrap(),
        errors,
        serde_json::to_value(state.metrics_snapshot()).unwrap(),
        serde_json::to_value(state.packrat_cache_entries()).unwrap(),
        serde_json::to_value(state.drain_span_trace()).unwrap(),
    )
}
fn outcome(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    before: bool,
    mode: u8,
    enabled: bool,
) -> Outcome {
    let state = StreamingState::new(super::super::StreamingStateConfig {
        packrat_enabled: enabled,
        trace_enabled: enabled,
        ..Default::default()
    });
    if before {
        let (a, b, c) = fixture_before(input, &state);
        match mode {
            0 => observe(input, tokens, a, &state),
            1 => observe(input, tokens, b, &state),
            _ => observe(input, tokens, c, &state),
        }
    } else {
        let (a, b, c) = fixture_current(input, &state);
        match mode {
            0 => observe(input, tokens, a, &state),
            1 => observe(input, tokens, b, &state),
            _ => observe(input, tokens, c, &state),
        }
    }
}

fn assert_function_grammar(
    input: &str,
    tokens: &[(TokenKind, Range<usize>)],
    mode: u8,
    enabled: bool,
) {
    let current = outcome(input, tokens, false, mode, enabled);
    let legacy = outcome(input, tokens, true, mode, enabled);
    if mode == 1 && legacy.0 && !current.0 {
        let (span, _, _, found, _) = &current.2[0];
        assert_eq!(current.2.len(), 1);
        assert!(matches!(found, Some(TokenKind::Assign | TokenKind::LBrace)));
        assert!(span.start as u64 >= legacy.1["span"]["end"].as_u64().unwrap());
    } else {
        assert_eq!(
            current, legacy,
            "{mode} {input} {tokens:?} enabled{enabled}"
        );
    }
}

#[test]
fn function_and_method_grammar_preserves_metadata_state_and_prefix_errors() {
    for mode in 0..3 {
        let inputs = match mode {
            0 => vec![
                "fn f()=1",
                "pub fn f(x:Int)->Int{1;}",
                "@tag async unsafe fn f<T>(x:T)=x",
                "fn A.new()=1",
                "fn f()",
                "fn f()=",
                "fn f(){",
                "fn f(x:) =1",
                "@tag pub fn f(){}",
                "fn あ()=値",
            ],
            1 => vec![
                "fn f();",
                "fn f() = 1",
                "fn f() { 1 }",
                "pub fn f<T>(x:T)->T",
                "@tag async unsafe fn A.new();",
                "fn f(",
                "fn f(x:)",
                "pub fn f() ->",
                "fn あ();",
            ],
            _ => vec![
                "fn Bag.f()=1",
                "pub fn Bag<Int>.f(self)->Int{1}",
                "@tag async unsafe fn Bag.f<T>(x:T)=x",
                "fn Bag::new()=1",
                "fn Bag.f()",
                "fn Bag.f()=",
                "fn Bag.f(){",
                "fn Bag.f(x:) =1",
                "fn 袋.値()=1",
            ],
        };
        for input in inputs {
            let tokens = token_stream(input);
            for enabled in [false, true] {
                assert_function_grammar(input, &tokens, mode, enabled);
                for n in 0..=tokens.len() {
                    assert_function_grammar(input, &tokens[..n], mode, enabled);
                    for tag in [
                        TokenKind::Identifier,
                        TokenKind::Semicolon,
                        TokenKind::Assign,
                        TokenKind::RBrace,
                        TokenKind::Unknown,
                    ] {
                        let mut altered = tokens[..n].to_vec();
                        altered.push((tag, input.len()..input.len()));
                        assert_function_grammar(input, &altered, mode, enabled);
                    }
                }
            }
        }
    }
}
#[test]
fn function_and_method_ast_preserves_fields_visibility_attributes_and_state() {
    for (mode, input) in [
        (0, "fn f()=1"),
        (0, "@tag pub async unsafe fn f<T>(x:T)->T=x"),
        (0, "fn A.new(){}"),
        (1, "@tag pub fn f<T>(x:T)->T;"),
        (2, "@tag pub fn Bag<Int>.f(self)->Int{1}"),
        (2, "fn Bag::new()=1"),
    ] {
        let tokens = token_stream(input);
        let expected = outcome(input, &tokens, true, mode, true);
        assert!(expected.0, "{input}: {expected:?}");
        assert_eq!(outcome(input, &tokens, false, mode, true), expected);
    }
}
#[test]
fn recursive_functions_and_methods_match_legacy_on_fixed_stack_and_in_benchmarks() {
    std::thread::Builder::new().stack_size(8*1024*1024).spawn(||{for depth in [1,2,4,6]{for(mode,prefix)in [(0,"fn f()="),(2,"fn Bag<Int>.f()=")]{let input=prefix.to_string()+&"(".repeat(depth)+"1"+&")".repeat(depth);let tokens=token_stream(&input);let expected=outcome(&input,&tokens,true,mode,true);assert!(expected.0);assert_eq!(outcome(&input,&tokens,false,mode,true),expected);}}let input="@tag pub async unsafe fn Bag<Int>.f<T>(x:T)->T=x";let tokens=token_stream(input);let expected=outcome(input,&tokens,true,2,true);assert!(expected.0);let mut a=Vec::new();let mut b=Vec::new();for round in 0..5{for before in [round%2==0,round%2!=0]{let start=std::time::Instant::now();for _ in 0..100{let result=outcome(input,&tokens,before,2,true);assert_eq!(result,expected);std::hint::black_box(result);}let n=start.elapsed().as_nanos();if before{a.push(n)}else{b.push(n)}}}eprintln!("function_declarations fixed iterations100 rounds5 before_ns={a:?} current_ns={b:?}");}).unwrap().join().unwrap();
}
