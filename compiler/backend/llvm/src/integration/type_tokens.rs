//! Maps MIR type tokens to backend types without side effects.
use crate::codegen::is_parse_result_type_token;
use crate::type_mapping::RemlType;
use reml_analysis_model::fixed_integer_semantics::{integer_slice_borrow, FixedScalarArrayType};
use reml_mir::c_scalar::{CIntegerType, C_PTRDIFF_T, C_SIZE_T};

/// Converts a Reml type token to `RemlType`.
pub(crate) fn parse_reml_type(token: &str) -> RemlType {
    parse_reml_type_with_diagnostics(token, None)
}

/// Maps a Reml value to its calling representation. Fixed scalar arrays use inline storage.
pub(crate) fn parse_reml_value_type(token: &str) -> RemlType {
    if let Some((_, mutable)) = integer_slice_borrow(token) {
        return if mutable {
            RemlType::MutableIntegerSlice
        } else {
            RemlType::ReadOnlyIntegerSlice
        };
    }
    if let Some(nullable) = crate::type_mapping::c_address_nullability(token) {
        return RemlType::CAddress { nullable };
    }
    match parse_reml_type(token) {
        RemlType::Array { element, .. } if FixedScalarArrayType::from_type_token(token).is_none() => {
            RemlType::Slice(element)
        }
        ty => ty,
    }
}

/// Parses a Reml type token and adds a diagnostic when needed.
pub(super) fn parse_reml_type_with_diagnostics(
    token: &str,
    mut diagnostics: Option<&mut Vec<String>>,
) -> RemlType {
    let trimmed = token.trim();
    let lowered = trimmed.to_ascii_lowercase();
    if lowered == "unknown" {
        if let Some(diagnostics) = diagnostics.as_deref_mut() {
            diagnostics.push(format!(
                "internal.backend.todo.unknown_type: token={trimmed}"
            ));
        }
        return RemlType::Pointer;
    }
    if trimmed.eq_ignore_ascii_case("&str") {
        return RemlType::String;
    }
    if is_parse_result_type_token(trimmed) {
        return RemlType::ParseResult;
    }
    if let Some(rest) = trimmed.strip_prefix('&') {
        return parse_reference_type(rest);
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
        return parse_array_type(trimmed, diagnostics);
    }
    if let Some((name, inner)) = split_generic_type(trimmed) {
        if name.eq_ignore_ascii_case("set") {
            let inner = if inner.is_empty() {
                RemlType::Pointer
            } else {
                parse_reml_type(inner)
            };
            return RemlType::Set(Box::new(inner));
        }
    }
    parse_scalar_type(&lowered)
}

/// Adds a diagnostic message for a fixed-length array.
fn push_fixed_array_diagnostic(
    diagnostics: &mut Option<&mut Vec<String>>,
    token: &str,
    reason: &str,
) {
    if let Some(diagnostics) = diagnostics.as_deref_mut() {
        diagnostics.push(format!(
            "internal.backend.todo.fixed_array_type: token={token} reason={reason}"
        ));
    }
}

/// Splits generic types of the form `Foo<Bar>`.
fn split_generic_type(token: &str) -> Option<(&str, &str)> {
    let trimmed = token.trim();
    let open = trimmed.find('<')?;
    if !trimmed.ends_with('>') {
        return None;
    }
    let name = trimmed[..open].trim();
    let inner = trimmed[open + 1..trimmed.len() - 1].trim();
    if name.is_empty() {
        return None;
    }
    Some((name, inner))
}

fn parse_reference_type(rest: &str) -> RemlType {
    let rest = rest.trim_start();
    let (mutable, inner) = match rest
        .strip_prefix("write")
        .filter(|after| after.is_empty() || after.starts_with(char::is_whitespace))
    {
        Some(after_mut) => (true, after_mut.trim_start()),
        None => (false, rest),
    };
    if inner.is_empty() {
        return RemlType::Pointer;
    }
    RemlType::Ref {
        mutable,
        to: Box::new(parse_reml_type(inner)),
    }
}

fn parse_scalar_type(lowered: &str) -> RemlType {
    match lowered {
        "unit" | "void" => RemlType::Unit,
        "bool" => RemlType::Bool,
        "char" => RemlType::Char,
        "i8" | "int8" => RemlType::I8,
        "i16" | "int16" => RemlType::I16,
        "i32" | "int32" => RemlType::I32,
        "i64" | "int64" | "int" | "isize" => RemlType::I64,
        "u8" | "uint8" => RemlType::U8,
        "u16" | "uint16" => RemlType::U16,
        "u32" | "uint32" => RemlType::U32,
        "u64" | "uint64" | "uint" | "usize" => RemlType::U64,
        "f32" | "float32" => RemlType::F32,
        "f64" | "float64" | "double" | "float" => RemlType::F64,
        "memorysize" => RemlType::MemorySize,
        "memoryoffset" => RemlType::MemoryOffset,
        "memoryaddress" => RemlType::MemoryAddress,
        C_SIZE_T => RemlType::CSize,
        C_PTRDIFF_T => RemlType::CPtrDiff,
        "pointer" | "ptr" | "i8*" => RemlType::Pointer,
        "string" | "str" => RemlType::String,
        _ => CIntegerType::from_mir_token(lowered)
            .map(RemlType::CInteger)
            .unwrap_or(RemlType::Pointer),
    }
}

fn parse_array_type(trimmed: &str, mut diagnostics: Option<&mut Vec<String>>) -> RemlType {
    let inner = trimmed[1..trimmed.len() - 1].trim();
    if inner.is_empty() {
        return RemlType::Pointer;
    }
    let mut depth = 0usize;
    let length_separator = inner.char_indices().find_map(|(index, ch)| {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => return Some(index),
            _ => {}
        }
        None
    });
    if let Some(separator) = length_separator {
        let (element, length) = (&inner[..separator], &inner[separator + 1..]);
        let element = element.trim();
        let length = length.trim();
        let length = match parse_fixed_array_length(element, length) {
            Ok(length) => length,
            Err(reason) => {
                push_fixed_array_diagnostic(&mut diagnostics, trimmed, reason);
                return RemlType::Pointer;
            }
        };
        let element = parse_reml_type_with_diagnostics(element, diagnostics.as_deref_mut());
        return RemlType::Array {
            element: Box::new(element),
            length,
        };
    }
    RemlType::Slice(Box::new(parse_reml_type_with_diagnostics(
        inner,
        diagnostics,
    )))
}

fn parse_fixed_array_length(element: &str, length: &str) -> Result<u64, &'static str> {
    if element.is_empty() {
        return Err("element_empty");
    }
    if length.is_empty() {
        return Err("length_empty");
    }
    if length.starts_with('-') {
        return Err("length_negative");
    }
    if !length.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("length_not_decimal");
    }
    length.parse::<u64>().map_err(|_| "length_overflow")
}
