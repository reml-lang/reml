use super::*;
pub(super) use reml_runtime_core::path::EffectiveStyle;

pub(super) fn decode_layout_profile(value: &MirValue) -> Result<PlanLayoutProfile, &'static str> {
    let MirValue::Record(fields) = value else {
        return Err("layout profile must be a record");
    };
    let string = |name| match fields.get(name) {
        Some(MirValue::String(value)) => Some(value.clone()),
        _ => None,
    };
    let boolean = |name| match fields.get(name) {
        Some(MirValue::Bool(value)) => Some(*value),
        _ => None,
    };
    Ok(PlanLayoutProfile {
        indent_token: string("indent_token").ok_or("layout profile indent_token is missing")?,
        dedent_token: string("dedent_token").ok_or("layout profile dedent_token is missing")?,
        newline_token: string("newline_token").ok_or("layout profile newline_token is missing")?,
        offside: boolean("offside").ok_or("layout profile offside is missing")?,
        allow_mixed_tabs: boolean("allow_mixed_tabs")
            .ok_or("layout profile allow_mixed_tabs is missing")?,
    })
}

pub(super) fn decode_parser_recovery_profile(config: &[MirValue]) -> ParserRecoveryProfile {
    config
        .iter()
        .rev()
        .find_map(|value| match value {
            MirValue::Constructor { name, args } if name == "RecoveryProfile" => {
                let [MirValue::Constructor { name: mode, .. }, MirValue::Int(max), MirValue::Array(tokens)] =
                    args.as_slice()
                else {
                    return None;
                };
                Some(ParserRecoveryProfile {
                    collect: mode == "RecoveryMode.Collect",
                    max_diagnostics: usize::try_from(*max).unwrap_or(0),
                    sync_tokens: tokens
                        .iter()
                        .filter_map(|token| match token {
                            MirValue::String(token) => Some(token.clone()),
                            _ => None,
                        })
                        .collect(),
                })
            }
            _ => None,
        })
        .unwrap_or_default()
}

pub(super) fn decode_parse_whitespace_profile(config: &[MirValue]) -> Option<bool> {
    config.iter().rev().find_map(|value| match value {
        MirValue::Constructor { name, args } if name == "LexProfile" => match args.as_slice() {
            [_, MirValue::Constructor { name, .. }] => match name.as_str() {
                "IdentifierProfile.Unicode" => Some(false),
                "IdentifierProfile.AsciiCompat" => Some(true),
                _ => None,
            },
            _ => None,
        },
        MirValue::Record(extensions) => {
            let MirValue::Record(profile) = extensions.get("lex")? else {
                return None;
            };
            let MirValue::String(name) = profile.get("identifier_profile")? else {
                return None;
            };
            Some(name == "ascii-compat")
        }
        _ => None,
    })
}

pub(super) fn decode_public_parse_execution_limits(
    config: &[MirValue],
    outer_input_bytes: usize,
    outer_steps: u64,
    outer_call_depth: usize,
) -> PlanExecutionLimits {
    use reml_parse_plan::public_limits::{
        public_limit_key, PublicLimitValues, PublicLimits, TYPED_LIMIT_KEYS,
    };

    let mut typed = PublicLimitValues::new();
    let mut compatibility = PublicLimitValues::new();
    let integer = |value: &MirValue| match value {
        MirValue::Int(value) => Some(*value),
        _ => None,
    };
    for value in config {
        match value {
            MirValue::Constructor { name, args } if name == "ParseLimits" => {
                typed = TYPED_LIMIT_KEYS
                    .into_iter()
                    .zip(args.iter().map(integer))
                    .collect();
            }
            MirValue::Record(entries) => {
                for (key, value) in entries {
                    if let Some(key) = key.strip_prefix("limits.").and_then(public_limit_key) {
                        compatibility.insert(key, integer(value));
                    }
                }
            }
            _ => {}
        }
    }
    let defaults = PlanExecutionLimits::default();
    let ceilings = PlanExecutionLimits {
        max_input_bytes: defaults.max_input_bytes.min(outer_input_bytes),
        max_steps: defaults.max_steps.min(outer_steps),
        max_call_depth: defaults.max_call_depth.min(outer_call_depth),
        max_ast_nodes: defaults.max_repeat_items as u64,
        ..defaults
    };
    let mut limits = PublicLimits::apply(&typed, &compatibility, ceilings);
    limits.ascii_whitespace_only = decode_parse_whitespace_profile(config).unwrap_or_default();
    let recovery = decode_parser_recovery_profile(config);
    limits.recovery_enabled = recovery.collect;
    if recovery.collect {
        limits.limit_recovery_diagnostics(recovery.max_diagnostics);
    }
    limits
}

pub(super) fn mir_parser_span(source: Option<&str>, start: usize, end: usize) -> MirValue {
    let position = |byte: usize| {
        if let Some(source) = source {
            let position = reml_parse_plan::lexer::SourcePosition::at(source, byte);
            mir_input_position(
                position.byte as i128,
                position.line as i128,
                position.column as i128,
            )
        } else {
            mir_input_position(byte as i128, 1, byte.saturating_add(1) as i128)
        }
    };
    MirValue::Record(BTreeMap::from([
        ("end".into(), position(end)),
        ("start".into(), position(start)),
    ]))
}

pub(super) fn mir_parse_error_value(
    code: &str,
    message: String,
    span: BTreeMap<String, MirValue>,
    notes: Vec<String>,
    extensions: BTreeMap<String, MirValue>,
) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("code".into(), MirValue::String(code.into())),
        ("extensions".into(), MirValue::Record(extensions)),
        ("message".into(), MirValue::String(message)),
        (
            "notes".into(),
            MirValue::Array(notes.into_iter().map(MirValue::String).collect()),
        ),
        ("span".into(), MirValue::Record(span)),
    ]))
}

pub(super) fn mir_span_byte_range(span: &BTreeMap<String, MirValue>) -> Option<PlanByteSpan> {
    let byte = |edge: &str| {
        let MirValue::Record(position) = span.get(edge)? else {
            return None;
        };
        let MirValue::Int(byte) = position.get("byte")? else {
            return None;
        };
        usize::try_from(*byte).ok()
    };
    let start = byte("start")?;
    let end = byte("end")?;
    (start <= end).then_some(PlanByteSpan { start, end })
}

pub(super) fn plan_diagnostic(
    code: &str,
    message: String,
    primary_span: Option<PlanByteSpan>,
    notes: Vec<String>,
    extensions: BTreeMap<String, JsonValue>,
) -> PlanDiagnostic {
    PlanDiagnostic {
        code: Cow::Owned(code.to_owned()),
        message: Some(message),
        severity: PlanDiagnosticSeverity::Error,
        cause: PlanDiagnosticCause::Syntactic,
        unexpected: None,
        expected: Default::default(),
        context: Default::default(),
        secondary_spans: Vec::new(),
        primary_span,
        action: None,
        stage: Some("parser".into()),
        notes,
        extensions,
        fix: None,
    }
}

pub(super) fn mir_parse_error_to_plan_diagnostic(
    error: &BTreeMap<String, MirValue>,
) -> Result<PlanDiagnostic, &'static str> {
    let MirValue::String(code) = error.get("code").ok_or("ParseError.code is missing")? else {
        return Err("ParseError.code must be String");
    };
    let MirValue::String(message) = error
        .get("message")
        .ok_or("ParseError.message is missing")?
    else {
        return Err("ParseError.message must be String");
    };
    let primary_span = match error.get("span") {
        Some(MirValue::Record(span)) => mir_span_byte_range(span),
        Some(_) => return Err("ParseError.span must be Span"),
        None => None,
    };
    let notes = match error.get("notes") {
        Some(MirValue::Array(notes)) => notes
            .iter()
            .map(|note| match note {
                MirValue::String(note) => Ok(note.clone()),
                _ => Err("ParseError.notes must contain String values"),
            })
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("ParseError.notes must be an Array"),
        None => Vec::new(),
    };
    let extensions = match error.get("extensions") {
        Some(MirValue::Record(extensions)) => extensions
            .iter()
            .map(|(key, value)| (key.clone(), mir_value_to_json(value)))
            .collect(),
        Some(_) => return Err("ParseError.extensions must be a Record"),
        None => BTreeMap::new(),
    };
    Ok(plan_diagnostic(
        code,
        message.clone(),
        primary_span,
        notes,
        extensions,
    ))
}

/// Converts a Reml floating-point literal to a runtime value.
///
/// MIR keeps the literal's original spelling for diagnostics, so consumers apply the same
/// digit separator rules as the lexer. JSON literals and pattern literals use this one conversion
/// to keep the accepted inputs consistent across the engine.
pub(super) fn parse_float_literal_raw(raw: &str) -> Result<f64, std::num::ParseFloatError> {
    raw.replace('_', "").parse::<f64>()
}

pub(super) fn parse_literal(value: &JsonValue) -> Result<MirValue, String> {
    let kind = value
        .get("kind")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "literal kind is missing".to_string())?;
    match kind {
        "unit" => Ok(MirValue::Unit),
        "bool" => value
            .get("value")
            .and_then(JsonValue::as_bool)
            .map(MirValue::Bool)
            .ok_or_else(|| "Bool literal value missing".into()),
        "int" => value
            .get("value")
            .and_then(reml_mir::integer_literal_value)
            .map(MirValue::Int)
            .ok_or_else(|| "Int literal value missing".into()),
        "float" => {
            let raw = value
                .get("raw")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| "Float raw missing".to_string())?;
            parse_float_literal_raw(raw)
                .map(MirValue::Float)
                .map_err(|error| error.to_string())
        }
        "char" => value
            .get("value")
            .and_then(JsonValue::as_str)
            .and_then(|value| {
                let mut chars = value.chars();
                let first = chars.next()?;
                chars.next().is_none().then_some(first)
            })
            .map(MirValue::Char)
            .ok_or_else(|| "Char must contain one scalar".into()),
        "string" => value
            .get("value")
            .and_then(JsonValue::as_str)
            .map(|value| MirValue::String(value.into()))
            .ok_or_else(|| "String literal value missing".into()),
        "bytes" => {
            let bytes = value
                .get("value")
                .and_then(reml_mir::byte_literal_value)
                .ok_or_else(|| "Bytes literal requires an array of octets".to_string())?;
            Ok(MirValue::ByteBuffer(bytes.into()))
        }
        "tuple" => parse_literal_elements(value).map(MirValue::Tuple),
        "array" => parse_literal_elements(value).map(MirValue::Array),
        "record" => {
            let mut fields = BTreeMap::new();
            for field in value
                .get("fields")
                .and_then(JsonValue::as_array)
                .ok_or_else(|| "record fields missing".to_string())?
            {
                let key = field
                    .get("key")
                    .and_then(json_name)
                    .ok_or_else(|| "record key missing".to_string())?;
                let item = field
                    .get("value")
                    .ok_or_else(|| "record value missing".to_string())?;
                fields.insert(key, parse_nested_literal(item)?);
            }
            Ok(MirValue::Record(fields))
        }
        other => Err(format!("unsupported literal kind: {other}")),
    }
}

pub(super) fn parse_literal_elements(value: &JsonValue) -> Result<Vec<MirValue>, String> {
    value
        .get("elements")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| "aggregate elements missing".to_string())?
        .iter()
        .map(parse_nested_literal)
        .collect()
}
pub(super) fn parse_nested_literal(value: &JsonValue) -> Result<MirValue, String> {
    if let Some(kind) = value.get("kind") {
        if kind.is_object() {
            return parse_nested_literal(kind);
        }
        if kind.is_string() {
            if kind.as_str() == Some("literal") {
                return value
                    .get("value")
                    .ok_or_else(|| "nested literal value missing".to_string())
                    .and_then(parse_literal);
            }
            return parse_literal(value);
        }
    }
    if let Some(kind) = value.get("kind").and_then(|item| item.get("kind")) {
        let normalized = value.get("kind").cloned().unwrap_or_default();
        if kind.is_string() {
            return parse_nested_literal(&normalized);
        }
    }
    Err("nested literal shape unsupported".into())
}
pub(super) fn json_name(value: &JsonValue) -> Option<String> {
    json_name_ref(value).map(str::to_owned)
}

pub(super) fn json_name_ref(value: &JsonValue) -> Option<&str> {
    value
        .as_str()
        .or_else(|| value.get("name").and_then(JsonValue::as_str))
        .or_else(|| value.get("ident").and_then(json_name_ref))
}

pub(super) fn nested_field_operation_name(value: &JsonValue) -> Option<String> {
    if value.get("kind").and_then(JsonValue::as_str) != Some("field_access") {
        return None;
    }
    let target = value.get("target")?;
    let target = target
        .get("kind")
        .filter(|kind| kind.is_object())
        .unwrap_or(target);
    let alias = json_name(target).or_else(|| nested_field_operation_name(target))?;
    let field = value.get("field").and_then(json_name)?;
    let namespace = match alias.as_str() {
        "Map" => "std.collections.map",
        "Set" => "std.collections.set",
        "List" => "std.collections.list",
        "Text" => "std.text",
        "Pretty" => "std.text.pretty",
        "Parse" => "std.parse",
        "Test" => "std.tools.test",
        _ => return Some(format!("{alias}.{field}")),
    };
    Some(format!("{namespace}.{field}"))
}

pub(super) fn binary(
    operator: &str,
    left: MirValue,
    right: MirValue,
    result_type: &str,
) -> Result<MirValue, String> {
    if operator == "__reml_compare_order" {
        let variant = match mir_collection_value_cmp(&left, &right) {
            CmpOrdering::Less => "Ordering::Less",
            CmpOrdering::Equal => "Ordering::Equal",
            CmpOrdering::Greater => "Ordering::Greater",
        };
        return Ok(adt(variant, Vec::new()));
    }
    if matches!(operator, "==" | "!=" | "<" | "<=" | ">" | ">=") {
        if let Some(order) = mir_string_order(&left, &right) {
            return Ok(MirValue::Bool(match operator {
                "==" => order.is_eq(),
                "!=" => order.is_ne(),
                "<" => order.is_lt(),
                "<=" => order.is_le(),
                ">" => order.is_gt(),
                _ => order.is_ge(),
            }));
        }
    }
    match (operator, left, right) {
        (".." | "..=", start, end) => Ok(MirValue::Tuple(vec![start, end])),
        ("+", MirValue::Int(a), MirValue::Int(b)) => checked_signed(a.checked_add(b), result_type),
        ("-", MirValue::Int(a), MirValue::Int(b)) => checked_signed(a.checked_sub(b), result_type),
        ("*", MirValue::Int(a), MirValue::Int(b)) => checked_signed(a.checked_mul(b), result_type),
        ("/", MirValue::Int(_), MirValue::Int(0)) | ("%", MirValue::Int(_), MirValue::Int(0)) => {
            Err("division by zero".into())
        }
        ("/", MirValue::Int(a), MirValue::Int(b)) => checked_signed(a.checked_div(b), result_type),
        ("%", MirValue::Int(a), MirValue::Int(b)) => checked_signed(a.checked_rem(b), result_type),
        ("&", MirValue::Int(a), MirValue::Int(b)) => checked_signed(Some(a & b), result_type),
        ("|", MirValue::Int(a), MirValue::Int(b)) => checked_signed(Some(a | b), result_type),
        ("^", MirValue::Int(a), MirValue::Int(b)) => checked_signed(Some(a ^ b), result_type),
        ("~", MirValue::Int(a), _) => checked_signed(Some(!a), result_type),
        ("+", MirValue::UInt(a), MirValue::UInt(b)) => {
            checked_unsigned(a.checked_add(b), result_type)
        }
        ("-", MirValue::UInt(a), MirValue::UInt(b)) => {
            checked_unsigned(a.checked_sub(b), result_type)
        }
        ("*", MirValue::UInt(a), MirValue::UInt(b)) => {
            checked_unsigned(a.checked_mul(b), result_type)
        }
        ("/", MirValue::UInt(_), MirValue::UInt(0))
        | ("%", MirValue::UInt(_), MirValue::UInt(0)) => Err("division by zero".into()),
        ("/", MirValue::UInt(a), MirValue::UInt(b)) => {
            checked_unsigned(a.checked_div(b), result_type)
        }
        ("%", MirValue::UInt(a), MirValue::UInt(b)) => {
            checked_unsigned(a.checked_rem(b), result_type)
        }
        ("&", MirValue::UInt(a), MirValue::UInt(b)) => checked_unsigned(Some(a & b), result_type),
        ("|", MirValue::UInt(a), MirValue::UInt(b)) => checked_unsigned(Some(a | b), result_type),
        ("^", MirValue::UInt(a), MirValue::UInt(b)) => checked_unsigned(Some(a ^ b), result_type),
        ("~", MirValue::UInt(a), _) => {
            let bits = unsigned_bits(result_type).ok_or_else(|| "invalid bitwise complement type".to_string())?;
            Ok(MirValue::UInt(!a & (u128::MAX >> (128 - bits))))
        }
        ("**", MirValue::Float(base), MirValue::Int(exponent)) => {
            use reml_analysis_model::fixed_integer_semantics::floating_integer_power;
            let exponent = i64::try_from(exponent).map_err(|_| "integer exponent out of range")?;
            let value = if result_type.eq_ignore_ascii_case("f32") || result_type == "Float32" {
                f64::from(floating_integer_power(base as f32, exponent))
            } else {
                floating_integer_power(base, exponent)
            };
            Ok(float_result(value, result_type))
        }
        ("**", MirValue::Float(base), MirValue::Float(exponent)) => {
            let value = if result_type.eq_ignore_ascii_case("f32") || result_type == "Float32" {
                f64::from((base as f32).powf(exponent as f32))
            } else {
                base.powf(exponent)
            };
            Ok(float_result(value, result_type))
        }
        (op @ ("**" | "<<" | ">>" | "lshr"), value, MirValue::Int(count)) => {
            use reml_analysis_model::fixed_integer_semantics::{
                evaluate_with_count, FixedIntegerType, IntegerCountOperation,
            };
            let operation = match op {
                "**" => IntegerCountOperation::Power,
                "<<" => IntegerCountOperation::ShiftLeft,
                ">>" => IntegerCountOperation::ShiftRight,
                _ => IntegerCountOperation::LogicalShiftRight,
            };
            let ty = FixedIntegerType::from_type_token(result_type)
                .ok_or_else(|| format!("invalid integer type for {op}"))?;
            let value = match (ty.signed, value) {
                (true, MirValue::Int(value)) => value,
                (false, MirValue::UInt(value)) => {
                    i128::try_from(value).map_err(|_| "integer overflow")?
                }
                _ => return Err(format!("invalid integer operand for {op}")),
            };
            let output = evaluate_with_count(operation, ty, value, count)
                .map_err(|error| error.diagnostic_message().to_string())?;
            Ok(if ty.signed {
                MirValue::Int(output)
            } else {
                MirValue::UInt(output as u128)
            })
        }
        ("+", MirValue::Float(a), MirValue::Float(b)) => Ok(float_result(a + b, result_type)),
        ("-", MirValue::Float(a), MirValue::Float(b)) => Ok(float_result(a - b, result_type)),
        ("*", MirValue::Float(a), MirValue::Float(b)) => Ok(float_result(a * b, result_type)),
        ("/", MirValue::Float(a), MirValue::Float(b)) => Ok(float_result(a / b, result_type)),
        ("+", MirValue::String(a), MirValue::String(b)) => Ok(MirValue::String(a + &b)),
        ("==", a, b) => Ok(MirValue::Bool(mir_values_equal(&a, &b, false))),
        ("!=", a, b) => Ok(MirValue::Bool(!mir_values_equal(&a, &b, false))),
        ("<", MirValue::Int(a), MirValue::Int(b)) => Ok(MirValue::Bool(a < b)),
        ("<=", MirValue::Int(a), MirValue::Int(b)) => Ok(MirValue::Bool(a <= b)),
        (">", MirValue::Int(a), MirValue::Int(b)) => Ok(MirValue::Bool(a > b)),
        (">=", MirValue::Int(a), MirValue::Int(b)) => Ok(MirValue::Bool(a >= b)),
        ("<", MirValue::UInt(a), MirValue::UInt(b)) => Ok(MirValue::Bool(a < b)),
        ("<=", MirValue::UInt(a), MirValue::UInt(b)) => Ok(MirValue::Bool(a <= b)),
        (">", MirValue::UInt(a), MirValue::UInt(b)) => Ok(MirValue::Bool(a > b)),
        (">=", MirValue::UInt(a), MirValue::UInt(b)) => Ok(MirValue::Bool(a >= b)),
        ("<", MirValue::Float(a), MirValue::Float(b)) => Ok(MirValue::Bool(a < b)),
        ("<=", MirValue::Float(a), MirValue::Float(b)) => Ok(MirValue::Bool(a <= b)),
        (">", MirValue::Float(a), MirValue::Float(b)) => Ok(MirValue::Bool(a > b)),
        (">=", MirValue::Float(a), MirValue::Float(b)) => Ok(MirValue::Bool(a >= b)),
        ("<", MirValue::Char(a), MirValue::Char(b)) => Ok(MirValue::Bool(a < b)),
        ("<=", MirValue::Char(a), MirValue::Char(b)) => Ok(MirValue::Bool(a <= b)),
        (">", MirValue::Char(a), MirValue::Char(b)) => Ok(MirValue::Bool(a > b)),
        (">=", MirValue::Char(a), MirValue::Char(b)) => Ok(MirValue::Bool(a >= b)),
        ("&&", MirValue::Bool(a), MirValue::Bool(b)) => Ok(MirValue::Bool(a && b)),
        ("||", MirValue::Bool(a), MirValue::Bool(b)) => Ok(MirValue::Bool(a || b)),
        (operator, _, _) => Err(format!("unsupported binary operands for {operator}")),
    }
}

/// Lets differential tests against the proof logical core exercise the interpreter's actual arithmetic path.
pub fn evaluate_fixed_integer_binary_runtime(
    operator: reml_analysis_model::fixed_integer_semantics::FixedIntegerOperator,
    left: &reml_analysis_model::fixed_integer_semantics::FixedIntegerValue,
    right: &reml_analysis_model::fixed_integer_semantics::FixedIntegerValue,
) -> reml_analysis_model::fixed_integer_semantics::FixedIntegerOutcome {
    use reml_analysis_model::fixed_integer_semantics::{FixedIntegerOperator, FixedIntegerOutcome};
    if left.ty != right.ty {
        return FixedIntegerOutcome::TypeMismatch;
    }
    let (Some(left_value), Some(right_value)) = (left.parse(), right.parse()) else {
        return FixedIntegerOutcome::InvalidInput;
    };
    let left_mir = if left.ty.signed {
        MirValue::Int(left_value)
    } else {
        MirValue::UInt(left_value as u128)
    };
    let right_mir = if right.ty.signed {
        MirValue::Int(right_value)
    } else {
        MirValue::UInt(right_value as u128)
    };
    let symbol = match operator {
        FixedIntegerOperator::Add => "+",
        FixedIntegerOperator::Subtract => "-",
        FixedIntegerOperator::Multiply => "*",
        FixedIntegerOperator::Divide => "/",
        FixedIntegerOperator::Remainder => "%",
    };
    match binary(symbol, left_mir, right_mir, &left.ty.label()) {
        Ok(MirValue::Int(value)) => FixedIntegerOutcome::Value {
            ty: left.ty,
            decimal: value.to_string(),
        },
        Ok(MirValue::UInt(value)) => FixedIntegerOutcome::Value {
            ty: left.ty,
            decimal: value.to_string(),
        },
        Err(message) if message == "division by zero" => FixedIntegerOutcome::DivisionByZero,
        Err(message) if message == "integer overflow" => FixedIntegerOutcome::Overflow,
        _ => FixedIntegerOutcome::InvalidInput,
    }
}

/// Feeds the same inputs as a proof logical cast through the interpreter's `as` cast path.
pub fn evaluate_fixed_integer_cast_runtime(
    value: &reml_analysis_model::fixed_integer_semantics::FixedIntegerValue,
    target: reml_analysis_model::fixed_integer_semantics::FixedIntegerType,
) -> reml_analysis_model::fixed_integer_semantics::FixedIntegerOutcome {
    use reml_analysis_model::fixed_integer_semantics::FixedIntegerOutcome;
    use reml_mir::MirCastTarget;
    let Some(source) = value.parse() else {
        return FixedIntegerOutcome::InvalidInput;
    };
    if !target.validate() {
        return FixedIntegerOutcome::InvalidInput;
    }
    let source = if value.ty.signed {
        MirValue::Int(source)
    } else {
        MirValue::UInt(source as u128)
    };
    let target_contract = if target.signed {
        MirCastTarget::SignedInt { bits: target.bits }
    } else {
        MirCastTarget::UnsignedInt { bits: target.bits }
    };
    match cast(source, target_contract) {
        Ok(MirValue::Int(value)) => FixedIntegerOutcome::Value {
            ty: target,
            decimal: value.to_string(),
        },
        Ok(MirValue::UInt(value)) => FixedIntegerOutcome::Value {
            ty: target,
            decimal: value.to_string(),
        },
        Err(message) if message == INTEGER_CAST_RANGE => FixedIntegerOutcome::InvalidCast,
        _ => FixedIntegerOutcome::InvalidInput,
    }
}

pub(super) fn signed_bits(ty: &str) -> Option<u32> {
    match ty.trim() {
        "Int" | "Int64" | "i64" => Some(64),
        "Int8" | "i8" => Some(8),
        "Int16" | "i16" => Some(16),
        "Int32" | "i32" => Some(32),
        "i128" => Some(128),
        _ => None,
    }
}

pub(super) fn unsigned_bits(ty: &str) -> Option<u32> {
    match ty.trim() {
        "UInt" | "UInt64" | "u64" => Some(64),
        "UInt8" | "u8" => Some(8),
        "UInt16" | "u16" => Some(16),
        "UInt32" | "u32" => Some(32),
        "u128" => Some(128),
        _ => None,
    }
}

pub(super) fn checked_signed(value: Option<i128>, ty: &str) -> Result<MirValue, String> {
    let value = value.ok_or_else(|| "integer overflow".to_string())?;
    let bits = signed_bits(ty).unwrap_or(64);
    let in_range = if bits == 128 {
        true
    } else {
        let min = -(1_i128 << (bits - 1));
        let max = (1_i128 << (bits - 1)) - 1;
        value >= min && value <= max
    };
    in_range
        .then_some(MirValue::Int(value))
        .ok_or_else(|| "integer overflow".into())
}

pub(super) fn checked_unsigned(value: Option<u128>, ty: &str) -> Result<MirValue, String> {
    let value = value.ok_or_else(|| "integer overflow".to_string())?;
    let bits = unsigned_bits(ty).unwrap_or(64);
    let in_range = bits == 128 || value < (1_u128 << bits);
    in_range
        .then_some(MirValue::UInt(value))
        .ok_or_else(|| "integer overflow".into())
}

pub(super) fn float_result(value: f64, ty: &str) -> MirValue {
    if ty.trim() == "f32" {
        MirValue::Float((value as f32) as f64)
    } else {
        MirValue::Float(value)
    }
}

pub(super) fn cast(
    value: MirValue,
    target: reml_mir::MirCastTarget,
) -> Result<MirValue, String> {
    use reml_mir::MirCastTarget;
    match (value, target) {
        (MirValue::Int(value), MirCastTarget::SignedInt { bits }) => {
            let (min, max) = signed_range(bits)?;
            (value >= min && value <= max)
                .then_some(MirValue::Int(value))
                .ok_or_else(|| INTEGER_CAST_RANGE.into())
        }
        (MirValue::Int(value), MirCastTarget::UnsignedInt { bits }) => {
            let max = unsigned_max(bits)?;
            (value >= 0 && (value as u128) <= max)
                .then_some(MirValue::UInt(value as u128))
                .ok_or_else(|| INTEGER_CAST_RANGE.into())
        }
        (MirValue::UInt(value), MirCastTarget::SignedInt { bits }) => {
            let (_, max) = signed_range(bits)?;
            (value <= max as u128)
                .then_some(MirValue::Int(value as i128))
                .ok_or_else(|| INTEGER_CAST_RANGE.into())
        }
        (MirValue::UInt(value), MirCastTarget::UnsignedInt { bits }) => {
            let max = unsigned_max(bits)?;
            (value <= max)
                .then_some(MirValue::UInt(value))
                .ok_or_else(|| INTEGER_CAST_RANGE.into())
        }
        (MirValue::Int(value), MirCastTarget::Float { .. }) => Ok(MirValue::Float(value as f64)),
        (MirValue::Float(value), MirCastTarget::Float { bits }) => match bits {
            32 => Ok(MirValue::Float((value as f32) as f64)),
            64 => Ok(MirValue::Float(value)),
            _ => Err(format!("invalid float width: {bits}")),
        },
        (MirValue::Float(value), MirCastTarget::SignedInt { bits }) => {
            let (min, _) = signed_range(bits)?;
            let lower = min as f64;
            let value = value.trunc();
            if !(lower..-lower).contains(&value) {
                return Err("E7102: float to int cast out of range".into());
            }
            Ok(MirValue::Int(value as i128))
        }
        (MirValue::Float(value), MirCastTarget::UnsignedInt { bits }) => {
            unsigned_max(bits)?;
            let limit = 2_f64.powi(i32::from(bits));
            let value = value.trunc();
            if !(0.0..limit).contains(&value) {
                return Err("E7102: float to int cast out of range".into());
            }
            Ok(MirValue::UInt(value as u128))
        }
        (MirValue::Int(value), MirCastTarget::Bool) => Ok(MirValue::Bool(value != 0)),
        (MirValue::UInt(value), MirCastTarget::Bool) => Ok(MirValue::Bool(value != 0)),
        (MirValue::Float(value), MirCastTarget::Bool) => Ok(MirValue::Bool(value != 0.0)),
        (MirValue::Bool(value), MirCastTarget::Bool) => Ok(MirValue::Bool(value)),
        (MirValue::Int(value), MirCastTarget::Char) => integer_to_char(u32::try_from(value).ok()),
        (MirValue::UInt(value), MirCastTarget::Char) => integer_to_char(u32::try_from(value).ok()),
        (MirValue::Char(value), MirCastTarget::Char) => Ok(MirValue::Char(value)),
        _ => Err("unsupported cast".into()),
    }
}

const INTEGER_CAST_RANGE: &str = "E7101: integer cast out of range";

fn integer_to_char(value: Option<u32>) -> Result<MirValue, String> {
    value
        .and_then(char::from_u32)
        .map(MirValue::Char)
        .ok_or_else(|| "E7103: invalid char cast".into())
}

pub(super) fn signed_range(bits: u16) -> Result<(i128, i128), String> {
    match bits {
        1..=127 => {
            let magnitude = 1_i128 << (bits - 1);
            Ok((-magnitude, magnitude - 1))
        }
        128 => Ok((i128::MIN, i128::MAX)),
        _ => Err(format!("invalid signed integer width: {bits}")),
    }
}

pub(super) fn unsigned_max(bits: u16) -> Result<u128, String> {
    match bits {
        1..=127 => Ok((1_u128 << bits) - 1),
        128 => Ok(u128::MAX),
        _ => Err(format!("invalid unsigned integer width: {bits}")),
    }
}

pub(super) fn format_values(template: &str, values: &[MirValue]) -> Result<MirValue, String> {
    let mut rendered = String::new();
    let mut chars = template.chars().peekable();
    let mut values = values.iter();
    while let Some(ch) = chars.next() {
        match ch {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                rendered.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                rendered.push('}');
            }
            '{' => {
                let mut inner = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(next) => inner.push(next),
                        None => return Err("unterminated format placeholder".into()),
                    }
                }
                let spec = if inner.is_empty() {
                    None
                } else {
                    Some(
                        inner
                            .strip_prefix(':')
                            .ok_or_else(|| "invalid format placeholder".to_string())?,
                    )
                };
                let value = values
                    .next()
                    .ok_or_else(|| "format argument count mismatch".to_string())?;
                rendered.push_str(&format_value(value, spec)?);
            }
            '}' => return Err("unmatched closing format brace".into()),
            _ => rendered.push(ch),
        }
    }
    if values.next().is_some() {
        return Err("format argument count mismatch".into());
    }
    Ok(MirValue::String(rendered))
}

pub(super) fn format_value(value: &MirValue, spec: Option<&str>) -> Result<String, String> {
    let plain = || value.display();
    match spec {
        None | Some("?") => Ok(plain()),
        Some(spec)
            if matches!(
                spec.as_bytes().first(),
                Some(b'<') | Some(b'>') | Some(b'^')
            ) =>
        {
            let align = spec.as_bytes()[0];
            let width = spec[1..]
                .parse::<usize>()
                .map_err(|_| "invalid alignment width".to_string())?;
            let value = plain();
            Ok(match align {
                b'<' => format!("{value:<width$}"),
                b'>' => format!("{value:>width$}"),
                _ => format!("{value:^width$}"),
            })
        }
        Some(spec) if spec.starts_with('.') => {
            let precision = spec[1..]
                .parse::<usize>()
                .map_err(|_| "invalid float precision".to_string())?;
            match value {
                MirValue::Float(value) => Ok(format!("{value:.precision$}")),
                _ => Err("precision format requires Float".into()),
            }
        }
        Some(spec) => {
            let format = reml_text_core::integer_format::IntegerFormat::parse(spec)
                .ok_or_else(|| "unsupported format specifier".to_string())?;
            match value {
                MirValue::Int(value) => i64::try_from(*value).map(|value| format.render(value))
                    .map_err(|_| "integer format requires a signed 64-bit value".into()),
                MirValue::UInt(value) => u64::try_from(*value).map(|value| format.render(value))
                    .map_err(|_| "integer format requires an unsigned 64-bit value".into()),
                _ => Err("integer format requires integer".into()),
            }
        }
    }
}
pub(super) fn as_index(value: MirValue) -> Result<Option<usize>, &'static str> {
    match value {
        MirValue::Int(value) => Ok(usize::try_from(value).ok()),
        MirValue::UInt(value) => Ok(usize::try_from(value).ok()),
        _ => Err("index is not an integer"),
    }
}
pub(super) fn is_constructor(name: &str) -> bool {
    matches!(
        name.rsplit('.').next(),
        Some("Some" | "None" | "Ok" | "Err")
    ) || name.chars().next().is_some_and(char::is_uppercase)
        || name
            .rsplit_once("::")
            .is_some_and(|(_, variant)| variant.chars().next().is_some_and(char::is_uppercase))
}

pub(super) fn constructor_leaf(name: &str) -> &str {
    name.rsplit(['.', ':'])
        .find(|part| !part.is_empty())
        .unwrap_or(name)
}

pub(super) fn adt(name: &str, args: Vec<MirValue>) -> MirValue {
    MirValue::Constructor {
        name: name.into(),
        args,
    }
}

pub(super) fn mir_option(value: Option<MirValue>) -> MirValue {
    match value {
        Some(value) => adt("Some", vec![value]),
        None => adt("None", Vec::new()),
    }
}

pub(super) fn mir_url_error(kind: &str, message: &str, diagnostic_key: &str) -> MirValue {
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            (
                "kind".into(),
                adt(&format!("UrlErrorKind::{kind}"), Vec::new()),
            ),
            ("message".into(), MirValue::String(message.into())),
            (
                "diagnostic_key".into(),
                MirValue::String(diagnostic_key.into()),
            ),
        ]))],
    )
}

pub(super) fn mir_url_validate_component(value: &str, forbidden: &[char]) -> bool {
    if value.chars().any(char::is_control) || value.contains(' ') {
        return false;
    }
    if value
        .chars()
        .any(|character| forbidden.contains(&character))
    {
        return false;
    }
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len()
                || !bytes[index + 1].is_ascii_hexdigit()
                || !bytes[index + 2].is_ascii_hexdigit()
            {
                return false;
            }
            index += 3;
        } else {
            index += 1;
        }
    }
    true
}

pub(super) fn mir_url_record(
    scheme: String,
    user_info: Option<String>,
    host: String,
    port: Option<i128>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("scheme".into(), MirValue::String(scheme)),
        (
            "authority".into(),
            MirValue::Record(BTreeMap::from([
                (
                    "user_info".into(),
                    mir_option(user_info.map(MirValue::String)),
                ),
                ("host".into(), MirValue::String(host)),
                ("port".into(), mir_option(port.map(MirValue::Int))),
            ])),
        ),
        ("path".into(), MirValue::String(path)),
        ("query".into(), mir_option(query.map(MirValue::String))),
        (
            "fragment".into(),
            mir_option(fragment.map(MirValue::String)),
        ),
    ]))
}

pub(super) fn mir_url_parse(text: &str) -> MirValue {
    let Some((scheme, remainder)) = text.split_once("://") else {
        return mir_url_error(
            "InvalidScheme",
            "invalid url scheme",
            "net.url.invalid_scheme",
        );
    };
    let scheme = scheme.trim().to_ascii_lowercase();
    if !matches!(
        scheme.as_str(),
        "http" | "https" | "ws" | "wss" | "tcp" | "udp"
    ) {
        return mir_url_error(
            "UnsupportedScheme",
            "unsupported url scheme",
            "net.url.unsupported_scheme",
        );
    }
    if remainder.is_empty() {
        return mir_url_error(
            "MissingAuthority",
            "missing url authority",
            "net.url.missing_authority",
        );
    }
    let (authority, suffix) = match remainder.find(['/', '?', '#']) {
        Some(index) => (&remainder[..index], &remainder[index..]),
        None => (remainder, "/"),
    };
    if authority.is_empty() {
        return mir_url_error(
            "MissingAuthority",
            "missing url authority",
            "net.url.missing_authority",
        );
    }
    let (user_info, authority) = authority
        .rsplit_once('@')
        .map(|(head, tail)| (Some(head.to_string()), tail))
        .unwrap_or((None, authority));
    if user_info.as_ref().is_some_and(|value| value.contains('@')) {
        return mir_url_error("InvalidHost", "invalid host", "net.url.invalid_host");
    }
    let (host, port_text) = if authority.starts_with('[') {
        let Some(end) = authority.find(']') else {
            return mir_url_error("InvalidHost", "invalid ipv6 host", "net.url.invalid_host");
        };
        let tail = &authority[end + 1..];
        if !tail.is_empty() && !tail.starts_with(':') {
            return mir_url_error("InvalidHost", "invalid ipv6 host", "net.url.invalid_host");
        }
        (&authority[..=end], tail.strip_prefix(':'))
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        (host, Some(port))
    } else {
        (authority, None)
    };
    let Some(host) = reml_text_core::normalize_url_host(host) else {
        return mir_url_error("InvalidHost", "invalid host", "net.url.invalid_host");
    };
    let port = match port_text {
        Some(value) => match value.parse::<u16>() {
            Ok(port) if port != 0 && value.bytes().all(|byte| byte.is_ascii_digit()) => {
                Some(i128::from(port))
            }
            _ => return mir_url_error("InvalidPort", "invalid port", "net.url.invalid_port"),
        },
        None => match reml_text_core::url_default_port(&scheme) {
            Some(port) => Some(i128::from(port)),
            None => {
                return mir_url_error(
                    "MissingAuthority",
                    &format!("{scheme} url requires explicit port"),
                    "net.url.missing_authority",
                );
            }
        },
    };
    let (without_fragment, fragment) = suffix
        .split_once('#')
        .map(|(head, tail)| (head, Some(tail.to_string())))
        .unwrap_or((suffix, None));
    let (path, query) = without_fragment
        .split_once('?')
        .map(|(head, tail)| (head, Some(tail.to_string())))
        .unwrap_or((without_fragment, None));
    let path = if path.is_empty() { "/" } else { path };
    if !path.starts_with('/') || !mir_url_validate_component(path, &['?', '#']) {
        return mir_url_error("InvalidPath", "invalid path", "net.url.invalid_path");
    }
    if query
        .as_deref()
        .is_some_and(|value| !mir_url_validate_component(value, &['#']))
    {
        return mir_url_error("InvalidQuery", "invalid query", "net.url.invalid_query");
    }
    if fragment
        .as_deref()
        .is_some_and(|value| !mir_url_validate_component(value, &['#']))
    {
        return mir_url_error(
            "InvalidFragment",
            "invalid fragment",
            "net.url.invalid_fragment",
        );
    }
    adt(
        "Ok",
        vec![mir_url_record(
            scheme,
            user_info,
            host,
            port,
            path.to_string(),
            query,
            fragment,
        )],
    )
}

pub(super) fn mir_record_string(record: &BTreeMap<String, MirValue>, key: &str) -> Option<String> {
    match record.get(key) {
        Some(MirValue::String(value)) => Some(value.clone()),
        _ => None,
    }
}

pub(super) fn mir_option_string(value: &MirValue) -> Option<Option<String>> {
    match adt_payload(value, "None") {
        Some(None) => return Some(None),
        Some(Some(_)) => return None,
        None => {}
    }
    match adt_payload(value, "Some") {
        Some(Some(MirValue::String(value))) => Some(Some(value)),
        _ => None,
    }
}

pub(super) fn mir_option_int(value: &MirValue) -> Option<Option<i128>> {
    match adt_payload(value, "None") {
        Some(None) => return Some(None),
        Some(Some(_)) => return None,
        None => {}
    }
    match adt_payload(value, "Some") {
        Some(Some(MirValue::Int(value))) => Some(Some(value)),
        _ => None,
    }
}

pub(super) fn mir_url_build(parts: &BTreeMap<String, MirValue>) -> MirValue {
    let Some(scheme) = mir_record_string(parts, "scheme") else {
        return mir_url_error(
            "InvalidScheme",
            "invalid url scheme",
            "net.url.invalid_scheme",
        );
    };
    let Some(host) = mir_record_string(parts, "host") else {
        return mir_url_error("InvalidHost", "invalid host", "net.url.invalid_host");
    };
    let Some(host) = reml_text_core::normalize_url_build_host(&host) else {
        return mir_url_error("InvalidHost", "invalid host", "net.url.invalid_host");
    };
    let Some(path) = mir_record_string(parts, "path") else {
        return mir_url_error("InvalidPath", "invalid path", "net.url.invalid_path");
    };
    let Some(user_info) = parts.get("user_info").and_then(mir_option_string) else {
        return mir_url_error(
            "InvalidEncoding",
            "invalid user info",
            "net.url.invalid_encoding",
        );
    };
    let Some(port) = parts.get("port").and_then(mir_option_int) else {
        return mir_url_error("InvalidPort", "invalid port", "net.url.invalid_port");
    };
    let Some(query) = parts.get("query").and_then(mir_option_string) else {
        return mir_url_error("InvalidQuery", "invalid query", "net.url.invalid_query");
    };
    let Some(fragment) = parts.get("fragment").and_then(mir_option_string) else {
        return mir_url_error(
            "InvalidFragment",
            "invalid fragment",
            "net.url.invalid_fragment",
        );
    };
    let authority = match port {
        Some(port) => format!("{host}:{port}"),
        None => host,
    };
    let user_info = user_info
        .map(|value| format!("{value}@"))
        .unwrap_or_default();
    let query = query.map(|value| format!("?{value}")).unwrap_or_default();
    let fragment = fragment
        .map(|value| format!("#{value}"))
        .unwrap_or_default();
    mir_url_parse(&format!(
        "{scheme}://{user_info}{authority}{path}{query}{fragment}"
    ))
}

pub(super) fn mir_url_to_text(url: &BTreeMap<String, MirValue>) -> Result<String, &'static str> {
    let scheme = mir_record_string(url, "scheme").ok_or("Url.scheme is missing")?;
    let path = mir_record_string(url, "path").ok_or("Url.path is missing")?;
    let MirValue::Record(authority) = url.get("authority").ok_or("Url.authority is missing")?
    else {
        return Err("Url.authority must be a record");
    };
    let host = mir_record_string(authority, "host").ok_or("Url.authority.host is missing")?;
    let user_info = authority
        .get("user_info")
        .and_then(mir_option_string)
        .ok_or("Url.authority.user_info is invalid")?
        .map(|value| format!("{value}@"))
        .unwrap_or_default();
    let port = authority
        .get("port")
        .and_then(mir_option_int)
        .ok_or("Url.authority.port is invalid")?;
    let default_port = reml_text_core::url_default_port(&scheme).map(i128::from);
    let port = port
        .filter(|value| Some(*value) != default_port)
        .map(|value| format!(":{value}"))
        .unwrap_or_default();
    let query = url
        .get("query")
        .and_then(mir_option_string)
        .ok_or("Url.query is invalid")?
        .map(|value| format!("?{value}"))
        .unwrap_or_default();
    let fragment = url
        .get("fragment")
        .and_then(mir_option_string)
        .ok_or("Url.fragment is invalid")?
        .map(|value| format!("#{value}"))
        .unwrap_or_default();
    Ok(format!(
        "{scheme}://{user_info}{host}{port}{path}{query}{fragment}"
    ))
}

pub(super) fn mir_json_value_valid(value: &MirValue) -> bool {
    mir_json_to_serde(value).is_ok()
}

pub(super) fn mir_json_to_serde(value: &MirValue) -> Result<JsonValue, &'static str> {
    let MirValue::Constructor { name, args } = value else {
        return Err("value is not Json");
    };
    match (name.as_str(), args.as_slice()) {
        ("@Json.Null", []) => Ok(JsonValue::Null),
        ("@Json.String", [MirValue::String(value)]) => Ok(JsonValue::String(value.clone())),
        ("@Json.Bool", [MirValue::Bool(value)]) => Ok(JsonValue::Bool(*value)),
        ("@Json.Number", [MirValue::Int(value)]) => i64::try_from(*value)
            .map(serde_json::Number::from)
            .map(JsonValue::Number)
            .map_err(|_| "JSON integer is out of range"),
        ("@Json.Number", [MirValue::UInt(value)]) => u64::try_from(*value)
            .map(serde_json::Number::from)
            .map(JsonValue::Number)
            .map_err(|_| "JSON unsigned integer is out of range"),
        ("@Json.Number", [MirValue::Float(value)]) => serde_json::Number::from_f64(*value)
            .map(JsonValue::Number)
            .ok_or("JSON number must be finite"),
        ("@Json.Array", [MirValue::Array(values)]) => values
            .iter()
            .map(mir_json_to_serde)
            .collect::<Result<Vec<_>, _>>()
            .map(JsonValue::Array),
        ("@Json.Object", [MirValue::Map(entries)]) => entries
            .iter()
            .map(|(key, value)| match key {
                MirValue::String(key) => Ok((key.clone(), mir_json_to_serde(value)?)),
                _ => Err("JSON object key must be Str"),
            })
            .collect::<Result<serde_json::Map<_, _>, _>>()
            .map(JsonValue::Object),
        _ => Err("invalid Json representation"),
    }
}

pub(super) fn mir_json_option_to_serde(value: &MirValue) -> Result<JsonValue, &'static str> {
    match adt_payload(value, "None") {
        Some(None) => return Ok(JsonValue::Null),
        Some(Some(_)) => return Err("Option.None must not have a payload"),
        None => {}
    }
    match adt_payload(value, "Some") {
        Some(Some(value)) => mir_json_to_serde(&value),
        _ => Err("Json.stringify requires Option<Json>"),
    }
}

pub(super) fn mir_schema_state(value: &MirValue) -> Option<BTreeMap<String, MirValue>> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    match (name.as_str(), args.as_slice()) {
        ("@Schema", [MirValue::Record(state)]) => Some(state.clone()),
        _ => None,
    }
}

pub(super) fn mir_async_error(kind: &str, message: &str, origin: &str) -> MirValue {
    mir_async_error_with_causes(kind, message, origin, Vec::new())
}

pub(super) fn mir_async_error_with_causes(
    kind: &str,
    message: &str,
    origin: &str,
    causes: Vec<MirValue>,
) -> MirValue {
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            (
                "kind".into(),
                MirValue::Constructor {
                    name: kind.into(),
                    args: Vec::new(),
                },
            ),
            ("message".into(), MirValue::String(message.into())),
            ("span".into(), adt("None", Vec::new())),
            ("cause".into(), MirValue::Array(causes)),
            ("metadata".into(), MirValue::Map(Vec::new())),
            ("origin".into(), MirValue::String(origin.into())),
        ]))],
    )
}

pub(super) fn mir_resource_limit_ok(kind: &str, value: MirValue) -> MirValue {
    adt("Ok", vec![adt(kind, vec![value])])
}

pub(super) fn mir_opaque_id(value: &MirValue, expected: &str) -> Option<u64> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    match (name.as_str(), args.as_slice()) {
        (name, [MirValue::UInt(id)]) if name == expected => u64::try_from(*id).ok(),
        _ => None,
    }
}

pub(super) fn mir_timer_duration(value: &MirValue) -> Option<std::time::Duration> {
    match value {
        MirValue::Record(fields) => {
            let (Some(MirValue::Int(seconds)), Some(MirValue::Int(nanos))) =
                (fields.get("seconds"), fields.get("nanos"))
            else {
                return None;
            };
            let seconds = u64::try_from(*seconds).ok()?;
            let nanos = u32::try_from(*nanos)
                .ok()
                .filter(|nanos| *nanos < 1_000_000_000)?;
            Some(std::time::Duration::new(seconds, nanos))
        }
        MirValue::Constructor { name, args } if name == "@DurationMillis" => {
            let [MirValue::Int(value)] = args.as_slice() else {
                return None;
            };
            u64::try_from(*value)
                .ok()
                .map(std::time::Duration::from_millis)
        }
        _ => None,
    }
}

pub(super) fn mir_stream_policy(value: &MirValue) -> Option<MirStreamPolicy> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    match constructor_leaf(name) {
        "Block" => Some(MirStreamPolicy::Block),
        "Drop" => Some(MirStreamPolicy::DropNewest),
        "DropOldest" => Some(MirStreamPolicy::DropOldest),
        _ => None,
    }
}

pub(super) fn mir_future_delay(value: &MirValue) -> Option<std::time::Duration> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    match (name.as_str(), args.as_slice()) {
        ("@Future.Sleep", [duration]) => mir_timer_duration(duration),
        ("@Future.Map", [source, _]) => mir_future_delay(source),
        ("@Future.Timeout", [source, timeout]) => {
            Some(mir_future_delay(source)?.min(mir_timer_duration(timeout)?))
        }
        _ => None,
    }
}

/// The outer `Option` indicates a matching variant, and the inner `Option` indicates a payload.
pub(super) fn adt_payload(value: &MirValue, variant: &str) -> Option<Option<MirValue>> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    if constructor_leaf(name) != variant || args.len() > 1 {
        return None;
    }
    Some(args.first().cloned())
}

pub(super) fn mir_path(kind: &str, path: &str) -> MirValue {
    mir_path_with_style(kind, path, EffectiveStyle::native())
}

pub(super) fn mir_path_with_style(kind: &str, path: &str, style: EffectiveStyle) -> MirValue {
    let style = match style {
        EffectiveStyle::Posix => "PathStyle::Posix",
        EffectiveStyle::Windows => "PathStyle::Windows",
    };
    adt(
        kind,
        vec![MirValue::String(path.into()), adt(style, vec![])],
    )
}

pub(super) fn mir_path_style(value: &MirValue) -> Option<EffectiveStyle> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    if !matches!(name.as_str(), "@Path" | "@PathBuf") {
        return None;
    }
    match args.as_slice() {
        [MirValue::String(_)] => Some(EffectiveStyle::native()),
        [MirValue::String(_), style] => mir_decode_path_style(style),
        _ => None,
    }
}

pub(super) fn mir_decode_path_style(value: &MirValue) -> Option<EffectiveStyle> {
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    match constructor_leaf(name) {
        "Native" => Some(EffectiveStyle::native()),
        "Posix" => Some(EffectiveStyle::Posix),
        "Windows" => Some(EffectiveStyle::Windows),
        _ => None,
    }
}

pub(super) fn mir_path_text<'a>(value: &'a MirValue, kind: &str) -> Option<&'a str> {
    match value {
        MirValue::Constructor { name, args } if name == kind && mir_path_style(value).is_some() => {
            args.first()?.as_str()
        }
        _ => None,
    }
}

pub(super) fn mir_any_path_text(value: &MirValue) -> Option<&str> {
    mir_path_text(value, "@Path").or_else(|| mir_path_text(value, "@PathBuf"))
}

pub(super) fn mir_io_path_style_error(path: &MirValue, operation: &str) -> Option<MirValue> {
    let style = mir_path_style(path)?;
    if style == EffectiveStyle::native() {
        return None;
    }
    let MirValue::Record(mut fields) = mir_io_error_record(
        "InvalidInput",
        operation,
        None,
        "path style does not match the host",
        adt("None", vec![]),
    ) else {
        unreachable!("IoError はレコード型")
    };
    let path = mir_path_with_style("@Path", mir_any_path_text(path)?, style);
    fields.insert("path".into(), adt("Some", vec![path]));
    Some(adt("Err", vec![MirValue::Record(fields)]))
}

pub(super) fn mir_io_handle(value: &MirValue, kind: &str) -> Option<(u64, String)> {
    if kind == "@IoHandle" {
        return match value {
            MirValue::IoHandle(handle) => Some((handle.id, handle.path.clone())),
            _ => None,
        };
    }
    let MirValue::Constructor { name, args } = value else {
        return None;
    };
    match args.as_slice() {
        [MirValue::UInt(id), MirValue::String(path)] if name == kind => {
            Some((u64::try_from(*id).ok()?, path.clone()))
        }
        _ => None,
    }
}

pub(super) fn mir_io_error_kind(
    kind: &str,
    operation: &str,
    path: &str,
    message: &str,
) -> MirValue {
    mir_io_error(kind, operation, path, message, adt("None", vec![]))
}

pub(super) fn mir_read_exact_eof(
    operation: &str,
    path: &str,
    message: &str,
    requested: usize,
    partial: Vec<u8>,
) -> MirValue {
    let detail = MirValue::Record(BTreeMap::from([
        ("partial".into(), MirValue::ByteBuffer(partial.into())),
        ("requested".into(), MirValue::Int(requested as i128)),
    ]));
    mir_io_error(
        "UnexpectedEof",
        operation,
        path,
        message,
        adt("Some", vec![detail]),
    )
}

fn mir_io_error(
    kind: &str,
    operation: &str,
    path: &str,
    message: &str,
    read_exact_eof: MirValue,
) -> MirValue {
    adt(
        "Err",
        vec![mir_io_error_record(
            kind,
            operation,
            Some(path),
            message,
            read_exact_eof,
        )],
    )
}

pub(super) fn mir_io_error_record(
    kind: &str,
    operation: &str,
    path: Option<&str>,
    message: &str,
    read_exact_eof: MirValue,
) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (
            "kind".into(),
            adt(&format!("IoErrorKind::{kind}"), Vec::new()),
        ),
        ("message".into(), MirValue::String(message.into())),
        (
            "path".into(),
            path.map_or_else(
                || adt("None", vec![]),
                |path| adt("Some", vec![mir_path("@Path", path)]),
            ),
        ),
        (
            "operation".into(),
            adt("Some", vec![MirValue::String(operation.into())]),
        ),
        ("capability".into(), adt("None", Vec::new())),
        ("read_exact_eof".into(), read_exact_eof),
    ]))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct MirFileOptions {
    pub append: bool,
    pub truncate: bool,
}

pub(super) fn mir_file_options(value: &MirValue) -> Option<MirFileOptions> {
    let MirValue::Record(fields) = value else {
        return None;
    };
    let append = matches!(fields.get("append"), Some(MirValue::Bool(true)));
    let truncate = matches!(fields.get("truncate"), Some(MirValue::Bool(true)));
    if !matches!(fields.get("append"), Some(MirValue::Bool(_)))
        || !matches!(fields.get("truncate"), Some(MirValue::Bool(_)))
        || !matches!(
            fields.get("permissions"),
            Some(MirValue::Constructor { name, args })
                if constructor_leaf(name) == "None" && args.is_empty()
        )
    {
        return None;
    }
    Some(MirFileOptions { append, truncate })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct MirTextDecodeOptions {
    pub buffer_size: i128,
    pub bom_handling: u8,
    pub invalid_sequence: u8,
    pub max_output_bytes: Option<u128>,
}

pub(super) fn mir_text_decode_options(value: &MirValue) -> Option<MirTextDecodeOptions> {
    let MirValue::Record(fields) = value else {
        return None;
    };
    let MirValue::Int(buffer_size) = fields.get("buffer_size")? else {
        return None;
    };
    let MirValue::Constructor {
        name: bom_name,
        args: bom_args,
    } = fields.get("bom_handling")?
    else {
        return None;
    };
    let MirValue::Constructor {
        name: invalid_name,
        args: invalid_args,
    } = fields.get("invalid_sequence")?
    else {
        return None;
    };
    if !bom_args.is_empty() || !invalid_args.is_empty() {
        return None;
    }
    let bom_handling = match constructor_leaf(bom_name) {
        "Auto" => 0,
        "Require" => 1,
        "Ignore" => 2,
        _ => return None,
    };
    let invalid_sequence = match constructor_leaf(invalid_name) {
        "Error" => 0,
        "Replace" => 1,
        _ => return None,
    };
    let MirValue::Constructor { name, args } = fields.get("max_output_bytes")? else {
        return None;
    };
    let max_output_bytes = match (constructor_leaf(name), args.as_slice()) {
        ("None", []) => None,
        ("Some", [MirValue::UInt(limit)]) => Some(*limit),
        ("Some", [MirValue::Int(limit)]) => Some(u128::try_from(*limit).ok()?),
        _ => return None,
    };
    Some(MirTextDecodeOptions {
        buffer_size: *buffer_size,
        bom_handling,
        invalid_sequence,
        max_output_bytes,
    })
}

pub(super) fn valid_path_text(path: &str) -> bool {
    !path.is_empty() && !path.as_bytes().contains(&0)
}

pub(super) fn mir_path_error(path: &str, kind: &str, message: &str) -> MirValue {
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            (
                "kind".into(),
                adt(&format!("PathErrorKind::{kind}"), vec![]),
            ),
            ("message".into(), MirValue::String(message.into())),
            (
                "path".into(),
                if path.is_empty() {
                    adt("None", vec![])
                } else {
                    adt("Some", vec![MirValue::String(path.into())])
                },
            ),
        ]))],
    )
}

pub(super) fn mir_sandbox_path(
    (candidate, style): (&str, EffectiveStyle),
    (root, root_style): (&str, EffectiveStyle),
    relative_only: bool,
) -> MirValue {
    use reml_runtime_core::path::{
        is_absolute_component, is_drive_prefix, is_separator, normalize,
    };

    let kind = if relative_only { "@Path" } else { "@PathBuf" };
    let error = |kind_name: &str, reason: &str, message: &str, path: &str| {
        adt(
            "Err",
            vec![MirValue::Record(BTreeMap::from([
                (
                    "kind".into(),
                    adt(&format!("PathSecurityErrorKind::{kind_name}"), vec![]),
                ),
                ("message".into(), MirValue::String(message.into())),
                (
                    "path".into(),
                    adt("Some", vec![mir_path_with_style(kind, path, style)]),
                ),
                ("reason".into(), MirValue::String(reason.into())),
            ]))],
        )
    };
    if style != root_style {
        return error(
            "InvalidInput",
            "style_mismatch",
            "path styles must match",
            candidate,
        );
    }
    let absolute = is_absolute_component(candidate, style);
    let drive = style == EffectiveStyle::Windows && is_drive_prefix(candidate);
    if relative_only && (absolute || drive) {
        return error(
            "SandboxViolation",
            "relative_path_denied",
            "resolve_under child must be relative",
            candidate,
        );
    }
    if !valid_path_text(candidate) || !valid_path_text(root) {
        return error(
            "InvalidInput",
            "invalid_input",
            "sandbox path and root must be non-empty and contain no NUL",
            candidate,
        );
    }
    let Ok(normalized_root) = normalize(root, style) else {
        return error(
            "InvalidInput",
            "invalid_sandbox_root",
            "sandbox root must be absolute",
            root,
        );
    };
    if !is_absolute_component(root, style) {
        return error(
            "InvalidInput",
            "invalid_sandbox_root",
            "sandbox root must be absolute",
            root,
        );
    }
    let has_parent = |path: &str| {
        let path = if style == EffectiveStyle::Windows && is_drive_prefix(path) {
            &path[2..]
        } else {
            path
        };
        path.split(|ch| is_separator(ch, style))
            .any(|part| part == "..")
    };
    if has_parent(root) {
        return error(
            "InvalidInput",
            "traversal_detected",
            "sandbox root must contain no parent components",
            root,
        );
    }
    if has_parent(candidate) {
        return error(
            "SandboxViolation",
            "traversal_detected",
            "path contains a parent component",
            candidate,
        );
    }
    let Ok(normalized_candidate) = normalize(candidate, style) else {
        return error(
            "InvalidInput",
            "invalid_input",
            "sandbox path has an invalid root",
            candidate,
        );
    };
    if drive && !absolute {
        return error(
            "InvalidInput",
            "invalid_input",
            "sandbox path has an invalid root",
            candidate,
        );
    }
    let separator = style.separator_char();
    let resolved = if absolute {
        normalized_candidate
    } else if normalized_candidate == "." {
        normalized_root.clone()
    } else {
        format!(
            "{}{separator}{normalized_candidate}",
            normalized_root.trim_end_matches(separator)
        )
    };
    let inside = resolved
        .strip_prefix(&normalized_root)
        .is_some_and(|suffix| {
            suffix.is_empty()
                || normalized_root.ends_with(separator)
                || suffix.starts_with(separator)
        });
    if !inside {
        return error(
            "SandboxViolation",
            "outside_allowed_root",
            "resolved path is outside the sandbox root",
            candidate,
        );
    }
    adt("Ok", vec![mir_path_with_style(kind, &resolved, style)])
}

pub(super) fn mir_env_error(kind: &str, key: &str, message: &str) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (
            "kind".into(),
            adt(&format!("EnvErrorKind::{kind}"), Vec::new()),
        ),
        ("message".into(), MirValue::String(message.into())),
        (
            "key".into(),
            adt("Some", vec![MirValue::String(key.into())]),
        ),
    ]))
}

pub(super) fn mir_compatibility_profile(profile: &str) -> MirValue {
    let normalized = profile.trim().to_ascii_lowercase();
    let canonical = match normalized.as_str() {
        "strict" | "strict-json" | "json-strict" => Some("strict-json"),
        "json-relaxed" | "relaxed-json" => Some("json-relaxed"),
        "toml" | "toml-strict" | "strict-toml" => Some("toml-strict"),
        "toml-relaxed" | "relaxed-toml" => Some("toml-relaxed"),
        _ => None,
    };
    match canonical {
        Some(label) => adt(
            "Ok",
            vec![MirValue::Record(BTreeMap::from([(
                "profile".into(),
                MirValue::String(label.into()),
            )]))],
        ),
        None => adt(
            "Err",
            vec![MirValue::Record(BTreeMap::from([(
                "requested".into(),
                MirValue::String(profile.into()),
            )]))],
        ),
    }
}

pub(super) fn mir_replace_grapheme_sequence(
    source: &str,
    pattern: &str,
    replacement: &str,
) -> String {
    let source = UnicodeSegmentation::graphemes(source, true).collect::<Vec<_>>();
    let pattern = UnicodeSegmentation::graphemes(pattern, true).collect::<Vec<_>>();
    debug_assert!(!pattern.is_empty());
    let mut output = String::new();
    let mut index = 0usize;
    while index < source.len() {
        if source[index..].starts_with(&pattern) {
            output.push_str(replacement);
            index += pattern.len();
        } else {
            output.push_str(source[index]);
            index += 1;
        }
    }
    output
}

pub(super) fn mir_regex_syntax_node_count(hir: &regex_syntax::hir::Hir) -> usize {
    1usize.saturating_add(
        hir.kind()
            .subs()
            .iter()
            .map(mir_regex_syntax_node_count)
            .fold(0usize, usize::saturating_add),
    )
}

pub(super) fn mir_unicode_error(
    kind: &str,
    offset: Option<usize>,
    phase: &str,
    message: Option<&str>,
) -> MirValue {
    let mut fields = BTreeMap::from([
        (
            "kind".into(),
            MirValue::Constructor {
                name: format!("UnicodeErrorKind::{kind}"),
                args: Vec::new(),
            },
        ),
        (
            "offset".into(),
            offset
                .map(|value| MirValue::Constructor {
                    name: "Some".into(),
                    args: vec![MirValue::Int(value as i128)],
                })
                .unwrap_or_else(|| MirValue::Constructor {
                    name: "None".into(),
                    args: Vec::new(),
                }),
        ),
        ("phase".into(), MirValue::String(phase.into())),
    ]);
    if let Some(message) = message {
        fields.insert("message".into(), MirValue::String(message.into()));
    }
    MirValue::Record(fields)
}

pub(super) fn pointer_type(ty: &str) -> bool {
    let ty = ty.trim();
    ty.starts_with("Ptr<")
        || ty.starts_with("MutPtr<")
        || ty.starts_with("NonNullPtr<")
        || ty == "FnPtr"
}

pub(super) fn mir_collection_value_cmp(left: &MirValue, right: &MirValue) -> CmpOrdering {
    fn ctor_identity(name: &str) -> (&str, &str) {
        name.rsplit_once("::").unwrap_or(("", name))
    }

    fn rank(value: &MirValue) -> u8 {
        match value {
            MirValue::Unit => 0,
            MirValue::Bool(_) => 1,
            MirValue::Int(_) => 2,
            MirValue::UInt(_) => 3,
            MirValue::Float(_) => 4,
            MirValue::Char(_) => 5,
            MirValue::String(_) => 6,
            MirValue::SharedString(_) => 6,
            MirValue::ByteBuffer(_) => 7,
            MirValue::Tuple(_) => 8,
            MirValue::Array(_) => 9,
            MirValue::Map(_) => 10,
            MirValue::Set(_) => 11,
            MirValue::Constructor { .. } => 12,
            MirValue::Parser(_) | MirValue::ParserMethod { .. } => 13,
            MirValue::Closure(_) => 14,
            MirValue::Iter(_) => 15,
            MirValue::Record(_) => 16,
            MirValue::Lexer(_) => 17,
            MirValue::LexerOutput(_) => 18,
            MirValue::Cst(_) => 19,
            MirValue::Generator(_) => 20,
            MirValue::Vector(_) => 21,
            MirValue::Table(_) => 22,
            MirValue::Utf8Decoder(_) => 23,
            MirValue::SyncResource(_) => 24,
            MirValue::SyncGuard(_) => 25,
            MirValue::MovedSyncOwner => 26,
            MirValue::TaskCancellation(_) => 27,
            MirValue::ChannelEndpoint(_) => 28,
            MirValue::ActorReply(_) => 29,
            MirValue::ChannelMetricsHandle(_) => 30,
            MirValue::Ref(_) => 31,
            MirValue::ArrayPlace(_) | MirValue::SumPlace(_) => 31,
            MirValue::ParseContinuation(_) => 32,
            MirValue::IoHandle(_) => 33,
            MirValue::DirectoryRoot(_) => 34,
            MirValue::Slot(_) => 35,
            MirValue::Buffer(_) => 36,
            MirValue::ReadView(_) => 37,
            MirValue::Rng(_) => 38,
            MirValue::UniqueBox(_) => 39,
            MirValue::Queue(_) => 40,
            MirValue::AudioHandle(_) => 41,
        }
    }
    if let Some(order) = mir_string_order(left, right) {
        return order;
    }
    match (left, right) {
        (MirValue::Bool(left), MirValue::Bool(right)) => left.cmp(right),
        (MirValue::Int(left), MirValue::Int(right)) => left.cmp(right),
        (MirValue::UInt(left), MirValue::UInt(right)) => left.cmp(right),
        (MirValue::Float(left), MirValue::Float(right)) => left
            .partial_cmp(right)
            .unwrap_or_else(|| left.is_nan().cmp(&right.is_nan())),
        (MirValue::Char(left), MirValue::Char(right)) => left.cmp(right),
        (MirValue::ByteBuffer(left), MirValue::ByteBuffer(right)) => left.0.cmp(&right.0),
        (MirValue::Tuple(left), MirValue::Tuple(right)) => left
            .iter()
            .zip(right)
            .map(|(left, right)| mir_collection_value_cmp(left, right))
            .find(|order| *order != CmpOrdering::Equal)
            .unwrap_or_else(|| left.len().cmp(&right.len())),
        (MirValue::Record(left), MirValue::Record(right)) => left
            .iter()
            .zip(right)
            .map(|((left_name, left), (right_name, right))| {
                left_name
                    .cmp(right_name)
                    .then_with(|| mir_collection_value_cmp(left, right))
            })
            .find(|order| *order != CmpOrdering::Equal)
            .unwrap_or_else(|| left.len().cmp(&right.len())),
        (
            MirValue::Constructor {
                name: left_name,
                args: left,
            },
            MirValue::Constructor {
                name: right_name,
                args: right,
            },
        ) => ctor_identity(left_name)
            .cmp(&ctor_identity(right_name))
            .then_with(|| left.len().cmp(&right.len()))
            .then_with(|| {
                left.iter()
                    .zip(right)
                    .map(|(left, right)| mir_collection_value_cmp(left, right))
                    .find(|order| *order != CmpOrdering::Equal)
                    .unwrap_or(CmpOrdering::Equal)
            }),
        _ => rank(left)
            .cmp(&rank(right))
            .then_with(|| left.display().cmp(&right.display())),
    }
}

fn mir_string_order(left: &MirValue, right: &MirValue) -> Option<CmpOrdering> {
    Some(left.as_str()?.cmp(right.as_str()?))
}

pub(super) fn mir_collection_value_eq(left: &MirValue, right: &MirValue) -> bool {
    mir_values_equal(left, right, true)
}

pub(super) fn mir_values_equal(left: &MirValue, right: &MirValue, collection_key: bool) -> bool {
    if let Some(order) = mir_string_order(left, right) {
        return order.is_eq();
    }
    if let (Some(left_style), Some(right_style)) = (mir_path_style(left), mir_path_style(right)) {
        return left_style == right_style
            && ["@Path", "@PathBuf"].into_iter().any(|kind| {
                mir_path_text(left, kind)
                    .is_some_and(|text| mir_path_text(right, kind) == Some(text))
            });
    }
    match (left, right) {
        (MirValue::Float(left), MirValue::Float(right)) => {
            left == right || (collection_key && left.is_nan() && right.is_nan())
        }
        (MirValue::Tuple(left), MirValue::Tuple(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| mir_values_equal(left, right, collection_key))
        }
        (MirValue::Record(left), MirValue::Record(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|((left_name, left), (right_name, right))| {
                        left_name == right_name && mir_values_equal(left, right, collection_key)
                    })
        }
        (
            MirValue::Constructor {
                name: left_name,
                args: left,
            },
            MirValue::Constructor {
                name: right_name,
                args: right,
            },
        ) => {
            left_name == right_name
                && left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| mir_values_equal(left, right, collection_key))
        }
        _ => left == right,
    }
}

pub(super) fn mir_set_from_values(mut values: Vec<MirValue>) -> Vec<MirValue> {
    values.sort_by(mir_collection_value_cmp);
    values.dedup_by(|later, first| mir_collection_value_eq(later, first));
    values
}

pub(super) enum MapEntriesError<'a> {
    InvalidTuple(&'static str),
    Duplicate(&'a MirValue),
}

pub(super) fn map_entries_from_values(
    values: &[MirValue],
    reject_duplicates: bool,
) -> Result<Vec<(MirValue, MirValue)>, MapEntriesError<'_>> {
    let mut entries = Vec::with_capacity(values.len());
    for value in values {
        let MirValue::Tuple(pair) = value else {
            return Err(MapEntriesError::InvalidTuple(
                "map source requires tuple pairs",
            ));
        };
        let [key, value] = pair.as_slice() else {
            return Err(MapEntriesError::InvalidTuple(
                "map source requires two-element tuple pairs",
            ));
        };
        if let Some((_, current)) = entries
            .iter_mut()
            .find(|(current, _)| mir_collection_value_eq(current, key))
        {
            if reject_duplicates {
                return Err(MapEntriesError::Duplicate(key));
            }
            *current = value.clone();
        } else {
            entries.push((key.clone(), value.clone()));
        }
    }
    entries.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
    Ok(entries)
}

pub(super) fn collect_success(value: MirValue) -> MirValue {
    collect_success_with_audit(value, empty_audit_envelope())
}

pub(super) fn collect_pair_success(
    value: MirValue,
    kind: reml_contracts::stdlib::PairCollectorKind,
) -> MirValue {
    collect_success_with_audit(value, audit_envelope(kind.success_metadata()))
}

pub(super) fn collect_success_with_audit(value: MirValue, audit: MirValue) -> MirValue {
    MirValue::Constructor {
        name: "Ok".into(),
        args: vec![MirValue::Record(BTreeMap::from([
            ("value".into(), value),
            ("audit".into(), audit),
        ]))],
    }
}

pub(super) fn mir_read_iterator_collector_audit(
    audit: &MirValue,
) -> Option<reml_contracts::stdlib::IteratorCollectorAudit> {
    let MirValue::Record(fields) = audit else {
        return None;
    };
    let MirValue::Map(entries) = fields.get("metadata")? else {
        return None;
    };
    let text = |name| match adt_payload(fields.get(name)?, "Some")? {
        Some(MirValue::String(value)) => Some(value),
        _ => None,
    };
    let change = fields.get("change_set")?;
    let change_set = match adt_payload(change, "Some") {
        Some(Some(value)) => Some(mir_json_to_serde(&value).ok()?),
        _ => None,
    };
    let mut metadata = serde_json::Map::new();
    for (key, value) in entries {
        let MirValue::String(key) = key else {
            return None;
        };
        metadata.insert(key.clone(), mir_json_to_serde(value).ok()?);
    }
    Some(reml_contracts::stdlib::IteratorCollectorAudit {
        audit_id: text("audit_id"),
        change_set,
        capability: text("capability"),
        metadata,
    })
}

pub(super) fn mir_iterator_collector_audit(
    audit: reml_contracts::stdlib::IteratorCollectorAudit,
) -> MirValue {
    let option_text = |text: Option<String>| {
        text.map_or_else(mir_none, |value| mir_some(MirValue::String(value)))
    };
    let mut metadata = audit
        .metadata
        .into_iter()
        .map(|(key, value)| (MirValue::String(key), mir_json_from_serde(value)))
        .collect::<Vec<_>>();
    metadata.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
    MirValue::Record(BTreeMap::from([
        ("audit_id".into(), option_text(audit.audit_id)),
        (
            "change_set".into(),
            audit
                .change_set
                .map_or_else(mir_none, |value| mir_some(mir_json_from_serde(value))),
        ),
        ("capability".into(), option_text(audit.capability)),
        ("metadata".into(), MirValue::Map(metadata)),
    ]))
}

pub(super) fn mir_json_from_serde(value: JsonValue) -> MirValue {
    match value {
        JsonValue::Null => adt("@Json.Null", vec![]),
        JsonValue::Bool(value) => adt("@Json.Bool", vec![MirValue::Bool(value)]),
        JsonValue::String(value) => adt("@Json.String", vec![MirValue::String(value)]),
        JsonValue::Number(value) => {
            let value = if let Some(int) = value.as_i64() {
                MirValue::Int(int.into())
            } else if let Some(int) = value.as_u64() {
                MirValue::UInt(int.into())
            } else {
                MirValue::Float(value.as_f64().expect("JSON number is finite"))
            };
            adt("@Json.Number", vec![value])
        }
        JsonValue::Array(values) => adt(
            "@Json.Array",
            vec![MirValue::Array(
                values.into_iter().map(mir_json_from_serde).collect(),
            )],
        ),
        JsonValue::Object(values) => {
            let mut entries = values
                .into_iter()
                .map(|(key, value)| (MirValue::String(key), mir_json_from_serde(value)))
                .collect::<Vec<_>>();
            entries.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
            adt("@Json.Object", vec![MirValue::Map(entries)])
        }
    }
}

pub(super) fn collect_duplicate_key(
    key: &MirValue,
    collector: reml_contracts::stdlib::PairCollectorKind,
    message: &str,
) -> MirValue {
    let key_text = match key {
        MirValue::ByteBuffer(bytes) => {
            reml_mir::collection_key::display_bytes_key(&bytes.0)
        }
        _ => key.display(),
    };
    let audit = audit_envelope(collector.duplicate_metadata(Some(&key_text)));
    adt(
        "Err",
        vec![collect_error_with_audit(
            "DuplicateKey",
            message,
            mir_some(MirValue::String(key_text)),
            audit,
        )],
    )
}

pub(super) fn collect_error_record(kind: &str, message: &str, key: MirValue) -> MirValue {
    collect_error_with_audit(kind, message, key, empty_audit_envelope())
}

pub(super) fn collect_error_with_audit(
    kind: &str,
    message: &str,
    key: MirValue,
    audit: MirValue,
) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (
            "kind".into(),
            adt(&format!("CollectErrorKind::{kind}"), Vec::new()),
        ),
        ("message".into(), MirValue::String(message.into())),
        ("detail".into(), mir_none()),
        ("audit".into(), audit),
        ("key".into(), key),
        ("capability".into(), mir_none()),
    ]))
}

fn empty_audit_envelope() -> MirValue {
    audit_envelope(std::iter::empty())
}

fn audit_envelope<'a>(entries: impl IntoIterator<Item = (&'static str, &'a str)>) -> MirValue {
    let mut entries = entries
        .into_iter()
        .map(|(key, value)| {
            (
                MirValue::String(key.into()),
                adt("@Json.String", vec![MirValue::String(value.into())]),
            )
        })
        .collect::<Vec<_>>();
    entries.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
    MirValue::Record(BTreeMap::from([
        ("audit_id".into(), mir_none()),
        ("change_set".into(), mir_none()),
        ("capability".into(), mir_none()),
        ("metadata".into(), MirValue::Map(entries)),
    ]))
}

pub(super) fn none_value() -> MirValue {
    MirValue::Constructor {
        name: "None".into(),
        args: Vec::new(),
    }
}

pub(super) fn confusable_scripts(value: &str) -> BTreeSet<String> {
    const SCRIPTS: [&str; 6] = ["Latin", "Greek", "Cyrillic", "Han", "Hiragana", "Katakana"];
    let tables = SCRIPTS
        .into_iter()
        .filter_map(|script| {
            canonical_unicode_ranges("script", script).map(|ranges| (script, ranges))
        })
        .collect::<Vec<_>>();
    value
        .chars()
        .filter_map(|ch| {
            let scalar = u32::from(ch);
            tables.iter().find_map(|(script, ranges)| {
                ranges
                    .iter()
                    .any(|range| range.start <= scalar && scalar <= range.end)
                    .then(|| (*script).to_owned())
            })
        })
        .collect()
}

pub(super) fn scripts_are_confusable(scripts: &BTreeSet<String>) -> bool {
    if scripts.len() <= 1 {
        return false;
    }
    scripts
        .iter()
        .any(|script| script == "Latin" || script == "Greek" || script == "Cyrillic")
        || !scripts
            .iter()
            .all(|script| matches!(script.as_str(), "Han" | "Hiragana" | "Katakana"))
}

pub fn mir_std_operation_availability(name: &str) -> MirStdOperationAvailability {
    if is_registered_std_operation(name) {
        MirStdOperationAvailability::Supported
    } else {
        MirStdOperationAvailability::Unsupported
    }
}

pub(super) fn lsp_severity_constructor(name: &str) -> Option<&'static str> {
    match name {
        "std.tools.lsp.DiagnosticSeverity::Error" => Some("LspDiagnosticSeverity::Error"),
        "std.tools.lsp.DiagnosticSeverity::Warning" => Some("LspDiagnosticSeverity::Warning"),
        "std.tools.lsp.DiagnosticSeverity::Information" => {
            Some("LspDiagnosticSeverity::Information")
        }
        "std.tools.lsp.DiagnosticSeverity::Hint" => Some("LspDiagnosticSeverity::Hint"),
        _ => None,
    }
}

pub(super) fn is_registered_std_operation(name: &str) -> bool {
    if name.starts_with("profile.audio.") {
        // GUI の窓を受け取る操作には公開 MIR のウィンドウ提供元が必要。
        if name == "profile.audio.wake_at_remaining" {
            return false;
        }
        let id = reml_api_ids::StdApiId::from_canonical_path(name);
        return reml_contracts::stdlib::v3::runtime_profile_operation(id)
            .is_some_and(|(profile, path)| profile == reml_contracts::stdlib::v3::PROFILE_AUDIO_ID && path == name);
    }
    if reml_contracts::stdlib::v3::is_text_position_operation(name)
        || reml_contracts::float_math::complex::Operation::from_path(name).is_some()
    {
        return true;
    }
    matches!(
        name,
        "argv"
            | reml_contracts::target_layout::c_struct::VALIDATE_C_STRUCT_LAYOUT
            | "std.io.print"
            | "std.io.println"
            | "std.io.eprintln"
            | "std.io.eprintln_error"
            | "std.io.format_error"
            | "std.io.stdout"
            | "std.io.stderr"
            | "std.io.open"
            | "std.io.create"
            | "std.io.stream.open_reader"
            | "std.io.stream.open_writer"
            | "std.io.stream.close"
            | "std.net.url.parse"
            | "std.net.url.build"
            | "std.net.url.to_text"
            | "std.encode.json.null"
            | "std.encode.json.string"
            | "std.encode.json.bool"
            | "std.encode.json.number"
            | "std.encode.json.array"
            | "std.encode.json.object"
            | "std.encode.json.stringify"
            | "std.errors.diagnostic.from_error"
            | "std.errors.diagnostic.from_str"
            | "std.errors.option.and_then"
            | "std.errors.result.and_then"
            | "std.errors.result.map_error"
            | "std.encode.schema.schema"
            | "std.db.migration.validate_migration"
            | "std.text.byte_len"
            | "std.text.string.char_len"
            | "std.text.char.is_alphanumeric"
            | "std.text.contains"
            | "std.text.ends_with"
            | "std.text.find"
            | "std.text.utf8.decode"
            | "std.text.utf8.decode_lossy"
            | "std.text.utf8.decoder"
            | "std.text.utf8.decoder_lossy"
            | "std.text.utf8.encode"
            | "std.text.utf8.feed"
            | "std.text.utf8.finish"
            | "std.text.unicode.eq_bytes"
            | "std.text.unicode.eq_canonical"
            | "std.text.unicode.eq_codepoint"
            | "std.text.unicode.find_canonical"
            | "std.text.unicode.to_casefold"
            | "std.text.unicode.normalize"
            | "std.text.unicode.grapheme.graphemes"
            | "std.text.unicode.grapheme.slice_by_grapheme"
            | "std.text.unicode.Grapheme.graphemes"
            | "std.text.unicode.grapheme.display_width"
            | "std.text.unicode.Grapheme.display_width"
            | "std.text.regex.options.default"
            | "std.text.regex.compile"
            | "std.text.regex.is_match"
            | "std.text.bytes.from_list"
            | "std.text.bytes.slice_by_byte"
            | "std.text.append"
            | "std.text.join"
            | reml_contracts::stdlib::v3::TEXT_GENERATE
            | "std.text.convert.format_float"
            | "std.text.convert.parse_float"
            | "std.text.convert.parse_finite_float"
            | "std.text.char_at"
            | "std.text.string.char_at"
            | "std.text.empty"
            | "std.text.from_char"
            | "std.text.is_empty"
            | "std.text.string.is_empty"
            | "std.text.unicode.chars"
            | "std.text.string.chars"
            | "std.text.split"
            | "std.text.string.split"
            | "std.text.trim"
            | "std.text.string.trim"
            | "std.text.string.to_lowercase"
            | "std.text.string.to_uppercase"
            | "std.text.len"
            | "std.text.pretty.cst_printer"
            | "std.text.pretty.cst_doc"
            | "std.text.pretty.render"
            | "std.text.replace"
            | "std.text.string.slice_by_scalar"
            | "std.text.string.slice_from_scalar"
            | "std.text.split_whitespace"
            | "std.text.starts_with"
            | "std.time.duration.from_millis"
            | "std.time.duration.seconds"
            | "std.time.deadline.after"
            | "std.concurrency.sync.mutex"
            | "std.concurrency.sync.rw_lock"
            | "std.concurrency.sync.semaphore"
            | "std.concurrency.sync.lock"
            | "std.concurrency.sync.read"
            | "std.concurrency.sync.write"
            | "std.concurrency.sync.acquire"
            | "std.concurrency.sync.try_lock"
            | "std.concurrency.sync.try_read"
            | "std.concurrency.sync.try_write"
            | "std.concurrency.sync.try_acquire"
            | "std.concurrency.sync.with_lock"
            | "std.concurrency.sync.with_permit"
            | "std.concurrency.actor.create_channel"
            | "std.concurrency.actor.send"
            | "std.concurrency.actor.receive"
            | "std.concurrency.actor.close_channel"
            | "std.concurrency.actor.channel_metrics"
            | "std.concurrency.actor.snapshot_channel_metrics"
            | "std.concurrency.channel.bounded"
            | "std.concurrency.channel.capacity"
            | "std.concurrency.channel.close"
            | "std.concurrency.channel.is_closed"
            | "std.concurrency.channel.send"
            | "std.concurrency.channel.try_send"
            | "std.concurrency.channel.receive"
            | "std.concurrency.channel.try_receive"
            | "std.concurrency.actor.in_memory_system"
            | "std.concurrency.actor.spawn_actor"
            | "std.concurrency.actor.tell"
            | "std.concurrency.actor.reply"
            | "std.concurrency.actor.stop"
            | "std.concurrency.actor.ask"
            | "std.concurrency.actor.ask_with"
            | "std.concurrency.resource.memory_limit.mebibytes"
            | "std.concurrency.resource.memory_limit.hard"
            | "std.concurrency.resource.memory_limit.relative"
            | "std.concurrency.resource.memory_limit.relative_effective"
            | "std.concurrency.resource.memory_limit.resolve"
            | "std.concurrency.resource.memory_limit.resolve_with_environment"
            | "std.concurrency.resource.cpu_quota.cores"
            | "std.concurrency.resource.cpu_quota.fraction"
            | "std.concurrency.resource.cpu_quota.milli_cores"
            | "std.concurrency.resource.cpu_quota.normalize"
            | "std.concurrency.resource.resource_limit_set.new"
            | "std.concurrency.plan.flow"
            | "std.concurrency.plan.then_step"
            | "std.concurrency.plan.fail_on_error"
            | "std.concurrency.plan.validate"
            | "std.concurrency.plan.run"
            | "std.concurrency.plan.builder.create"
            | "std.concurrency.plan.builder.add_source"
            | "std.concurrency.plan.builder.add_step"
            | "std.concurrency.plan.builder.connect"
            | "std.concurrency.plan.builder.order_before"
            | "std.concurrency.plan.builder.finish"
            | "std.concurrency.stream.from_iter"
            | "std.concurrency.stream.with_plan"
            | "std.concurrency.stream.with_resource_limits"
            | "std.concurrency.stream.request"
            | "std.concurrency.stream.prefetch"
            | "std.concurrency.stream.close"
            | "std.concurrency.stream.stream_batch.items"
            | "std.concurrency.stream.stream_batch.dropped"
            | "std.concurrency.stream.stream_batch.pending"
            | "std.concurrency.stream.stream_batch.completed"
            | "std.concurrency.stream.stream_batch.max_buffered"
            | "std.concurrency.stream.StreamBatch.items"
            | "std.concurrency.stream.StreamBatch.dropped"
            | "std.concurrency.stream.StreamBatch.pending"
            | "std.concurrency.stream.StreamBatch.completed"
            | "std.concurrency.stream.StreamBatch.max_buffered"
            | "std.concurrency.task.sleep_async"
            | "std.concurrency.task.future.map"
            | "std.concurrency.task.Future.map"
            | "std.concurrency.task.spawn"
            | "std.concurrency.task.join_task"
            | "std.concurrency.task.cancel"
            | "std.concurrency.task.cancellation"
            | "std.concurrency.task.race"
            | "std.concurrency.task.race_index"
            | "std.concurrency.task.try_race"
            | "std.concurrency.task.race_cancel_remaining"
            | "std.concurrency.task.select"
            | "std.concurrency.task.select_cancel_remaining"
            | "std.concurrency.task.first_success"
            | "std.concurrency.task.timeout"
            | "std.concurrency.task.with_task_scope"
            | "std.concurrency.task.with_task_scope_options"
            | "std.concurrency.task.task_scope.spawn"
            | "std.concurrency.task.TaskScope.spawn"
            | "std.concurrency.task.task_scope.join_all"
            | "std.concurrency.task.TaskScope.join_all"
            | "std.concurrency.task.task_scope.cancel_all"
            | "std.concurrency.task.TaskScope.cancel_all"
            | "internal.std.parse.plan.run_json"
            | "std.parse.parse_f64"
            | "std.parse.ok"
            | "std.parse.do_notation"
            | "std.parse.fail"
            | "std.parse.fail_with_expectations"
            | "std.parse.fail_error"
            | "std.parse.numeric_overflow_error"
            | "std.parse.numeric_parse_error"
            | "std.parse.then"
            | "std.parse.then_with"
            | "std.parse.or"
            | "std.parse.or_with"
            | "std.parse.between"
            | "std.parse.preceded"
            | "std.parse.terminated"
            | "std.parse.delimited"
            | "std.parse.trace"
            | "std.parse.attempt"
            | "std.parse.cut"
            | "std.parse.cut_here"
            | "std.parse.label"
            | "std.parse.label_with"
            | "std.parse.spanned"
            | "std.parse.recover"
            | "std.parse.recover_until"
            | "std.parse.recover_with_default"
            | "std.parse.recover_with_insert"
            | "std.parse.recover_with_context"
            | "std.parse.recovery.recover_missing"
            | "std.parse.recovery.panic_until"
            | "std.parse.recovery.panic_block"
            | "std.parse.recovery.sync_to"
            | "std.parse.recursive"
            | "std.parse.located"
            | "std.parse.location.map"
            | "std.parse.location.merge"
            | "std.parse.identifier_profile.unicode"
            | "std.parse.identifier_profile.ascii_compat"
            | "std.parse.recovery_mode.fail_fast"
            | "std.parse.recovery_mode.collect"
            | "std.parse.lex_profile.new"
            | "std.parse.lexer_spec.decode"
            | "std.parse.tokenize"
            | "std.parse.lexer_output.to_json"
            | "std.parse.token_any"
            | "std.parse.token_kind"
            | "std.parse.token_lexeme"
            | "std.parse.token_position"
            | "std.parse.token_view_any"
            | "std.parse.token_view_kind"
            | "std.parse.token_view_lexeme"
            | "std.parse.token_decode"
            | "std.parse.bytes.any"
            | "std.parse.bytes.byte"
            | "std.parse.bytes.byte_range"
            | "std.parse.bytes.bit_fields"
            | "std.parse.bytes.bit_pattern"
            | "std.parse.bytes.crc32"
            | "std.parse.bytes.magic"
            | "std.parse.bytes.signed"
            | "std.parse.bytes.take"
            | "std.parse.bytes.u8"
            | "std.parse.bytes.u16_be"
            | "std.parse.bytes.u16_le"
            | "std.parse.bytes.u32_be"
            | "std.parse.bytes.u32_le"
            | "std.parse.bytes.unsigned_wide"
            | "std.parse.bytes.varint"
            | "std.parse.bytes.varint_wide"
            | "std.parse.bytes.zigzag"
            | "std.parse.bytes.remaining"
            | "std.parse.bytes.length_prefixed_u8"
            | "std.parse.bytes.length_prefixed_u16_be"
            | "std.parse.bytes.length_prefixed_u16_le"
            | "std.parse.run_bytes"
            | "std.parse.observe"
            | "std.parse.observe_bytes"
            | "std.parse.recovery_profile.new"
            | "std.parse.recovery_profile.with_sync_token"
            | "std.parse.parse_limits.default"
            | "std.parse.parse_limits.new"
            | "std.parse.run_config.with_lex"
            | "std.parse.run_config.with_recovery"
            | "std.parse.run_config.with_limits"
            | "std.parse.eof"
            | "std.parse.bol"
            | "std.parse.eol"
            | "std.parse.line_ending"
            | "std.parse.column"
            | "std.parse.indent_eq"
            | "std.parse.indent_gt"
            | "std.parse.layout"
            | "std.parse.layout_token"
            | "std.parse.peek"
            | "std.parse.space"
            | "std.parse.spaces0"
            | "std.parse.hspace0"
            | "std.parse.hspace1"
            | "std.parse.vspace0"
            | "std.parse.take"
            | "std.parse.take_codepoints"
            | "std.parse.take_while"
            | "std.parse.take_while1"
            | "std.parse.till"
            | "std.parse.grapheme"
            | "std.parse.unicode_category"
            | "std.parse.unicode_script"
            | "std.parse.unicode_property"
            | "std.parse.forbid_bidi_controls"
            | "std.parse.string"
            | "std.parse.string_case_insensitive"
            | "std.parse.char"
            | "std.parse.one_of"
            | "std.parse.none_of"
            | "std.parse.satisfy"
            | "std.parse.char_where"
            | "std.parse.position"
            | "std.parse.choice"
            | "std.parse.opt"
            | "std.parse.lookahead"
            | "std.parse.not_followed_by"
            | "std.parse.repeat"
            | "std.parse.map"
            | "std.parse.map_with"
            | "std.parse.skip_l"
            | "std.parse.skip_l_with"
            | "std.parse.skip_r"
            | "std.parse.skip_r_with"
            | "std.parse.lexeme"
            | "std.parse.lexeme_with"
            | "std.parse.padded"
            | "std.parse.leading"
            | "std.parse.trim"
            | "std.parse.trim_with"
            | "std.parse.identifier"
            | "std.parse.int10"
            | "std.parse.int"
            | "std.parse.int_auto"
            | "std.parse.float"
            | "std.parse.string_lit"
            | "std.parse.string_raw"
            | "std.parse.string_raw_hash"
            | "std.parse.string_multiline"
            | "std.parse.char_lit"
            | "std.parse.whitespace"
            | "std.parse.comment_line"
            | "std.parse.comment_block"
            | "std.parse.skip_many"
            | "std.parse.many"
            | "std.parse.many1"
            | "std.parse.many_till"
            | "std.parse.chainl1"
            | "std.parse.chainr1"
            | "std.parse.op.precedence"
            | "std.parse.op.op_builder.new"
            | "std.parse.op.OpBuilder.new"
            | "std.parse.sep_by"
            | "std.parse.sep_by1"
            | "std.parse.keyword"
            | "std.parse.expect_keyword"
            | "std.parse.expect_symbol"
            | "std.parse.keyword_with"
            | "std.parse.token"
            | "std.parse.symbol"
            | "std.parse.symbol_with"
            | "std.parse.config_trivia"
            | "std.parse.config_lexeme"
            | "std.parse.config_symbol"
            | "std.parse.rule"
            | "std.parse.rule_with"
            | "std.parse.diagnostics_first_message"
            | "std.parse.parse_i64"
            | "std.parse.parse_u64"
            | "std.parse.require_nfc"
            | "std.parse.warn_confusable"
            | "std.parse.run"
            | "std.parse.run_partial"
            | "std.parse.parse_all"
            | "std.parse.parse_prefix"
            | "std.parse.run_tokens"
            | "std.parse.cst.run_with_cst"
            | "std.parse.cst.run_with_cst_shared"
            | "std.parse.stream.config"
            | "std.parse.stream.config_v2"
            | "std.parse.stream.with_lex"
            | "std.parse.stream.feeder"
            | "std.parse.stream.feeder_bytes"
            | "std.parse.stream.run_stream"
            | "std.parse.stream.run_stream_v2"
            | "std.parse.stream.resume"
            | "std.parse.stream.resume_bytes"
            | "std.parse.stream.resume_v2"
            | "std.parse.stream.resume_bytes_v2"
            | "std.parse.stream.finish"
            | "std.parse.stream.cancel"
            | "std.parse.stream.finish_v2"
            | "std.parse.stream.cancel_v2"
            | "std.parse.stream.feeder_error_v2"
            | "std.parse.stream.take_continuation"
            | "std.parse.stream.take_continuation_v2"
            | "std.parse.stream.to_result"
            | "std.parse.stream.status"
            | "std.parse.stream.to_result_v2"
            | "std.parse.stream.status_v2"
            | "std.parse.stream.state"
            | "std.parse.stream.state_v2"
            | "std.parse.stream.rest_v2"
            | "std.parse.stream.received_bytes_v2"
            | "std.parse.stream.reclaimed_bytes_v2"
            | "std.parse.stream.DemandHint"
            | "std.parse.stream.StreamOutcome"
            | "std.parse.run_config.default"
            | "std.parse.run_config.builder"
            | "std.parse.span"
            | "std.parse.span.empty"
            | "std.math.abs"
            | "std.math.min"
            | "std.math.max"
            | "std.math.div_ceil"
            | "std.math.is_finite"
            | "std.math.sin"
            | "std.math.cos"
            | "std.math.sqrt"
            | "std.math.round_to"
            | "std.math.truncate_to"
            | "std.math.clamp"
            | "std.math.checked.add"
            | "std.math.checked.pow"
            | "std.math.checked.shl"
            | "std.math.checked.shr"
            | "std.math.bits.count_ones"
            | "std.math.bits.is_set"
            | "std.math.bits.logical_shift_right"
            | "std.math.bits.lowest_one_mask"
            | "std.math.bits.trailing_zeros"
            | "std.math.modular.mul"
            | "std.math.modular.pow"
            | "std.math.checked.sub"
            | "std.math.checked.mul"
            | "std.math.checked.div"
            | "std.math.checked.clamp"
            | "std.math.convert.try_into"
            | "std.math.mean"
            | "std.math.variance"
            | "std.math.quantiles"
            | "std.math.correlation"
            | "std.math.z_score"
            | "std.collections.list.empty"
            | "std.collections.list.singleton"
            | "std.collections.list.push_front"
            | "std.collections.list.push_back"
            | "std.collections.list.append"
            | "std.collections.list.fold"
            | "std.collections.list.filter"
            | "std.collections.list.is_empty"
            | "std.collections.list.get"
            | "std.collections.list.length"
            | "std.collections.list.len"
            | "std.collections.list.pop_front"
            | "std.collections.list.iter"
            | "std.collections.list.to_iter"
            | "std.collections.list.from_iter"
            | "std.collections.map.empty"
            | "std.collections.map.empty_map"
            | "std.collections.map.insert"
            | "std.collections.map.get"
            | "std.collections.map.contains"
            | "std.collections.map.contains_key"
            | "std.collections.map.to_list"
            | "std.collections.map.from_list"
            | "std.collections.map.from_pairs"
            | "std.collections.set.empty"
            | "std.collections.set.empty_set"
            | "std.collections.set.insert"
            | "std.collections.set.contains"
            | "std.collections.set.len"
            | "std.collections.set.is_empty"
            | "std.collections.set.to_list"
            | "std.collections.set.from_list"
            | "std.collections.set.difference"
            | "std.collections.iter.map"
            | "std.collections.iter.from_generator"
            | "std.collections.iter.empty"
            | "std.collections.iter.enumerate"
            | "std.collections.iter.once"
            | "std.collections.iter.range"
            | "std.collections.iter.unfold"
            | "std.collections.iter.try_unfold"
            | "std.collections.iter.filter"
            | "std.collections.iter.take"
            | "std.collections.iter.fold"
            | "std.collections.iter.all"
            | "std.collections.iter.find"
            | reml_contracts::stdlib::v3::ITER_MAX_WITH_KEY
            | "std.collections.iter.try_fold"
            | "std.collections.iter.try_collect"
            | "std.collections.iter.collect_list"
            | reml_contracts::stdlib::v3::ITER_COLLECT_BUFFER
            | reml_contracts::stdlib::v3::BUFFER_FROM_ITER
            | "std.collections.iter.collect_set"
            | "std.collections.iter.collect_map"
            | "std.collections.iter.collect_table"
            | "std.collections.table.new_table"
            | "std.collections.table.insert"
            | "std.collections.table.remove"
            | "std.collections.table.iter"
            | "std.collections.table.load_csv"
            | "std.collections.table.load_csv_with_header"
            | "std.collections.table.freeze"
            | "std.collections.table.share"
            | reml_contracts::stdlib::v3::SLOT_NEW
            | reml_contracts::stdlib::v3::SLOT_GET
            | reml_contracts::stdlib::v3::SLOT_BORROW
            | reml_contracts::stdlib::v3::SLOT_SET
            | reml_contracts::stdlib::v3::SLOT_SHARE
            | reml_contracts::stdlib::v3::SLOT_FREEZE
            | reml_contracts::stdlib::v3::BUFFER_NEW
            | reml_contracts::stdlib::v3::BUFFER_WITH_CAPACITY
            | reml_contracts::stdlib::v3::PARALLEL_GENERATE
            | reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS
            | reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE
            | reml_contracts::stdlib::v3::BUFFER_GENERATE
            | reml_contracts::stdlib::v3::ARRAY_MAP
            | reml_mir::BUFFER_READ_BORROW_SYMBOL
            | reml_mir::LIST_FINISH_SYMBOL
            | reml_contracts::stdlib::v3::BUFFER_GET
            | reml_contracts::stdlib::v3::BUFFER_READ_AT
            | reml_contracts::stdlib::v3::BUFFER_MAX_BY_KEY
            | reml_contracts::stdlib::v3::BUFFER_BORROW_AT
            | reml_contracts::stdlib::v3::BUFFER_SET
            | reml_contracts::stdlib::v3::BUFFER_SWAP
            | reml_contracts::stdlib::v3::BUFFER_LEN
            | reml_contracts::stdlib::v3::BUFFER_PUSH
            | reml_contracts::stdlib::v3::BUFFER_POP
            | reml_contracts::stdlib::v3::QUEUE_NEW
            | reml_contracts::stdlib::v3::QUEUE_LEN
            | reml_contracts::stdlib::v3::QUEUE_PUSH_BACK
            | reml_contracts::stdlib::v3::QUEUE_POP_FRONT
            | reml_contracts::stdlib::v3::BUFFER_RESERVE
            | reml_contracts::stdlib::v3::BUFFER_SHRINK_TO_FIT
            | reml_contracts::stdlib::v3::BUFFER_SHARE
            | reml_contracts::stdlib::v3::BUFFER_FREEZE
            | reml_contracts::stdlib::v3::BUFFER_VIEW
            | reml_contracts::stdlib::v3::READ_VIEW_GET
            | reml_contracts::stdlib::v3::READ_VIEW_BORROW_AT
            | reml_contracts::stdlib::v3::READ_VIEW_LEN
            | "std.system.cli.flag"
            | "std.system.cli.command"
            | "std.system.cli.parse"
            | "std.system.cli.option"
            | "std.system.cli.positional"
            | "std.system.cli.subcommand"
            | "std.system.cli.subcommands"
            | "std.system.cli.zip"
            | "std.system.cli.map"
            | "std.system.cli.render_help"
            | "std.system.config.compatibility_profile"
            | "std.io.log_io"
            | "std.io.with_reader"
            | "std.io.with_lines"
            | "std.io.with_stdin_lines"
            | "std.io.reader_open"
            | "std.io.read_line"
            | "std.io.stream.read"
            | "std.io.stream.read_exact"
            | "std.io.stream.write"
            | "std.io.stream.write_all"
            | "std.io.stream.flush"
            | "reml_std_io_writer_write_v1"
            | "reml_std_io_writer_flush_v1"
            | "reml_std_io_buffered_with_reader_v1"
            | "reml_std_io_buffered_with_reader_v2"
            | "std.io.decode_stream"
            | "std.io.with_writer"
            | "std.io.fs.with_atomic_writer"
            | "std.io.stream.copy"
            | "std.path.from_string"
            | "std.path.path"
            | "std.path.normalize"
            | "std.path.normalize_lexically"
            | "std.path.is_absolute"
            | "std.path.sandbox_path"
            | "std.path.resolve_under"
            | "std.path.resolve_under_lexically"
            | "std.path.exists"
            | "std.path.relative_to"
            | "std.path.path_with_style"
            | "std.path.parse"
            | "std.path.parse_with_style"
            | "std.path.is_absolute_str"
            | "std.path.normalize_path_str"
            | "std.path.to_string"
            | "std.path.components"
            | "std.path.filename"
            | "std.path.extension"
            | "std.path.parent"
            | "std.path.join"
            | "std.path.NATIVE"
            | "std.path.POSIX"
            | "std.path.WINDOWS"
            | "std.time.now"
            | "std.time.instant_now"
            | "std.time.elapsed"
            | "std.time.sleep"
            | "std.time.sleep_until"
            | "std.io.decode_options_default"
            | "std.io.read_bytes"
            | "std.io.write_bytes"
            | "std.io.read_text"
            | "std.io.write_text"
            | "std.io.write_text_with_options"
            | "std.io.append_text"
            | "std.io.fs.same_file"
            | "std.io.fs.copy_file"
            | "std.io.fs.move_path"
            | "std.io.fs.atomic_replace"
            | "std.io.fs.write_atomic"
            | "std.io.fs.inspect_symlink"
            | "std.io.fs.open_root"
            | "std.io.fs.open_under"
            | "std.system.env.get"
            | "std.errors.diagnostic.builder"
            | "std.errors.diagnostic.with_code"
            | "std.errors.diagnostic.with_severity"
            | "std.errors.diagnostic.with_domain"
            | "std.errors.diagnostic.add_hint"
            | "std.errors.diagnostic.attach_audit"
            | "std.errors.diagnostic.finish"
            | "std.errors.diagnostic.hint_text"
            | "std.system.diagnostics.emit"
            | "std.tools.lsp.position"
            | "std.tools.lsp.utf16_character"
            | "std.tools.lsp.range"
            | "std.tools.lsp.diagnostic"
            | "std.tools.lsp.diagnostic_related"
            | "std.tools.lsp.encode_publish"
            | "std.tools.lsp.encode_publish_versioned"
            | "std.testing.assert"
            | "std.testing.assert_equal"
            | "std.testing.assert_error"
            | "std.testing.render"
            | "std.testing.run"
            | "std.testing.run_with"
            | "std.testing.test"
            | "std.testing.test_with_id"
            | "std.tools.test.assert_eq"
            | "std.tools.test.assert_eq_case"
            | "std.tools.test.check"
            | "std.tools.test.fail"
            | "std.tools.test.assert_round_trip_case"
            | "std.tools.test.assert_snapshot"
            | "std.tools.test.table_test"
            | "std.tools.test.fuzz_bytes"
            | "std.tools.test.at.offset"
            | "std.tools.test.case"
            | "std.tools.test.error_expectation"
            | "std.tools.test.expectation.ast"
            | "std.tools.test.expectation.ast_rest"
            | "std.tools.test.expectation.ast_span"
            | "std.tools.test.expectation.recovered"
            | "std.tools.test.expectation.metrics"
            | "std.tools.test.expectation.golden"
            | "std.tools.test.expectation.error"
            | "std.tools.test.golden_case"
            | "std.tools.test.matcher.any"
            | "std.tools.test.matcher.exact"
            | "std.tools.test.matcher.list"
            | "std.tools.test.matcher.pattern"
            | "std.tools.test.matcher.record"
            | "std.tools.test.test_parser"
            | "std.random.next_u64"
            | "std.random.int"
            | "std.random.float"
            | reml_contracts::stdlib::v3::RANDOM_WEIGHTED_INDEX
            | "std.random.seeded"
            | "std.random.split"
            | "std.random.shuffle"
    ) || lsp_severity_constructor(name).is_some()
}

impl Machine<'_> {
    pub(super) fn record_test_event(
        &mut self,
        case: &str,
        passed: bool,
        actual: Option<String>,
        expected: Option<String>,
    ) {
        self.record_test_event_with_details(case, passed, actual, expected, serde_json::json!({}));
    }

    pub(super) fn record_test_event_with_details(
        &mut self,
        case: &str,
        passed: bool,
        actual: Option<String>,
        expected: Option<String>,
        details: JsonValue,
    ) {
        let mut event = serde_json::json!({
            "schema_version": 1,
            "case": case,
            "status": if passed { "passed" } else { "failed" },
            "engine": "mir",
            "diagnostic_code": if passed { JsonValue::Null } else { JsonValue::String("test.failed".into()) },
            "actual": actual,
            "expected": expected,
        });
        write_compat_test_event(&event);
        event["details"] = details;
        self.advanced_test_events.push(event);
    }
}

pub(super) fn write_compat_test_event(event: &JsonValue) {
    let Ok(path) = std::env::var("REML_TEST_EVENTS_PATH") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    let _ = writeln!(file, "{event}");
}

pub(super) fn mir_usize_field(value: Option<&MirValue>) -> Option<usize> {
    match value? {
        MirValue::UInt(value) => usize::try_from(*value).ok(),
        MirValue::Int(value) => usize::try_from(*value).ok(),
        _ => None,
    }
}

pub(super) fn mir_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn mir_none() -> MirValue {
    MirValue::Constructor {
        name: "None".into(),
        args: Vec::new(),
    }
}

pub(super) fn mir_some(value: MirValue) -> MirValue {
    MirValue::Constructor {
        name: "Some".into(),
        args: vec![value],
    }
}

pub(super) fn mir_input_position(byte: i128, line: i128, column: i128) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("byte".into(), MirValue::Int(byte)),
        ("line".into(), MirValue::Int(line)),
        ("column".into(), MirValue::Int(column)),
    ]))
}

/// Owned projection of all 23 fields for `Str: IntoDiagnostic<Str>`.
pub(super) fn mir_diagnostic_from_string(message: String) -> MirValue {
    let origin = mir_input_position(0, 1, 1);
    MirValue::Record(BTreeMap::from([
        ("schema_version".into(), MirValue::String("4.0.0".into())),
        ("id".into(), mir_none()),
        ("message".into(), MirValue::String(message)),
        (
            "severity".into(),
            MirValue::Constructor {
                name: "Severity::Error".into(),
                args: Vec::new(),
            },
        ),
        ("severity_hint".into(), mir_none()),
        ("domain".into(), mir_none()),
        ("source_dsl".into(), mir_none()),
        (
            "code".into(),
            mir_some(MirValue::String("errors.message".into())),
        ),
        ("codes".into(), MirValue::Array(Vec::new())),
        (
            "primary".into(),
            MirValue::Record(BTreeMap::from([
                ("start".into(), origin.clone()),
                ("end".into(), origin),
            ])),
        ),
        ("location".into(), mir_none()),
        ("span_trace".into(), MirValue::Array(Vec::new())),
        ("secondary".into(), MirValue::Array(Vec::new())),
        ("notes".into(), MirValue::Array(Vec::new())),
        ("hints".into(), MirValue::Array(Vec::new())),
        ("structured_hints".into(), MirValue::Array(Vec::new())),
        ("fixits".into(), MirValue::Array(Vec::new())),
        ("expected".into(), mir_none()),
        (
            "recoverability".into(),
            MirValue::Constructor {
                name: "Recoverability::Fatal".into(),
                args: Vec::new(),
            },
        ),
        ("extensions".into(), MirValue::Map(Vec::new())),
        ("audit_metadata".into(), MirValue::Map(Vec::new())),
        ("audit".into(), empty_audit_envelope()),
        (
            "timestamp".into(),
            MirValue::Constructor {
                name: "@Timestamp.UnixEpoch".into(),
                args: Vec::new(),
            },
        ),
    ]))
}

pub(super) fn mir_diagnostic_from_collect_error(
    error: &BTreeMap<String, MirValue>,
) -> Option<MirValue> {
    let MirValue::String(message) = error.get("message")? else {
        return None;
    };
    let audit = error.get("audit")?;
    let MirValue::Record(envelope) = audit else {
        return None;
    };
    let metadata = envelope.get("metadata")?;
    let MirValue::Record(mut fields) = mir_diagnostic_from_string(message.clone()) else {
        unreachable!("Diagnostic は公開レコード")
    };
    let code = MirValue::String("collections.collect".into());
    fields.insert("code".into(), mir_some(code.clone()));
    fields.insert("codes".into(), MirValue::Array(vec![code]));
    fields.insert(
        "domain".into(),
        mir_some(adt("DiagnosticDomain::Runtime", vec![])),
    );
    fields.insert("audit_metadata".into(), metadata.clone());
    fields.insert("audit".into(), audit.clone());
    Some(MirValue::Record(fields))
}

pub(super) fn mir_diagnostic_from_statistics_error(
    error: &BTreeMap<String, MirValue>,
) -> Option<MirValue> {
    let MirValue::String(message) = error.get("message")? else {
        return None;
    };
    let MirValue::Constructor { name, args } = error.get("kind")? else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let kind = match name.rsplit("::").next()? {
        "InsufficientData" => "insufficient_data",
        "InvalidParameter" => "invalid_parameter",
        "NumericalInstability" => "numerical_instability",
        "NonFiniteInput" => "non_finite_input",
        "LengthMismatch" => "length_mismatch",
        "ZeroVariance" => "zero_variance",
        _ => return None,
    };
    let MirValue::Record(mut fields) = mir_diagnostic_from_string(message.clone()) else {
        unreachable!("Diagnostic は公開レコード");
    };
    let code = MirValue::String(format!("math.statistics.{kind}"));
    let kind = adt("@Json.String", vec![MirValue::String(kind.into())]);
    let entry = (MirValue::String("kind".into()), kind.clone());
    fields.insert("code".into(), mir_some(code.clone()));
    fields.insert("codes".into(), MirValue::Array(vec![code]));
    fields.insert(
        "domain".into(),
        mir_some(adt("DiagnosticDomain::Runtime", vec![])),
    );
    fields.insert(
        "extensions".into(),
        MirValue::Map(vec![
            (
                MirValue::String("message".into()),
                adt("@Json.String", vec![MirValue::String(message.clone())]),
            ),
            (
                MirValue::String("numeric.statistics".into()),
                adt("@Json.Object", vec![MirValue::Map(vec![entry])]),
            ),
        ]),
    );
    fields.insert(
        "audit_metadata".into(),
        MirValue::Map(vec![(
            MirValue::String("numeric.statistics.kind".into()),
            kind,
        )]),
    );
    Some(MirValue::Record(fields))
}

pub(super) fn mir_assert_eq_result(actual: &MirValue, expected: &MirValue) -> MirValue {
    if actual == expected {
        MirValue::Constructor {
            name: "Ok".into(),
            args: vec![MirValue::Unit],
        }
    } else {
        mir_equality_test_failure(actual.display(), expected.display())
    }
}

pub(super) fn mir_equality_test_failure(actual: String, expected: String) -> MirValue {
    let message = format!("assert_eq failed: actual={actual} expected={expected}");
    let extensions = [("actual", actual), ("expected", expected)]
        .into_iter()
        .map(|(name, value)| {
            (
                MirValue::String(name.into()),
                adt("@Json.String", vec![MirValue::String(value)]),
            )
        })
        .collect();
    mir_test_failure_with_extensions(message, extensions)
}

pub(super) fn mir_test_failure(message: impl Into<String>) -> MirValue {
    mir_test_failure_with_extensions(message.into(), Vec::new())
}

fn mir_test_failure_with_extensions(
    message: String,
    extensions: Vec<(MirValue, MirValue)>,
) -> MirValue {
    let MirValue::Record(mut diagnostic) = mir_diagnostic_from_string(message) else {
        unreachable!("Diagnostic は公開レコード")
    };
    let code = MirValue::String("test.failed".into());
    diagnostic.insert("code".into(), mir_some(code.clone()));
    diagnostic.insert("codes".into(), MirValue::Array(vec![code]));
    diagnostic.insert("extensions".into(), MirValue::Map(extensions));
    MirValue::Constructor {
        name: "Err".into(),
        args: vec![MirValue::Record(diagnostic)],
    }
}

pub(super) fn mir_constructor_leaf(name: &str) -> &str {
    name.rsplit(['.', ':'])
        .find(|part| !part.is_empty())
        .unwrap_or(name)
}

pub(super) fn mir_diagnostic_builder(id: u64, message: String) -> MirValue {
    mir_diagnostic_builder_from_state(
        id,
        BTreeMap::from([
            ("builder_id".into(), MirValue::UInt(id.into())),
            ("message".into(), MirValue::String(message)),
            (
                "code".into(),
                MirValue::String("diagnostics.unspecified".into()),
            ),
            ("domain".into(), MirValue::String("runtime".into())),
            ("severity".into(), MirValue::String("error".into())),
            ("hints".into(), MirValue::Array(Vec::new())),
            ("audit".into(), mir_none()),
        ]),
    )
}

pub(super) fn mir_diagnostic_builder_from_state(
    id: u64,
    state: BTreeMap<String, MirValue>,
) -> MirValue {
    MirValue::Constructor {
        name: "@DiagnosticBuilder".into(),
        args: vec![MirValue::UInt(id.into()), MirValue::Record(state)],
    }
}

pub(super) fn mir_diagnostic_builder_parts(
    builder: MirValue,
) -> Option<(u64, BTreeMap<String, MirValue>)> {
    let MirValue::Constructor { name, args } = builder else {
        return None;
    };
    let [MirValue::UInt(id), MirValue::Record(state)] = args.as_slice() else {
        return None;
    };
    if name != "@DiagnosticBuilder" {
        return None;
    }
    Some((u64::try_from(*id).ok()?, state.clone()))
}

pub(super) fn mir_lsp_range(
    start_line: i128,
    start_character: i128,
    end_line: i128,
    end_character: i128,
) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (
            "start".into(),
            MirValue::Record(BTreeMap::from([
                ("line".into(), MirValue::Int(start_line)),
                ("character".into(), MirValue::Int(start_character)),
            ])),
        ),
        (
            "end".into(),
            MirValue::Record(BTreeMap::from([
                ("line".into(), MirValue::Int(end_line)),
                ("character".into(), MirValue::Int(end_character)),
            ])),
        ),
    ]))
}

pub(super) fn mir_record_to_json(record: &BTreeMap<String, MirValue>) -> JsonValue {
    JsonValue::Object(
        record
            .iter()
            .map(|(key, value)| (key.clone(), mir_value_to_json(value)))
            .collect(),
    )
}

pub(super) fn mir_value_to_json(value: &MirValue) -> JsonValue {
    match value {
        MirValue::Unit => JsonValue::Null,
        MirValue::Bool(value) => JsonValue::Bool(*value),
        MirValue::Int(value) => i64::try_from(*value)
            .map(serde_json::Number::from)
            .map(JsonValue::Number)
            .unwrap_or_else(|_| JsonValue::String(value.to_string())),
        MirValue::UInt(value) => u64::try_from(*value)
            .map(serde_json::Number::from)
            .map(JsonValue::Number)
            .unwrap_or_else(|_| JsonValue::String(value.to_string())),
        MirValue::Float(value) => serde_json::Number::from_f64(*value)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        MirValue::Char(value) => JsonValue::String(value.to_string()),
        MirValue::String(value) => JsonValue::String(value.clone()),
        MirValue::SharedString(value) => JsonValue::String(value.as_str().to_owned()),
        MirValue::Tuple(values) | MirValue::Array(values) | MirValue::Set(values) => {
            JsonValue::Array(values.iter().map(mir_value_to_json).collect())
        }
        MirValue::Vector(values) => {
            JsonValue::Array(values.borrow().iter().map(mir_value_to_json).collect())
        }
        MirValue::Record(values) => mir_record_to_json(values),
        MirValue::Map(entries) => JsonValue::Array(
            entries
                .iter()
                .map(|(key, value)| {
                    JsonValue::Array(vec![mir_value_to_json(key), mir_value_to_json(value)])
                })
                .collect(),
        ),
        MirValue::Table(entries) => entries
            .read(|entries| {
                JsonValue::Array(
                    entries
                        .iter()
                        .map(|(key, value)| {
                            JsonValue::Array(vec![mir_value_to_json(key), mir_value_to_json(value)])
                        })
                        .collect(),
                )
            })
            .unwrap_or(JsonValue::Null),
        MirValue::Constructor { name, args } if name.ends_with("None") && args.is_empty() => {
            JsonValue::Null
        }
        MirValue::Constructor { name, args } if name.ends_with("Some") && args.len() == 1 => {
            mir_value_to_json(&args[0])
        }
        MirValue::Constructor { name, args } => serde_json::json!({
            "constructor": name,
            "args": args.iter().map(mir_value_to_json).collect::<Vec<_>>()
        }),
        MirValue::ByteBuffer(_)
        | MirValue::Utf8Decoder(_)
        | MirValue::AudioHandle(_)
        | MirValue::IoHandle(_)
        | MirValue::DirectoryRoot(_)
        | MirValue::Ref(_)
        | MirValue::ArrayPlace(_)
        | MirValue::SumPlace(_)
        | MirValue::Rng(_)
        | MirValue::Slot(_)
        | MirValue::Buffer(_)
        | MirValue::Queue(_)
        | MirValue::ReadView(_)
        | MirValue::SyncResource(_)
        | MirValue::SyncGuard(_)
        | MirValue::ParseContinuation(_)
        | MirValue::TaskCancellation(_)
        | MirValue::ChannelEndpoint(_)
        | MirValue::MovedSyncOwner
        | MirValue::UniqueBox(_)
        | MirValue::Iter(_)
        | MirValue::Generator(_)
        | MirValue::Parser(_)
        | MirValue::ParserMethod { .. }
        | MirValue::Lexer(_)
        | MirValue::LexerOutput(_)
        | MirValue::Cst(_)
        | MirValue::ActorReply(_)
        | MirValue::ChannelMetricsHandle(_)
        | MirValue::Closure(_) => JsonValue::String(value.display()),
    }
}

pub(super) fn mir_fuzz_config_valid(seed: &[u8], max_cases: usize, max_bytes: usize) -> bool {
    !seed.is_empty() && (1..=10_000).contains(&max_cases) && (1..=1_048_576).contains(&max_bytes)
}

type MirSnapshotFailure = (String, Option<String>, JsonValue);

pub(super) fn mir_assert_snapshot(
    name: &str,
    actual: &str,
    environment: Option<&std::collections::BTreeMap<String, String>>,
) -> Result<JsonValue, MirSnapshotFailure> {
    use reml_runtime_core::snapshot_review::{Observation, Scope, CAPTURE_NAME, MIR_CAPTURE};

    let setting = |key| {
        environment
            .and_then(|values| values.get(key))
            .map(String::as_str)
    };
    let scope = Scope::Tools;
    let mut details = serde_json::json!({
        "operation": "std.tools.test.assert_snapshot", "mode": "verify", "name": name,
    });
    let root = match setting("REML_SNAPSHOT_ROOT") {
        Some(path) => scope.root(Some(std::path::Path::new(path))),
        None => scope.root_from_environment(),
    }
    .map_err(|error| (error.to_string(), None, details.clone()))?;
    let filename = scope
        .filename(name)
        .map_err(|error| (error.code.into(), None, details.clone()))?;
    details["artifact_path"] = serde_json::json!(root.join(filename));
    let observation = Observation::read(scope, root, name, actual)
        .map_err(|error| (error.to_string(), None, details.clone()))?;
    if let Some(path) = setting(MIR_CAPTURE).filter(|_| setting(CAPTURE_NAME) == Some(name)) {
        observation
            .capture(std::path::Path::new(path))
            .map_err(|error| (error.to_string(), None, details.clone()))?;
    }
    let matches = observation.matches();
    let expected = observation
        .before
        .map(|value| mir_normalize_snapshot(&value));
    if let Some(value) = &expected {
        details["artifact_sha256"] = serde_json::json!(format!("{:x}", Sha256::digest(value)));
    }
    if matches {
        Ok(details)
    } else {
        let code = if expected.is_some() {
            "snapshot.mismatch"
        } else {
            "snapshot.missing"
        };
        Err((code.into(), expected, details))
    }
}

pub(super) fn mir_normalize_snapshot(value: &str) -> String {
    let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
    format!("{}\n", normalized.trim_end_matches('\n'))
}

pub(super) fn parse_identifier(source: &str) -> Option<(String, usize)> {
    let mut chars = source.char_indices();
    let (_, first) = chars.next()?;
    if first != '_' && !first.is_alphabetic() {
        return None;
    }
    let end = chars
        .take_while(|(_, ch)| *ch == '_' || ch.is_alphanumeric())
        .map(|(offset, ch)| offset + ch.len_utf8())
        .last()
        .unwrap_or(first.len_utf8());
    Some((source[..end].to_owned(), end))
}

pub(super) fn canonical_std_operation_name(_name: &str, id: StdApiId) -> Option<String> {
    // Use the `StdApiId` fixed by the type checker as the authority regardless of import alias spelling.
    canonical_value_path(id)
}

pub(super) fn test_value_constructor(
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let [value] = args.as_slice() else {
        return Err(MirDiagnostic::new(
            "execution.mir.type_contract_missing",
            format!("std.tools.test {name} constructor requires one argument"),
        ));
    };
    Ok(MirValue::Constructor {
        name: name.into(),
        args: vec![value.clone()],
    })
}

pub(super) fn mir_source_projection(value: &MirValue) -> String {
    match value {
        MirValue::String(value) => format!("{value:?}"),
        MirValue::Char(value) => format!("{value:?}"),
        MirValue::Tuple(values) => format!(
            "({})",
            values
                .iter()
                .map(mir_source_projection)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        MirValue::Record(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(name, value)| format!("{name}: {}", mir_source_projection(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        MirValue::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(mir_source_projection)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        MirValue::Constructor { name, args } if args.is_empty() => name.clone(),
        MirValue::Constructor { name, args } => format!(
            "{name}({})",
            args.iter()
                .map(mir_source_projection)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        other => other.display(),
    }
}

pub(super) fn mir_test_pattern_matches(actual: &str, pattern: &str) -> bool {
    if pattern == "..." {
        return true;
    }
    if !pattern.contains("...") {
        return actual == pattern;
    }
    let mut remainder = actual;
    for (index, part) in pattern.split("...").enumerate() {
        if part.is_empty() {
            continue;
        }
        if index == 0 && !pattern.starts_with("...") {
            let Some(next) = remainder.strip_prefix(part) else {
                return false;
            };
            remainder = next;
            continue;
        }
        let Some(offset) = remainder.find(part) else {
            return false;
        };
        remainder = &remainder[offset + part.len()..];
    }
    pattern.ends_with("...") || remainder.is_empty()
}

pub(super) fn mir_test_matcher_matches(actual: &MirValue, matcher: &MirValue) -> bool {
    let MirValue::Constructor { name, args } = matcher else {
        return false;
    };
    match (constructor_leaf(name), args.as_slice()) {
        ("Any", []) => true,
        ("Exact", [expected]) => actual == expected,
        ("Pattern", [MirValue::String(pattern)]) => {
            mir_test_pattern_matches(&mir_source_projection(actual), pattern)
        }
        ("List", [MirValue::Array(matchers)]) => match actual {
            MirValue::Array(values) if values.len() == matchers.len() => values
                .iter()
                .zip(matchers)
                .all(|(value, matcher)| mir_test_matcher_matches(value, matcher)),
            _ => false,
        },
        ("Record", [MirValue::Array(fields)]) => {
            let MirValue::Record(actual_fields) = actual else {
                return false;
            };
            fields.iter().all(|field| {
                let MirValue::Tuple(pair) = field else {
                    return false;
                };
                let [MirValue::String(name), matcher] = pair.as_slice() else {
                    return false;
                };
                actual_fields
                    .get(name)
                    .is_some_and(|value| mir_test_matcher_matches(value, matcher))
            })
        }
        _ => false,
    }
}

pub(super) fn mir_test_expectation_matches(
    parsed: &ParserReplyValue,
    expectation: &MirValue,
    source: &str,
) -> bool {
    let MirValue::Constructor { name, args } = expectation else {
        return false;
    };
    match (constructor_leaf(name), args.as_slice()) {
        ("Ast", [matcher]) => parsed
            .value
            .as_ref()
            .map(|value| mir_test_matcher_matches(value, matcher))
            .unwrap_or(false),
        ("AstRest", [matcher, MirValue::String(rest)]) => parsed
            .value
            .as_ref()
            .map(|value| {
                mir_test_matcher_matches(value, matcher)
                    && source
                        .get(parsed.offset..)
                        .is_some_and(|actual| actual == rest)
            })
            .unwrap_or(false),
        ("AstSpan", [matcher, MirValue::Int(start), MirValue::Int(end)]) => parsed
            .value
            .as_ref()
            .map(|value| {
                mir_test_matcher_matches(value, matcher)
                    && *start == 0
                    && usize::try_from(*end).ok() == Some(parsed.offset)
            })
            .unwrap_or(false),
        ("Recovered", [matcher, MirValue::Bool(recovered)]) => parsed
            .value
            .as_ref()
            .map(|value| mir_test_matcher_matches(value, matcher) && !*recovered)
            .unwrap_or(false),
        ("Metrics", [matcher, MirValue::Int(min_recoveries)]) => parsed
            .value
            .as_ref()
            .map(|value| mir_test_matcher_matches(value, matcher) && *min_recoveries <= 0)
            .unwrap_or(false),
        ("Error", [MirValue::Record(fields)]) if parsed.value.is_none() => {
            let expected_code = fields.get("code").and_then(|value| match value {
                MirValue::String(value) => Some(value.as_str()),
                _ => None,
            });
            let raw_code = parsed
                .structured_diagnostics
                .first()
                .map(|diagnostic| diagnostic.code.as_ref())
                .unwrap_or("parser.syntax.error");
            let actual_code = if raw_code == "parse.expected" {
                "parser.syntax.error"
            } else {
                raw_code
            };
            let at_matches = match fields.get("at") {
                None => true,
                Some(MirValue::Constructor { name, args })
                    if constructor_leaf(name) == "None" && args.is_empty() =>
                {
                    true
                }
                Some(MirValue::Constructor { name, args }) if constructor_leaf(name) == "Some" => {
                    matches!(
                        args.as_slice(),
                        [MirValue::Constructor { name, args }]
                            if constructor_leaf(name) == "Offset"
                                && matches!(args.as_slice(), [MirValue::Int(offset)] if usize::try_from(*offset).ok() == Some(parsed.offset))
                    )
                }
                _ => false,
            };
            let actual_message = parsed
                .structured_diagnostics
                .first()
                .and_then(|diagnostic| diagnostic.message.as_deref())
                .unwrap_or("");
            let message_matches = match fields.get("message") {
                None => true,
                Some(MirValue::Constructor { name, args })
                    if constructor_leaf(name) == "None" && args.is_empty() =>
                {
                    true
                }
                Some(MirValue::Constructor { name, args }) if constructor_leaf(name) == "Some" => {
                    matches!(args.as_slice(), [MirValue::String(expected)] if actual_message.contains(expected))
                }
                _ => false,
            };
            expected_code == Some(actual_code) && at_matches && message_matches
        }
        _ => false,
    }
}

pub(super) fn match_pattern(
    pattern: &MirPattern,
    value: &MirValue,
    evaluate_active: &mut impl FnMut(
        &MirActivePatternCall,
        &MirValue,
    ) -> Result<Option<MirValue>, MirDiagnostic>,
) -> Result<Option<BTreeMap<String, MirValue>>, MirDiagnostic> {
    if let MirValue::SumPlace(place) = value {
        return place.read(|value| match_sum_place(pattern, place, value, evaluate_active))?;
    }
    match &pattern.kind {
        MirPatternKind::Active(active) => {
            let Some(payload) = evaluate_active(active, value)? else {
                return Ok(None);
            };
            let mut bindings = if let Some(argument) = &active.argument {
                let Some(bindings) = match_pattern(argument, &payload, evaluate_active)? else {
                    return Ok(None);
                };
                bindings
            } else {
                BTreeMap::new()
            };
            if let Some(name) = &active.input_binding {
                bindings.insert(name.clone(), value.clone());
            }
            Ok(Some(bindings))
        }
        MirPatternKind::Tagged(MirTaggedPatternKind::Literal {
            value: MirScalarLiteral::Float { raw },
        }) if pattern.ty.as_deref() == Some("Float32") => Ok(match value {
            MirValue::Float(value) => raw
                .replace('_', "")
                .parse::<f32>()
                .ok()
                .filter(|expected| *expected == *value as f32)
                .map(|_| BTreeMap::new()),
            _ => None,
        }),
        MirPatternKind::Tagged(kind) => {
            match_tagged_pattern(kind, pattern.ty.as_deref(), value, evaluate_active)
        }
    }
}

fn match_sum_place(
    pattern: &MirPattern,
    place: &MirSumPlace,
    value: &MirValue,
    evaluate_active: &mut impl FnMut(&MirActivePatternCall, &MirValue) -> Result<Option<MirValue>, MirDiagnostic>,
) -> Result<Option<BTreeMap<String, MirValue>>, MirDiagnostic> {
    let MirPatternKind::Tagged(MirTaggedPatternKind::Constructor { name, args }) = &pattern.kind else {
        return match_pattern(pattern, value, evaluate_active);
    };
    let MirValue::Constructor { name: actual, args: values } = value else { return Ok(None) };
    if constructor_leaf(actual) != constructor_leaf(name) {
        return Ok(None);
    }
    let ([record], [MirValue::Record(values)]) = (args.as_slice(), values.as_slice()) else {
        return match_pattern(pattern, value, evaluate_active);
    };
    let MirPatternKind::Tagged(MirTaggedPatternKind::Record { fields, .. }) = &record.kind else {
        return match_pattern(pattern, value, evaluate_active);
    };
    let mut bindings = BTreeMap::new();
    for field in fields {
        let Some(item) = values.get(&field.key) else { return Ok(None) };
        if let Some(child) = &field.value {
            if child.ty.as_deref().is_some_and(|ty| ty.starts_with("&write ")) {
                if let MirPatternKind::Tagged(MirTaggedPatternKind::Var { name }) = &child.kind {
                    bindings.insert(name.clone(), MirValue::SumPlace(place.field(&field.key)));
                    continue;
                }
            }
            let Some(matched) = match_pattern(child, item, evaluate_active)? else { return Ok(None) };
            bindings.extend(matched);
        } else {
            bindings.insert(field.key.clone(), item.clone());
        }
    }
    Ok(Some(bindings))
}

fn match_tagged_pattern(
    kind: &MirTaggedPatternKind,
    pattern_ty: Option<&str>,
    value: &MirValue,
    evaluate_active: &mut impl FnMut(
        &MirActivePatternCall,
        &MirValue,
    ) -> Result<Option<MirValue>, MirDiagnostic>,
) -> Result<Option<BTreeMap<String, MirValue>>, MirDiagnostic> {
    let mut bindings = BTreeMap::new();
    let matched = match kind {
        MirTaggedPatternKind::Wildcard => true,
        MirTaggedPatternKind::Var { name } => {
            bindings.insert(name.clone(), value.clone());
            true
        }
        MirTaggedPatternKind::Literal { value: literal } => match (literal, value) {
            (
                MirScalarLiteral::Int {
                    value: expected, ..
                },
                MirValue::UInt(actual),
            ) => u128::try_from(*expected) == Ok(*actual),
            _ => scalar_pattern_value(literal).is_some_and(|literal| literal == *value),
        },
        MirTaggedPatternKind::Tuple { elements } => {
            if let MirValue::Tuple(values) = value {
                merge_pattern_sequence(elements, values, evaluate_active, &mut bindings)?
            } else {
                false
            }
        }
        MirTaggedPatternKind::Record { fields, .. } => {
            if let MirValue::Record(values) = value {
                let mut matched = true;
                for field in fields {
                    let Some(item) = values.get(&field.key) else {
                        matched = false;
                        break;
                    };
                    if let Some(pattern) = &field.value {
                        if let Some(child) = match_pattern(pattern, item, evaluate_active)? {
                            bindings.extend(child);
                        } else {
                            matched = false;
                            break;
                        }
                    } else {
                        bindings.insert(field.key.clone(), item.clone());
                    }
                }
                matched
            } else {
                false
            }
        }
        MirTaggedPatternKind::Constructor { name, args } => {
            if let MirValue::Constructor {
                name: actual,
                args: values,
            } = value
            {
                constructor_leaf(actual) == constructor_leaf(name)
                    && merge_pattern_sequence(args, values, evaluate_active, &mut bindings)?
            } else {
                false
            }
        }
        MirTaggedPatternKind::Binding { name, pattern, .. } => {
            if let Some(child) = match_pattern(pattern, value, evaluate_active)? {
                bindings.extend(child);
                bindings.insert(name.clone(), value.clone());
                true
            } else {
                false
            }
        }
        MirTaggedPatternKind::Or { variants } => {
            for variant in variants {
                if let Some(child) = match_pattern(variant, value, evaluate_active)? {
                    bindings = child;
                    return Ok(Some(bindings));
                }
            }
            false
        }
        MirTaggedPatternKind::Slice(slice) => {
            if let MirValue::Array(values) = value {
                let required = slice.head.len() + slice.tail.len();
                if values.len() < required || (slice.rest.is_none() && values.len() != required) {
                    false
                } else {
                    let mut matched = merge_pattern_sequence(
                        &slice.head,
                        &values[..slice.head.len()],
                        evaluate_active,
                        &mut bindings,
                    )?;
                    if matched {
                        matched = merge_pattern_sequence(
                            &slice.tail,
                            &values[values.len() - slice.tail.len()..],
                            evaluate_active,
                            &mut bindings,
                        )?;
                    }
                    if matched {
                        if let Some(rest) = &slice.rest {
                            if let Some(name) = &rest.binding {
                                bindings.insert(
                                    name.clone(),
                                    MirValue::Array(
                                        values[slice.head.len()..values.len() - slice.tail.len()]
                                            .to_vec(),
                                    ),
                                );
                            }
                        }
                    }
                    matched
                }
            } else {
                false
            }
        }
        MirTaggedPatternKind::Range {
            start,
            end,
            inclusive,
        } => {
            let range_order = |pattern: &MirPattern| {
                let bound = pattern_literal(pattern).ok_or_else(|| {
                    MirDiagnostic::new(
                        "execution.mir.range_bound_unsupported",
                        "範囲パターンの境界にはリテラルが必要です",
                    )
                })?;
                Ok(compare_order(value, &bound))
            };
            let start_ok = match start {
                Some(pattern) => range_order(pattern)?.is_some_and(|order| order >= 0),
                None => true,
            };
            let end_ok = match end {
                Some(pattern) => range_order(pattern)?
                    .is_some_and(|order| order < 0 || (*inclusive && order == 0)),
                None => true,
            };
            start_ok && end_ok
        }
        MirTaggedPatternKind::Regex { pattern: regex } => {
            let snapshot;
            let bytes = match value {
                MirValue::String(value) => value.as_bytes(),
                MirValue::SharedString(value) => value.as_bytes(),
                _ if matches!(value, MirValue::ByteBuffer(_)) || pattern_ty == Some("Bytes") => {
                    let Ok(bytes) = mir_bytes_input(value) else {
                        return Ok(None);
                    };
                    snapshot = bytes;
                    snapshot.as_ref()
                }
                _ => return Ok(None),
            };
            regex::bytes::RegexBuilder::new(&format!(r"\A(?:{regex})\z"))
                .unicode(false)
                .build()
                .map_err(|error| {
                    MirDiagnostic::new("execution.mir.regex_pattern_invalid", error.to_string())
                })?
                .is_match(bytes)
        }
    };
    Ok(matched.then_some(bindings))
}

fn merge_pattern_sequence(
    patterns: &[MirPattern],
    values: &[MirValue],
    evaluate_active: &mut impl FnMut(
        &MirActivePatternCall,
        &MirValue,
    ) -> Result<Option<MirValue>, MirDiagnostic>,
    bindings: &mut BTreeMap<String, MirValue>,
) -> Result<bool, MirDiagnostic> {
    if patterns.len() != values.len() {
        return Ok(false);
    }
    for (pattern, value) in patterns.iter().zip(values) {
        if let Some(child) = match_pattern(pattern, value, evaluate_active)? {
            bindings.extend(child);
        } else {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn scalar_pattern_value(value: &MirScalarLiteral) -> Option<MirValue> {
    match value {
        MirScalarLiteral::Int { value, .. } => Some(MirValue::Int(*value)),
        MirScalarLiteral::Float { raw } => parse_float_literal_raw(raw).ok().map(MirValue::Float),
        MirScalarLiteral::Char { value } => {
            let mut chars = value.chars();
            let first = chars.next()?;
            chars.next().is_none().then_some(MirValue::Char(first))
        }
        MirScalarLiteral::String { string_kind: reml_mir::MirStringKind::C, .. } => None,
        MirScalarLiteral::String { value, .. } => Some(MirValue::String(value.clone())),
        MirScalarLiteral::Bool { value } => Some(MirValue::Bool(*value)),
        MirScalarLiteral::Unit => Some(MirValue::Unit),
    }
}
pub(super) fn pattern_literal(pattern: &MirPattern) -> Option<MirValue> {
    if let MirPatternKind::Tagged(MirTaggedPatternKind::Literal { value }) = &pattern.kind {
        scalar_pattern_value(value)
    } else {
        None
    }
}
pub(super) fn compare_order(left: &MirValue, right: &MirValue) -> Option<i8> {
    match (left, right) {
        (MirValue::Int(a), MirValue::Int(b)) => Some(a.cmp(b) as i8),
        (MirValue::UInt(a), MirValue::Int(b)) => {
            Some(u128::try_from(*b).map_or(1, |bound| a.cmp(&bound) as i8))
        }
        (MirValue::Char(a), MirValue::Char(b)) => Some(a.cmp(b) as i8),
        _ => None,
    }
}

pub fn std_api_id(path: &str) -> StdApiId {
    StdApiId::from_canonical_path(path)
}
pub fn runtime_call_id(path: &str) -> RuntimeCallId {
    RuntimeCallId::from_manifest_key(path)
}
