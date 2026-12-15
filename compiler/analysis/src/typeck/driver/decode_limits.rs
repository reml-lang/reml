//! Checks the standard decoder's byte limits while the expected nominal type is available.
use super::{
    Literal, LiteralKind, StdApiId, Type, TypeEnv, TypecheckViolation, TypedExprDraft,
    TypedExprKindDraft,
};
use reml_analysis_model::fixed_integer_semantics::{
    evaluate_binary, evaluate_cast, FixedIntegerOperator, FixedIntegerOutcome, FixedIntegerType,
    FixedIntegerValue,
};
use reml_contracts::stdlib::v3::UTF8_DECODER_MAX_BYTES;

const DECODER_API: StdApiId = StdApiId::from_canonical_path("std.text.utf8.decoder");
const LOSSY_DECODER_API: StdApiId = StdApiId::from_canonical_path("std.text.utf8.decoder_lossy");
const OUT_OF_RANGE: &str = "language.decode_limits.out_of_range";

pub(super) fn validate_expected(
    value: &TypedExprDraft,
    expected: &Type,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) {
    let Type::App { constructor, .. } = expected else {
        return;
    };
    if env
        .lookup_type_decl_surface(constructor.as_str())
        .and_then(|surface| surface.canonical_name.as_deref())
        == Some("DecodeLimits")
    {
        validate_literal(value, violations);
    }
}

pub(super) fn validate_argument(
    api: Option<StdApiId>,
    index: usize,
    value: &TypedExprDraft,
    expected: &Type,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) {
    if matches!(api, Some(DECODER_API | LOSSY_DECODER_API)) && index == 0 {
        validate_literal(value, violations);
    } else {
        validate_expected(value, expected, env, violations);
    }
}

fn validate_literal(value: &TypedExprDraft, violations: &mut Vec<TypecheckViolation>) {
    match &value.kind {
        TypedExprKindDraft::Record { fields, .. } => {
            let range = 1..=UTF8_DECODER_MAX_BYTES as i128;
            for (name, field) in fields {
                if !matches!(name.as_str(), "max_output_bytes" | "max_chunk_bytes") {
                    continue;
                }
                let Some(bytes) = integer_constant(field).and_then(|value| value.parse()) else {
                    continue;
                };
                if !range.contains(&bytes)
                    && !violations.iter().any(|violation| {
                        violation.code == OUT_OF_RANGE && violation.span == Some(field.span)
                    })
                {
                    violations.push(TypecheckViolation::record_field_error(
                        field.span,
                        OUT_OF_RANGE,
                        format!("DecodeLimits の `{name}` に指定した {bytes} は範囲外です。1 以上 {UTF8_DECODER_MAX_BYTES} 以下のバイト数を指定してください"),
                    ));
                }
            }
        }
        TypedExprKindDraft::Block {
            tail: Some(tail), ..
        } => validate_literal(tail, violations),
        TypedExprKindDraft::IfElse {
            then_branch,
            else_branch,
            ..
        } => {
            validate_literal(then_branch, violations);
            validate_literal(else_branch, violations);
        }
        TypedExprKindDraft::Match { arms, .. } => {
            for arm in arms {
                validate_literal(&arm.body, violations);
            }
        }
        _ => {}
    }
}

fn integer_constant(expr: &TypedExprDraft) -> Option<FixedIntegerValue> {
    let ty = FixedIntegerType::from_type_token(&expr.ty.label())?;
    let outcome = match &expr.kind {
        TypedExprKindDraft::Literal(Literal {
            value: LiteralKind::Int { value, .. },
        }) => {
            return Some(FixedIntegerValue {
                ty,
                decimal: value.to_string(),
            });
        }
        TypedExprKindDraft::AsCast { expr, .. } => evaluate_cast(&integer_constant(expr)?, ty),
        TypedExprKindDraft::Binary {
            operator,
            left,
            right,
        } => {
            let operator = match operator.as_str() {
                "+" => FixedIntegerOperator::Add,
                "-" => FixedIntegerOperator::Subtract,
                "*" => FixedIntegerOperator::Multiply,
                "/" => FixedIntegerOperator::Divide,
                "%" => FixedIntegerOperator::Remainder,
                _ => return None,
            };
            evaluate_binary(
                operator,
                &integer_constant(left)?,
                &integer_constant(right)?,
            )
        }
        _ => return None,
    };
    let FixedIntegerOutcome::Value { ty, decimal } = outcome else {
        return None;
    };
    Some(FixedIntegerValue { ty, decimal })
}
