//! Token parser value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.parse.token_any" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::TokenAny)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "token_any argument mismatch",
            )),
        },
        "std.parse.token_kind" => match args.as_slice() {
            [MirValue::Int(kind)] if (0..=i128::from(u32::MAX)).contains(kind) => {
                context.allocate(MirValue::Parser(ParserValue::TokenKind(*kind as u32)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.token.kind_invalid",
                "token_kind requires a UInt32-compatible kind",
            )),
        },
        "std.parse.token_lexeme" => match args.as_slice() {
            [MirValue::String(text)] => {
                context.allocate(MirValue::Parser(ParserValue::TokenLexeme(text.clone())))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "token_lexeme argument mismatch",
            )),
        },
        "std.parse.token_position" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::TokenPosition)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "token_position argument mismatch",
            )),
        },
        "std.parse.token_view_any" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::TokenViewAny)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "token_view_any argument mismatch",
            )),
        },
        "std.parse.token_view_kind" => match args.as_slice() {
            [MirValue::Int(kind)] if (0..=i128::from(u32::MAX)).contains(kind) => {
                context.allocate(MirValue::Parser(ParserValue::TokenViewKind(*kind as u32)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.token.kind_invalid",
                "token_view_kind requires a UInt32-compatible kind",
            )),
        },
        "std.parse.token_view_lexeme" => match args.as_slice() {
            [MirValue::String(text)] => {
                context.allocate(MirValue::Parser(ParserValue::TokenViewLexeme(text.clone())))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "token_view_lexeme argument mismatch",
            )),
        },
        "std.parse.token_decode" => match args.as_slice() {
            [MirValue::Parser(parser), MirValue::Closure(decoder)] => {
                context.allocate(MirValue::Parser(ParserValue::TokenDecode(
                    Box::new(parser.clone()),
                    decoder.clone(),
                )))
            }
            [MirValue::Parser(parser), MirValue::String(decoder)] => {
                context.allocate(MirValue::Parser(ParserValue::TokenDecodeFunction(
                    Box::new(parser.clone()),
                    decoder.clone(),
                )))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "token_decode argument mismatch",
            )),
        },
        _ => Err(at_expr(
            function_name,
            expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}
