//! Parses inline assembly and collects owned operands independently of type and streaming state.

use super::{
    delimited_with_cut, range_to_span, CutParserExt, Expr, ExprKind, Ident, InlineAsmExpr,
    InlineAsmInput, InlineAsmOutput, TokenKind,
};
use chumsky::{error::Simple, prelude::*, Parser as ChumskyParser};
use std::ops::Range;

#[derive(Clone)]
enum InlineAsmArg {
    Outputs(Vec<InlineAsmOutput>),
    Inputs(Vec<InlineAsmInput>),
    Clobbers(Vec<String>),
    Options(Vec<String>),
}
struct InlineAsmParts {
    outputs: Vec<InlineAsmOutput>,
    inputs: Vec<InlineAsmInput>,
    clobbers: Vec<String>,
    options: Vec<String>,
}

fn build_inline_asm_ident<'src, I>(
    lower_ident: I,
) -> impl ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident.try_map(|ident, span| {
        if ident.name == "inline_asm" {
            Ok(ident)
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    })
}

fn build_inline_asm_output<'src, S, E>(
    string_literal_value: S,
    expr: &E,
) -> impl ChumskyParser<TokenKind, InlineAsmOutput, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    string_literal_value
        .then_ignore(just(TokenKind::Colon))
        .then(expr.clone())
        .map(|(constraint, target)| InlineAsmOutput { constraint, target })
}

fn build_inline_asm_input<'src, S, E>(
    string_literal_value: S,
    expr: &E,
) -> impl ChumskyParser<TokenKind, InlineAsmInput, Error = Simple<TokenKind>> + Clone + 'src
where
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    string_literal_value
        .then_ignore(just(TokenKind::Colon))
        .then(expr.clone())
        .map(|(constraint, expr)| InlineAsmInput { constraint, expr })
}

fn build_inline_asm_outputs<'src, I, O>(
    lower_ident: I,
    inline_asm_output: O,
) -> impl ChumskyParser<TokenKind, InlineAsmArg, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    O: ChumskyParser<TokenKind, InlineAsmOutput, Error = Simple<TokenKind>> + Clone + 'src,
{
    lower_ident
        .try_map(|ident, span| {
            if ident.name == "outputs" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            inline_asm_output
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|outputs| outputs.unwrap_or_default()),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Outputs)
}

fn build_inline_asm_inputs<'src, I, O>(
    lower_ident: I,
    inline_asm_input: O,
) -> impl ChumskyParser<TokenKind, InlineAsmArg, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    O: ChumskyParser<TokenKind, InlineAsmInput, Error = Simple<TokenKind>> + Clone + 'src,
{
    lower_ident
        .try_map(|ident, span| {
            if ident.name == "inputs" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            inline_asm_input
                .separated_by(just(TokenKind::Comma))
                .allow_trailing()
                .or_not()
                .map(|inputs| inputs.unwrap_or_default()),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Inputs)
}

fn build_inline_asm_clobbers<'src, I, S>(
    lower_ident: I,
    string_literal_value: S,
) -> impl ChumskyParser<TokenKind, InlineAsmArg, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident
        .try_map(|ident, span| {
            if ident.name == "clobbers" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            string_literal_value
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Clobbers)
}

fn build_inline_asm_options<'src, I, S>(
    lower_ident: I,
    string_literal_value: S,
) -> impl ChumskyParser<TokenKind, InlineAsmArg, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident
        .try_map(|ident, span| {
            if ident.name == "options" {
                Ok(())
            } else {
                Err(Simple::expected_input_found(span, Vec::new(), None))
            }
        })
        .ignore_then(delimited_with_cut(
            TokenKind::LParen,
            string_literal_value
                .separated_by(just(TokenKind::Comma))
                .allow_trailing(),
            TokenKind::RParen,
        ))
        .map(InlineAsmArg::Options)
}

pub(super) fn build_inline_asm<'src, I, S, E>(
    lower_ident: I,
    string_literal_value: S,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    S: ChumskyParser<TokenKind, String, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let inline_asm_ident = build_inline_asm_ident(lower_ident);

    let inline_asm_output = build_inline_asm_output(string_literal_value, expr);

    let inline_asm_input = build_inline_asm_input(string_literal_value, expr);

    let inline_asm_outputs = build_inline_asm_outputs(lower_ident, inline_asm_output);

    let inline_asm_inputs = build_inline_asm_inputs(lower_ident, inline_asm_input);

    let inline_asm_clobbers = build_inline_asm_clobbers(lower_ident, string_literal_value);

    let inline_asm_options = build_inline_asm_options(lower_ident, string_literal_value);

    let inline_asm_arg = choice((
        inline_asm_outputs,
        inline_asm_inputs,
        inline_asm_clobbers,
        inline_asm_options,
    ));

    inline_asm_ident
        .ignore_then(just(TokenKind::LParen))
        .ignore_then(string_literal_value)
        .then(
            just(TokenKind::Comma)
                .ignore_then(
                    inline_asm_arg
                        .clone()
                        .separated_by(just(TokenKind::Comma))
                        .allow_trailing(),
                )
                .or_not(),
        )
        .then_ignore(just(TokenKind::RParen).cut())
        .map_with_span(|(template, args), span: Range<usize>| {
            make_inline_asm_expr(template, args, span)
        })
}

fn append_inline_asm_arg(parts: &mut InlineAsmParts, arg: InlineAsmArg) {
    match arg {
        InlineAsmArg::Outputs(items) => parts.outputs.extend(items),
        InlineAsmArg::Inputs(items) => parts.inputs.extend(items),
        InlineAsmArg::Clobbers(items) => parts.clobbers.extend(items),
        InlineAsmArg::Options(items) => parts.options.extend(items),
    }
}

fn collect_inline_asm_args(args: Option<Vec<InlineAsmArg>>) -> InlineAsmParts {
    let mut parts = InlineAsmParts {
        outputs: Vec::new(),
        inputs: Vec::new(),
        clobbers: Vec::new(),
        options: Vec::new(),
    };
    for arg in args.unwrap_or_default() {
        append_inline_asm_arg(&mut parts, arg);
    }
    parts
}

fn make_inline_asm_expr(
    template: String,
    args: Option<Vec<InlineAsmArg>>,
    span: Range<usize>,
) -> Expr {
    let InlineAsmParts {
        outputs,
        inputs,
        clobbers,
        options,
    } = collect_inline_asm_args(args);
    Expr {
        span: range_to_span(span),
        kind: ExprKind::InlineAsm(InlineAsmExpr {
            template,
            outputs,
            inputs,
            clobbers,
            options,
        }),
    }
}

#[cfg(test)]
#[path = "expr_inline_asm_tests.rs"]
mod tests;
