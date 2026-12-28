//! Diagnostics for native and FFI boundaries.
use super::{TypecheckViolation, TypecheckViolationKind, ViolationNote};
use crate::span::Span;

impl TypecheckViolation {
    /// Builds a diagnostic for a missing native escape hatch capability grant.
    pub(in crate::typeck::driver) fn native_capability_denied(
        span: Span,
        capability: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeCapabilityDenied,
            code: "native.capability.denied",
            message: format!("native Capability `{capability}` が許可されていません"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "native構文の実使用から自動検出されるため、属性だけでgrant検査を回避することはできません。",
            )],
            capability: Some(capability),
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an effect missing from an `inline_asm` expression.
    pub(in crate::typeck::driver) fn inline_asm_missing_effect(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let label = function.unwrap_or_else(|| "unknown".to_string());
        let message = format!(
            "`inline_asm` を含む関数 `{}` は `!{{native}}` を必ず指定する必要があります。",
            label
        );
        Self {
            kind: TypecheckViolationKind::NativeInlineAsmMissingEffect,
            code: "native.inline_asm.missing_effect",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "例: `fn read() !{native} = unsafe { inline_asm(...) }` のように効果注釈を追加してください。",
            )],
            capability: None,
            function: Some(label),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an effect missing from an `llvm_ir!` expression.
    pub(in crate::typeck::driver) fn llvm_ir_missing_effect(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let label = function.unwrap_or_else(|| "unknown".to_string());
        let message = format!(
            "`llvm_ir!` を含む関数 `{}` は `!{{native}}` を必ず指定する必要があります。",
            label
        );
        Self {
            kind: TypecheckViolationKind::NativeLlvmIrMissingEffect,
            code: "native.llvm_ir.missing_effect",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "例: `fn add() !{native} = unsafe { llvm_ir!(Int) { ... } }` のように効果注釈を追加してください。",
            )],
            capability: None,
            function: Some(label),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a missing cfg predicate on `inline_asm`.
    pub(in crate::typeck::driver) fn inline_asm_missing_cfg(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let message =
            "`inline_asm` は `@cfg(target_...)` によるターゲット限定が必須です。".to_string();
        Self {
            kind: TypecheckViolationKind::NativeInlineAsmMissingCfg,
            code: "native.inline_asm.missing_cfg",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "例: `@cfg(target_arch: \"x86_64\")` を併用してください。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a missing cfg predicate on `llvm_ir!`.
    pub(in crate::typeck::driver) fn llvm_ir_missing_cfg(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let message =
            "`llvm_ir!` は `@cfg(target_...)` によるターゲット限定が必須です。".to_string();
        Self {
            kind: TypecheckViolationKind::NativeLlvmIrMissingCfg,
            code: "native.llvm_ir.missing_cfg",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "例: `@cfg(target_arch: \"x86_64\")` を併用してください。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a missing unstable attribute on `inline_asm`.
    pub(in crate::typeck::driver) fn inline_asm_unstable_annotation_missing(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let message = "`inline_asm` は `@unstable(\"inline_asm\")` による明示 opt-in が必須です。"
            .to_string();
        Self {
            kind: TypecheckViolationKind::NativeInlineAsmUnstableAnnotationMissing,
            code: "native.inline_asm.unstable_annotation_missing",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "native 構文の使用事実から判定するため、属性を省略して feature gate を回避することはできません。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a missing unstable attribute on `llvm_ir!`.
    pub(in crate::typeck::driver) fn llvm_ir_unstable_annotation_missing(
        span: Span,
        function: Option<String>,
    ) -> Self {
        let message =
            "`llvm_ir!` は `@unstable(\"llvm_ir\")` による明示 opt-in が必須です。".to_string();
        Self {
            kind: TypecheckViolationKind::NativeLlvmIrUnstableAnnotationMissing,
            code: "native.llvm_ir.unstable_annotation_missing",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "native 構文の使用事実から判定するため、属性を省略して feature gate を回避することはできません。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an unknown or duplicate unstable attribute for a native escape hatch.
    pub(in crate::typeck::driver) fn native_unstable_annotation_invalid(
        span: Span,
        function: Option<String>,
        detail: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeUnstableAnnotationInvalid,
            code: "native.unstable.annotation_invalid",
            message: format!("native escape hatch の `@unstable` 属性が不正です: {detail}"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "許可される値は `inline_asm` と `llvm_ir` で、同じ値は1回だけ指定できます。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an invalid target cfg predicate on a native escape hatch.
    pub(in crate::typeck::driver) fn native_target_cfg_invalid(
        span: Span,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeTargetCfgInvalid,
            code: "native.target_cfg.invalid",
            message: "native escape hatch の `@cfg` は `target_arch` / `target_os` / `target_family` のいずれかを指定する必要があります。".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "例: `@cfg(target_arch: \"x86_64\")`。feature flag など無関係な cfg は target 制約の代わりになりません。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic when a native escape hatch's cfg does not match the compilation target.
    pub(in crate::typeck::driver) fn native_target_cfg_unsupported(
        span: Span,
        function: Option<String>,
        expected: String,
        actual: String,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeTargetCfgUnsupported,
            code: "native.target_cfg.unsupported",
            message: format!(
                "native escape hatch の target cfg `{expected}` はコンパイル対象 `{actual}` と一致しません。"
            ),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "対象ターゲット用の実装へ切り替えるか、対応するポリフィルを用意してください。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn native_wasm_unsupported(
        span: Span,
        construct: &str,
        code: &'static str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeTargetCfgUnsupported,
            code,
            message: format!("`{construct}` はWasmターゲットで利用できません。"),
            span: Some(span),
            notes: Vec::new(),
            capability: None,
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn native_unsafe_required(span: Span, construct: &str) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeUnsafeRequired,
            code: "native.unsafe_required",
            message: format!("`{construct}` を `unsafe` 式または `unsafe {{ ... }}` で囲んでください。"),
            span: Some(span),
            notes: Vec::new(),
            capability: None,
            function: None,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an invalid `inline_asm` type.
    pub(in crate::typeck::driver) fn inline_asm_invalid_type(
        span: Span,
        ty_label: String,
        function: Option<String>,
    ) -> Self {
        let message = format!(
            "`inline_asm` の型 `{}` は ABI 安全/Copy 制約に違反しています。",
            ty_label
        );
        Self {
            kind: TypecheckViolationKind::NativeInlineAsmInvalidType,
            code: "native.inline_asm.invalid_type",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "Int/UInt/Float/Bool/Char/Unit と Ptr/&T、それらのみで構成される Tuple のみ許可されます。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic when an `inline_asm` output is not a writable place expression.
    pub(in crate::typeck::driver) fn inline_asm_output_invalid(
        span: Span,
        function: Option<String>,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::NativeInlineAsmOutputInvalid,
            code: "native.inline_asm.output_invalid",
            message: "`inline_asm` outputには書き込み可能な変数か配列要素が必要です。"
                .to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "`var` の変数か、代入で書き込める配列・sliceの要素を指定してください。タプル要素とrecordのfieldは書き込めません。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an invalid `llvm_ir!` type.
    pub(in crate::typeck::driver) fn llvm_ir_invalid_type(
        span: Span,
        ty_label: String,
        function: Option<String>,
    ) -> Self {
        let message = format!(
            "`llvm_ir!` の型 `{}` は ABI 安全/Copy 制約に違反しています。",
            ty_label
        );
        Self {
            kind: TypecheckViolationKind::NativeLlvmIrInvalidType,
            code: "native.llvm_ir.invalid_type",
            message,
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "Int/UInt/Float/Bool/Char/Unit と Ptr/&T、それらのみで構成される Tuple のみ許可されます。",
            )],
            capability: None,
            function,
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a direct extern call boundary violation.
    pub(in crate::typeck::driver) fn ffi_call_boundary(
        span: Span,
        function: &str,
        code: &'static str,
        message: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FfiCallBoundary,
            code,
            message: format!("{message} (`{function}`)"),
            span: Some(span),
            notes: Vec::new(),
            capability: Some("ffi".to_string()),
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// 外部宣言のリンク名を解決できない場合の診断を作る。
    pub(in crate::typeck::driver) fn ffi_contract_symbol_missing(
        span: Span,
        function: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FfiContractSymbolMissing,
            code: "ffi.contract.symbol_missing",
            message: "extern 宣言のリンク名を解決できません".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{function}` に空でない `@link_name(\"...\")` を指定してください。",
            ))],
            capability: None,
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for an unsupported extern ABI.
    pub(in crate::typeck::driver) fn ffi_contract_unsupported_abi(
        span: Span,
        function: &str,
        abi: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FfiContractUnsupportedAbi,
            code: "ffi.contract.unsupported_abi",
            message: "extern ABI がターゲットで未対応です".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{function}` の ABI \"{abi}\" は未対応です。extern \"C\" または \"system\" を使用してください。"
            ))],
            capability: None,
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// 外部宣言が非公開の列挙型の表現を直接受け渡すことを拒否する。
    pub(in crate::typeck::driver) fn ffi_contract_private_representation(
        span: Span,
        function: &str,
        ty: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FfiContractPrivateRepresentation,
            code: "ffi.contract.private_representation",
            message: format!("外部宣言には非公開の列挙型を含む型 `{ty}` を指定できません"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "ABIに対応する入力型を使い、定義元の公開APIで値を変換してください。",
            )],
            capability: None,
            function: Some(function.to_owned()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    pub(in crate::typeck::driver) fn ffi_contract_sequence_layout_required(
        span: Span,
        function: &str,
        ty: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::FfiContractSequenceLayoutRequired,
            code: "ffi.contract.sequence_layout_required",
            message: format!("外部宣言の型 `{ty}` には配列・スライスの C ABI 配置を指定する必要があります"),
            span: Some(span),
            notes: vec![ViolationNote::plain(
                "C 側の署名に対応するポインタと要素数を明示し、バッファの所有者と借用の範囲を指定してください。",
            )],
            capability: None,
            function: Some(function.to_owned()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a variadic declaration with an invalid ABI.
    pub(in crate::typeck::driver) fn varargs_invalid_abi(
        span: Span,
        function: &str,
        abi: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::VarargsInvalidAbi,
            code: "ffi.varargs.invalid_abi",
            message: "可変長引数は extern \"C\" でのみ使用できます".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{function}` は ABI \"{abi}\" で宣言されています。"
            ))],
            capability: None,
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }

    /// Builds a diagnostic for a variadic declaration missing fixed parameters.
    pub(in crate::typeck::driver) fn varargs_missing_fixed_param(
        span: Span,
        function: &str,
    ) -> Self {
        Self {
            kind: TypecheckViolationKind::VarargsMissingFixedParam,
            code: "ffi.varargs.missing_fixed_param",
            message: "可変長引数の前に固定引数が必要です".to_string(),
            span: Some(span),
            notes: vec![ViolationNote::plain(format!(
                "`{function}` の可変長引数に最低 1 つの固定引数を指定してください。"
            ))],
            capability: None,
            function: Some(function.to_string()),
            expected: None,
            recover: None,
            iterator_stage: None,
            capability_mismatch: None,
            pattern_missing_variants: None,
            pattern_missing_ranges: None,
            pattern_range: None,
        }
    }
}
