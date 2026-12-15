//! Remlソースの構文検査で、エラー後の解析を続けるかを決める。

use super::RunConfig;
use crate::diagnostic::{DiagnosticDomain, DiagnosticSeverity, FrontendDiagnostic};
use crate::error::Recoverability;
use crate::Span;
use serde::Deserialize;
use std::str::FromStr;

/// Remlソースの構文検査で使う回復モード。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SyntaxRecoveryMode {
    /// 補える区切りを記録し、後続の構文の診断を集める。
    #[default]
    Collect,
    /// 最初のエラーで構文解析を止める。
    FailFast,
}

impl SyntaxRecoveryMode {
    /// CLIと設定で使う名称を返す。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Collect => "collect",
            Self::FailFast => "fail-fast",
        }
    }

    pub(super) fn from_run_config(config: &RunConfig) -> Self {
        config
            .extension("source_syntax")
            .and_then(|extension| extension.get("recovery"))
            .and_then(|value| value.as_str()?.parse().ok())
            .unwrap_or_default()
    }
}

impl FromStr for SyntaxRecoveryMode {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "collect" => Ok(Self::Collect),
            "fail-fast" => Ok(Self::FailFast),
            _ => Err("collect または fail-fast を指定してください"),
        }
    }
}

/// Remlソースの解析で保持する診断数と、適用できる構文回復回数の上限。
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SyntaxRecoveryLimits {
    /// 打ち切り理由を除いて保持できる診断の数。
    pub max_diagnostics: Option<usize>,
    /// 元の入力を解析するために適用できる補完の回数。
    pub max_recoveries: Option<usize>,
}

impl SyntaxRecoveryLimits {
    pub(super) fn from_run_config(config: &RunConfig) -> Self {
        let value = config.extension("source_syntax");
        let read = |key| usize::try_from(value?.get(key)?.as_u64()?).ok();
        Self {
            max_diagnostics: read("max_diagnostics"),
            max_recoveries: read("max_recoveries"),
        }
    }

    /// 診断数または回復回数に上限が指定されているかを返す。
    pub fn is_configured(self) -> bool {
        self.max_diagnostics.is_some() || self.max_recoveries.is_some()
    }

    /// 診断を入力順に保持し、上限に達した理由を末尾に付ける。
    pub(super) fn finish_diagnostics(self, diagnostics: &mut Vec<FrontendDiagnostic>) -> bool {
        if !self.is_configured() {
            return false;
        }
        let mut cutoff = diagnostics
            .iter()
            .position(|diag| diag.extensions.contains_key("syntax_cutoff"))
            .map(|index| diagnostics.remove(index));
        diagnostics.sort_by_key(diagnostic_start);
        if let Some(span) = cutoff.as_ref().and_then(FrontendDiagnostic::primary_span) {
            diagnostics.retain(|diagnostic| diagnostic_start(diagnostic) <= span.start);
        }
        if let Some(limit) = self.max_diagnostics {
            if let Some(omitted) = diagnostics.get(limit) {
                cutoff =
                    Some(SyntaxCutoff::diagnostics(limit, omitted.primary_span()).diagnostic());
                diagnostics.truncate(limit);
            }
        }
        if let Some(cutoff) = cutoff {
            diagnostics.push(cutoff);
            true
        } else {
            false
        }
    }
}

pub(super) fn diagnostic_start(diagnostic: &FrontendDiagnostic) -> u32 {
    diagnostic.primary_span().map_or(0, |span| span.start)
}

#[derive(Clone, Copy)]
pub(super) struct SyntaxCutoff {
    code: &'static str,
    resource: &'static str,
    limit: usize,
    span: Span,
}

impl SyntaxCutoff {
    pub(super) fn diagnostics(limit: usize, span: Option<Span>) -> Self {
        Self {
            code: "parse.resource.diagnostic_limit",
            resource: "max_diagnostics",
            limit,
            span: span.unwrap_or(Span::new(0, 0)),
        }
    }

    pub(super) fn recoveries(limit: usize, span: Span) -> Self {
        Self {
            code: "parse.resource.recovery_limit",
            resource: "max_recoveries",
            limit,
            span,
        }
    }

    pub(super) fn diagnostic(self) -> FrontendDiagnostic {
        let message = match self.resource {
            "max_diagnostics" => format!(
                "診断数の上限（{}件）に達したため、構文解析を打ち切りました。",
                self.limit
            ),
            _ => format!(
                "構文回復の上限（{}回）に達したため、構文解析を打ち切りました。",
                self.limit
            ),
        };
        let mut diagnostic = FrontendDiagnostic::new(message)
            .with_code(self.code)
            .with_severity(DiagnosticSeverity::Error)
            .with_domain(DiagnosticDomain::Parser)
            .with_span(self.span)
            .with_recoverability(Recoverability::Fatal);
        diagnostic.extensions.insert(
            "syntax_cutoff".into(),
            serde_json::json!({"resource": self.resource, "limit": self.limit, "span": self.span}),
        );
        diagnostic
    }
}

/// 最初のエラーと、その位置までに得られた警告・情報を保持する。
pub(super) fn retain_first_error(diagnostics: &mut Vec<FrontendDiagnostic>) -> bool {
    let Some((first_index, first_error)) = diagnostics
        .iter()
        .enumerate()
        .filter(|(_, item)| item.severity_or_default() == DiagnosticSeverity::Error)
        .min_by_key(|(_, item)| item.primary_span().map_or(0, |span| span.start))
    else {
        return false;
    };
    let first_span = first_error.primary_span();
    let mut index = 0;
    diagnostics.retain_mut(|item| {
        let keep = if index == first_index {
            item.recoverability = Recoverability::Fatal;
            true
        } else {
            item.severity_or_default() != DiagnosticSeverity::Error
                && first_span.is_some_and(|first| {
                    item.primary_span()
                        .is_some_and(|span| span.start <= first.start)
                })
        };
        index += 1;
        keep
    });
    true
}
