//! Locale-independent conversion between Float and decimal text.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatTextError {
    Invalid,
    OutOfRange,
    NonFinite,
}

impl FloatTextError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Invalid => "std.text.convert.invalid_float",
            Self::OutOfRange => "std.text.convert.float_out_of_range",
            Self::NonFinite => "std.text.convert.non_finite_float",
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::Invalid => "invalid Float syntax",
            Self::OutOfRange => "decimal value exceeds the Float range",
            Self::NonFinite => "expected a finite Float",
        }
    }
}

pub fn format_float(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Inf"
        } else {
            "+Inf"
        }
        .into();
    }
    let mut rendered = value.to_string();
    if !rendered.contains(['.', 'e', 'E']) {
        rendered.push_str(".0");
    }
    rendered
}

pub fn parse_float(source: &str) -> Result<f64, FloatTextError> {
    match source {
        "NaN" => return Ok(f64::NAN),
        "+Inf" => return Ok(f64::INFINITY),
        "-Inf" => return Ok(f64::NEG_INFINITY),
        _ => {}
    }
    let value = source.parse::<f64>().map_err(|_| FloatTextError::Invalid)?;
    if value.is_finite() {
        Ok(value)
    } else if source.bytes().any(|byte| byte.is_ascii_digit()) {
        // A recognized special token contains no digits. The decimal parser
        // yields infinity when a syntactically valid magnitude overflows.
        Err(FloatTextError::OutOfRange)
    } else {
        Err(FloatTextError::Invalid)
    }
}

pub fn parse_finite_float(source: &str) -> Result<f64, FloatTextError> {
    let value = parse_float(source)?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(FloatTextError::NonFinite)
    }
}
