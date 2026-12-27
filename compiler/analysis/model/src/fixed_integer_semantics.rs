//! Logical semantics of fixed-width integers for RCPS-D005.
//!
//! Models values, overflow, division by zero, and cast failures separately from mathematical integers.

use serde::{Deserialize, Serialize};

pub const FIXED_INTEGER_SEMANTICS_SCHEMA: &str = "reml.fixed-integer-semantics/1";
const CONVERSION_FIXED_WIDTH_START: i32 = 8;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FixedIntegerOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

impl FixedIntegerOperator {
    /// Operations accepted by `reml_fixed_int_checked`.
    pub fn runtime_code(self) -> i32 {
        match self {
            Self::Add => 0,
            Self::Subtract => 1,
            Self::Multiply => 2,
            Self::Divide => 3,
            Self::Remainder => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FixedIntegerType {
    pub signed: bool,
    pub bits: u16,
}

/// MIR 上の固定長整数配列。長さは最外の配列型に含まれる。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixedIntegerArrayType {
    pub element: FixedIntegerType,
    pub length: u64,
}

impl FixedIntegerArrayType {
    pub fn from_type_token(token: &str) -> Option<Self> {
        let (element, length) = token
            .trim()
            .strip_prefix('[')?
            .strip_suffix(']')?
            .split_once(';')?;
        Some(Self {
            element: FixedIntegerType::from_type_token(element)?,
            length: length.trim().parse().ok()?,
        })
    }

    pub fn borrow_from_type_token(token: &str) -> Option<(Self, bool)> {
        let target = token.trim().strip_prefix('&')?;
        let (target, mutable) = target
            .strip_prefix("write ")
            .map_or((target, false), |ty| (ty, true));
        Some((Self::from_type_token(target)?, mutable))
    }
}

/// 固定幅整数か `float` を要素とする、行数と列数が固定の配列。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixedScalarMatrixType {
    pub row: FixedScalarArrayType,
    pub rows: u64,
}

impl FixedScalarMatrixType {
    pub fn from_type_token(token: &str) -> Option<Self> {
        let (row, rows) = token
            .trim()
            .strip_prefix('[')?
            .strip_suffix(']')?
            .rsplit_once(';')?;
        Some(Self {
            row: FixedScalarArrayType::from_type_token(row)?,
            rows: rows.trim().parse().ok()?,
        })
    }

    pub fn borrow_from_type_token(token: &str) -> Option<(Self, bool)> {
        let target = token.trim().strip_prefix('&')?;
        let (target, mutable) = target
            .strip_prefix("write ")
            .map_or((target, false), |ty| (ty, true));
        Some((Self::from_type_token(target)?, mutable))
    }
}

/// Scalar layouts supported by the inline fixed-length array ABI.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixedArrayElement {
    Integer(FixedIntegerType),
    Float64,
}

impl FixedArrayElement {
    pub fn from_type_token(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "float" | "float64" | "f64" | "double" => Some(Self::Float64),
            _ => FixedIntegerType::from_type_token(token).map(Self::Integer),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixedScalarArrayType {
    pub element: FixedArrayElement,
    pub length: u64,
}

impl FixedScalarArrayType {
    pub fn from_type_token(token: &str) -> Option<Self> {
        let (element, length) = token
            .trim()
            .strip_prefix('[')?
            .strip_suffix(']')?
            .split_once(';')?;
        Some(Self {
            element: FixedArrayElement::from_type_token(element)?,
            length: length.trim().parse().ok()?,
        })
    }

    pub fn borrow_from_type_token(token: &str) -> Option<(Self, bool)> {
        let target = token.trim().strip_prefix('&')?;
        let (target, mutable) = target
            .strip_prefix("write ")
            .map_or((target, false), |ty| (ty, true));
        Some((Self::from_type_token(target)?, mutable))
    }
}

/// Integer element type and writability of a borrowed slice used by ordinary Reml calls.
pub fn integer_slice_borrow(token: &str) -> Option<(FixedIntegerType, bool)> {
    let target = token.trim().strip_prefix('&')?.trim_start();
    let (target, mutable) = target
        .strip_prefix("write ")
        .map_or((target, false), |ty| (ty, true));
    let element =
        FixedIntegerType::from_type_token(target.trim().strip_prefix('[')?.strip_suffix(']')?)?;
    Some((element, mutable))
}

/// Integer element type of a mutable slice.
pub fn mutable_integer_slice_element(token: &str) -> Option<FixedIntegerType> {
    let (element, writable) = integer_slice_borrow(token)?;
    writable.then_some(element)
}

/// Whether a fixed scalar array, scalar matrix or integer slice borrow permits writes.
pub fn array_borrow_write(token: &str) -> Option<bool> {
    FixedScalarArrayType::borrow_from_type_token(token)
        .map(|(_, write)| write)
        .or_else(|| FixedScalarMatrixType::borrow_from_type_token(token).map(|(_, write)| write))
        .or_else(|| integer_slice_borrow(token).map(|(_, write)| write))
}

/// 整数の商を正の無限大方向に丸める。
pub fn div_ceil(left: i64, right: i64) -> Result<i64, ArithmeticError> {
    if right == 0 {
        return Err(ArithmeticError::DivisionByZero);
    }
    let quotient = left.checked_div(right).ok_or(ArithmeticError::Overflow)?;
    let remainder = left % right;
    Ok(if remainder != 0 && (remainder > 0) == (right > 0) {
        quotient + 1
    } else {
        quotient
    })
}

/// `std.math.pow` の整数のべき乗。指数は `u32` の範囲に限る。
pub fn integer_pow(
    ty: FixedIntegerType,
    base: i128,
    exponent: i128,
) -> Result<i128, ArithmeticError> {
    if exponent > i128::from(u32::MAX) {
        return Err(ArithmeticError::Overflow);
    }
    evaluate_with_count(IntegerCountOperation::Power, ty, base, exponent)
}

/// 符号付きの刻みで、終端を含まない整数列を遅延生成する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SteppedRange {
    next: Option<i64>,
    end: i64,
    step: i64,
}

impl SteppedRange {
    pub fn new(start: i64, end: i64, step: i64) -> Option<Self> {
        (step != 0).then_some(Self {
            next: Some(start),
            end,
            step,
        })
    }
}

impl Iterator for SteppedRange {
    type Item = i64;

    fn next(&mut self) -> Option<Self::Item> {
        let value = self.next.take()?;
        if (self.step > 0 && value >= self.end) || (self.step < 0 && value <= self.end) {
            return None;
        }
        self.next = value.checked_add(self.step);
        Some(value)
    }
}

pub const INVALID_RANGE_STEP_MESSAGE: &str = "Iter.range の刻みは 0 にできません";

/// 積の全128ビットを使い、法を取ってから戻り値を64ビットに収める。
pub fn modular_mul(left: u64, right: u64, modulus: u64) -> Result<u64, ArithmeticError> {
    (u128::from(left) * u128::from(right))
        .checked_rem(u128::from(modulus))
        .map(|remainder| remainder as u64)
        .ok_or(ArithmeticError::DivisionByZero)
}

/// 剰余を保ちながら、指数を二進数の下位ビットから処理する。
pub fn modular_pow(base: u64, mut exponent: u64, modulus: u64) -> Result<u64, ArithmeticError> {
    let base = base
        .checked_rem(modulus)
        .ok_or(ArithmeticError::DivisionByZero)?;
    let mut factor = u128::from(base);
    let modulus = u128::from(modulus);
    let mut power = 1 % modulus;
    while exponent != 0 {
        if exponent & 1 != 0 {
            power = power * factor % modulus;
        }
        exponent >>= 1;
        if exponent != 0 {
            factor = factor * factor % modulus;
        }
    }
    Ok(power as u64)
}

impl FixedIntegerType {
    pub fn from_type_token(token: &str) -> Option<Self> {
        let token = token.trim().to_ascii_lowercase();
        let (signed, width) = if let Some(width) = token.strip_prefix("uint") {
            (false, width)
        } else if let Some(width) = token.strip_prefix("int") {
            (true, width)
        } else if let Some(width) = token.strip_prefix('u') {
            (false, width)
        } else {
            (true, token.strip_prefix('i')?)
        };
        let bits = match width {
            "8" => 8,
            "16" => 16,
            "32" => 32,
            "" if matches!(token.as_str(), "int" | "uint") => 64,
            "64" => 64,
            _ => return None,
        };
        Some(Self { signed, bits })
    }

    pub fn validate(self) -> bool {
        matches!(self.bits, 8 | 16 | 32 | 64)
    }

    /// Target selector for checked conversion ABI calls. Selectors 0–7 retain their existing roles.
    pub fn conversion_abi_tag(self) -> Option<i32> {
        let offset = match self.bits {
            8 => 0,
            16 => 2,
            32 => 4,
            64 => 6,
            _ => return None,
        };
        Some(CONVERSION_FIXED_WIDTH_START + offset + i32::from(!self.signed))
    }

    pub fn from_conversion_abi_tag(tag: i32) -> Option<Self> {
        let offset = tag.checked_sub(CONVERSION_FIXED_WIDTH_START)?;
        (0..8).contains(&offset).then(|| Self {
            signed: offset % 2 == 0,
            bits: 8_u16 << (offset / 2),
        })
    }

    pub fn label(self) -> String {
        format!("{}{}", if self.signed { "Int" } else { "UInt" }, self.bits)
    }

    pub fn bounds(self) -> Option<(i128, i128)> {
        if !self.validate() {
            return None;
        }
        if self.signed {
            let magnitude = 1_i128 << (self.bits - 1);
            Some((-magnitude, magnitude - 1))
        } else {
            Some((0, (1_i128 << self.bits) - 1))
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FixedIntegerValue {
    pub ty: FixedIntegerType,
    pub decimal: String,
}

impl FixedIntegerValue {
    pub fn parse(&self) -> Option<i128> {
        let value = self.decimal.parse::<i128>().ok()?;
        let (minimum, maximum) = self.ty.bounds()?;
        (value >= minimum && value <= maximum).then_some(value)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FixedIntegerOutcome {
    Value {
        ty: FixedIntegerType,
        decimal: String,
    },
    Overflow,
    DivisionByZero,
    InvalidCast,
    InvalidInput,
    TypeMismatch,
}

pub fn evaluate_binary(
    operator: FixedIntegerOperator,
    left: &FixedIntegerValue,
    right: &FixedIntegerValue,
) -> FixedIntegerOutcome {
    if left.ty != right.ty {
        return FixedIntegerOutcome::TypeMismatch;
    }
    let Some(left_value) = left.parse() else {
        return FixedIntegerOutcome::InvalidInput;
    };
    let Some(right_value) = right.parse() else {
        return FixedIntegerOutcome::InvalidInput;
    };
    match evaluate_in_range(operator, left.ty, left_value, right_value) {
        Ok(value) => FixedIntegerOutcome::Value {
            ty: left.ty,
            decimal: value.to_string(),
        },
        Err(ArithmeticError::DivisionByZero) => FixedIntegerOutcome::DivisionByZero,
        Err(ArithmeticError::Overflow) => FixedIntegerOutcome::Overflow,
        Err(ArithmeticError::NegativeExponent | ArithmeticError::InvalidShiftCount) => {
            unreachable!("binary arithmetic has no count operand")
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ArithmeticError {
    DivisionByZero = 0,
    Overflow = 1,
    NegativeExponent = 2,
    InvalidShiftCount = 3,
}

impl ArithmeticError {
    pub fn diagnostic_message(self) -> &'static str {
        match self {
            Self::DivisionByZero => "division by zero",
            Self::Overflow => "integer overflow",
            Self::NegativeExponent => "negative integer exponent",
            Self::InvalidShiftCount => "shift count out of range",
        }
    }

    pub fn constructor(self) -> &'static str {
        match self {
            Self::DivisionByZero => "ArithmeticError::DivisionByZero",
            Self::Overflow => "ArithmeticError::Overflow",
            Self::NegativeExponent => "ArithmeticError::NegativeExponent",
            Self::InvalidShiftCount => "ArithmeticError::InvalidShiftCount",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IntegerCountOperation {
    Power = 5,
    ShiftLeft = 6,
    ShiftRight = 7,
    LogicalShiftRight = 8,
}

pub fn evaluate_with_count(
    operation: IntegerCountOperation,
    ty: FixedIntegerType,
    value: i128,
    count: i128,
) -> Result<i128, ArithmeticError> {
    let (minimum, maximum) = ty.bounds().ok_or(ArithmeticError::Overflow)?;
    let bounds = minimum..=maximum;
    if !bounds.contains(&value) {
        return Err(ArithmeticError::Overflow);
    }
    if operation == IntegerCountOperation::Power {
        let mut exponent = u64::try_from(count).map_err(|_| ArithmeticError::NegativeExponent)?;
        let mut power = 1_i128;
        let mut factor = value;
        while exponent != 0 {
            if exponent & 1 != 0 {
                power = power.checked_mul(factor).ok_or(ArithmeticError::Overflow)?;
            }
            exponent >>= 1;
            if exponent != 0 {
                factor = factor
                    .checked_mul(factor)
                    .ok_or(ArithmeticError::Overflow)?;
            }
        }
        return bounds
            .contains(&power)
            .then_some(power)
            .ok_or(ArithmeticError::Overflow);
    }

    if !(0..i128::from(ty.bits)).contains(&count) {
        return Err(ArithmeticError::InvalidShiftCount);
    }
    let modulus = 1_i128 << ty.bits;
    let mask = modulus - 1;
    let bits = match operation {
        IntegerCountOperation::ShiftLeft => ((value & mask) << count) & mask,
        IntegerCountOperation::ShiftRight => return Ok(value >> count),
        IntegerCountOperation::LogicalShiftRight => (value & mask) >> count,
        IntegerCountOperation::Power => unreachable!(),
    };
    Ok(if ty.signed && bits > maximum {
        bits - modulus
    } else {
        bits
    })
}

/// Retains the full integer exponent, including its parity beyond float precision.
pub fn floating_integer_power<T>(base: T, exponent: i64) -> T
where
    T: Copy + From<u8> + std::ops::Div<Output = T> + std::ops::Mul<Output = T>,
{
    let one = T::from(1);
    let mut factor = if exponent < 0 { one / base } else { base };
    let mut result = one;
    let mut remaining = exponent.unsigned_abs();
    while remaining != 0 {
        if remaining & 1 != 0 {
            result = result * factor;
        }
        remaining >>= 1;
        if remaining != 0 {
            factor = factor * factor;
        }
    }
    result
}

/// Evaluates operands already represented as mathematical integers.
pub fn evaluate_in_range(
    operator: FixedIntegerOperator,
    ty: FixedIntegerType,
    left: i128,
    right: i128,
) -> Result<i128, ArithmeticError> {
    let (minimum, maximum) = ty.bounds().ok_or(ArithmeticError::Overflow)?;
    let bounds = minimum..=maximum;
    if !bounds.contains(&left) || !bounds.contains(&right) {
        return Err(ArithmeticError::Overflow);
    }
    if matches!(
        operator,
        FixedIntegerOperator::Divide | FixedIntegerOperator::Remainder
    ) && right == 0
    {
        return Err(ArithmeticError::DivisionByZero);
    }
    let value = match operator {
        FixedIntegerOperator::Add => left.checked_add(right),
        FixedIntegerOperator::Subtract => left.checked_sub(right),
        FixedIntegerOperator::Multiply => left.checked_mul(right),
        FixedIntegerOperator::Divide => left.checked_div(right),
        FixedIntegerOperator::Remainder => left.checked_rem(right),
    };
    value
        .filter(|value| bounds.contains(value))
        .ok_or(ArithmeticError::Overflow)
}

pub fn evaluate_cast(value: &FixedIntegerValue, target: FixedIntegerType) -> FixedIntegerOutcome {
    let Some(value) = value.parse() else {
        return FixedIntegerOutcome::InvalidInput;
    };
    let Some((minimum, maximum)) = target.bounds() else {
        return FixedIntegerOutcome::InvalidInput;
    };
    if value < minimum || value > maximum {
        return FixedIntegerOutcome::InvalidCast;
    }
    FixedIntegerOutcome::Value {
        ty: target,
        decimal: value.to_string(),
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FixedIntegerSemanticsFixture {
    pub schema: String,
    pub cases: Vec<FixedIntegerSemanticsCase>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FixedIntegerSemanticsCase {
    pub id: String,
    pub operation: String,
    pub left: FixedIntegerValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<FixedIntegerValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<FixedIntegerType>,
    pub expected: FixedIntegerOutcome,
}

impl FixedIntegerSemanticsFixture {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let fixture: Self = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        fixture.validate()?;
        Ok(fixture)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != FIXED_INTEGER_SEMANTICS_SCHEMA {
            return Err(format!(
                "unsupported integer semantics schema: {}",
                self.schema
            ));
        }
        let mut ids = std::collections::BTreeSet::new();
        for case in &self.cases {
            if case.id.is_empty() || !ids.insert(&case.id) || case.left.parse().is_none() {
                return Err(format!("invalid integer semantics case: {}", case.id));
            }
            let actual = match case.operation.as_str() {
                "cast" => {
                    if case.right.is_some() {
                        return Err(format!("cast case has a right operand: {}", case.id));
                    }
                    evaluate_cast(
                        &case.left,
                        case.target
                            .ok_or_else(|| format!("cast target missing: {}", case.id))?,
                    )
                }
                operation => {
                    if case.target.is_some() {
                        return Err(format!("binary case has a cast target: {}", case.id));
                    }
                    let operator = parse_operator(operation)
                        .ok_or_else(|| format!("unknown integer operation: {operation}"))?;
                    evaluate_binary(
                        operator,
                        &case.left,
                        case.right
                            .as_ref()
                            .ok_or_else(|| format!("right operand missing: {}", case.id))?,
                    )
                }
            };
            if actual != case.expected {
                return Err(format!(
                    "integer semantics mismatch for {}: expected {:?}, actual {:?}",
                    case.id, case.expected, actual
                ));
            }
        }
        Ok(())
    }
}

pub fn parse_operator(value: &str) -> Option<FixedIntegerOperator> {
    match value {
        "add" => Some(FixedIntegerOperator::Add),
        "subtract" => Some(FixedIntegerOperator::Subtract),
        "multiply" => Some(FixedIntegerOperator::Multiply),
        "divide" => Some(FixedIntegerOperator::Divide),
        "remainder" => Some(FixedIntegerOperator::Remainder),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_fixture_matches_the_logical_model() {
        FixedIntegerSemanticsFixture::from_json(include_bytes!(
            "../../../../tests/examples/schema/fixed-integer-semantics-v1.json"
        ))
        .expect("logical integer fixture");
    }

    #[test]
    fn signed_min_divided_by_negative_one_is_overflow() {
        let ty = FixedIntegerType {
            signed: true,
            bits: 8,
        };
        assert_eq!(
            evaluate_binary(
                FixedIntegerOperator::Divide,
                &FixedIntegerValue {
                    ty,
                    decimal: "-128".into(),
                },
                &FixedIntegerValue {
                    ty,
                    decimal: "-1".into(),
                },
            ),
            FixedIntegerOutcome::Overflow
        );
    }

    #[test]
    fn checked_operations_cover_every_fixed_width_identity() {
        for bits in [8, 16, 32, 64] {
            for signed in [true, false] {
                let ty = FixedIntegerType { signed, bits };
                let value = |decimal: &str| FixedIntegerValue {
                    ty,
                    decimal: decimal.into(),
                };
                for (operator, left, right, expected) in [
                    (FixedIntegerOperator::Add, "1", "2", "3"),
                    (FixedIntegerOperator::Subtract, "3", "2", "1"),
                    (FixedIntegerOperator::Multiply, "2", "3", "6"),
                    (FixedIntegerOperator::Divide, "7", "3", "2"),
                    (FixedIntegerOperator::Remainder, "7", "3", "1"),
                ] {
                    assert_eq!(
                        evaluate_binary(operator, &value(left), &value(right)),
                        FixedIntegerOutcome::Value {
                            ty,
                            decimal: expected.into(),
                        },
                        "{} {operator:?}",
                        ty.label()
                    );
                }
                assert_eq!(
                    evaluate_cast(&value("1"), ty),
                    FixedIntegerOutcome::Value {
                        ty,
                        decimal: "1".into(),
                    }
                );
                let (_, maximum) = ty.bounds().unwrap();
                assert_eq!(
                    evaluate_binary(
                        FixedIntegerOperator::Add,
                        &value(&maximum.to_string()),
                        &value("1")
                    ),
                    FixedIntegerOutcome::Overflow,
                    "{} maximum overflow",
                    ty.label()
                );
            }
        }
    }
}
