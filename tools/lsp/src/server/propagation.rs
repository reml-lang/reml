//! 型検査が決めた伝播点と、実際の復帰先を編集操作に使う。
use super::code_action_edits::{build_single_text_workspace_edit, lsp_ranges_intersect};
use super::positions::{byte_span_to_lsp_range, lsp_position_to_byte_offset};
use crate::lexer::lex_source;
use crate::lsp::session::{OpenDocument, Range};
use crate::semantics::typed::{TypedExpr, TypedExprKind as Kind};
use crate::token::{Token, TokenKind as K};
use crate::typeck::{visit_typed_expr, TypecheckConfig, TypecheckDriver, TypecheckReport};
use crate::Span;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn slice(source: &str, span: Span) -> Option<&str> {
    source.get(span.start as usize..span.end as usize)
}

fn contains(scope: Span, span: Span) -> bool {
    scope.start <= span.start && span.end <= scope.end
}

fn nodes(report: &TypecheckReport) -> Vec<&TypedExpr> {
    let mut result = Vec::new();
    for function in &report.typed_module.functions {
        visit_typed_expr(&function.body, &mut |node| result.push(node));
    }
    result
}

#[cfg(test)]
#[path = "propagation/tests.rs"]
mod tests;

fn prefix(tokens: &[Token], block: Span) -> Option<Span> {
    let i = tokens.partition_point(|t| t.span.start < block.start);
    let t = tokens[..i].iter().rev().find(|t| t.kind != K::LParen)?;
    (t.kind == K::KeywordTry).then_some(t.span)
}

pub(super) fn completions(source: &str, line: u32, character: u32) -> Vec<Value> {
    let Some(end) = lsp_position_to_byte_offset(source, line, character) else {
        return vec![];
    };
    let text = &source[..end];
    let word = text
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    let before = &text[..end - word.len()];
    let previous = before.trim_end();
    let in_statement = previous.ends_with(['{', ';'])
        || before.ends_with('\n')
        || before
            .rsplit('\n')
            .next()
            .is_some_and(|line| line.trim().is_empty());
    if !in_statement && !previous.ends_with("|>") {
        return vec![];
    }
    // 入力途中は構文木が得られない。閉じた実行境界の外では元の候補に戻す。
    let mut scopes = Vec::new();
    let mut last = None;
    let mut previous_token = None;
    for token in lex_source(before).tokens {
        match token.kind {
            K::LBrace => {
                let inherited = scopes.last().copied().unwrap_or(false);
                let active = match (previous_token, last) {
                    (_, Some(K::KeywordTry)) => true,
                    (_, Some(K::KeywordAsync | K::KeywordDefer | K::DoubleArrow))
                    | (Some(K::KeywordAsync), Some(K::KeywordMove))
                    | (Some(K::KeywordAs), Some(K::Identifier)) => false,
                    _ => inherited,
                };
                scopes.push(active);
            }
            K::RBrace => {
                scopes.pop();
            }
            K::LParen => continue,
            _ => {}
        }
        previous_token = last;
        last = Some(token.kind);
    }
    let mut items = Vec::new();
    for (name, detail) in [
        ("try", "呼び出しの失敗を伝播"),
        ("try let", "成功値を不変の変数に束縛"),
        ("try var", "成功値を可変の変数に束縛"),
        ("keep let", "初期化の結果をそのまま保持"),
        ("keep var", "初期化の結果を可変の変数に保持"),
    ] {
        if !name.starts_with(word)
            || (name != "try" && (!in_statement || scopes.is_empty()))
            || (name.starts_with("keep") && scopes.last() != Some(&true))
        {
            continue;
        }
        items.push(
            json!({"label":name, "kind":14, "detail":detail, "insertText":format!("{name} ")}),
        );
    }
    items
}

fn operation(expr: &TypedExpr) -> Option<(&'static str, &TypedExpr, &'static str)> {
    Some(match &expr.kind {
        Kind::Spawn { expr } => ("spawn", expr, "最後の Future を登録"),
        Kind::Await { expr } => ("await", expr, "最後の Future を待機"),
        Kind::Join { expr } => ("join", expr, "最後の Task を回収"),
        Kind::Yield { expr } => ("yield", expr, "最後の値を一度送出"),
        _ => return None,
    })
}

pub(super) fn hover(
    report: &TypecheckReport,
    source: &str,
    line: u32,
    character: u32,
) -> Option<Value> {
    let offset = lsp_position_to_byte_offset(source, line, character)? as u32;
    let function = report
        .typed_module
        .functions
        .iter()
        .find(|f| f.span.start <= offset && offset < f.span.end)?;
    let nodes = nodes(report);
    let tokens = lex_source(source).tokens;
    let mut selected = Vec::new();
    for node in &nodes {
        let span = node.span;
        let mut area = span;
        let text = match &node.kind {
            Kind::Propagate { expr } => {
                let how = if span == expr.span {
                    "自動伝播"
                } else {
                    "明示的な伝播"
                };
                format!("{how}　`{}` → `{}`", expr.ty, node.ty)
            }
            Kind::Return { .. } => "`return`".to_string(),
            Kind::Block { .. } => {
                let Some(start) = prefix(&tokens, span) else {
                    continue;
                };
                area = start;
                "`try` ブロック。各文の結果を一層だけ調べます".to_string()
            }
            _ => {
                let Some((name, input, hint)) = operation(node) else {
                    continue;
                };
                area.end = area.start + name.len() as u32;
                let mut detail = format!("`{name}`　{hint}。`{}` → `{}`", input.ty, node.ty);
                if matches!(&input.kind, Kind::Block { statements, .. } if !statements.is_empty()) {
                    let binding = if matches!(name, "join" | "await") {
                        "var"
                    } else {
                        "let"
                    };
                    detail.push_str(&format!(
                        "\n\n分割例　`{{ {binding} pending = {{ … }}; {name} pending }}`"
                    ));
                }
                detail
            }
        };
        if area.start <= offset && offset < area.end {
            selected.push((area, text));
        }
    }
    let (area, mut text) = selected.into_iter().min_by_key(|(area, _)| area.len())?;
    let callback = nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Kind::Lambda { body, params, .. } if contains(body.span, area) => {
                let names = params
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let head = if names.is_empty() || names.contains(['(', ',']) {
                    format!("({names}) =>")
                } else {
                    format!("{names} =>")
                };
                Some((
                    n.span,
                    format!("内側のコールバック `{head}`　`{}`", n.ty),
                ))
            }
            Kind::Async { body, .. } if contains(body.span, area) => {
                Some((n.span, format!("内側の `async`　`{}`", n.ty)))
            }
            _ => None,
        })
        .min_by_key(|(s, _)| s.len());
    if let Some((scope, description)) = callback {
        text.push_str(&format!("\n\n戻り先は{description}"));
        if let Some(call) = nodes
            .iter()
            .filter(|n| {
                matches!(&n.kind, Kind::Call { args, .. }
            if args.iter().any(|arg| arg.span == scope))
            })
            .min_by_key(|n| n.span.len())
        {
            if let Kind::Call { callee, .. } = &call.kind {
                text.push_str(&format!(
                    "\n\n外側の `{}` の結果　`{}`",
                    slice(source, callee.span)?,
                    call.ty
                ));
            }
        }
    } else {
        text.push_str(&format!(
            "\n\n戻り先は関数 `{}`　`{}`",
            function.name, function.return_type
        ));
    }
    Some(
        json!({"contents":{"kind":"markdown","value":text}, "range":byte_span_to_lsp_range(source, area)?}),
    )
}

fn expand(
    source: &str,
    tokens: &[Token],
    nodes: &[&TypedExpr],
    block: Span,
    start: Span,
) -> Option<String> {
    let mut changes = BTreeSet::new();
    changes.insert((start.start, start.end, ""));
    for node in nodes {
        if !contains(block, node.span) {
            continue;
        }
        match &node.kind {
            Kind::Propagate { expr } if expr.span == node.span => {
                // 合流後の伝播を枝ごとに複製しない。ブロック自身の場合だけ末尾式を囲う。
                let site = match &expr.kind {
                    Kind::Block {
                        tail: Some(tail), ..
                    } => tail.span,
                    _ => expr.span,
                };
                changes.insert((site.start, site.start, "try ("));
                changes.insert((site.end, site.end, ")"));
            }
            Kind::Block { .. } => {
                if let Some(mark) = prefix(tokens, node.span) {
                    changes.insert((mark.start, mark.end, ""));
                }
            }
            _ => {}
        }
    }
    for pair in tokens.windows(2) {
        if contains(block, pair[0].span)
            && slice(source, pair[0].span) == Some("keep")
            && matches!(pair[1].kind, K::KeywordLet | K::KeywordVar)
        {
            changes.insert((pair[0].span.start, pair[0].span.end, ""));
        }
    }
    let mut changed = source.to_owned();
    for (lo, hi, replacement) in changes.into_iter().rev() {
        changed.replace_range(lo as usize..hi as usize, replacement);
    }
    Some(changed)
}

pub(super) fn actions(
    document: &OpenDocument,
    requested: Range,
    report: &TypecheckReport,
) -> Vec<Value> {
    let source = &document.text;
    let tokens = lex_source(source).tokens;
    let nodes = nodes(report);
    let mut result = Vec::new();
    for node in &nodes {
        let (title, area, changed) = if let Some((name, input, _)) = operation(node) {
            if !matches!(&input.kind, Kind::Block { statements, .. } if !statements.is_empty()) {
                continue;
            }
            let Some(raw) = slice(source, input.span) else {
                continue;
            };
            let Some(full) = slice(source, node.span) else {
                continue;
            };
            if !full.starts_with(name) || !full.ends_with(raw) {
                continue;
            }
            let var = (0..)
                .map(|i| format!("pending{i}"))
                .find(|s| !source.contains(s))
                .unwrap();
            let mut changed = source.clone();
            // 元のブロックを初期化式に残して defer と捕捉の範囲を維持する。
            let binding = if matches!(name, "join" | "await") {
                "var"
            } else {
                "let"
            };
            let value = &full[name.len()..];
            changed.replace_range(
                node.span.start as usize..node.span.end as usize,
                &format!("{{ {binding} {var} ={value}; {name} {var} }}"),
            );
            (
                format!("`{name}` の入力を先に評価する形に分ける"),
                node.span,
                changed,
            )
        } else if matches!(node.kind, Kind::Block { .. }) {
            let Some(mark) = prefix(&tokens, node.span) else {
                continue;
            };
            let Some(changed) = expand(source, &tokens, &nodes, node.span, mark) else {
                continue;
            };
            ("自動伝播を明示的な try に展開".to_string(), mark, changed)
        } else {
            continue;
        };
        let Some(range) = byte_span_to_lsp_range(source, area) else {
            continue;
        };
        if !lsp_ranges_intersect(&range, requested) {
            continue;
        }
        let parsed = crate::analysis::analyze_source(&changed);
        if !parsed.diagnostics.is_empty()
            || !TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
                .is_success()
        {
            continue;
        }
        let Some(whole) = byte_span_to_lsp_range(source, Span::new(0, source.len() as u32)) else {
            continue;
        };
        let edit = build_single_text_workspace_edit(&document.uri, whole, changed);
        result.push(json!({"title":title, "kind":"refactor.rewrite", "edit":edit}));
    }
    result
}
