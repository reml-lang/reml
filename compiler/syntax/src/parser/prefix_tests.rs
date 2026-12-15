use super::*;
mod original {
    use super::*;
    /// Looks ahead in the tokens for the module header and `use` declarations.
    pub(super) fn parse_top_level_prefix(tokens: &[Token]) -> TopLevelPrefix {
        let mut prefix = TopLevelPrefix::default();
        let mut index = 0usize;
        if tokens.is_empty() {
            return prefix;
        }
        if let Some((header, consumed)) = parse_module_header_tokens(tokens, index) {
            prefix.events.push(ParserTraceEvent::module_header(&header));
            prefix.header = Some(header);
            index = consumed;
        }
        loop {
            if index >= tokens.len() {
                break;
            }
            if matches!(tokens[index].kind, TokenKind::EndOfFile) {
                break;
            }
            if let Some((use_decl, event, consumed)) = parse_use_decl_tokens(tokens, index) {
                prefix.events.push(event);
                prefix.uses.push(use_decl);
                index = consumed;
            } else {
                break;
            }
        }
        prefix.consumed = index;
        prefix
    }

    /// Parses a module header from the tokens.
    pub(super) fn parse_module_header_tokens(
        tokens: &[Token],
        start: usize,
    ) -> Option<(ModuleHeader, usize)> {
        let mut idx = start;
        if idx >= tokens.len() {
            return None;
        }
        let mut visibility = Visibility::Private;
        if tokens[idx].kind == TokenKind::KeywordPub {
            visibility = Visibility::Public;
            idx += 1;
        }
        let module_token = tokens.get(idx)?;
        if module_token.kind != TokenKind::KeywordModule {
            return None;
        }
        let span_start = if visibility == Visibility::Public {
            tokens[start].span
        } else {
            module_token.span
        };
        idx += 1;
        let (path, path_span, next_idx) = parse_module_path(tokens, idx)?;
        if matches!(tokens.get(next_idx), Some(token) if token.kind == TokenKind::LBrace) {
            return None;
        }
        let header = ModuleHeader {
            path,
            visibility,
            attrs: Vec::new(),
            span: span_union(span_start, path_span),
        };
        Some((header, next_idx))
    }

    /// Parses a use declaration from the tokens.
    pub(super) fn parse_use_decl_tokens(
        tokens: &[Token],
        start: usize,
    ) -> Option<(UseDecl, ParserTraceEvent, usize)> {
        let mut idx = start;
        if idx >= tokens.len() {
            return None;
        }
        let mut is_pub = false;
        if tokens[idx].kind == TokenKind::KeywordPub {
            if matches!(
                tokens.get(idx + 1),
                Some(token) if token.kind == TokenKind::KeywordUse
            ) {
                is_pub = true;
                idx += 1;
            } else {
                return None;
            }
        }
        let use_token = tokens.get(idx)?;
        if use_token.kind != TokenKind::KeywordUse {
            return None;
        }
        let span_start = if is_pub {
            tokens[start].span
        } else {
            use_token.span
        };
        idx += 1;
        let (path, mut span_end, next_idx) = parse_module_path(tokens, idx)?;
        idx = next_idx;
        let mut tree = UseTree::Path {
            path: path.clone(),
            alias: None,
        };
        if matches!(tokens.get(idx), Some(token) if token.kind == TokenKind::ColonColon) {
            idx += 1;
            if matches!(tokens.get(idx), Some(token) if token.kind == TokenKind::LBrace) {
                let (items, brace_span, consumed_idx) = parse_use_items(tokens, idx)?;
                idx = consumed_idx;
                span_end = span_union(span_end, brace_span);
                tree = UseTree::StaticItems { path, items };
            } else {
                let (item, consumed_idx) = parse_module_path_segment(tokens, idx)?;
                idx = consumed_idx;
                span_end = span_union(span_end, item.span);
                let mut alias = None;
                if matches!(tokens.get(idx), Some(token) if token.kind == TokenKind::KeywordAs) {
                    idx += 1;
                    let (parsed_alias, consumed_idx) = parse_ident_with_index(tokens, idx)?;
                    idx = consumed_idx;
                    span_end = span_union(span_end, parsed_alias.span);
                    alias = Some(parsed_alias);
                }
                tree = UseTree::Item { path, item, alias };
            }
        } else if let Some(token) = tokens.get(idx) {
            match token.kind {
                TokenKind::KeywordAs => {
                    idx += 1;
                    let (alias, consumed_idx) = parse_ident_with_index(tokens, idx)?;
                    idx = consumed_idx;
                    span_end = span_union(span_end, alias.span);
                    if let UseTree::Path { alias: slot, .. } = &mut tree {
                        *slot = Some(alias);
                    }
                }
                TokenKind::Dot => {
                    if let Some(next) = tokens.get(idx + 1) {
                        match next.kind {
                            TokenKind::LBrace => {
                                idx += 1;
                                let (items, brace_span, consumed_idx) =
                                    parse_use_items(tokens, idx)?;
                                idx = consumed_idx;
                                span_end = span_union(span_end, brace_span);
                                tree = UseTree::Brace {
                                    path: path.clone(),
                                    items,
                                };
                            }
                            TokenKind::Star => {
                                idx += 2;
                                let glob_item = UseItem {
                                    name: None,
                                    alias: None,
                                    nested: Vec::new(),
                                    glob: true,
                                    span: next.span,
                                };
                                span_end = span_union(span_end, next.span);
                                tree = UseTree::Brace {
                                    path: path.clone(),
                                    items: vec![glob_item],
                                };
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(token) = tokens.get(idx) {
            if token.kind == TokenKind::Semicolon {
                idx += 1;
            }
        }
        let span = span_union(span_start, span_end);
        let decl = UseDecl { is_pub, tree, span };
        let event = ParserTraceEvent::use_decl(&decl);
        Some((decl, event, idx))
    }

    /// Parses a module path from the tokens.
    pub(super) fn parse_module_path(
        tokens: &[Token],
        start: usize,
    ) -> Option<(ModulePath, Span, usize)> {
        let mut idx = start;
        if idx >= tokens.len() {
            return None;
        }
        if matches!(
            tokens.get(idx),
            Some(token) if token.kind == TokenKind::ColonColon
        ) {
            idx += 1;
            let (first_segment, consumed_idx) = parse_module_path_segment(tokens, idx)?;
            idx = consumed_idx;
            let mut segments = vec![first_segment];
            let mut span_end = segments.last().map(|ident| ident.span).unwrap();
            while let Some(token) = tokens.get(idx) {
                if token.kind != TokenKind::Dot {
                    break;
                }
                if let Some((segment, consumed_idx)) = parse_module_path_segment(tokens, idx + 1) {
                    span_end = span_union(span_end, segment.span);
                    segments.push(segment);
                    idx = consumed_idx;
                } else {
                    break;
                }
            }
            let span_start = segments.first().map(|ident| ident.span).unwrap_or(span_end);
            let span = Span::new(span_start.start, span_end.end);
            return Some((ModulePath::Root { segments }, span, idx));
        }

        let contextual_anchor = tokens
            .get(idx)
            .and_then(|token| token.lexeme.as_deref())
            .filter(|name| matches!(*name, "root" | "builtin"));
        if contextual_anchor.is_some()
            && matches!(tokens.get(idx + 1), Some(token) if token.kind == TokenKind::Dot)
        {
            let anchor_span = tokens[idx].span;
            idx += 2;
            let (first_segment, consumed_idx) = parse_module_path_segment(tokens, idx)?;
            idx = consumed_idx;
            let mut segments = vec![first_segment];
            let mut span_end = segments.last()?.span;
            while matches!(tokens.get(idx), Some(token) if token.kind == TokenKind::Dot) {
                let Some((segment, consumed_idx)) = parse_module_path_segment(tokens, idx + 1)
                else {
                    break;
                };
                span_end = span_union(span_end, segment.span);
                segments.push(segment);
                idx = consumed_idx;
            }
            return Some((
                ModulePath::Root { segments },
                Span::new(anchor_span.start, span_end.end),
                idx,
            ));
        }

        if matches!(
            tokens.get(idx).and_then(|token| token.lexeme.as_deref()),
            Some("package")
        ) && matches!(tokens.get(idx + 1), Some(token) if token.kind == TokenKind::LParen)
            && matches!(tokens.get(idx + 3), Some(token) if token.kind == TokenKind::RParen)
            && matches!(tokens.get(idx + 4), Some(token) if token.kind == TokenKind::Dot)
        {
            let anchor_span = tokens[idx].span;
            let (alias, _) = parse_ident_with_index(tokens, idx + 2)?;
            idx += 5;
            let (first_segment, consumed_idx) = parse_module_path_segment(tokens, idx)?;
            idx = consumed_idx;
            let mut segments = vec![first_segment];
            let mut span_end = segments.last()?.span;
            while matches!(tokens.get(idx), Some(token) if token.kind == TokenKind::Dot) {
                let Some((segment, consumed_idx)) = parse_module_path_segment(tokens, idx + 1)
                else {
                    break;
                };
                span_end = span_union(span_end, segment.span);
                segments.push(segment);
                idx = consumed_idx;
            }
            return Some((
                ModulePath::Relative {
                    head: RelativeHead::PlainIdent(alias),
                    segments,
                },
                Span::new(anchor_span.start, span_end.end),
                idx,
            ));
        }

        let token = tokens.get(idx)?;
        let mut head_span = token.span;
        let head = match token.kind {
            TokenKind::KeywordSelf => {
                idx += 1;
                RelativeHead::Self_
            }
            TokenKind::KeywordSuper => {
                idx += 1;
                let mut depth = 1u32;
                while let Some(dot) = tokens.get(idx) {
                    if dot.kind != TokenKind::Dot {
                        break;
                    }
                    if let Some(next) = tokens.get(idx + 1) {
                        if next.kind == TokenKind::KeywordSuper {
                            head_span = span_union(head_span, next.span);
                            idx += 2;
                            depth = depth.saturating_add(1);
                            continue;
                        }
                    }
                    break;
                }
                RelativeHead::Super(depth)
            }
            TokenKind::Identifier
            | TokenKind::UpperIdentifier
            | TokenKind::KeywordTest
            | TokenKind::KeywordExpect
            | TokenKind::KeywordRequire => {
                let (ident, consumed_idx) = parse_ident_with_index(tokens, idx)?;
                idx = consumed_idx;
                head_span = ident.span;
                RelativeHead::PlainIdent(ident)
            }
            _ => return None,
        };
        let mut segments = Vec::new();
        let mut span_end = head_span;
        while let Some(token) = tokens.get(idx) {
            if token.kind != TokenKind::Dot {
                break;
            }
            if let Some((ident, consumed_idx)) = parse_module_path_segment(tokens, idx + 1) {
                span_end = span_union(span_end, ident.span);
                segments.push(ident);
                idx = consumed_idx;
            } else {
                break;
            }
        }
        let span = Span::new(head_span.start, span_end.end);
        Some((ModulePath::Relative { head, segments }, span, idx))
    }

    /// Parses one module path segment.
    pub(super) fn parse_module_path_segment(
        tokens: &[Token],
        start: usize,
    ) -> Option<(Ident, usize)> {
        let token = tokens.get(start)?;
        match token.kind {
            TokenKind::Identifier | TokenKind::UpperIdentifier => {
                parse_ident_with_index(tokens, start)
            }
            TokenKind::KeywordActor
            | TokenKind::KeywordThen
            | TokenKind::KeywordTest
            | TokenKind::KeywordExpect
            | TokenKind::KeywordRequire => {
                let name = token
                    .lexeme
                    .clone()
                    .or_else(|| token.kind.keyword_literal().map(|text| text.to_string()))
                    .unwrap_or_else(String::new);
                Some((
                    Ident {
                        name,
                        span: token.span,
                    },
                    start + 1,
                ))
            }
            _ => None,
        }
    }

    /// Parses a list of import items.
    pub(super) fn parse_use_items(
        tokens: &[Token],
        start: usize,
    ) -> Option<(Vec<UseItem>, Span, usize)> {
        let mut idx = start;
        let brace = tokens.get(idx)?;
        if brace.kind != TokenKind::LBrace {
            return None;
        }
        let mut span = brace.span;
        idx += 1;
        let mut items = Vec::new();
        loop {
            if idx >= tokens.len() {
                return None;
            }
            if let Some(token) = tokens.get(idx) {
                if token.kind == TokenKind::RBrace {
                    span = span_union(span, token.span);
                    idx += 1;
                    break;
                }
            }
            let (item, item_span, consumed_idx) = parse_use_item(tokens, idx)?;
            span = span_union(span, item_span);
            idx = consumed_idx;
            items.push(item);
            if let Some(token) = tokens.get(idx) {
                match token.kind {
                    TokenKind::Comma => idx += 1,
                    TokenKind::RBrace => {}
                    _ => {}
                }
            } else {
                return None;
            }
        }
        Some((items, span, idx))
    }

    /// Parses one import item.
    pub(super) fn parse_use_item(tokens: &[Token], start: usize) -> Option<(UseItem, Span, usize)> {
        let mut idx = start;
        let token = tokens.get(idx)?;
        if token.kind == TokenKind::Star {
            idx += 1;
            return Some((
                UseItem {
                    name: None,
                    alias: None,
                    nested: Vec::new(),
                    glob: true,
                    span: token.span,
                },
                token.span,
                idx,
            ));
        }
        let (ident, consumed_idx) = parse_ident_with_index(tokens, idx)?;
        idx = consumed_idx;
        let mut span = ident.span;
        let mut alias = None;
        if let Some(peek) = tokens.get(idx) {
            if peek.kind == TokenKind::KeywordAs {
                idx += 1;
                let (alias_ident, consumed_idx) = parse_ident_with_index(tokens, idx)?;
                span = span_union(span, alias_ident.span);
                alias = Some(alias_ident);
                idx = consumed_idx;
            }
        }
        let mut nested = Vec::new();
        if let Some(dot) = tokens.get(idx) {
            if dot.kind == TokenKind::Dot {
                if let Some(next) = tokens.get(idx + 1) {
                    if next.kind == TokenKind::LBrace {
                        idx += 1;
                        let (items, brace_span, consumed_idx) = parse_use_items(tokens, idx)?;
                        nested = items;
                        span = span_union(span, brace_span);
                        idx = consumed_idx;
                    }
                }
            }
        }
        let item = UseItem {
            name: Some(ident),
            alias,
            nested,
            glob: false,
            span,
        };
        Some((item, span, idx))
    }

    /// Parses an identifier and reports how many tokens it consumed.
    pub(super) fn parse_ident_with_index(tokens: &[Token], start: usize) -> Option<(Ident, usize)> {
        let token = tokens.get(start)?;
        match token.kind {
            TokenKind::Identifier
            | TokenKind::UpperIdentifier
            | TokenKind::KeywordTest
            | TokenKind::KeywordExpect
            | TokenKind::KeywordRequire => {
                let name = token
                    .lexeme
                    .clone()
                    .or_else(|| token.kind.keyword_literal().map(|text| text.to_string()))
                    .unwrap_or_default();
                Some((
                    Ident {
                        name,
                        span: token.span,
                    },
                    start + 1,
                ))
            }
            _ => None,
        }
    }
}

fn lex(source: &str) -> Vec<Token> {
    crate::lexer::lex_source(source)
        .tokens
        .into_iter()
        .filter(|t| !matches!(t.kind, TokenKind::Whitespace | TokenKind::Comment))
        .collect()
}
fn prefix_value(value: &TopLevelPrefix) -> serde_json::Value {
    serde_json::json!({"header":value.header,"uses":value.uses,"consumed":value.consumed,"events":value.events})
}
fn compare(tokens: &[Token]) {
    let before_input = serde_json::to_value(tokens).unwrap();
    for start in (0..=tokens.len() + 1).chain(std::iter::once(usize::MAX)) {
        assert_eq!(
            serde_json::to_value(original::parse_module_path(tokens, start)).unwrap(),
            serde_json::to_value(parse_module_path(tokens, start)).unwrap(),
            "path/start={start}: {tokens:?}"
        );
        assert_eq!(
            serde_json::to_value(original::parse_module_header_tokens(tokens, start)).unwrap(),
            serde_json::to_value(parse_module_header_tokens(tokens, start)).unwrap()
        );
        assert_eq!(
            serde_json::to_value(original::parse_use_decl_tokens(tokens, start)).unwrap(),
            serde_json::to_value(parse_use_decl_tokens(tokens, start)).unwrap()
        );
        assert_eq!(
            serde_json::to_value(original::parse_use_items(tokens, start)).unwrap(),
            serde_json::to_value(parse_use_items(tokens, start)).unwrap()
        );
        assert_eq!(
            serde_json::to_value(original::parse_use_item(tokens, start)).unwrap(),
            serde_json::to_value(parse_use_item(tokens, start)).unwrap()
        );
        assert_eq!(
            serde_json::to_value(original::parse_module_path_segment(tokens, start)).unwrap(),
            serde_json::to_value(parse_module_path_segment(tokens, start)).unwrap()
        );
        assert_eq!(
            serde_json::to_value(original::parse_ident_with_index(tokens, start)).unwrap(),
            serde_json::to_value(parse_ident_with_index(tokens, start)).unwrap()
        );
    }
    assert_eq!(
        prefix_value(&original::parse_top_level_prefix(tokens)),
        prefix_value(&parse_top_level_prefix(tokens))
    );
    assert_eq!(before_input, serde_json::to_value(tokens).unwrap());
}
#[test]
fn path_and_header_shapes_keep_anchor_span_consume_and_incomplete_fallback() {
    for source in [
        "",
        "::",
        "::a",
        "::a.b",
        "::a.",
        "root.a.b",
        "builtin.a",
        "root",
        "root.",
        "package(alias).a.b",
        "package(alias).",
        "package().a",
        "package(alias)a",
        "self",
        "self.a",
        "super",
        "super.super.a",
        "super.",
        "a",
        "a.b",
        "a.",
        "a::b",
        "module a",
        "pub module ::a.b",
        "module a {",
        "pub module self.a {",
        "module",
        "pub",
        "pub use a",
        "module app.root.a use a as b",
    ] {
        compare(&lex(source));
    }
}
#[test]
fn use_tree_suffix_matrix_keeps_alias_nested_glob_static_and_event_fields() {
    for path in [
        "a",
        "::a.b",
        "root.a",
        "builtin.a",
        "self.a",
        "super.super.a",
        "package(alias).a",
    ] {
        for suffix in [
            "",
            ";",
            " as alias",
            " as",
            ".{a}",
            ".{a as b, c}",
            ".{a.{b,*},c}",
            ".*",
            ".",
            "::b",
            "::b as alias",
            "::{a}",
            "::{a as b,*}",
            "::{",
            "::",
            ".{a b}",
            ".{,}",
        ] {
            for visibility in ["use ", "pub use "] {
                compare(&lex(&format!("{visibility}{path}{suffix}")));
            }
        }
    }
    let input = lex("use a; use b as c; use ::d::{x,*}; fn value()=1");
    let prefix = parse_top_level_prefix(&input);
    assert_eq!(prefix.uses.len(), 3);
    assert_eq!(prefix.events.len(), 3);
    assert_eq!(
        prefix_value(&prefix),
        prefix_value(&original::parse_top_level_prefix(&input))
    );
}
#[test]
fn nested_use_items_keep_alias_before_nested_and_failure_boundaries() {
    for depth in [0, 1, 2, 4, 8] {
        let mut source = "x as alias".to_string();
        for _ in 0..depth {
            source = format!("x as alias.{{{source},*}}");
        }
        for suffix in ["", ",", ",*", ",next"] {
            compare(&lex(&format!("{{{source}{suffix}}}")));
        }
        compare(&lex(&format!("{{{source}")));
    }
    for source in [
        "{}",
        "{*}",
        "{x as a}",
        "{x as}",
        "{x.{}}",
        "{x as a.{y as b}}",
        "{x y}",
        "{x,,y}",
        "{x,}",
        "{x",
        "{* as alias}",
    ] {
        compare(&lex(source));
    }
}
#[test]
fn segment_lexeme_fallback_keywords_and_duplicate_spans_keep_every_field() {
    for kind in [
        TokenKind::Identifier,
        TokenKind::UpperIdentifier,
        TokenKind::KeywordActor,
        TokenKind::KeywordThen,
        TokenKind::KeywordTest,
        TokenKind::KeywordExpect,
        TokenKind::KeywordRequire,
        TokenKind::KeywordFn,
        TokenKind::Unknown,
    ] {
        for lexeme in [None, Some(""), Some("名前🦀")] {
            let token = Token {
                kind,
                span: Span::new(7, 11),
                lexeme: lexeme.map(str::to_string),
                literal: None,
            };
            let input = vec![
                Token::new(TokenKind::ColonColon, Span::new(7, 11)),
                token.clone(),
                Token::new(TokenKind::Dot, Span::new(7, 11)),
                token,
            ];
            compare(&input);
        }
    }
}
