//! Registry of diagnostic messages defined by the language specification.
//!
//! Collects diagnostic codes and display messages for language rules enforced by the
//! parser, type checker, and other frontend stages.
//! See [`find_language_message`] and [`language_messages`].

use crate::diagnostic::DiagnosticSeverity;

/// Definition of a language diagnostic message.
///
/// An immutable record containing the diagnostic code, display text, and severity.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::messages::find_language_message;
/// let message = find_language_message("parser.rec.invalid_form").expect("message exists");
/// assert_eq!(message.code, "parser.rec.invalid_form");
/// ```
///
/// # Notes
///
/// - Borrows the result from the static registry.
/// - The `code`, `title`, and `message` fields are all `'static` strings.
/// - The shared registry can be read concurrently.
///
/// Update the registry definition to change a message.
#[derive(Debug, Clone)]
pub struct LanguageDiagnosticMessage {
    /// The diagnostic code, such as `parser.rec.invalid_form`.
    pub code: &'static str,
    /// A short title for display.
    pub title: &'static str,
    /// The detailed message.
    pub message: &'static str,
    /// The diagnostic severity.
    pub severity: DiagnosticSeverity,
}

/// Looks up the language message for a diagnostic code.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::messages::find_language_message;
/// assert!(find_language_message("parser.rec.invalid_form").is_some());
/// assert!(find_language_message("parser.unknown.code").is_none());
/// ```
///
/// # Notes
///
/// - Borrows the result from the static registry.
/// - The returned reference has a `'static` lifetime.
/// - The shared registry can be read concurrently.
///
/// Lookup uses a linear search.
pub fn find_language_message(code: &str) -> Option<&'static LanguageDiagnosticMessage> {
    language_messages().iter().find(|entry| entry.code == code)
}

/// Returns the language diagnostic message registry.
///
/// # Examples
///
/// ```
/// use reml_syntax::diagnostic::messages::language_messages;
/// assert!(language_messages()
///     .iter()
///     .any(|entry| entry.code == "parser.rec.invalid_form"));
/// ```
///
/// # Notes
///
/// - Borrows the result from the static registry.
/// - The returned slice has a `'static` lifetime.
/// - The shared registry can be read concurrently.
///
/// Order is unspecified and may change.
pub fn language_messages() -> &'static [LanguageDiagnosticMessage] {
    static REGISTRY: &[LanguageDiagnosticMessage] = &[
        LanguageDiagnosticMessage {
            code: "parser.rec.invalid_form",
            title: "`rec` の形式が不正です",
            message: "`rec <ident>` の形式のみ受理されます。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "parser.rec.unsupported_position",
            title: "`rec` の位置が不正です",
            message: "`rec` は代入対象として使用できません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "parser.lambda.param_missing",
            title: "ラムダ引数がありません",
            message: "ラムダ式には 1 つ以上の引数を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "typeck.lambda.capture_unsupported",
            title: "キャプチャ付きラムダは未実装です",
            message: "ラムダが外側の束縛を参照しています。引数で明示してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "typeck.lambda.capture_mut_unsupported",
            title: "可変キャプチャは未実装です",
            message: "ラムダ内で外側の束縛を更新しています。引数で明示してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "typeck.rec.unresolved_ident",
            title: "`rec` 参照が未解決です",
            message: "`rec <ident>` の参照先が見つかりません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.unresolved_ident",
            title: "型参照が未解決です",
            message: "型名に対応する `type` 宣言が見つかりません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.generic_arity_mismatch",
            title: "型コンストラクタの型引数数が一致しません",
            message: "型コンストラクタへ指定した型引数の数が期待と一致しません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.union.unsupported",
            title: "無名 union 型は未対応です",
            message: "この無名 union 型は現在の型検査で扱えません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.alias.cycle",
            title: "型エイリアスが循環参照しています",
            message: "型エイリアスの循環参照が検出されました。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.alias.expansion_limit",
            title: "型エイリアスの展開上限に達しました",
            message: "型エイリアスの展開が上限に達しました。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.sum.constructor_arity_mismatch",
            title: "合成型コンストラクタの引数数が一致しません",
            message: "合成型コンストラクタへ渡した引数の数が期待と一致しません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "parser.ident.reserved_keyword",
            title: "予約語を識別子に使用できません",
            message: "予約語は識別子として使用できません。別の名前に変更してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "parser.literal.char_escape_invalid",
            title: "文字リテラルのエスケープが不正です",
            message: "文字リテラルのエスケープ表記が無効です。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.must_await",
            title: "未 await の Future/Task が破棄されました",
            message: "戻り値の Future/Task は await してください。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.must_use",
            title: "使用が必要な戻り値が破棄されました",
            message: "値を使用するか、意図的な破棄を `let _ = expr` で明示してください。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "stdlib.field.deprecated",
            title: "標準ライブラリのfield名が非推奨です",
            message: "診断に示された正準field名へ置換してください。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "api.deprecated_alias",
            title: "標準ライブラリの互換表記が非推奨です",
            message: "診断に示された正準名を使用してください。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.no_panic",
            title: "no_panic契約に違反しています",
            message: "panic effectまたは未証明calleeをno_panic関数から除去してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.async_free",
            title: "async_free契約に違反しています",
            message: "io.async effectをasync_free関数から除去してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.no_blocking",
            title: "no_blocking契約に違反しています",
            message: "io.blocking effectをno_blocking関数から除去してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.no_timer",
            title: "no_timer契約に違反しています",
            message: "io.timer effectをno_timer関数から除去してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.contract.attribute_unsupported",
            title: "安全属性はまだ検証できません",
            message: "未実装の安全属性を保証として使用できません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.lint.expect_in_release",
            title: "release profileでexpectが使用されています",
            message: "Option/Resultを明示処理し、panic依存を除去してください。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "effects.declaration.metadata_invalid",
            title: "effect宣言のstage/realmが不正です",
            message: "@effect_stageと@effect_realmを正規形式でペア指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "migration.try_block.intermediate",
            title: "途中の操作から失敗を伝播します",
            message: "結果を保持するには `keep let`、回復するには `match` を使用してください。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.empty_block",
            title: "伝播する操作がありません",
            message: "通常のブロックにできます。",
            severity: DiagnosticSeverity::Warning,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.mixed_paths",
            title: "経路ごとに伝播の有無が異なります",
            message: "各経路で `try` の位置を明記してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.ambiguous",
            title: "伝播する型を決められません",
            message: "右辺の型を確定するか、保持する宣言にしてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.unused_success",
            title: "伝播後の成功値が使われていません",
            message: "変数で受けるか、`let _ =` を明記してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.keep_outside",
            title: "保持宣言が自動伝播範囲の外にあります",
            message: "通常の `let` または `var` を使用してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.operand_invalid",
            title: "`?` のoperand型が不正です",
            message: "`?` は Option または Result にだけ適用できます。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.outside_boundary",
            title: "`?` の伝播先がありません",
            message: "OptionまたはResultを返す関数・ラムダの内側で使用してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.return_container_incompatible",
            title: "`?` の失敗形と戻り値containerが一致しません",
            message: "OptionはOptionへ、ResultはResultへ伝播してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "type.propagate.error_type_incompatible",
            title: "`?` で伝播するerror型が一致しません",
            message: "map_err等でerror型を明示変換してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "effects.syntax.experimental_feature_required",
            title: "代数的効果構文には実験フラグが必要です",
            message:
                "`effect` / `handler` / `perform` / `handle` / `resume` を使うには experimental effects を有効にしてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.missing_effect",
            title: "inline asm に native 効果が必要です",
            message: "asm を使用する関数へ !{native} を宣言してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.missing_effect",
            title: "LLVM IR 埋め込みに native 効果が必要です",
            message: "llvm_ir! を使用する関数へ !{native} を宣言してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.missing_cfg",
            title: "inline asm に target cfg が必要です",
            message: "asm を対象targetへ限定する @cfg を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.missing_cfg",
            title: "LLVM IR 埋め込みに target cfg が必要です",
            message: "llvm_ir! を対象targetへ限定する @cfg を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.unstable_annotation_missing",
            title: "inline asm の unstable opt-in がありません",
            message: "asm を使用する関数へ @unstable(\"asm\") を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.unstable_annotation_missing",
            title: "LLVM IR 埋め込みの unstable opt-in がありません",
            message: "llvm_ir! を使用する関数へ @unstable(\"llvm_ir\") を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.target_cfg.invalid",
            title: "native target cfg が不正です",
            message: "target_arch、target_os、target_family のいずれかを文字列値で指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.target_cfg.unsupported",
            title: "native target cfg がcompile targetと一致しません",
            message: "native構文の @cfg を実際のcompile targetと一致させてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.capability.denied",
            title: "native Capabilityが許可されていません",
            message: "使用するnative機能のCapabilityを明示的に許可してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.const_operand",
            title: "constのオペランドがコンパイル時に決まりません",
            message: "constを外して値で渡してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.duplicate_name",
            title: "asm式の名前が重複しています",
            message: "オペランド、結果、作業用のレジスタに別の名前を付けてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.modifier",
            title: "レジスタの種類に合わない修飾です",
            message: "レジスタの種類に合う修飾を使ってください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.named_label",
            title: "asm式で名前付きのラベルは使えません",
            message: "`1:` のような数字のラベルと、`1b`、`1f` を使ってください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.operand_type",
            title: "asm式に渡せない型です",
            message: "整数、浮動小数点数、ポインタのいずれかを渡してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.option",
            title: "asm式の知らない指定です",
            message: "pure、nomem、preserves_flags、alignstackのいずれかを使ってください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.place",
            title: "asm式に渡せない場所です",
            message: "memには変数か配列の要素、varとvar memにはvarの変数か代入できる配列の要素を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.pure_memory_write",
            title: "メモリに書き込むasm式にpureを指定しています",
            message: "`pure` を外すか、結果で値を返してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.pure_without_result",
            title: "結果のないasm式にpureは指定できません",
            message: "結果かvarのオペランドを書くか、pureを取り除いてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.reference",
            title: "命令文の$の後に名前がありません",
            message: "名前で書いてください。$の文字は$$と書きます。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.register_conflict",
            title: "asm式の固定レジスタが重複しています",
            message: "別のレジスタを指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.result_shadows",
            title: "asm式の結果が見えている変数と同じ名前です",
            message: "別の名前にしてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.retired_syntax",
            title: "inline_asmは廃止しました",
            message: "`asm` 式で書いてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.target_unsupported",
            title: "この対象では命令文から名前を参照できません",
            message: "固定レジスタだけで書いてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.unknown_name",
            title: "命令文の名前が見つかりません",
            message: "見えている変数かオペランドの名前を書いてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.unused_operand",
            title: "命令文で使っていないオペランドです",
            message: "取り除くか、命令文で使ってください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.unsafe_required",
            title: "native構文にはunsafeブロックが必要です",
            message: "native構文をunsafeブロック内に移動してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "target.wasm.asm_unsupported",
            title: "Wasmターゲットではinline asmを利用できません",
            message: "Wasmで利用できる処理を条件付きコンパイルで選んでください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "target.wasm.llvm_ir_unsupported",
            title: "WasmターゲットではLLVM IRを埋め込めません",
            message: "Wasmで利用できる処理を条件付きコンパイルで選んでください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.unstable.disabled",
            title: "native unstable機能が無効です",
            message: "native embeddingを生成できるcompiler featureが無効です。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.unstable.annotation_invalid",
            title: "native unstable属性が不正です",
            message: "既知のnative unstable kindを重複なしで指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.typed_contract_missing",
            title: "inline asm の型付きABI契約がありません",
            message: "すべてのinline asm operandへ型付きABI契約を付与してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.writeback_mismatch",
            title: "inline asm outputのwriteback契約が一致しません",
            message: "output ABI型とscalar・pointer・reference・aggregate writeback方式を一致させてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.output_invalid",
            title: "inline asm outputが書き込み可能ではありません",
            message: "outputにはmutableな変数または書き込み可能なplace式を指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.alignment_unresolved",
            title: "inline asm outputのalignmentを解決できません",
            message: "target data layoutで定義されたABI alignmentを使用してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.reserved_register",
            title: "inline asmで予約レジスタを使用できません",
            message: "stack pointerなどtargetが予約するレジスタをoperandやclobberに指定しないでください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.typed_contract_missing",
            title: "LLVM IR 埋め込みの型付きABI契約がありません",
            message: "LLVM IRのoperandとresultへ型付きABI契約を付与してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.operand_type_mismatch",
            title: "LLVM IR operand型が一致しません",
            message: "placeholderが要求するLLVM型と入力operandのABI型を一致させてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.result_type_mismatch",
            title: "LLVM IR result型が一致しません",
            message: "LLVM instructionの結果型と宣言したnative ABI結果型を一致させてください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.module_directive_forbidden",
            title: "LLVM IR module directiveは使用できません",
            message: "llvm_ir!には関数内の許可済みstraight-line命令だけを指定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.symbol_escape_forbidden",
            title: "LLVM IRから外部symbolへアクセスできません",
            message: "llvm_ir!の初期subsetではglobal・function・intrinsic symbol参照を使用できません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.control_flow_forbidden",
            title: "LLVM IR control flowは使用できません",
            message: "llvm_ir!の初期subsetは単一関数内のstraight-line命令に限定されます。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.opcode_unsupported",
            title: "LLVM IR opcodeはサポートされていません",
            message: "許可済みの算術・bitwise・比較・conversion命令を使用してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.ssa_definition_invalid",
            title: "LLVM IR SSA定義が不正です",
            message: "各命令の結果を有効なローカルSSA名へ束縛してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.ssa_definition_duplicate",
            title: "LLVM IR SSA定義が重複しています",
            message: "llvm_ir! fragment内でSSA名を一度だけ定義してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm_ir.ssa_undefined",
            title: "LLVM IR SSA参照が未定義です",
            message: "SSA値は使用前に同じfragment内で定義してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm.verification_failed",
            title: "LLVM正式検証に失敗しました",
            message: "pre/post optimization verifierまたはobject emissionに失敗したため成果物を発行しません。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm.toolchain.missing",
            title: "LLVM toolchainが見つかりません",
            message: "native embeddingには対応するoptとllcを設定してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.llvm.toolchain.version_unsupported",
            title: "LLVM toolchain versionが未対応です",
            message: "native embeddingが固定するLLVM major versionを使用してください。",
            severity: DiagnosticSeverity::Error,
        },
        LanguageDiagnosticMessage {
            code: "native.asm.invalid_constraint",
            title: "inline asm constraintがtargetで無効です",
            message: "compile targetでサポートされるconstraintまたはregisterを指定してください。",
            severity: DiagnosticSeverity::Error,
        },
    ];
    REGISTRY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_contains_language_codes() {
        assert!(find_language_message("parser.rec.invalid_form").is_some());
        assert!(find_language_message("parser.rec.unsupported_position").is_some());
        assert!(find_language_message("parser.lambda.param_missing").is_some());
        assert!(find_language_message("typeck.lambda.capture_unsupported").is_some());
        assert!(find_language_message("typeck.lambda.capture_mut_unsupported").is_some());
        assert!(find_language_message("typeck.rec.unresolved_ident").is_some());
        assert!(find_language_message("type.unresolved_ident").is_some());
        assert!(find_language_message("type.generic_arity_mismatch").is_some());
        assert!(find_language_message("type.alias.cycle").is_some());
        assert!(find_language_message("type.alias.expansion_limit").is_some());
        assert!(find_language_message("type.sum.constructor_arity_mismatch").is_some());
        assert!(find_language_message("parser.ident.reserved_keyword").is_some());
        assert!(find_language_message("parser.literal.char_escape_invalid").is_some());
        assert!(find_language_message("effects.contract.must_await").is_some());
        assert!(find_language_message("stdlib.field.deprecated").is_some());
        assert!(find_language_message("effects.syntax.experimental_feature_required").is_some());
        for code in [
            "native.asm.missing_effect",
            "native.llvm_ir.missing_effect",
            "native.asm.missing_cfg",
            "native.llvm_ir.missing_cfg",
            "native.asm.unstable_annotation_missing",
            "native.llvm_ir.unstable_annotation_missing",
            "native.target_cfg.invalid",
            "native.target_cfg.unsupported",
            "native.capability.denied",
            "native.unstable.disabled",
            "native.unstable.annotation_invalid",
            "native.asm.typed_contract_missing",
            "native.asm.writeback_mismatch",
            "native.asm.output_invalid",
            "native.asm.alignment_unresolved",
            "native.asm.reserved_register",
            "native.asm.register_conflict",
            "native.llvm_ir.typed_contract_missing",
            "native.llvm_ir.operand_type_mismatch",
            "native.llvm_ir.result_type_mismatch",
            "native.llvm_ir.module_directive_forbidden",
            "native.llvm_ir.symbol_escape_forbidden",
            "native.llvm_ir.control_flow_forbidden",
            "native.llvm_ir.opcode_unsupported",
            "native.llvm_ir.ssa_definition_invalid",
            "native.llvm_ir.ssa_definition_duplicate",
            "native.llvm_ir.ssa_undefined",
            "native.llvm.verification_failed",
            "native.llvm.toolchain.missing",
            "native.llvm.toolchain.version_unsupported",
            "native.asm.invalid_constraint",
        ] {
            assert!(find_language_message(code).is_some(), "missing {code}");
        }
    }
}
