//! Recursive grammar for type forms. The root parser declares and defines the mutual recursion with expressions.

use super::ast::TypeArrayLengthKind;
use super::{
    delimited_with_cut, parse_integer_literal, parse_string_literal_value, range_to_span,
    CutParserExt, Expr, Ident, Span, TokenKind, TraitRef, TypeAnnot, TypeArrayLength, TypeKind,
    TypeLiteral, TypeRecordField, TypeTupleElement, TypeUnionVariant, VariantPayload,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use reml_contracts::trait_environment::TypeSyntaxVersion;
use std::ops::Range;

pub(super) type RecursiveType<'src> = Recursive<'src, TokenKind, TypeAnnot, Simple<TokenKind>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TypeBoundary {
    General,
    FunctionBody,
}

#[derive(Clone)]
enum ArrayDimension {
    Fixed(TypeArrayLength),
    Buffer,
    Slice,
}

#[cfg(test)]
pub(super) fn build_type_definition<'src, I, L, Q, E>(
    source: &'src str,
    ident: I,
    lower_ident: L,
    qualified_ident: Q,
    expr: &E,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    build_type_with_boundary(
        source,
        ident,
        lower_ident,
        qualified_ident,
        expr,
        None,
        TypeBoundary::General,
        TypeSyntaxVersion::LegacyTuple,
    )
}

pub(super) fn build_type_with_boundary<'src, I, L, Q, E>(
    source: &'src str,
    ident: I,
    lower_ident: L,
    qualified_ident: Q,
    expr: &E,
    nested: Option<RecursiveType<'src>>,
    boundary: TypeBoundary,
    type_syntax: TypeSyntaxVersion,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    recursive(|ty: RecursiveType<'src>| {
        let nested = nested.unwrap_or_else(|| ty.clone());
        let args = nested
            .clone()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing()
            .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt));

        let string_literal_type = build_string_literal_type(source);

        let int_literal_type = build_int_literal_type(source);

        let projection_trait = build_projection_trait(qualified_ident, &args);
        let projection_type = build_projection_type(&nested, &projection_trait, ident);
        let array_length = build_array_length(source, qualified_ident, &projection_type);

        let tuple_element = build_tuple_element(ident, &nested);

        let parenthesized = build_parenthesized_type(&tuple_element, type_syntax);

        let slice_type = build_slice_type(&nested);

        let array_type = build_array_type(&nested, array_length.clone());
        let array_dimension = delimited_with_cut(
            TokenKind::LBracket,
            choice((
                just(TokenKind::Star).to(ArrayDimension::Buffer),
                array_length.map(ArrayDimension::Fixed),
                just(TokenKind::RBracket).rewind().to(ArrayDimension::Slice),
            )),
            TokenKind::RBracket,
        );

        let simple = build_simple_type(qualified_ident);

        let app = build_application_type(qualified_ident, &args);

        let witness_projection_type =
            build_witness_projection_type(lower_ident, projection_trait, &nested, ident);

        let record_field = build_record_field(ident, &nested, expr);

        let record_type = build_record_type(&record_field);

        let variant_record_payload = build_variant_record_payload(&record_field);
        let variant_record_payload = if boundary == TypeBoundary::FunctionBody {
            variant_record_payload
                .then_ignore(
                    one_of([
                        TokenKind::Bar,
                        TokenKind::LBrace,
                        TokenKind::Assign,
                        TokenKind::DoubleArrow,
                    ])
                    .rewind(),
                )
                .boxed()
        } else {
            variant_record_payload.boxed()
        };

        let variant_tuple_payload = build_variant_tuple_payload(&tuple_element);

        let variant_payload = choice((variant_record_payload, variant_tuple_payload));

        let fn_type = build_function_type(ident, &nested, &ty);

        let atom = recursive(
            |atom: Recursive<'src, TokenKind, TypeAtom, Simple<TokenKind>>| {
                let ref_type = build_ref_type(lower_ident, &atom.map(TypeAtom::into_annotation));
                let base = choice((
                    witness_projection_type,
                    projection_type,
                    fn_type,
                    record_type,
                    array_type,
                    slice_type,
                    app,
                    simple,
                    string_literal_type,
                    int_literal_type,
                ));
                let postfix = choice((parenthesized, base.map(TypeAtom::Plain)))
                    .then(array_dimension.repeated())
                    .map_with_span(|(base, dimensions), span: Range<usize>| {
                        if dimensions.is_empty() {
                            return base;
                        }
                        let span = range_to_span(span);
                        // C と同じく右端の寸法が最も内側の配列になる。
                        let ty = dimensions.into_iter().rev().fold(
                            base.into_annotation(),
                            |element, dimension| TypeAnnot {
                                span,
                                kind: match dimension {
                                    ArrayDimension::Fixed(length) => TypeKind::Array {
                                        element: Box::new(element),
                                        length,
                                    },
                                    ArrayDimension::Buffer => TypeKind::App {
                                        callee: Ident {
                                            name: "Buffer".into(),
                                            span,
                                        },
                                        args: vec![element],
                                    },
                                    ArrayDimension::Slice => TypeKind::Slice {
                                        element: Box::new(element),
                                    },
                                },
                                annotation_kind: None,
                            },
                        );
                        TypeAtom::Plain(ty)
                    });
                choice((ref_type.map(TypeAtom::Plain), postfix))
            },
        );

        let arrow_type = build_arrow_type(&atom, &ty);

        let union_variant_payload = build_union_variant_payload(ident, &variant_payload);

        let union_variant = choice((
            union_variant_payload,
            arrow_type.clone().map(|ty| TypeUnionVariant::Type { ty }),
        ));

        union_variant
            .separated_by(just(TokenKind::Bar))
            .at_least(1)
            .map_with_span(|variants, span: Range<usize>| make_union_type(variants, span))
            .boxed()
    })
}

/// 式の `[値; 長さ]` で使う長さ。型の `[T; N]` と同じ形を読む。
pub(super) fn build_length<'src, I, Q, T>(
    source: &'src str,
    ident: I,
    qualified_ident: Q,
    ty: &T,
) -> impl ChumskyParser<TokenKind, TypeArrayLength, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    let args = ty
        .clone()
        .separated_by(just(TokenKind::Comma))
        .allow_trailing()
        .delimited_by(just(TokenKind::Lt), just(TokenKind::Gt));
    let projection_trait = build_projection_trait(qualified_ident, &args);
    let projection = build_projection_type(ty, &projection_trait, ident);
    build_array_length(source, qualified_ident, &projection)
}

fn build_string_literal_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::StringLiteral).map_with_span(move |_, span: Range<usize>| TypeAnnot {
        span: range_to_span(span.clone()),
        kind: TypeKind::Literal {
            value: TypeLiteral::String {
                value: parse_string_literal_value(source, span),
            },
        },
        annotation_kind: None,
    })
}

fn build_int_literal_type<'src>(
    source: &'src str,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src {
    just(TokenKind::IntLiteral).try_map(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let (value, _) = parse_integer_literal(slice)
            .ok_or_else(|| Simple::custom(span.clone(), "整数リテラルがi64範囲外です"))?;
        Ok(TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Literal {
                value: TypeLiteral::Int {
                    value,
                    raw: slice.to_string(),
                },
            },
            annotation_kind: None,
        })
    })
}

fn build_array_length<'src, Q, P>(
    source: &'src str,
    qualified_ident: Q,
    projection: &P,
) -> impl ChumskyParser<TokenKind, TypeArrayLength, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    P: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    let literal = just(TokenKind::IntLiteral).try_map(move |_, span: Range<usize>| {
        let slice = &source[span.start..span.end];
        let (value, _) = parse_integer_literal(slice)
            .ok_or_else(|| Simple::custom(span.clone(), "配列長リテラルがi64範囲外です"))?;
        Ok(TypeArrayLength {
            kind: TypeArrayLengthKind::Literal { value },
            raw: slice.to_string(),
            span: range_to_span(span),
        })
    });
    let name = qualified_ident.map(|name| TypeArrayLength {
        span: name.span,
        raw: name.name.clone(),
        kind: TypeArrayLengthKind::Name { name },
    });
    let projected_value = projection.clone().map(|projection| TypeArrayLength {
        span: projection.span,
        raw: projection.render(),
        kind: TypeArrayLengthKind::Projection {
            projection: Box::new(projection),
        },
    });
    choice((literal, name, projected_value)).labelled("配列長には整数かコンパイル時の値が必要です")
}

fn build_tuple_element<'src, I, T>(
    ident: I,
    ty: &T,
) -> impl ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    let tuple_element_labeled = ident
        .then_ignore(just(TokenKind::Colon))
        .then(ty.clone())
        .map(|(label, ty)| TypeTupleElement {
            label: Some(label),
            ty,
        });

    choice((
        tuple_element_labeled,
        ty.clone().map(|ty| TypeTupleElement { label: None, ty }),
    ))
}

enum TypeAtom {
    Plain(TypeAnnot),
    Grouped { ty: TypeAnnot, span: Span },
}

impl TypeAtom {
    fn into_annotation(self) -> TypeAnnot {
        match self {
            Self::Plain(ty) => ty,
            Self::Grouped { mut ty, span } => {
                ty.span = span;
                ty
            }
        }
    }
}

fn build_parenthesized_type<'src, T>(
    tuple_element: &T,
    type_syntax: TypeSyntaxVersion,
) -> impl ChumskyParser<TokenKind, TypeAtom, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src,
{
    let tail = just(TokenKind::Comma).ignore_then(
        tuple_element
            .clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
    );
    let contents = tuple_element.clone().then(tail.or_not()).or_not();
    delimited_with_cut(TokenKind::LParen, contents, TokenKind::RParen).map_with_span(
        move |contents, span: Range<usize>| {
            let span = range_to_span(span);
            let mut elements = Vec::new();
            if let Some((first, tail)) = contents {
                if type_syntax == TypeSyntaxVersion::Grouped
                    && first.label.is_none()
                    && tail.is_none()
                {
                    return TypeAtom::Grouped { ty: first.ty, span };
                }
                elements.push(first);
                elements.extend(tail.into_iter().flatten());
            }
            TypeAtom::Plain(TypeAnnot {
                span,
                kind: TypeKind::Tuple { elements },
                annotation_kind: None,
            })
        },
    )
}

fn build_slice_type<'src, T>(
    ty: &T,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(TokenKind::LBracket, ty.clone().cut(), TokenKind::RBracket).map_with_span(
        |element, span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Slice {
                element: Box::new(element),
            },
            annotation_kind: None,
        },
    )
}

fn build_array_type<'src, T, L>(
    ty: &T,
    array_length: L,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    L: ChumskyParser<TokenKind, TypeArrayLength, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::LBracket)
        .ignore_then(ty.clone())
        .then_ignore(just(TokenKind::Semicolon).cut())
        .then(array_length.cut())
        .then_ignore(just(TokenKind::RBracket).cut())
        .map_with_span(|(element, length), span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Array {
                element: Box::new(element),
                length,
            },
            annotation_kind: None,
        })
}

fn build_simple_type<'src, Q>(
    qualified_ident: Q,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    qualified_ident.map(|name| TypeAnnot {
        span: name.span,
        kind: TypeKind::Ident { name },
        annotation_kind: None,
    })
}

fn build_application_type<'src, Q, A>(
    qualified_ident: Q,
    args: &A,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    A: ChumskyParser<TokenKind, Vec<TypeAnnot>, Error = Simple<TokenKind>> + Clone + 'src,
{
    qualified_ident
        .then(args.clone())
        .map_with_span(|(callee, args), span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::App { callee, args },
            annotation_kind: None,
        })
}

fn build_projection_trait<'src, Q, A>(
    qualified_ident: Q,
    args: &A,
) -> impl ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src
where
    Q: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    A: ChumskyParser<TokenKind, Vec<TypeAnnot>, Error = Simple<TokenKind>> + Clone + 'src,
{
    qualified_ident
        .then(args.clone().or_not())
        .map_with_span(|(name, args), span: Range<usize>| TraitRef {
            name,
            args: args.unwrap_or_default(),
            span: range_to_span(span),
        })
}

fn build_projection_type<'src, T, R, I>(
    ty: &T,
    projection_trait: &R,
    ident: I,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    just(TokenKind::Lt)
        .ignore_then(ty.clone().cut())
        .then_ignore(just(TokenKind::KeywordAs).cut())
        .then(projection_trait.clone().cut())
        .then_ignore(just(TokenKind::Gt).cut())
        .then_ignore(just(TokenKind::ColonColon).cut())
        .then(ident.cut())
        .map_with_span(
            |((self_type, trait_ref), item), span: Range<usize>| TypeAnnot {
                span: range_to_span(span),
                kind: TypeKind::Projection {
                    self_type: Box::new(self_type),
                    trait_ref,
                    item,
                },
                annotation_kind: None,
            },
        )
}

fn build_witness_projection_type<'src, L, R, T, I>(
    lower_ident: L,
    projection_trait: R,
    ty: &T,
    ident: I,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    R: ChumskyParser<TokenKind, TraitRef, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let via_projection_keyword = lower_ident.try_map(|ident, span| {
        if ident.name == "via" {
            Ok(())
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    });
    via_projection_keyword
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(projection_trait.cut())
        .then_ignore(just(TokenKind::KeywordFor).cut())
        .then(ty.clone().cut())
        .then_ignore(just(TokenKind::RParen).cut())
        .then_ignore(just(TokenKind::ColonColon).cut())
        .then(ident.cut())
        .map_with_span(
            |((trait_ref, self_type), item), span: Range<usize>| TypeAnnot {
                span: range_to_span(span),
                kind: TypeKind::WitnessProjection {
                    trait_ref,
                    self_type: Box::new(self_type),
                    item,
                },
                annotation_kind: None,
            },
        )
}

fn build_record_field<'src, I, T, E>(
    ident: I,
    ty: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then_ignore(just(TokenKind::Colon))
        .then(ty.clone().cut())
        .then(
            just(TokenKind::Assign)
                .ignore_then(expr.clone().cut())
                .or_not(),
        )
        .map(|((label, ty), default_expr)| TypeRecordField {
            label,
            ty,
            default_expr,
        })
}

fn build_record_type<'src, F>(
    record_field: &F,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        record_field
            .clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    )
    .map_with_span(|fields, span: Range<usize>| TypeAnnot {
        span: range_to_span(span),
        kind: TypeKind::Record { fields },
        annotation_kind: None,
    })
}

fn build_variant_record_payload<'src, F>(
    record_field: &F,
) -> impl ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    F: ChumskyParser<TokenKind, TypeRecordField, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LBrace,
        record_field
            .clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RBrace,
    )
    .map(|fields| VariantPayload::Record { fields })
}

fn build_variant_tuple_payload<'src, T>(
    tuple_element: &T,
) -> impl ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src
where
    T: ChumskyParser<TokenKind, TypeTupleElement, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        tuple_element
            .clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
    .map(|elements| VariantPayload::Tuple { elements })
}

fn build_function_type<'src, I, T, R>(
    ident: I,
    ty: &T,
    ret: &R,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    R: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    let fn_param_labeled = ident
        .then_ignore(just(TokenKind::Colon))
        .then(ty.clone())
        .map(|(label, ty)| (Some(label), ty));

    let fn_param_unlabeled = ty.clone().map(|ty| (None, ty));

    let fn_param = choice((fn_param_labeled, fn_param_unlabeled));

    let generics = just(TokenKind::Lt)
        .ignore_then(ident.separated_by(just(TokenKind::Comma)).at_least(1))
        .then_ignore(just(TokenKind::Gt));
    just(TokenKind::KeywordUnsafe)
        .or_not()
        .then_ignore(just(TokenKind::KeywordFn))
        .then(generics.or_not().map(Option::unwrap_or_default))
        .then(delimited_with_cut(
            TokenKind::LParen,
            fn_param
                .clone()
                .cut()
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|params| params.unwrap_or_default()),
            TokenKind::RParen,
        ))
        .then_ignore(just(TokenKind::Arrow))
        .then(ret.clone().cut())
        .map_with_span(
            |(((unsafe_keyword, generics), params), ret_ty), span: Range<usize>| {
                make_function_type(unsafe_keyword.is_some(), generics, params, ret_ty, span)
            },
        )
}

fn build_arrow_type<'src, A, T>(
    atom: &A,
    ty: &T,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    A: ChumskyParser<TokenKind, TypeAtom, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    atom.clone()
        .then(just(TokenKind::Arrow).ignore_then(ty.clone()).or_not())
        .map(|(left, ret_opt)| match (left, ret_opt) {
            (TypeAtom::Grouped { ty, span }, Some(ret)) => {
                let arrow_span = Span::new(span.start, ret.span.end);
                make_single_arrow_type(ty, ret, arrow_span)
            }
            (TypeAtom::Plain(ty), ret) => make_arrow_type(ty, ret),
            (grouped, None) => grouped.into_annotation(),
        })
}

fn build_union_variant_payload<'src, I, V>(
    ident: I,
    variant_payload: &V,
) -> impl ChumskyParser<TokenKind, TypeUnionVariant, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    V: ChumskyParser<TokenKind, VariantPayload, Error = Simple<TokenKind>> + Clone + 'src,
{
    ident
        .then(variant_payload.clone())
        .map_with_span(
            |(name, payload), span: Range<usize>| TypeUnionVariant::Variant {
                name,
                payload: Some(payload),
                span: range_to_span(span),
            },
        )
}

fn make_function_type(
    requires_unsafe: bool,
    generics: Vec<Ident>,
    params: Vec<(Option<Ident>, TypeAnnot)>,
    ret_ty: TypeAnnot,
    span: Range<usize>,
) -> TypeAnnot {
    let (param_labels, params) =
        params
            .into_iter()
            .fold((Vec::new(), Vec::new()), |mut acc, entry| {
                acc.0.push(entry.0);
                acc.1.push(entry.1);
                acc
            });
    TypeAnnot {
        span: range_to_span(span),
        kind: TypeKind::Fn {
            requires_unsafe,
            generics,
            params,
            param_labels,
            ret: Box::new(ret_ty),
        },
        annotation_kind: None,
    }
}

fn make_arrow_type(left: TypeAnnot, ret_opt: Option<TypeAnnot>) -> TypeAnnot {
    if let Some(ret_ty) = ret_opt {
        let span = Span::new(left.span.start, ret_ty.span.end);
        let left_span = left.span;
        let left_annotation_kind = left.annotation_kind;
        match left.kind {
            TypeKind::Tuple { elements } => make_tuple_arrow_type(elements, ret_ty, span),
            other_kind => {
                let param = TypeAnnot {
                    span: left_span,
                    kind: other_kind,
                    annotation_kind: left_annotation_kind,
                };
                make_single_arrow_type(param, ret_ty, span)
            }
        }
    } else {
        left
    }
}

fn make_tuple_arrow_type(
    elements: Vec<TypeTupleElement>,
    ret_ty: TypeAnnot,
    span: Span,
) -> TypeAnnot {
    TypeAnnot {
        span,
        kind: TypeKind::Fn {
            requires_unsafe: false,
            generics: Vec::new(),
            params: elements.iter().map(|elem| elem.ty.clone()).collect(),
            param_labels: elements.iter().map(|elem| elem.label.clone()).collect(),
            ret: Box::new(ret_ty),
        },
        annotation_kind: None,
    }
}

fn make_single_arrow_type(param: TypeAnnot, ret_ty: TypeAnnot, span: Span) -> TypeAnnot {
    TypeAnnot {
        span,
        kind: TypeKind::Fn {
            requires_unsafe: false,
            generics: Vec::new(),
            params: vec![param],
            param_labels: vec![None],
            ret: Box::new(ret_ty),
        },
        annotation_kind: None,
    }
}

fn build_ref_type<'src, L, A>(
    lower_ident: L,
    atom: &A,
) -> impl ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src
where
    L: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    A: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    // 区切りのない `&write[3]` は、要素型が `write` の配列を読み取り借用する。
    let next_token_start = any()
        .map_with_span(|_, span: Range<usize>| span.start)
        .rewind();
    let write_target = lower_ident
        .then(next_token_start)
        .try_map(|(ident, next_start), span| {
            if ident.name == "write" && (ident.span.end as usize) < next_start {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(atom.clone())
        .map(|target| (true, target));
    let read_target = atom.clone().map(|target| (false, target));
    just(TokenKind::Ampersand)
        .ignore_then(write_target.or(read_target).cut())
        .map_with_span(|(mutable, target), span: Range<usize>| TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Ref {
                target: Box::new(target),
                mutable,
            },
            annotation_kind: None,
        })
}

fn make_union_type(mut variants: Vec<TypeUnionVariant>, span: Range<usize>) -> TypeAnnot {
    if variants.len() == 1 {
        match variants.pop().unwrap() {
            TypeUnionVariant::Type { ty } => ty,
            variant => TypeAnnot {
                span: range_to_span(span),
                kind: TypeKind::Union {
                    variants: vec![variant],
                },
                annotation_kind: None,
            },
        }
    } else {
        TypeAnnot {
            span: range_to_span(span),
            kind: TypeKind::Union { variants },
            annotation_kind: None,
        }
    }
}

#[cfg(test)]
#[path = "type_grammar_tests.rs"]
mod tests;
