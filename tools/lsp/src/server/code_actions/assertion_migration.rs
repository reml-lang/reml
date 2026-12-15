//! 旧構造比較の呼び出しから、型と失敗処理を保存できる移行だけを提示する。
use super::super::code_action_edits::{lsp_ranges_intersect, validated_fixit_workspace_edit};
use super::super::positions::byte_span_to_lsp_range;
use crate::diagnostic::DiagnosticFixIt;
use crate::lsp::session::{OpenDocument, Range};
use crate::semantics::typed::{
    TypedExpr, TypedExprKind, TypedMatchArm, TypedModule, TypedPatternKind,
};
use crate::typeck::{visit_typed_expr, TypecheckConfig, TypecheckDriver, TypecheckReport};
use crate::Span;
use reml_api_ids::StdApiId;
use serde_json::{json, Value};
use std::collections::HashSet;

const LEGACY: StdApiId = StdApiId::from_canonical_path("std.tools.test.assert_eq");
const CANONICAL_PATH: &str = "std.testing.assert_equal";
const CANONICAL: StdApiId = StdApiId::from_canonical_path(CANONICAL_PATH);

pub(super) fn actions(
    document: &OpenDocument,
    report: &TypecheckReport,
    requested_range: Range,
) -> Vec<Value> {
    let mut matches = HashSet::new();
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for body in roots(&report.typed_module) {
        visit_typed_expr(body, &mut |expr| {
            if let TypedExprKind::Match { target, arms, .. } = &expr.kind {
                if ignores_payloads(arms) {
                    matches.insert(target.span);
                }
            }
            if let TypedExprKind::Call { callee, args, .. } = &expr.kind {
                if callee.std_api_id == Some(LEGACY)
                    && matches!(callee.kind, TypedExprKind::Identifier { .. })
                    && seen.insert(callee.span)
                    && byte_span_to_lsp_range(&document.text, expr.span)
                        .is_some_and(|range| lsp_ranges_intersect(&range, requested_range))
                {
                    candidates.push((expr.span, callee.span, args));
                }
            }
        });
    }
    candidates.into_iter().take(20).filter_map(|(call, callee, args)| {
        let reason = if !has_default_scalar_comparison(args) {
            if replacement_report(document, callee).is_some_and(|replacement| {
                replacement.violations.iter().any(|violation| {
                    violation.code == "typeclass.impl.missing"
                        && violation.span.is_some_and(|span| span.start == call.start)
                })
            }) {
                Some("対象型の Eq または Debug の実装が不足しています。必要な実装を用意するか、比較できるフィールドを選んで assert_equal を使ってください。")
            } else {
                Some("旧構造比較と Eq・Debug の同等性を確認してください。IDで比較する型で名前も検査する場合は、IDと名前を別々に assert_equal で比較してください。")
            }
        } else if !matches.contains(&call) {
            Some("呼び出し先の Result 型が変わります。失敗を処理する場合は TestFailure.diagnostic から、必要なコード・メッセージ・補助情報を取得できることを確認してください。")
        } else if !report.is_success() || !rechecks_as_canonical(document, callee) {
            Some("置換後の型または効果を確認できません。std.testing.assert_equal を使う箇所と、その戻り値の処理を確認してください。")
        } else {
            None
        };
        if let Some(reason) = reason {
            return Some(json!({
                "title": "等値アサーションの移行条件を確認",
                "kind": "quickfix.reml.testing",
                "disabled": { "reason": reason },
            }));
        }
        let fixit = DiagnosticFixIt::replace(callee, CANONICAL_PATH);
        let edit = validated_fixit_workspace_edit(document, &document.uri, document.version, &fixit)?;
        Some(json!({
            "title": "std.testing.assert_equal に移行",
            "kind": "quickfix.reml.testing",
            "edit": edit,
        }))
    }).collect()
}

fn roots(module: &TypedModule) -> impl Iterator<Item = &TypedExpr> {
    module
        .functions
        .iter()
        .map(|item| &item.body)
        .chain(module.tests.iter().map(|item| &item.body))
        .chain(module.module_bindings.iter().map(|item| &item.value))
        .chain(module.active_patterns.iter().map(|item| &item.body))
        .chain(module.actor_specs.iter().map(|item| &item.body))
}

fn ignores_payloads(arms: &[TypedMatchArm]) -> bool {
    let [first, second] = arms else {
        return false;
    };
    matches!(
        (wildcard_constructor(first), wildcard_constructor(second)),
        (Some("Ok"), Some("Err")) | (Some("Err"), Some("Ok"))
    )
}

fn wildcard_constructor(arm: &TypedMatchArm) -> Option<&str> {
    if arm.guard.is_some() || arm.alias.is_some() {
        return None;
    }
    let TypedPatternKind::Constructor { name, args } = &arm.pattern.kind else {
        return None;
    };
    let [payload] = args.as_slice() else {
        return None;
    };
    matches!(payload.kind, TypedPatternKind::Wildcard)
        .then(|| name.rsplit(['.', ':']).next())
        .flatten()
}

fn has_default_scalar_comparison(args: &[TypedExpr]) -> bool {
    let [left, right] = args else {
        return false;
    };
    left.ty == right.ty
        && matches!(
            left.ty.as_str(),
            "Bool"
                | "Char"
                | "Str"
                | "Int"
                | "Int8"
                | "Int16"
                | "Int32"
                | "Int64"
                | "UInt"
                | "UInt8"
                | "UInt16"
                | "UInt32"
                | "UInt64"
        )
}

fn replacement_report(document: &OpenDocument, span: Span) -> Option<TypecheckReport> {
    let mut edited = document.clone();
    let range = span.start as usize..span.end as usize;
    edited.text.get(range.clone())?;
    edited.text.replace_range(range, CANONICAL_PATH);
    let parsed = edited.parse();
    if parsed.syntax_cutoff().is_some() {
        return None;
    }
    Some(TypecheckDriver::infer_module(
        parsed.value.as_ref(),
        &TypecheckConfig::default(),
    ))
}

fn rechecks_as_canonical(document: &OpenDocument, span: Span) -> bool {
    let Some(report) = replacement_report(document, span) else {
        return false;
    };
    if !report.is_success() {
        return false;
    }
    let mut canonical = false;
    for body in roots(&report.typed_module) {
        visit_typed_expr(body, &mut |expr| {
            if let TypedExprKind::Call { callee, .. } = &expr.kind {
                canonical |=
                    callee.span.start == span.start && callee.std_api_id == Some(CANONICAL);
            }
        });
    }
    canonical
}
