//! パッケージに埋め込んだ値を、利用側で検査済みの型へ対応付ける。

use super::super::{BuiltinType, Type};
use super::{embed, Expr, LiteralKind, Span, TypedExpr};
use reml_contracts::trait_environment::PackageComptimeValue as Value;

pub(in crate::typeck) fn encode_package_value(expr: &TypedExpr) -> Option<Value> {
    Some(match &expr.kind {
        Expr::Literal(literal) => match &literal.value {
            LiteralKind::Unit => Value::Unit,
            LiteralKind::Bool { value } => Value::Bool(*value),
            LiteralKind::Int { value, .. } => Value::Integer(value.to_string()),
            LiteralKind::Float { raw } => Value::Float(raw.parse::<f64>().ok()?.to_be_bytes()),
            LiteralKind::Char { value } => Value::Char(value.parse().ok()?),
            LiteralKind::String { value, .. } => Value::Str(value.clone()),
            LiteralKind::Bytes { value } => Value::Bytes(value.clone()),
            _ => return None,
        },
        Expr::Array { elements } => Value::Array(
            elements
                .iter()
                .map(encode_package_value)
                .collect::<Option<_>>()?,
        ),
        Expr::Tuple { elements } => Value::Tuple(
            elements
                .iter()
                .map(encode_package_value)
                .collect::<Option<_>>()?,
        ),
        Expr::Record { fields, .. } => Value::Record(
            fields
                .iter()
                .map(|(name, value)| Some((name.clone(), encode_package_value(value)?)))
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}

pub(in crate::typeck::driver) fn decode_package_value(
    value: &Value,
    ty: &Type,
    span: Span,
) -> Option<TypedExpr> {
    embed(decode(value, ty)?, &ty.label(), span)
}

fn decode(value: &Value, ty: &Type) -> Option<Value> {
    use BuiltinType as B;
    Some(match (value, ty) {
        (Value::Unit, Type::Builtin(B::Unit)) => Value::Unit,
        (Value::Bool(value), Type::Builtin(B::Bool)) => Value::Bool(*value),
        (Value::Char(value), Type::Builtin(B::Char)) => Value::Char(*value),
        (Value::Str(value), Type::Builtin(B::Str)) => Value::Str(value.clone()),
        (Value::Bytes(value), Type::Builtin(B::Bytes)) => Value::Bytes(value.clone()),
        (Value::Integer(value), Type::Builtin(kind)) if kind.is_integer() => {
            let bits = kind.bit_width()?;
            let number = value.parse::<i128>().ok()?;
            if kind.is_signed_integer() {
                let limit = 1i128 << (bits - 1);
                if !(-limit..limit).contains(&number) {
                    return None;
                }
                Value::Integer(number.to_string())
            } else {
                let limit = 1u128 << bits;
                let number: u128 = number.try_into().ok()?;
                if number >= limit {
                    return None;
                }
                Value::Integer(number.to_string())
            }
        }
        (Value::Float(bytes), Type::Builtin(kind)) if kind.is_float() => {
            let value = f64::from_be_bytes(*bytes);
            if !value.is_finite()
                || (*kind == B::Float32 && f64::from(value as f32).to_bits() != value.to_bits())
            {
                return None;
            }
            Value::Float(*bytes)
        }
        (Value::Array(values), Type::Slice { element }) => array(values, element)?,
        (Value::Array(values), Type::FixedArray { element, length })
            if values.len() as u64 == *length =>
        {
            array(values, element)?
        }
        (
            Value::Array(values),
            Type::App {
                constructor,
                arguments,
            },
        ) if constructor == "List" && arguments.len() == 1 => array(values, &arguments[0])?,
        (
            Value::Tuple(values),
            Type::App {
                constructor,
                arguments,
            },
        ) if constructor == "Tuple" && values.len() == arguments.len() => Value::Tuple(
            values
                .iter()
                .zip(arguments)
                .map(|(value, ty)| decode(value, ty))
                .collect::<Option<_>>()?,
        ),
        (Value::Record(values), Type::Record { fields }) if values.len() == fields.len() => {
            Value::Record(
                fields
                    .iter()
                    .map(|(name, ty)| Some((name.clone(), decode(values.get(name)?, ty)?)))
                    .collect::<Option<_>>()?,
            )
        }
        _ => return None,
    })
}

fn array(values: &[Value], element: &Type) -> Option<Value> {
    Some(Value::Array(
        values
            .iter()
            .map(|value| decode(value, element))
            .collect::<Option<_>>()?,
    ))
}
