//! `effect {タグ} 式またはブロック` を読む。タグの規則は効果注釈と共有する。

use super::{
    declaration_leaves::build_effect_tag_list, range_to_span, token_driver::has_line_break, Expr,
    ExprKind, Ident, TokenKind,
};
use crate::parser::parse_error::Simple;
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

/// `effect {タグ} 式またはブロック` を読む。
///
/// `{` で始まるブロックは対応する `}` で終わり、それ以外は右側の式全体を対象にする。
/// 後ろの行を取り込まないように、本体は `}` と同じ行で始める。
pub(super) fn build_effect_expr<'src, B, E, P>(
    source: &'src str,
    ident: P,
    block_expr: &B,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    B: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
    P: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let tags_end =
        build_effect_tag_list(ident).map_with_span(|tags, span: Range<usize>| (tags, span.end));
    // 本体を読めない場合のうち、後ろに何もないときだけを欠落として扱う。
    // それ以外は、本体の中の構文エラーをそのまま伝える。
    let body = choice((
        choice((block_expr.clone(), expr.clone())).map(Some),
        choice((
            just(TokenKind::RBrace),
            just(TokenKind::Semicolon),
            just(TokenKind::EndOfFile),
        ))
        .rewind()
        .to(None),
        empty().then_ignore(end()).to(None),
    ));
    just(TokenKind::KeywordEffect)
        .ignore_then(tags_end)
        .then(body)
        .try_map(move |((tags, end), body), span: Range<usize>| {
            let same_line = body
                .as_ref()
                .is_some_and(|body| !has_line_break(source, end, body.span.start as usize));
            match body {
                Some(body) if same_line => Ok(Expr {
                    span: range_to_span(span),
                    kind: ExprKind::EffectBlock {
                        tags,
                        body: Box::new(body),
                    },
                }),
                _ => Err(Simple::custom(span.start..end, MISSING_BODY)),
            }
        })
}

const MISSING_BODY: &str =
    "`effect {…}` の後ろには、同じ行に制限する式かブロックを書いてください";
