//! Selects intrinsics and applies the fixed ABI for zero-argument lexer constructors.
use super::super::{
    BuiltinCallKind, EmittedValue, LlvmBuilder, LlvmInstr, MirExprId, INTRINSIC_PARSE_LEX_BOL,
    INTRINSIC_PARSE_LEX_CHAR_LIT, INTRINSIC_PARSE_LEX_COLUMN, INTRINSIC_PARSE_LEX_EOL,
    INTRINSIC_PARSE_LEX_FLOAT, INTRINSIC_PARSE_LEX_FORBID_BIDI_CONTROLS,
    INTRINSIC_PARSE_LEX_GRAPHEME, INTRINSIC_PARSE_LEX_HSPACE0, INTRINSIC_PARSE_LEX_HSPACE1,
    INTRINSIC_PARSE_LEX_IDENTIFIER, INTRINSIC_PARSE_LEX_INT10, INTRINSIC_PARSE_LEX_INT_AUTO,
    INTRINSIC_PARSE_LEX_LINE_ENDING, INTRINSIC_PARSE_LEX_PEEK, INTRINSIC_PARSE_LEX_SPACES0,
    INTRINSIC_PARSE_LEX_STRING_LIT, INTRINSIC_PARSE_LEX_STRING_RAW, INTRINSIC_PARSE_LEX_VSPACE0,
    INTRINSIC_PARSE_LEX_WHITESPACE,
};

pub(in crate::codegen) fn emit(
    kind: BuiltinCallKind,
    args: &[MirExprId],
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if !args.is_empty() {
        return None;
    }
    let callee = intrinsic(kind);
    let decl = format!("declare {} {}()", ssa.pointer_type(), callee);
    ssa.register_decl(decl);
    let result = ssa.new_tmp("lex_simple");
    let instrs = vec![LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args: Vec::new(),
    }];
    Some(EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    })
}

fn intrinsic(kind: BuiltinCallKind) -> &'static str {
    match kind {
        BuiltinCallKind::LexLineEnding => INTRINSIC_PARSE_LEX_LINE_ENDING,
        BuiltinCallKind::LexBol => INTRINSIC_PARSE_LEX_BOL,
        BuiltinCallKind::LexEol => INTRINSIC_PARSE_LEX_EOL,
        BuiltinCallKind::LexColumn => INTRINSIC_PARSE_LEX_COLUMN,
        BuiltinCallKind::LexPeek => INTRINSIC_PARSE_LEX_PEEK,
        BuiltinCallKind::LexWhitespace => INTRINSIC_PARSE_LEX_WHITESPACE,
        BuiltinCallKind::LexSpaces0 => INTRINSIC_PARSE_LEX_SPACES0,
        BuiltinCallKind::LexHspace0 => INTRINSIC_PARSE_LEX_HSPACE0,
        BuiltinCallKind::LexHspace1 => INTRINSIC_PARSE_LEX_HSPACE1,
        BuiltinCallKind::LexVspace0 => INTRINSIC_PARSE_LEX_VSPACE0,
        BuiltinCallKind::LexGrapheme => INTRINSIC_PARSE_LEX_GRAPHEME,
        BuiltinCallKind::LexIdentifier => INTRINSIC_PARSE_LEX_IDENTIFIER,
        BuiltinCallKind::LexForbidBidiControls => INTRINSIC_PARSE_LEX_FORBID_BIDI_CONTROLS,
        BuiltinCallKind::LexInt10 => INTRINSIC_PARSE_LEX_INT10,
        BuiltinCallKind::LexIntAuto => INTRINSIC_PARSE_LEX_INT_AUTO,
        BuiltinCallKind::LexFloat => INTRINSIC_PARSE_LEX_FLOAT,
        BuiltinCallKind::LexStringLit => INTRINSIC_PARSE_LEX_STRING_LIT,
        BuiltinCallKind::LexStringRaw => INTRINSIC_PARSE_LEX_STRING_RAW,
        BuiltinCallKind::LexCharLit => INTRINSIC_PARSE_LEX_CHAR_LIT,
        _ => INTRINSIC_PARSE_LEX_LINE_ENDING,
    }
}
