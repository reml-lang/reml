//! Parses `asm` expressions. The type checker gives each name a register.

use super::{
    delimited_with_cut, range_to_span, AsmExpr, AsmOperand, AsmOperandMode, AsmRegister,
    AsmTemplate, CutParserExt, Expr, ExprKind, Ident, TokenKind, TypeAnnot,
};
use crate::parser::asm_template::{asm_template_parts, AsmTemplatePart};
use crate::parser::parse_error::Simple;
use crate::parser::scalar_literals::{parse_string_literal_value, string_value_offsets};
use chumsky::{prelude::*, Parser as ChumskyParser};
use std::ops::Range;

pub(super) const RETIRED_ASM: &str = "`inline_asm` は廃止しました。`unsafe asm(a) -> (sum: i64) { \"add $sum, $a, #1\" }` のように、`asm` 式で書いてください";

enum Clause {
    Scratch(Vec<AsmRegister>),
    Clobbers(Vec<Ident>),
    Options(Vec<Ident>),
}

/// Matches a word that is special only at this position in an `asm` expression.
fn word<'src, I>(
    lower_ident: I,
    expected: &'static str,
) -> impl ChumskyParser<TokenKind, (), Error = Simple<TokenKind>> + Copy + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    lower_ident.try_map(move |ident, span| {
        if ident.name == expected {
            Ok(())
        } else {
            Err(Simple::expected_input_found(span, Vec::new(), None))
        }
    })
}

fn build_operand<'src, I, E>(
    lower_ident: I,
    expr: &E,
) -> impl ChumskyParser<TokenKind, AsmOperand, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let name = lower_ident.then_ignore(just(TokenKind::Colon)).or_not();
    // `mem` marks a place only in front of another name, so a variable called `mem` still works.
    let mem = word(lower_ident, "mem").then_ignore(lower_ident.rewind());
    let mode = choice((
        just(TokenKind::KeywordVar)
            .ignore_then(mem.or_not())
            .map(|mem| match mem {
                Some(()) => AsmOperandMode::VarMem,
                None => AsmOperandMode::Var,
            }),
        just(TokenKind::KeywordConst).to(AsmOperandMode::Const),
        mem.to(AsmOperandMode::Mem),
    ))
    .or_not()
    .map(Option::unwrap_or_default);
    let register = just(TokenKind::KeywordIn)
        .ignore_then(lower_ident.cut())
        .or_not();
    name.then(mode).then(expr.clone()).then(register).try_map(
        |(((name, mode), value), register), span| {
            let name = match (name, &value.kind) {
                (Some(name), _) => Some(name),
                (None, ExprKind::Identifier(variable)) => Some(variable.clone()),
                (None, _) if register.is_some() => None,
                _ => {
                    return Err(Simple::custom(
                        span,
                        "`asm` のオペランドには、`名前: 式` のように名前を付けるか、`式 in x0` のようにレジスタを指定してください",
                    ))
                }
            };
            let takes_register = matches!(mode, AsmOperandMode::Value | AsmOperandMode::Var);
            if register.is_some() && !takes_register {
                return Err(Simple::custom(
                    span,
                    "`mem` と `const` のオペランドには `in` でレジスタを指定できません",
                ));
            }
            Ok(AsmOperand {
                name,
                mode,
                value,
                register,
                implicit: false,
            })
        },
    )
}

fn build_register<'src, I, T>(
    lower_ident: I,
    type_annotation: &T,
) -> impl ChumskyParser<TokenKind, AsmRegister, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
{
    lower_ident
        .then_ignore(just(TokenKind::Colon))
        .then(type_annotation.clone())
        .then(
            just(TokenKind::KeywordIn)
                .ignore_then(lower_ident.cut())
                .or_not(),
        )
        .map(|((name, ty), register)| AsmRegister { name, ty, register })
}

/// Adds the variables that the template reads without an operand, in order of appearance.
///
/// Later passes then see every value that the expression uses among its operands.
fn add_implicit_operands(
    operands: &mut Vec<AsmOperand>,
    results: &[AsmRegister],
    scratch: &[AsmRegister],
    template: &AsmTemplate,
) {
    for (range, part) in asm_template_parts(&template.text) {
        let AsmTemplatePart::Reference { name, .. } = part else {
            continue;
        };
        let declared = operands
            .iter()
            .filter_map(|operand| operand.name.as_ref())
            .chain(results.iter().chain(scratch).map(|item| &item.name))
            .any(|declared| declared.name == name);
        if !declared {
            let name = Ident {
                name: name.to_string(),
                span: template.span_of(range),
            };
            operands.push(AsmOperand {
                value: Expr::identifier(name.clone()),
                name: Some(name),
                mode: AsmOperandMode::Value,
                register: None,
                implicit: true,
            });
        }
    }
}

fn build_template(source: &str, span: Range<usize>) -> AsmTemplate {
    let offsets = string_value_offsets(&source[span.clone()])
        .boundaries
        .into_iter()
        .map(|(text, literal)| (text as u32, (span.start + literal) as u32))
        .collect();
    AsmTemplate {
        text: parse_string_literal_value(source, span.clone()),
        span: range_to_span(span),
        offsets,
    }
}

pub(super) fn build_asm<'src, I, T, E>(
    source: &'src str,
    lower_ident: I,
    type_annotation: &T,
    expr: &E,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
    T: ChumskyParser<TokenKind, TypeAnnot, Error = Simple<TokenKind>> + Clone + 'src,
    E: ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src,
{
    let operands = delimited_with_cut(
        TokenKind::LParen,
        build_operand(lower_ident, expr)
            .separated_by(just(TokenKind::Comma))
            .allow_trailing(),
        TokenKind::RParen,
    );
    let registers = delimited_with_cut(
        TokenKind::LParen,
        build_register(lower_ident, type_annotation)
            .separated_by(just(TokenKind::Comma))
            .at_least(1)
            .allow_trailing(),
        TokenKind::RParen,
    );
    let names = delimited_with_cut(
        TokenKind::LParen,
        lower_ident
            .separated_by(just(TokenKind::Comma))
            .at_least(1)
            .allow_trailing(),
        TokenKind::RParen,
    );
    let results = just(TokenKind::Arrow).ignore_then(registers.clone().cut());
    let clause = choice((
        word(lower_ident, "scratch")
            .ignore_then(registers.cut())
            .map(Clause::Scratch),
        word(lower_ident, "clobbers")
            .ignore_then(names.clone().cut())
            .map(Clause::Clobbers),
        word(lower_ident, "options")
            .ignore_then(names.cut())
            .map(Clause::Options),
    ))
    .map_with_span(|clause, span: Range<usize>| (clause, span));
    let template = delimited_with_cut(
        TokenKind::LBrace,
        just(TokenKind::StringLiteral)
            .map_with_span(move |_, span: Range<usize>| build_template(source, span)),
        TokenKind::RBrace,
    );

    just(TokenKind::KeywordAsm)
        .ignore_then(operands.or_not())
        .then(results.or_not())
        .then(clause.repeated())
        .then(template.cut())
        .map_with_span(|parts, span: Range<usize>| (parts, span))
        .try_map(|((((operands, results), clauses), template), span), _| {
            let mut scratch = None;
            let mut clobbers = None;
            let mut options = None;
            for (clause, clause_span) in clauses {
                let repeated = match clause {
                    Clause::Scratch(items) => scratch.replace(items).is_some(),
                    Clause::Clobbers(items) => clobbers.replace(items).is_some(),
                    Clause::Options(items) => options.replace(items).is_some(),
                };
                if repeated {
                    return Err(Simple::custom(
                        clause_span,
                        "`asm` の `scratch`、`clobbers`、`options` は一度ずつ書いてください",
                    ));
                }
            }
            let mut operands = operands.unwrap_or_default();
            let results = results.unwrap_or_default();
            let scratch = scratch.unwrap_or_default();
            add_implicit_operands(&mut operands, &results, &scratch, &template);
            Ok(Expr {
                span: range_to_span(span),
                kind: ExprKind::Asm(AsmExpr {
                    operands,
                    results,
                    scratch,
                    clobbers: clobbers.unwrap_or_default(),
                    options: options.unwrap_or_default(),
                    template,
                }),
            })
        })
}

/// Reads the retired `inline_asm("...", ...)` as a whole, so that its arguments cause no further
/// errors. A function of the same name still works unless its first argument is a string literal.
pub(super) fn build_retired_asm<'src, I>(
    lower_ident: I,
) -> impl ChumskyParser<TokenKind, Expr, Error = Simple<TokenKind>> + Clone + 'src
where
    I: ChumskyParser<TokenKind, Ident, Error = Simple<TokenKind>> + Copy + 'src,
{
    let argument = recursive(|argument| {
        let nested = argument
            .repeated()
            .delimited_by(just(TokenKind::LParen), just(TokenKind::RParen))
            .ignored();
        let other =
            filter(|token: &TokenKind| !matches!(token, TokenKind::LParen | TokenKind::RParen));
        nested.or(other.ignored())
    });
    word(lower_ident, "inline_asm")
        .map_with_span(|(), span: Range<usize>| span)
        .then_ignore(just(TokenKind::LParen))
        .then_ignore(just(TokenKind::StringLiteral))
        .then_ignore(argument.repeated())
        .then_ignore(just(TokenKind::RParen))
        .validate(|name, span: Range<usize>, emit| {
            emit(Simple::custom(name, RETIRED_ASM));
            Expr {
                span: range_to_span(span),
                kind: ExprKind::Asm(AsmExpr::default()),
            }
        })
}
