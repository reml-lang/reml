//! 明示的に評価を選んだ呼び出し元のための MIR インタプリタ接続。
use super::*;
use reml_interpreter::{ExecutableMirProgram, MirValue, ResourceBudget};

pub(super) fn run(
    bytes: &[u8],
    entry: &str,
    ty: &str,
    span: Span,
    limits: EvaluationLimits,
) -> Result<TypedExpr, TypecheckViolation> {
    let budget = ResourceBudget {
        max_steps: limits.max_steps,
        max_call_depth: limits.max_call_depth,
        max_allocation_bytes: limits.max_allocation_bytes,
        wall_time: limits.wall_time,
        max_cleanup_steps: limits.max_cleanup_steps,
        cleanup_wall_time: limits.cleanup_wall_time,
    };
    let evaluation_error =
        |detail| TypecheckViolation::record_field_error(span, "comptime.evaluation_failed", detail);
    let program = ExecutableMirProgram::load_json(bytes)
        .map_err(|error| evaluation_error(error.message.to_string()))?;
    let value = program.evaluate_const(entry, budget).map_err(|error| {
        let code = if &*error.code == "execution.mir.budget_exhausted" {
            "comptime.resource_limit"
        } else {
            "comptime.evaluation_failed"
        };
        let mut violation = TypecheckViolation::record_field_error(
            span,
            code,
            format!(
                "コンパイル時評価に失敗しました（{}）。{}",
                error.code, error.message
            ),
        );
        if let Some(span) = error.span {
            violation.span = Some(Span::new(span.start, span.end));
        }
        violation
    })?;
    let value = project(value)
        .and_then(|v| embed(v, ty, span))
        .ok_or_else(|| {
            TypecheckViolation::record_field_error(
                span,
                "comptime.result_not_embeddable",
                format!("型 `{}` の評価結果を実行用成果物に埋め込めません。", ty),
            )
        })?;
    Ok(value)
}

/// キャッシュやパッケージと同じ値表現だけを解析側に渡す。
fn project(value: MirValue) -> Option<PackageValue> {
    Some(match value {
        MirValue::Unit => PackageValue::Unit,
        MirValue::Bool(v) => PackageValue::Bool(v),
        MirValue::Char(v) => PackageValue::Char(v),
        MirValue::Int(v) => PackageValue::Integer(v.to_string()),
        MirValue::UInt(v) => PackageValue::Integer(v.to_string()),
        MirValue::Float(v) if v.is_finite() => PackageValue::Float(v.to_be_bytes()),
        MirValue::String(v) => PackageValue::Str(v),
        MirValue::SharedString(v) => PackageValue::Str(v.to_string()),
        MirValue::ByteBuffer(v) => PackageValue::Bytes(v.snapshot().to_vec()),
        MirValue::Array(v) => {
            PackageValue::Array(v.into_iter().map(project).collect::<Option<_>>()?)
        }
        MirValue::Tuple(v) => {
            PackageValue::Tuple(v.into_iter().map(project).collect::<Option<_>>()?)
        }
        MirValue::Record(v) => PackageValue::Record(
            v.into_iter()
                .map(|(k, v)| Some((k, project(v)?)))
                .collect::<Option<_>>()?,
        ),
        _ => return None,
    })
}
