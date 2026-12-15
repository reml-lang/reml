//! 編集中の未閉じの囲みも扱うため、字句列から属性名と外側の区切りをたどる。
use crate::{lexer::lex_source, Span, Token, TokenKind as K};

pub fn pattern_at(tokens: &[Token], mut at: usize) -> bool {
    // 束縛名の直前がパターンの開始位置かを確認する。条件式の末尾の識別子や
    // 直前の単独属性も @ の前に現れ得る。
    while at >= 2 && tokens[at - 1].kind == K::Identifier {
        match tokens[at - 2].kind {
            K::At => at -= 2,
            K::Bar
            | K::KeywordLet
            | K::KeywordVar
            | K::KeywordFor
            | K::KeywordWith
            | K::LParen
            | K::LBracket
            | K::Comma
            | K::Colon => return true,
            _ => break,
        }
    }
    false
}

/// 構文解析が既に報告した位置に限って、外側の区切りの直し方を返す。
pub(crate) fn group_error(tokens: &[Token], offset: u32) -> Option<&'static str> {
    let index = tokens.partition_point(|t| t.span.start < offset);
    let at = tokens[..index].iter().rposition(|t| t.kind == K::At)?;
    if tokens.get(at + 1)?.kind != K::LBracket
        || pattern_at(tokens, at)
        || !group_tokens(tokens, at + 1)
            .take_while(|&i| i <= index)
            .any(|i| i == index)
    {
        return None;
    }
    match tokens[index].kind {
        K::Comma | K::RBracket if index == at + 2 => {
            Some("属性を一つ以上指定してください。不要なら `@[]` 全体を削除してください。")
        }
        K::At | K::LBracket => Some(
            "属性の囲みには `@` や別の囲みを入れず、`@[pure, inline]` のように書いてください。",
        ),
        K::Comma | K::Identifier => {
            Some("属性の項目の間にはコンマを一つ置いてください。例 `@[pure, inline]`")
        }
        _ => None,
    }
}

/// 先頭の [ から対応する ] まで。内側の引数とその配列は飛ばす。
pub fn group_tokens(tokens: &[Token], open: usize) -> impl Iterator<Item = usize> + '_ {
    let mut depth = 0usize;
    let mut closed = false;
    (open + 1..tokens.len())
        .map_while(move |i| {
            if closed {
                return None;
            }
            let outer = depth == 0;
            match tokens[i].kind {
                K::RBracket if outer => closed = true,
                K::LParen | K::LBrace | K::LBracket => depth += 1,
                K::RParen | K::RBrace | K::RBracket => depth = depth.saturating_sub(1),
                K::EndOfFile => return None,
                _ => {}
            }
            Some(outer.then_some(i))
        })
        .flatten()
}

pub struct AttributeName<'a> {
    pub name: &'a str,
    pub prefix: &'a str,
    pub range: Span,
    pub grouped: bool,
}

/// コメントや文字列中の記号を除外し、空の項目の補完にも対応する。
pub fn attribute_name(source: &str, offset: usize) -> Option<AttributeName<'_>> {
    let before = source.get(..offset)?;
    if !before.contains('@') && !source[offset..].starts_with('@') {
        return None;
    }
    let lexed = lex_source(source);
    let tokens = &lexed.tokens;
    let at = tokens
        .iter()
        .rposition(|t| t.kind == K::At && t.span.start as usize <= offset)?;
    if pattern_at(tokens, at) {
        return None;
    }
    let grouped = tokens.get(at + 1).is_some_and(|t| t.kind == K::LBracket);
    let separator = if grouped {
        std::iter::once(at + 1)
            .chain(group_tokens(tokens, at + 1))
            .take_while(|&i| tokens[i].span.end as usize <= offset)
            .filter(|&i| i == at + 1 || tokens[i].kind == K::Comma)
            .last()?
    } else {
        at
    };
    let boundary = tokens[separator].span;
    let next = tokens.get(separator + 1);
    let (start, end) = match next {
        Some(t)
            if t.kind == K::Identifier
                && t.span.start as usize <= offset
                && offset <= t.span.end as usize =>
        {
            (t.span.start as usize, t.span.end as usize)
        }
        Some(t) if !grouped && offset == boundary.start as usize && t.kind == K::Identifier => {
            (t.span.start as usize, t.span.end as usize)
        }
        _ if offset >= boundary.end as usize
            && source[boundary.end as usize..offset]
                .chars()
                .all(char::is_whitespace) =>
        {
            (offset, offset)
        }
        _ => return None,
    };
    Some(AttributeName {
        name: &source[start..end],
        prefix: &source[start..offset.max(start)],
        range: Span::new(
            if grouped {
                start as u32
            } else {
                boundary.start
            },
            end as u32,
        ),
        grouped,
    })
}
