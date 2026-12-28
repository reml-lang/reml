//! Structured diagnostics and outcomes produced by MIR lowering.

use serde::Serialize;

/// Severity of a lowering diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoweringSeverity {
    /// Warning that allows publication.
    Warning,
    /// Error that blocks publication.
    Error,
    /// Violation of an internal backend invariant.
    InternalError,
}

/// Byte span carried forward from frontend MIR.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LoweringSourceSpan {
    /// Byte offset at the start of the span.
    pub start: u32,
    /// Byte offset at the end of the span.
    pub end: u32,
}

/// Structured diagnostic for a MIR lowering failure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LoweringDiagnostic {
    /// Stable diagnostic code.
    pub code: String,
    /// Severity of the diagnostic.
    pub severity: LoweringSeverity,
    /// Name of the containing MIR function.
    pub function: Option<String>,
    /// ID of the owning MIR expression.
    pub expr_id: Option<usize>,
    /// source span.
    pub source_span: Option<LoweringSourceSpan>,
    /// Type expected by lowering.
    pub expected_type: Option<String>,
    /// Type supplied by MIR.
    pub actual_type: Option<String>,
    /// Whether lowering produced a poison or recovery value.
    pub recovery_generated: bool,
    /// Whether the diagnostic blocks artifact publication.
    pub publish_blocking: bool,
    /// Human-readable explanation.
    pub message: String,
}

impl LoweringDiagnostic {
    /// Reports a MIR policy violation as a publication-blocking error without creating a recovery value.
    pub fn policy_error(
        code: impl Into<String>,
        function: impl Into<String>,
        actual: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: LoweringSeverity::Error,
            function: Some(function.into()),
            expr_id: None,
            source_span: None,
            expected_type: Some("valid native policy annotation".to_string()),
            actual_type: Some(actual.into()),
            recovery_generated: false,
            publish_blocking: true,
            message: message.into(),
        }
    }

    /// Reports an unsupported lowering as a publication-blocking error after creating a recovery value.
    pub fn recovery_error(
        code: impl Into<String>,
        function: impl Into<String>,
        expr_id: Option<usize>,
        expected_type: impl Into<String>,
        actual_type: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: LoweringSeverity::Error,
            function: Some(function.into()),
            expr_id,
            source_span: None,
            expected_type: Some(expected_type.into()),
            actual_type: Some(actual_type.into()),
            recovery_generated: true,
            publish_blocking: true,
            message: message.into(),
        }
    }

    /// Reports a function whose fixed arrays cannot fit on the stack.
    pub fn stack_arrays_too_large(function: impl Into<String>, bytes: u64, limit: u64) -> Self {
        let function = function.into();
        let name = function.trim_start_matches('@');
        let name = name.strip_prefix("__reml_").unwrap_or(name);
        Self {
            message: format!(
                "関数 `{name}` の固定長配列は合わせて {bytes} バイトあり、スタックに置ける {limit} バイトを超えます。長い列には `Buffer` を使ってください。"
            ),
            code: "backend.stack.arrays_too_large".to_string(),
            severity: LoweringSeverity::Error,
            function: Some(function),
            expr_id: None,
            source_span: None,
            expected_type: None,
            actual_type: None,
            recovery_generated: false,
            publish_blocking: true,
        }
    }

    /// C の番地と、番地を入れた箱を取り違えた関数を報告する。コンパイラの不具合を示す。
    pub fn confused_c_address(function: impl Into<String>, instruction: &str) -> Self {
        let function = function.into();
        Self {
            message: format!(
                "関数 `{}` で C ポインタの番地と箱を取り違えています（コンパイラの不具合です）: {instruction}",
                function.trim_start_matches('@')
            ),
            code: "backend.c_pointer.address_confused".to_string(),
            severity: LoweringSeverity::Error,
            function: Some(function),
            expr_id: None,
            source_span: None,
            expected_type: None,
            actual_type: None,
            recovery_generated: false,
            publish_blocking: true,
        }
    }

    /// 1つにまとめられない C 関数の宣言を報告する。
    pub(crate) fn extern_symbol_conflict(
        conflict: &crate::codegen::extern_declarations::SymbolConflict,
    ) -> Self {
        use crate::codegen::extern_declarations::SymbolConflict;

        let message = match conflict {
            SymbolConflict::Defined(symbol) => format!(
                "C 関数 `{symbol}` と同じ名前の Reml 関数があります。Reml 側の関数の名前を変えてください"
            ),
            SymbolConflict::Internal(symbol) => format!(
                "`{symbol}` は処理系が内部で使う関数なので、別の型の C 関数として宣言できません"
            ),
        };
        Self {
            message,
            code: "backend.mir.extern.symbol_conflict".to_string(),
            severity: LoweringSeverity::Error,
            function: None,
            expr_id: None,
            source_span: None,
            expected_type: None,
            actual_type: None,
            recovery_generated: false,
            publish_blocking: true,
        }
    }

    /// Reports an unknown MIR expression as a publication-blocking error.
    pub fn unknown_expr(
        function: impl Into<String>,
        expr_id: usize,
        source_span: Option<LoweringSourceSpan>,
        actual_type: impl Into<String>,
    ) -> Self {
        Self {
            code: "backend.lowering.unknown_expr".to_string(),
            severity: LoweringSeverity::Error,
            function: Some(function.into()),
            expr_id: Some(expr_id),
            source_span,
            expected_type: Some("supported MIR expression".to_string()),
            actual_type: Some(actual_type.into()),
            recovery_generated: true,
            publish_blocking: true,
            message: "未知のMIR式をloweringできないため、回復値をpublishできません。".to_string(),
        }
    }

    /// Reports wildcard recovery for an unknown pattern as a publication-blocking error.
    pub fn unknown_pattern(
        function: impl Into<String>,
        expr_id: usize,
        source_span: Option<LoweringSourceSpan>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            code: "backend.lowering.unknown_pattern".to_string(),
            severity: LoweringSeverity::Error,
            function: Some(function.into()),
            expr_id: Some(expr_id),
            source_span,
            expected_type: Some("supported MIR pattern".to_string()),
            actual_type: Some(summary.into()),
            recovery_generated: true,
            publish_blocking: true,
            message: "未知パターンをwildcardとして回復しましたが、artifactはpublishできません。"
                .to_string(),
        }
    }

    /// Reports recovery that treats an unknown active pattern kind as total as a publication-blocking error.
    pub fn unknown_active_pattern_kind(
        function: impl Into<String>,
        expr_id: usize,
        source_span: Option<LoweringSourceSpan>,
        label: Option<&str>,
    ) -> Self {
        let actual = label.unwrap_or("missing");
        Self {
            code: "backend.lowering.unknown_active_pattern_kind".to_string(),
            severity: LoweringSeverity::Error,
            function: Some(function.into()),
            expr_id: Some(expr_id),
            source_span,
            expected_type: Some("partial or total active pattern".to_string()),
            actual_type: Some(actual.to_string()),
            recovery_generated: true,
            publish_blocking: true,
            message: "未知のactive pattern種別をtotal相当として回復しましたが、artifactはpublishできません。"
                .to_string(),
        }
    }

    /// Reports recovery that jumps to the next arm for an unknown active pattern target as a publication-blocking error.
    pub fn unknown_active_pattern_jump_target(
        function: impl Into<String>,
        expr_id: usize,
        source_span: Option<LoweringSourceSpan>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            code: "backend.lowering.unknown_active_pattern_jump_target".to_string(),
            severity: LoweringSeverity::Error,
            function: Some(function.into()),
            expr_id: Some(expr_id),
            source_span,
            expected_type: Some("next_arm active pattern jump target".to_string()),
            actual_type: Some(label.into()),
            recovery_generated: true,
            publish_blocking: true,
            message: "未知のactive pattern jump targetをnext armとして回復しましたが、artifactはpublishできません。"
                .to_string(),
        }
    }

    /// Converts an existing backend TODO diagnostic to a structured error that blocks publication.
    pub fn from_legacy_todo(message: impl Into<String>) -> Self {
        let message = message.into();
        let head = message.split(':').next().unwrap_or("internal.backend.todo");
        let suffix = head
            .strip_prefix("internal.backend.todo.")
            .unwrap_or("unsupported")
            .replace('.', "_");
        let function = token_value(&message, "function");
        let expr_id = token_value(&message, "expr_id").and_then(|value| value.parse().ok());
        let code = if head.starts_with("backend.") || head.starts_with("target.") {
            head.to_string()
        } else {
            match suffix.as_str() {
                "unknown_type" => "backend.lowering.unknown_type".to_string(),
                _ => format!("backend.lowering.todo_{suffix}"),
            }
        };
        Self {
            code,
            severity: LoweringSeverity::Error,
            function,
            expr_id,
            source_span: None,
            expected_type: None,
            actual_type: None,
            recovery_generated: true,
            publish_blocking: true,
            message,
        }
    }

    /// Projects the diagnostic into the legacy diagnostics array.
    pub fn render_legacy(&self) -> String {
        let mut context = Vec::new();
        if let Some(function) = &self.function {
            context.push(format!("function={function}"));
        }
        if let Some(expr_id) = self.expr_id {
            context.push(format!("expr_id={expr_id}"));
        }
        if let Some(actual) = &self.actual_type {
            context.push(format!("actual={actual}"));
        }
        if context.is_empty() {
            format!("{}: {}", self.code, self.message)
        } else {
            format!("{}: {} ({})", self.code, self.message, context.join(" "))
        }
    }
}

/// Carries a lowering result and its diagnostics together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoweringOutcome<T> {
    /// Generated value, which may be a recovery value.
    pub value: T,
    /// Diagnostics emitted during generation.
    pub diagnostics: Vec<LoweringDiagnostic>,
}

impl<T> LoweringOutcome<T> {
    /// Creates a successful outcome that can be published.
    pub fn success(value: T) -> Self {
        Self {
            value,
            diagnostics: Vec::new(),
        }
    }

    /// Returns whether there are any diagnostics that block publication.
    pub fn publishable(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.publish_blocking)
    }
}

fn token_value(message: &str, key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    message
        .split_ascii_whitespace()
        .find_map(|token| token.strip_prefix(&prefix))
        .map(|value| value.trim_end_matches(',').to_string())
}

#[cfg(test)]
mod tests {
    use super::{LoweringDiagnostic, LoweringOutcome};

    #[test]
    fn unknown_expr_is_publish_blocking() {
        let diagnostic = LoweringDiagnostic::unknown_expr("main", 7, None, "Unknown");
        let outcome = LoweringOutcome {
            value: (),
            diagnostics: vec![diagnostic.clone()],
        };

        assert_eq!(diagnostic.code, "backend.lowering.unknown_expr");
        assert!(diagnostic.recovery_generated);
        assert!(!outcome.publishable());
    }

    #[test]
    fn legacy_todo_preserves_function_and_expr_id() {
        let diagnostic = LoweringDiagnostic::from_legacy_todo(
            "internal.backend.todo.await: function=worker expr_id=12",
        );

        assert_eq!(diagnostic.code, "backend.lowering.todo_await");
        assert_eq!(diagnostic.function.as_deref(), Some("worker"));
        assert_eq!(diagnostic.expr_id, Some(12));
        assert!(diagnostic.publish_blocking);
    }
}
