//! Static registry of pattern diagnostic messages.
//!
//! Maps pattern analysis diagnostic codes to display titles, messages, and severities.
//! Use [`find_pattern_message`] to look up a message by diagnostic code.

use crate::diagnostic::DiagnosticSeverity;

/// Static definition of a pattern diagnostic message.
///
/// Contains the display title, message, and severity for a diagnostic code.
#[derive(Debug, Clone)]
pub struct PatternDiagnosticMessage {
    /// The diagnostic code (`pattern.*`).
    pub code: &'static str,
    /// The diagnostic title for display.
    pub title: &'static str,
    /// The detailed diagnostic message for display.
    pub message: &'static str,
    /// The diagnostic severity.
    pub severity: DiagnosticSeverity,
}

/// Returns the pattern message for the diagnostic code.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::messages::find_pattern_message;
///
/// let message = find_pattern_message("pattern.slice.multiple_rest");
/// assert!(message.is_some());
/// ```
///
/// # Notes
///
/// - The returned reference borrows from the static registry.
/// - Searches linearly in registration order.
///
/// See also: [`pattern_messages`]
pub fn find_pattern_message(code: &str) -> Option<&'static PatternDiagnosticMessage> {
    pattern_messages().iter().find(|entry| entry.code == code)
}

/// Returns the pattern diagnostic message registry.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::messages::pattern_messages;
///
/// let messages = pattern_messages();
/// assert!(!messages.is_empty());
/// ```
///
/// # Notes
///
/// - The returned slice borrows from the static registry.
/// - Update the registry definition to add or change messages.
pub fn pattern_messages() -> &'static [PatternDiagnosticMessage] {
    static REGISTRY: &[PatternDiagnosticMessage] = &[
        PatternDiagnosticMessage {
            code: "pattern.active.return_contract_invalid",
            title: "Active Pattern の戻り値契約違反",
            message: "Active Pattern の戻り値は Option<T>（部分）または T（完全）のみ許可されます。Result など別の型は使用できません。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.active.effect_violation",
            title: "純粋 Active Pattern での副作用",
            message: "`@pure` Active Pattern で副作用が検出されました。副作用を除去するか純粋でない関数へ移動してください。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.guard.if_deprecated",
            title: "`if` ガードは非推奨です",
            message: "`match` のガードは正規形の `when` を使用してください（`if` は互換目的のエイリアスです）。",
            severity: DiagnosticSeverity::Warning,
        },
        PatternDiagnosticMessage {
            code: "pattern.binding.duplicate_name",
            title: "パターン束縛が重複しています",
            message: "`as` や `@` で同じ名前を複数回束縛しています。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.regex.invalid_syntax",
            title: "正規表現パターンの構文が不正です",
            message: "r\"...\" 形式の正規表現パターンが無効です。表記を見直してください。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.regex.too_large",
            title: "正規表現パターンが大きすぎます",
            message: "正規表現パターンの照合表が大きすぎます。繰り返しの上限か文字の範囲を狭めてください。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.regex.unsupported_feature",
            title: "正規表現パターンで使えない機能です",
            message: "正規表現パターンでは、後方参照、先読み、後読みを使えません。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.regex.unsupported_target",
            title: "正規表現パターンの適用対象が不正です",
            message: "正規表現パターンは文字列またはバイト列にのみ適用できます。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.range.type_mismatch",
            title: "範囲パターンの型が一致しません",
            message: "範囲パターンの境界と対象の型は同じ比較可能な型である必要があります。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.range.bound_inverted",
            title: "範囲パターンの上下限が逆転しています",
            message: "開始境界が終了境界より大きくなっています。境界の順序を見直してください。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.slice.type_mismatch",
            title: "スライスパターンの適用対象が不正です",
            message: "スライスパターンは Array など反復可能な型にのみ適用できます。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.slice.multiple_rest",
            title: "スライスパターンで `..` が多重に指定されています",
            message: "`..` は 1 回のみ使用できます。パターンを 1 つにまとめてください。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.active.name_conflict",
            title: "Active Pattern 名が衝突しています",
            message: "同一モジュール内で Active Pattern 名が別のシンボルと衝突しています。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.exhaustiveness.missing",
            title: "match の網羅性が不足しています",
            message: "この match はすべての入力を網羅していません。未処理のケースを追加してください。",
            severity: DiagnosticSeverity::Error,
        },
        PatternDiagnosticMessage {
            code: "pattern.result.unhandled_error",
            title: "一時的な結果の失敗を見落とす可能性があります",
            message: "`match` で失敗時の処理を書くか、`try` で伝播するかを検討してください。",
            severity: DiagnosticSeverity::Warning,
        },
        PatternDiagnosticMessage {
            code: "pattern.binding.variant_name",
            title: "束縛名とバリアント名が一致しています",
            message: "引数なしのバリアントを照合する場合は先頭にドットを付けてください。",
            severity: DiagnosticSeverity::Warning,
        },
        PatternDiagnosticMessage {
            code: "pattern.unreachable_arm",
            title: "到達不能なパターンがあります",
            message: "前段のパターンによりこのアームは到達不能です。順序を見直すか冗長なアームを削除してください。",
            severity: DiagnosticSeverity::Warning,
        },
    ];
    REGISTRY
}

#[cfg(test)]
/// Tests for the pattern diagnostic message registry.
mod tests {
    use super::*;

    #[test]
    /// Checks that representative diagnostic codes are registered.
    fn registry_contains_all_pattern_codes() {
        assert!(find_pattern_message("pattern.active.return_contract_invalid").is_some());
        assert!(find_pattern_message("pattern.active.effect_violation").is_some());
        assert!(find_pattern_message("pattern.guard.if_deprecated").is_some());
        assert!(find_pattern_message("pattern.binding.duplicate_name").is_some());
        assert!(find_pattern_message("pattern.regex.invalid_syntax").is_some());
        assert!(find_pattern_message("pattern.regex.too_large").is_some());
        assert!(find_pattern_message("pattern.regex.unsupported_feature").is_some());
        assert!(find_pattern_message("pattern.regex.unsupported_target").is_some());
        assert!(find_pattern_message("pattern.range.type_mismatch").is_some());
        assert!(find_pattern_message("pattern.range.bound_inverted").is_some());
        assert!(find_pattern_message("pattern.slice.type_mismatch").is_some());
        assert!(find_pattern_message("pattern.slice.multiple_rest").is_some());
        assert!(find_pattern_message("pattern.exhaustiveness.missing").is_some());
        assert!(find_pattern_message("pattern.unreachable_arm").is_some());
        assert!(find_pattern_message("pattern.active.name_conflict").is_some());
    }
}
