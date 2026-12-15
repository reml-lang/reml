//! Builds literal values without needing a MIR index or expression ID.
use super::super::{
    emit_array_literal_value_from_elements, emit_bytes_literal_value, emit_c_string_literal_value, emit_char_literal_value,
    emit_float_literal_value_for_type, emit_literal_diagnostic_error_value,
    emit_record_literal_value_from_fields, emit_set_literal_value_from_elements,
    emit_string_literal_value, emit_tuple_literal_value_from_elements, emit_unit_value,
    is_char_type_token, llvm_integer_bit_width, map_type_token_to_llvm, parse_literal_summary,
    EmittedValue, LiteralSummary, LlvmBuilder,
};

pub(in crate::codegen) fn emit(summary: &str, ty: &str, ssa: &mut LlvmBuilder) -> EmittedValue {
    match parse_literal_summary(summary) {
        LiteralSummary::Unit => emit_unit_value(ssa),
        LiteralSummary::Bool(value) => EmittedValue {
            ty: ssa.bool_type(),
            operand: if value { "true".into() } else { "false".into() },
            instrs: vec![],
        },
        LiteralSummary::Int(value) => EmittedValue {
            ty: map_type_token_to_llvm(ty, ssa)
                .filter(|ty| llvm_integer_bit_width(ty).is_some())
                .unwrap_or_else(|| "i64".into()),
            operand: value.to_string(),
            instrs: vec![],
        },
        LiteralSummary::String(value) if ty == reml_contracts::stdlib::v3::C_STR_VIEW_TYPE => {
            emit_c_string_literal_value(&value, ssa)
        }
        LiteralSummary::String(value) => emit_string_literal_value(&value, ssa),
        LiteralSummary::Bytes(value) => emit_bytes_literal_value(&value, ssa),
        LiteralSummary::Set { elements } => emit_set_literal_value_from_elements(&elements, ssa),
        LiteralSummary::Float { raw } => emit_float_literal_value_for_type(&raw, ty, ssa),
        LiteralSummary::Char { value } => {
            emit_char_literal_value(&value, !is_char_type_token(ty), ssa)
        }
        LiteralSummary::Tuple { elements } => {
            emit_tuple_literal_value_from_elements(&elements, Some(ty), ssa)
        }
        LiteralSummary::Array { elements } => {
            emit_array_literal_value_from_elements(&elements, ty, ssa)
        }
        LiteralSummary::Record { type_name, fields } => {
            emit_record_literal_value_from_fields(&fields, type_name.as_deref(), ssa)
        }
        LiteralSummary::Unknown { kind } => emit_literal_diagnostic_error_value(
            ssa,
            "unknown",
            kind.map(|value| format!("kind={value}")),
        ),
    }
}
