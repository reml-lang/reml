//! Parses lambda parameters and fn and arrow forms, and diagnoses the retired bar form, into owned nodes. The root parser connects recursion and boxed bodies.

use super::token_driver::has_line_break;
use super::{
    delimited_with_cut, range_to_span, CutParserExt, Expr, ExprKind, Param, Pattern, PatternKind,
    TokenKind, TypeAnnot,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) const RETIRED_LAMBDA_ARROW: &str =
    "無名関数の本体を始める `=>` は廃止されました。`= 式` または直接の `{ ... }` を使ってください";

/// 廃止した縦棒ラムダの診断。直し方が引数の形で違うので、文面を分ける。
pub(super) const RETIRED_BAR_LAMBDA_EMPTY: &str =
    "縦棒のラムダは廃止されました。引数がない場合は `() => 式` と書いてください";
pub(super) const RETIRED_BAR_LAMBDA_NAME: &str =
    "縦棒のラムダは廃止されました。引数が1個の場合は `x => 式` と書いてください";
pub(super) const RETIRED_BAR_LAMBDA_LIST: &str =
    "縦棒のラムダは廃止されました。`(a, b) => 式` のように、引数を括弧で囲んで書いてください";

pub(super) fn retired_lambda_arrow(
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Clone {
    just(TokenKind::DoubleArrow).validate(|_, span, emit| {
        emit(Simple::custom(span, RETIRED_LAMBDA_ARROW));
    })
}

pub(super) fn build_lambda_parameter<'src, P, T>(
    pattern_for_lambda_param: &P,
    type_parser_for_expr: &T,
) -> impl ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    pattern_for_lambda_param
        .clone()
        .then(
            just(TokenKind::Colon)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .map(|(pattern, ty)| Param {
            external_label: None,
            span: pattern.span,
            pattern,
            type_annotation: ty,
            default: None,
        })
}

pub(super) fn build_lambda_parameters<'src, P>(
    lambda_param: &P,
) -> impl ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
{
    delimited_with_cut(
        TokenKind::LParen,
        lambda_param
            .clone()
            .cut()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    )
}

pub(super) fn build_fn_lambda<'src, P, T, B>(
    lambda_params: &P,
    type_parser_for_expr: &T,
    lambda_body_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Vec<Param>, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    just(TokenKind::KeywordFn)
        .ignore_then(lambda_params.clone())
        .then(
            just(TokenKind::Arrow)
                .ignore_then(type_parser_for_expr.clone().cut())
                .or_not(),
        )
        .then(lambda_body_expr.clone())
        .map_with_span(|((params, ret_type), body), span: Range<usize>| {
            make_lambda_expr(params, ret_type, body, span)
        })
}

fn make_lambda_expr(
    params: Vec<Param>,
    ret_type: Option<TypeAnnot>,
    body: Expr,
    span: Range<usize>,
) -> Expr {
    Expr {
        span: range_to_span(span),
        kind: ExprKind::Lambda {
            params,
            ret_type,
            body: Box::new(body),
            arrow: false,
        },
    }
}

/// 廃止した縦棒ラムダ。診断を出したうえで構文木を作り、後ろの解析を続ける。
pub(super) fn build_retired_bar_lambda<'src, P, B>(
    pattern_for_lambda_param: &P,
    lambda_body_expr: &B,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let params = pattern_for_lambda_param
        .clone()
        .map(untyped_param)
        .separated_by(just(TokenKind::Comma))
        .allow_trailing();
    let empty = just(TokenKind::LogicalOr).to(Vec::new());
    let named = just(TokenKind::Bar)
        .ignore_then(params)
        .then_ignore(just(TokenKind::Bar));
    let head = choice((empty, named)).map_with_span(|params, span: Range<usize>| (params, span));
    // 本体まで読めてから診断を出し、`match` のアームの `|` などをラムダと取り違えない。
    head.then(lambda_body_expr.clone()).validate(
        |((params, head), body), span: Range<usize>, emit| {
            let message = match params.as_slice() {
                [] => RETIRED_BAR_LAMBDA_EMPTY,
                [param] if is_bare_parameter(param) => RETIRED_BAR_LAMBDA_NAME,
                _ => RETIRED_BAR_LAMBDA_LIST,
            };
            emit(Simple::custom(head, message));
            make_lambda_expr(params, None, body, span)
        },
    )
}

/// `=>` の前で括弧を省ける引数。
fn is_bare_parameter(param: &Param) -> bool {
    matches!(
        param.pattern.kind,
        PatternKind::Var(_) | PatternKind::Wildcard
    )
}

const ARROW_LINE_BREAK: &str = "ラムダの `=>` は、引数と同じ行に置いてください";

/// `=>` 形式のラムダが始まりうる位置を集める。引数が括弧で囲まれていれば、対応する `(` の位置とする。
/// この位置以外では `=>` 形式を試さないので、括弧で囲んだ式やタプルを読み直さない。
/// ガードと生成節の反復元では、括弧の外にある最初の `->` が区切りなので、戻り値型の始まりとは見なさない。
pub(super) fn arrow_lambda_starts(tokens: &[(TokenKind, Range<usize>)]) -> Vec<usize> {
    /// 括弧1組の中の状態。
    #[derive(Default)]
    struct Frame {
        start: usize,
        list: bool,
        /// `)` の直後に `->` が続いた、引数の並びの候補。
        typed: Vec<usize>,
        /// ガードか生成節の式の中で、次の `->` はその区切りになる。
        clause: bool,
    }
    let mut frames = vec![Frame::default()];
    let mut starts = Vec::new();
    let mut previous: Option<(usize, bool)> = None;
    for (token, span) in tokens {
        let mut start = span.start;
        let mut closed = false;
        match token {
            TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => frames.push(Frame {
                start,
                list: matches!(token, TokenKind::LBracket),
                ..Frame::default()
            }),
            TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket if frames.len() > 1 => {
                start = frames.pop().map_or(start, |frame| frame.start);
                closed = matches!(token, TokenKind::RParen);
            }
            _ => {}
        }
        let frame = frames.last_mut().expect("最も外側の枠は取り除かない");
        match token {
            TokenKind::KeywordWhen => frame.clause = true,
            TokenKind::KeywordFor if frame.list => frame.clause = true,
            TokenKind::KeywordThen => frame.clause = false,
            TokenKind::Arrow if frame.clause => {
                frame.clause = false;
                frame.typed.clear();
            }
            TokenKind::Arrow => {
                if let Some((start, true)) = previous {
                    frame.typed.push(start);
                }
            }
            TokenKind::DoubleArrow => {
                starts.extend(previous.map(|(start, _)| start));
                starts.append(&mut frame.typed);
            }
            _ => {}
        }
        previous = Some((start, closed));
    }
    starts.sort_unstable();
    starts
}

/// `=>` 形式のラムダ。仮引数と戻り値の型は、引数を括弧で囲んだときだけ書ける。
pub(super) fn build_arrow_lambda<'src, P, L, T, B>(
    pattern_for_lambda_param: &P,
    lambda_param: &L,
    return_type: &T,
    lambda_body_expr: &B,
    source: &'src str,
    starts: &'src [usize],
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    P: ChumskyParser<TokenKind, Pattern, Error = Simple<TokenKind>> + Clone + 'src,
    L: ChumskyParser<TokenKind, Param, Error = Simple<TokenKind>> + Clone + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    // `try_map` の失敗は次の字句の位置になり、ほかの式の診断を隠すので、`filter_map` を使う。
    let at_start = filter_map(move |span: Range<usize>, token| {
        if starts.binary_search(&span.start).is_ok() {
            Ok(())
        } else {
            Err(Simple::expected_input_found(span, [], Some(token)))
        }
    });
    let param = pattern_for_lambda_param.clone().map(untyped_param);
    let list = delimited_with_cut(
        TokenKind::LParen,
        lambda_param
            .clone()
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    );
    let ret = just(TokenKind::Arrow)
        .map_with_span(|_, span: Range<usize>| span.start)
        .then(return_type.clone());
    let head = choice((
        list.map_with_span(|params, span: Range<usize>| (params, span.end))
            .then(ret.or_not()),
        param.map_with_span(|param, span: Range<usize>| ((vec![param], span.end), None)),
    ));
    let arrow = just(TokenKind::DoubleArrow).map_with_span(|_, span: Range<usize>| span);
    at_start
        .rewind()
        .ignore_then(head.then(arrow))
        .validate(move |(((params, end), ret), arrow), _, emit| {
            // 戻り値型の括弧の中では改行できる。
            let broken = match &ret {
                Some((start, ty)) => {
                    has_line_break(source, end, *start)
                        || has_line_break(source, ty.span.end as usize, arrow.start)
                }
                None => has_line_break(source, end, arrow.start),
            };
            if broken {
                emit(Simple::custom(arrow, ARROW_LINE_BREAK));
            }
            (params, ret.map(|(_, ty)| ty))
        })
        .then(lambda_body_expr.clone())
        .map_with_span(|((params, ret_type), body), span: Range<usize>| Expr {
            span: range_to_span(span),
            kind: ExprKind::Lambda {
                arrow: params.len() > 1,
                params,
                ret_type,
                body: Box::new(body),
            },
        })
}

fn untyped_param(pattern: Pattern) -> Param {
    Param {
        external_label: None,
        span: pattern.span,
        pattern,
        type_annotation: None,
        default: None,
    }
}

#[cfg(test)]
#[path = "expr_lambdas_tests.rs"]
mod tests;
