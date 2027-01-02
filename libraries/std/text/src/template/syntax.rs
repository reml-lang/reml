//! Parses template source into instructions.

use super::filter::{FilterCall, FilterRegistry};
use super::program::{Instruction, Operation, Program};
use super::{html, Failure};
use std::ops::Range;
use std::sync::Arc;
use unicode_ident::{is_xid_continue, is_xid_start};

enum Block {
    If(usize),
    Else { opening: usize, jump: usize },
    For(usize),
}

impl Block {
    fn instruction(&self) -> usize {
        match *self {
            Self::If(index) | Self::Else { opening: index, .. } | Self::For(index) => index,
        }
    }
}

impl Program {
    pub(super) fn compile(
        source: String,
        max_nodes: usize,
        max_depth: usize,
    ) -> Result<Self, Failure> {
        Self::compile_with_filters(source, max_nodes, max_depth, Arc::default())
    }

    pub(super) fn compile_with_filters(
        source: String,
        max_nodes: usize,
        max_depth: usize,
        filters: Arc<FilterRegistry>,
    ) -> Result<Self, Failure> {
        let mut instructions = Vec::new();
        let mut blocks = Vec::new();
        let mut html_conflict = None;
        let mut nodes = 1;
        let mut offset = 0;
        while let Some(start) = next_marker(&source, offset) {
            let marker = &source.as_bytes()[start..start + 2];
            if marker == b"}}" {
                return Err(parse_error(
                    "対応する開始記号がない埋め込みの終了記号です。",
                    start..start + 2,
                ));
            }
            let closing = if marker == b"{{" { "}}" } else { "%}" };
            let end = find_end(&source, start, closing)?;
            let span = start..end + 2;
            let literal = offset..start;
            if html_conflict.is_none() {
                if let Err(reason) = html::text_boundary(&source[literal.clone()]) {
                    html_conflict = Some((span.clone(), reason));
                }
            }
            if !literal.is_empty() {
                instructions.push(Instruction {
                    span: literal,
                    operation: Operation::Literal,
                });
            }
            offset = span.end;

            let inner = &source[start + 2..end];
            let operation = if marker == b"{{" {
                interpolation(
                    &source,
                    start + 2..end,
                    &filters,
                    max_nodes.saturating_sub(nodes + 1),
                )?
            } else {
                let mut words = inner.split_whitespace();
                let keyword = words.next();
                let arguments = (words.next(), words.next(), words.next(), words.next());
                match (keyword, arguments) {
                    (Some("if"), (Some(name), None, None, None)) if identifier(name) => {
                        open_block(&mut blocks, Block::If(instructions.len()), max_depth, &span)?;
                        Operation::If {
                            name: name.into(),
                            skip: 0,
                        }
                    }
                    (Some("for"), (Some(binding), Some("in"), Some(name), None))
                        if identifier(binding) && identifier(name) =>
                    {
                        open_block(
                            &mut blocks,
                            Block::For(instructions.len()),
                            max_depth,
                            &span,
                        )?;
                        Operation::For {
                            binding: binding.into(),
                            name: name.into(),
                            skip: 0,
                        }
                    }
                    (Some("else"), (None, None, None, None)) => {
                        let Some(block @ Block::If(_)) = blocks.last_mut() else {
                            return Err(parse_error("対応する if がない else です。", span));
                        };
                        let opening = block.instruction();
                        let branch = instructions.len();
                        set_skip(&mut instructions, opening, branch + 1);
                        *block = Block::Else {
                            opening,
                            jump: branch,
                        };
                        instructions.push(Instruction {
                            span,
                            operation: Operation::Jump(0),
                        });
                        continue;
                    }
                    (Some("endif"), (None, None, None, None)) => {
                        let index = match blocks.pop() {
                            Some(Block::If(index) | Block::Else { jump: index, .. }) => index,
                            _ => return Err(parse_error("対応する if がない endif です。", span)),
                        };
                        let next = instructions.len();
                        set_skip(&mut instructions, index, next);
                        continue;
                    }
                    (Some("endfor"), (None, None, None, None)) => {
                        let Some(Block::For(index)) = blocks.pop() else {
                            return Err(parse_error("対応する for がない endfor です。", span));
                        };
                        let next = instructions.len();
                        set_skip(&mut instructions, index, next + 1);
                        instructions.push(Instruction {
                            span,
                            operation: Operation::Next(index + 1),
                        });
                        continue;
                    }
                    (Some("if" | "for" | "else" | "endif" | "endfor") | None, _) => {
                        return Err(parse_error("制御ブロックの指定が不正です。", span));
                    }
                    _ => {
                        return Err(Failure::at(
                            "std.text.template.unsupported",
                            "この制御ブロックはこの版のテンプレートでは使えません。",
                            span,
                        ));
                    }
                }
            };
            let added = match &operation {
                Operation::Value { filters, .. } => {
                    1 + filters
                        .iter()
                        .map(|call| 1 + call.arguments.len())
                        .sum::<usize>()
                }
                _ => 1,
            };
            // The root, interpolation, control block, filter and argument each cost one node.
            if added > max_nodes.saturating_sub(nodes) {
                return Err(Failure::at(
                    "std.text.template.limit",
                    "埋め込みや制御ブロックを追加すると max_nodes を超えます。",
                    span,
                ));
            }
            nodes += added;
            instructions.push(Instruction { span, operation });
        }
        if let Some(block) = blocks.last() {
            return Err(parse_error(
                "制御ブロックが閉じていません。",
                instructions[block.instruction()].span.clone(),
            ));
        }
        if offset < source.len() {
            instructions.push(Instruction {
                span: offset..source.len(),
                operation: Operation::Literal,
            });
        }
        Ok(Self {
            source,
            instructions,
            max_depth,
            filters,
            html_conflict,
        })
    }
}

pub(super) fn identifier(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|ch| ch == '_' || is_xid_start(ch)) && chars.all(is_xid_continue)
}

fn open_block(
    blocks: &mut Vec<Block>,
    block: Block,
    max_depth: usize,
    span: &Range<usize>,
) -> Result<(), Failure> {
    if blocks.len() >= max_depth {
        return Err(Failure::at(
            "std.text.template.depth_limit",
            "制御ブロックの入れ子が max_depth を超えます。",
            span.clone(),
        ));
    }
    blocks.push(block);
    Ok(())
}

fn set_skip(instructions: &mut [Instruction], index: usize, next: usize) {
    match &mut instructions[index].operation {
        Operation::If { skip, .. } | Operation::For { skip, .. } | Operation::Jump(skip) => {
            *skip = next;
        }
        _ => unreachable!("control block index"),
    }
}

fn next_marker(source: &str, offset: usize) -> Option<usize> {
    source.as_bytes()[offset..]
        .windows(2)
        .position(|pair| matches!(pair, b"{{" | b"}}" | b"{%"))
        .map(|relative| offset + relative)
}

fn find_end(source: &str, start: usize, closing: &str) -> Result<usize, Failure> {
    let inner_start = start + 2;
    let closer = closing.as_bytes();
    for (offset, pair) in source.as_bytes()[inner_start..].windows(2).enumerate() {
        let end = inner_start + offset;
        if pair == closer {
            return Ok(end);
        }
        if matches!(pair, b"{{" | b"{%" | b"}}" | b"%}") {
            return Err(parse_error(
                "テンプレート構文の区切りが対応していません。",
                end..end + 2,
            ));
        }
    }
    Err(parse_error(
        "テンプレート構文が閉じていません。",
        start..source.len(),
    ))
}

fn parse_error(message: &str, span: Range<usize>) -> Failure {
    Failure::at("std.text.template.parse", message, span)
}

fn interpolation(
    source: &str,
    inner: Range<usize>,
    registry: &FilterRegistry,
    mut remaining: usize,
) -> Result<Operation, Failure> {
    let mut parts = source[inner.clone()].split('|');
    let reference = parts.next().expect("split always has one part");
    let name = trim_span(reference, inner.start);
    if name.is_empty() {
        return Err(parse_error(
            "埋め込みの値の名前が空です。",
            inner.start - 2..inner.end + 2,
        ));
    }
    let mut filters = Vec::new();
    let mut start = inner.start + reference.len();
    for part in parts {
        let separator = start;
        start += 1;
        let node = trim_span(part, start);
        if node.is_empty() {
            return Err(parse_error(
                "フィルターの名前が空です。",
                separator..separator + 1,
            ));
        }
        let Some(argument_budget) = remaining.checked_sub(1) else {
            return Err(filter_limit(node));
        };
        let call = filter_call(source, node, registry, argument_budget)?;
        remaining = argument_budget - call.arguments.len();
        filters.push(call);
        start += part.len();
    }
    Ok(Operation::Value { name, filters })
}

fn filter_call(
    source: &str,
    node: Range<usize>,
    registry: &FilterRegistry,
    argument_budget: usize,
) -> Result<FilterCall, Failure> {
    let segment = &source[node.clone()];
    let name_end = segment
        .find(|ch: char| ch.is_whitespace() || ch == '(')
        .unwrap_or(segment.len());
    let name = node.start..node.start + name_end;
    let identifier_text = &source[name.clone()];
    if !identifier(identifier_text) {
        return Err(parse_error("フィルターの名前が不正です。", name));
    }
    let index = registry.resolve(identifier_text, name.clone())?;
    let tail = trim_span(&source[name.end..node.end], name.end);
    let mut arguments = Vec::new();
    if !tail.is_empty() {
        let raw = &source[tail.clone()];
        let inside = raw
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'))
            .ok_or_else(|| parse_error("フィルター引数の書式が不正です。", tail.clone()))?;
        if !inside.trim().is_empty() {
            let mut offset = tail.start + 1;
            for argument in inside.split(',') {
                let span = trim_span(argument, offset);
                if !identifier(&source[span.clone()]) {
                    return Err(parse_error(
                        "フィルター引数には値の名前を指定してください。",
                        if span.is_empty() { tail } else { span },
                    ));
                }
                if arguments.len() >= argument_budget {
                    return Err(filter_limit(span));
                }
                arguments.push(span);
                offset += argument.len() + 1;
            }
        }
    }
    Ok(FilterCall {
        index,
        name,
        arguments,
    })
}

fn filter_limit(span: Range<usize>) -> Failure {
    Failure::at(
        "std.text.template.limit",
        "フィルターや引数を追加すると max_nodes を超えます。",
        span,
    )
}

fn trim_span(text: &str, offset: usize) -> Range<usize> {
    let left = text.trim_start();
    let start = offset + text.len() - left.len();
    start..start + left.trim_end().len()
}
