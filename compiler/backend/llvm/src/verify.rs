//! Verification and audit log generation for the LLVM backend.
//!
//! Accepts a [`ModuleIr`] and collects diagnostics in the basic `std.errors.diagnostic` vocabulary,
//! along with `std.system.audit`-style entries, into a [`VerificationResult`].
//! Target-specific and toolchain diagnostics are handled at the `std.system.diagnostics` layer.

use std::collections::{HashMap, HashSet};

use crate::codegen::ModuleIr;
use crate::intrinsics::IntrinsicStatus;
use crate::target_diagnostics::TargetDiagnosticEmitter;
use crate::target_machine::Triple;
use crate::unstable::UnstableStatus;
use reml_contracts::execution::{runtime_symbol_target_class, RuntimeSymbolTargetClass};
use serde_json::Value;

/// One diagnostic record.
///
/// Internal backend representation intended for conversion to the minimal `std.errors.diagnostic` vocabulary.
#[derive(Clone, Debug)]
pub struct Diagnostic {
    /// Diagnostic domain.
    pub domain: String,
    /// Diagnostic code.
    pub code: String,
    /// Human-readable description.
    pub message: String,
    /// Extension fields containing additional metadata.
    pub extensions: HashMap<String, String>,
}

impl Diagnostic {
    /// Creates a diagnostic record.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::Diagnostic;
    ///
    /// let diag = Diagnostic::new("internal.backend", "llvm.module.empty", "The module is empty.");
    /// assert_eq!(diag.domain, "internal.backend");
    /// ```
    pub fn new(
        domain: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            domain: domain.into(),
            code: code.into(),
            message: message.into(),
            extensions: HashMap::new(),
        }
    }

    /// Adds extension metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::Diagnostic;
    ///
    /// let diag = Diagnostic::new("internal.backend", "llvm.module.empty", "The module is empty.")
    ///     .with_extension("backend", "rust");
    /// assert_eq!(diag.extensions.get("backend").unwrap(), "rust");
    /// ```
    ///
    /// # Notes
    ///
    /// - Replaces any existing value with the same key.
    pub fn with_extension(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.extensions.insert(key.into(), value.into());
        self
    }
}

/// One audit log entry.
#[derive(Clone, Debug)]
pub struct AuditEntry {
    /// Key identifying the audited item.
    pub key: String,
    /// Value recorded for the item.
    pub value: String,
}

impl AuditEntry {
    /// Creates an audit log entry.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::AuditEntry;
    ///
    /// let entry = AuditEntry::new("audit.module", "demo");
    /// assert_eq!(entry.key, "audit.module");
    /// ```
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
        }
    }
}

/// Audit log.
///
/// Internal backend representation intended for the event and metadata surface of `std.system.audit`.
#[derive(Clone, Debug, Default)]
pub struct AuditLog {
    /// Recorded audit entries.
    pub entries: Vec<AuditEntry>,
}

impl AuditLog {
    /// Creates an empty audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::AuditLog;
    ///
    /// let log = AuditLog::new();
    /// assert!(log.entries.is_empty());
    /// ```
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Records a string in the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::AuditLog;
    ///
    /// let mut log = AuditLog::new();
    /// log.record("audit.module", "demo");
    /// assert_eq!(log.entries.len(), 1);
    /// ```
    pub fn record(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.push(AuditEntry::new(key, value));
    }

    /// Records a JSON value in the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::AuditLog;
    /// use serde_json::json;
    ///
    /// let mut log = AuditLog::new();
    /// log.record_value("audit.flags", &json!({ "enabled": true }));
    /// assert_eq!(log.entries.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - If conversion to JSON fails, records the value using `Debug` formatting.
    pub fn record_value(&mut self, key: impl Into<String>, value: &Value) {
        let serialized = serde_json::to_string(value).unwrap_or_else(|_| format!("{:?}", value));
        self.record(key, serialized);
    }
}

/// Verification result.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{AuditLog, Diagnostic, VerificationResult};
///
/// let result = VerificationResult {
///     passed: true,
///     diagnostics: vec![Diagnostic::new("internal.backend", "example", "Example verification message.")],
///     audit_log: AuditLog::new(),
/// };
/// assert!(result.passed);
/// ```
#[derive(Clone, Debug)]
pub struct VerificationResult {
    /// `true` if verification passed.
    pub passed: bool,
    /// Diagnostics produced during verification.
    pub diagnostics: Vec<Diagnostic>,
    /// Audit data collected during verification.
    pub audit_log: AuditLog,
}

/// Verifier for the LLVM backend.
///
/// Extracts information from [`ModuleIr`] for `std.errors.diagnostic`, `std.system.diagnostics`,
/// and `std.system.audit` and collects it in a [`VerificationResult`].
#[derive(Clone, Debug, Default)]
pub struct Verifier;

impl Verifier {
    /// Creates a verifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::Verifier;
    ///
    /// let verifier = Verifier::new();
    /// let _ = verifier;
    /// ```
    pub fn new() -> Self {
        Self
    }

    /// Verifies a `ModuleIr` and returns the result.
    ///
    /// Checks target settings, type layouts, inline assembly, and LLVM IR for consistency
    /// and records audit data for `std.system.runtime`, `std.system.inspect`, and `std.system.audit`.
    ///
    /// # Examples
    ///
    /// ```text
    /// TODO: Add a simple doctest once constructing a ModuleIr is less involved.
    /// ```
    pub fn verify_module(&self, module: &ModuleIr) -> VerificationResult {
        let mut diagnostics = Vec::new();
        for lowering in module
            .lowering_diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.publish_blocking)
        {
            let mut diagnostic =
                Diagnostic::new("Backend", lowering.code.clone(), lowering.message.clone())
                    .with_extension("backend", "rust")
                    .with_extension(
                        "lowering.recovery_generated",
                        lowering.recovery_generated.to_string(),
                    )
                    .with_extension(
                        "lowering.publish_blocking",
                        lowering.publish_blocking.to_string(),
                    );
            if let Some(function) = &lowering.function {
                diagnostic = diagnostic.with_extension("mir.function", function.clone());
            }
            if let Some(expr_id) = lowering.expr_id {
                diagnostic = diagnostic.with_extension("mir.expr_id", expr_id.to_string());
            }
            if let Some(span) = lowering.source_span {
                diagnostic = diagnostic
                    .with_extension("source.start", span.start.to_string())
                    .with_extension("source.end", span.end.to_string());
            }
            if let Some(expected) = &lowering.expected_type {
                diagnostic = diagnostic.with_extension("type.expected", expected.clone());
            }
            if let Some(actual) = &lowering.actual_type {
                diagnostic = diagnostic.with_extension("type.actual", actual.clone());
            }
            diagnostics.push(diagnostic);
        }
        let target_report = TargetDiagnosticEmitter::new(module.target_context.clone())
            .emit_for_machine(&module.target);
        if module.functions.is_empty() {
            diagnostics.push(
                Diagnostic::new(
                    "Backend",
                    "llvm.module.empty",
                    "LLVM モジュールに関数が含まれていません。",
                )
                .with_extension("backend", "rust"),
            );
        }
        if module.target.data_layout.description.is_empty() {
            diagnostics.push(
                Diagnostic::new(
                    "Backend",
                    "target.datalayout.missing",
                    "TargetMachine の DataLayout が不正です。",
                )
                .with_extension("backend", "rust"),
            );
        }
        for func in &module.functions {
            // LLVM array types can have size zero while retaining their element alignment.
            let zero_size_is_valid =
                func.layout.description == "void" || func.layout.description.starts_with('[');
            if func.layout.size == 0 && !zero_size_is_valid {
                diagnostics.push(
                    Diagnostic::new(
                        "Backend",
                        "type.layout.invalid",
                        format!("関数 {} のレイアウトが不正です。", func.name),
                    )
                    .with_extension("backend", "rust"),
                );
            }
        }
        for target_diag in target_report.diagnostics {
            diagnostics.push(
                Diagnostic::new("Target", target_diag.code, target_diag.message)
                    .with_extension(
                        "target",
                        serde_json::to_string(&target_diag.extension)
                            .unwrap_or_else(|_| format!("{:?}", target_diag.extension)),
                    )
                    .with_extension("backend", "rust"),
            );
        }
        if module.target.is_wasm() {
            for declaration in &module.llvm_decls {
                // この一覧にはコンストラクターなどの定義も含まれる。
                let Some(symbol) = declaration
                    .trim_start()
                    .strip_prefix("declare ")
                    .and_then(|declaration| declaration.split_once('@'))
                    .and_then(|(_, rest)| rest.split_once('(').map(|(symbol, _)| symbol))
                    .map(|symbol| symbol.trim_matches('"'))
                else {
                    continue;
                };
                let class = runtime_symbol_target_class(symbol);
                if class.is_none() && is_reml_constructor_declaration(symbol) {
                    continue;
                }
                if class.is_none()
                    && !module.llvm_functions.iter().any(|function| {
                        let ir = function.describe();
                        ir.contains(&format!("@{symbol}("))
                            || ir.contains(&format!("@\"{symbol}\"("))
                    })
                {
                    // Identifier resolution can retain unused constructor declarations.
                    // Only a referenced unknown declaration forms a native FFI edge.
                    continue;
                }
                let diagnostic_code =
                    wasm_external_symbol_diagnostic(symbol, &module.target.triple);
                let unavailable_package = match diagnostic_code {
                    Some(code @ "official.parse.unsupported_target") => {
                        Some((code, "reml-official-parse"))
                    }
                    Some(code @ "official.text.unsupported_target") => {
                        Some((code, "reml-official-text"))
                    }
                    _ => None,
                };
                if let Some((code, package)) = unavailable_package {
                    diagnostics.push(
                        Diagnostic::new(
                            "Target",
                            code,
                            format!("このWasmターゲットには {package} の実装がありません。"),
                        )
                        .with_extension("ffi.symbol", symbol)
                        .with_extension("target.triple", module.target.triple.as_str()),
                    );
                    continue;
                }
                if diagnostic_code == Some("target.wasm.native_ffi_unsupported") {
                    diagnostics.push(
                        Diagnostic::new(
                            "Target",
                            "target.wasm.native_ffi_unsupported",
                            format!(
                                "native or unclassified external symbol `{symbol}` is unavailable for this Wasm target"
                            ),
                        )
                        .with_extension("ffi.symbol", symbol)
                        .with_extension("target.triple", module.target.triple.as_str()),
                    );
                    continue;
                }
                if diagnostic_code == Some("target.wasm.runtime_symbol_unavailable") {
                    diagnostics.push(
                        Diagnostic::new(
                            "Target",
                            "target.wasm.runtime_symbol_unavailable",
                            format!(
                                "runtime symbol `{symbol}` is unavailable for this Wasm target"
                            ),
                        )
                        .with_extension("runtime.symbol", symbol)
                        .with_extension(
                            "runtime.target_class",
                            class
                                .map(|value| format!("{value:?}"))
                                .unwrap_or_else(|| "unclassified".into()),
                        )
                        .with_extension("target.triple", module.target.triple.as_str()),
                    );
                }
            }
        }
        let mut audit = AuditLog::new();
        audit.record("audit.source", format!("opt.verify {}", module.name));
        audit.record("backend.triple", module.target.triple.to_string());
        audit.record("backend.abi", module.target.backend_abi().to_string());
        audit.record(
            "backend.datalayout",
            module.target.data_layout.description.clone(),
        );
        audit.record(
            "backend.reloc_model",
            format!("{:?}", module.target.reloc_model),
        );
        audit.record("audit.target", module.target.describe());
        audit.record("audit.module", module.name.clone());
        audit.record("compiler.name", "reml-llvm-backend");
        audit.record("compiler.version", env!("CARGO_PKG_VERSION"));
        audit.record("native.llvm.required_major", "19");
        audit.record(
            "backend.opt_level",
            format!("{:?}", module.target.opt_level),
        );
        for entry in target_report.audit {
            audit.record_value(entry.key, &entry.value);
        }
        for (key, value) in module.bridge_metadata.audit_entries() {
            audit.record(key, value);
        }
        for intrinsic in &module.intrinsic_uses {
            audit.record("native.intrinsic.used", intrinsic.name.clone());
            audit.record("intrinsic.name", intrinsic.name.clone());
            audit.record("intrinsic.signature", intrinsic.signature.render());
            if intrinsic.status == IntrinsicStatus::Polyfill {
                audit.record("native.intrinsic.polyfill", intrinsic.name.clone());
            }
            if intrinsic.status == IntrinsicStatus::SignatureMismatch {
                let mut diagnostic = Diagnostic::new(
                    "Native",
                    "native.intrinsic.signature_mismatch",
                    format!(
                        "intrinsic `{}` のシグネチャが一致しません。",
                        intrinsic.name
                    ),
                )
                .with_extension("intrinsic.name", intrinsic.name.clone())
                .with_extension("intrinsic.signature", intrinsic.signature.render());
                if let Some(expected) = intrinsic.expected.as_ref() {
                    diagnostic = diagnostic.with_extension("intrinsic.expected", expected.render());
                }
                diagnostics.push(diagnostic);
            }
        }
        for unstable in &module.unstable_uses {
            audit.record("native.intrinsic.unstable_used", unstable.describe());
            if module.target.is_wasm() {
                diagnostics.push(
                    Diagnostic::new(
                        "Target",
                        wasm_unstable_diagnostic_code(&unstable.kind),
                        format!(
                            "unstable feature `{}` is unavailable for Wasm targets",
                            unstable.describe()
                        ),
                    )
                    .with_extension("target.triple", module.target.triple.as_str())
                    .with_extension("unstable.function", unstable.function.clone())
                    .with_extension("unstable.kind", unstable.kind.as_label()),
                );
            }
            if !unstable.annotation_present {
                let code = match &unstable.kind {
                    crate::unstable::UnstableKind::Asm => "native.asm.unstable_annotation_missing",
                    crate::unstable::UnstableKind::LlvmIr => {
                        "native.llvm_ir.unstable_annotation_missing"
                    }
                };
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        code,
                        format!(
                            "unstable 機能 `{}` には対応する `@unstable` 属性が必要です。",
                            unstable.describe()
                        ),
                    )
                    .with_extension("unstable.function", unstable.function.clone())
                    .with_extension("unstable.kind", unstable.kind.as_label()),
                );
            }
            if unstable.status == UnstableStatus::Disabled {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.unstable.disabled",
                        format!(
                            "unstable 機能 `{}` は feature \"native-unstable\" が必要です。",
                            unstable.describe()
                        ),
                    )
                    .with_extension("unstable.function", unstable.function.clone())
                    .with_extension("unstable.kind", unstable.kind.as_label()),
                );
            }
        }
        for asm in &module.asm_uses {
            let diagnostic_start = diagnostics.len();
            audit.record_value("native.asm.used", &Value::Bool(true));
            audit.record("native.asm.expr_id", asm.expr_id.to_string());
            if let Some((start, end)) = asm.source_span {
                audit.record("native.asm.source_span", format!("{start}:{end}"));
            }
            audit.record("asm.template_hash", asm.template_hash.clone());
            audit.record(
                "asm.output_alignments",
                serde_json::to_string(&asm.output_alignments)
                    .unwrap_or_else(|_| format!("{:?}", asm.output_alignments)),
            );
            let constraint_values =
                Value::Array(asm.constraints.iter().cloned().map(Value::String).collect());
            audit.record_value("asm.constraints", &constraint_values);
            audit.record_value(
                "asm.options",
                &Value::Array(asm.options.iter().cloned().map(Value::String).collect()),
            );
            if !asm.typed_contract_present {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.asm.typed_contract_missing",
                        "Inline ASMにfrontend確定済みのABI型契約がありません。",
                    )
                    .with_extension("asm.template_hash", asm.template_hash.clone()),
                );
            }
            if !asm.writeback_mismatches.is_empty() {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.asm.writeback_mismatch",
                        "Inline ASM outputのABI型とwriteback方式が一致しません。",
                    )
                    .with_extension("asm.template_hash", asm.template_hash.clone())
                    .with_extension(
                        "asm.writeback_mismatches",
                        serde_json::to_string(&asm.writeback_mismatches)
                            .unwrap_or_else(|_| format!("{:?}", asm.writeback_mismatches)),
                    ),
                );
            }
            if !asm.alignment_resolved {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.asm.alignment_unresolved",
                        "Inline ASM outputのalignmentをtarget data layoutから解決できません。",
                    )
                    .with_extension("asm.template_hash", asm.template_hash.clone())
                    .with_extension("target.triple", module.target.triple.as_str()),
                );
            }
            if asm
                .constraints
                .iter()
                .any(|constraint| !is_asm_constraint_valid(constraint, &module.target.triple))
            {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.asm.invalid_constraint",
                        "Inline ASM の制約文字列が無効です。",
                    )
                    .with_extension("asm.template_hash", asm.template_hash.clone())
                    .with_extension("target.triple", module.target.triple.as_str())
                    .with_extension(
                        "asm.constraints",
                        serde_json::to_string(&asm.constraints)
                            .unwrap_or_else(|_| format!("{:?}", asm.constraints)),
                    ),
                );
            }
            if let Some(register) = asm_reserved_register(
                &asm.operand_constraints,
                &asm.clobbers,
                &module.target.triple,
            ) {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.asm.reserved_register",
                        "Inline ASMで予約レジスタをoperandまたはclobberに指定できません。",
                    )
                    .with_extension("asm.template_hash", asm.template_hash.clone())
                    .with_extension("asm.register", register)
                    .with_extension("target.triple", module.target.triple.as_str()),
                );
            }
            if let Some(register) = asm_register_conflict(
                &asm.operand_constraints,
                &asm.clobbers,
                &module.target.triple,
            ) {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.asm.register_conflict",
                        "Inline ASMのexplicit registerが別operandまたはclobberと競合しています。",
                    )
                    .with_extension("asm.template_hash", asm.template_hash.clone())
                    .with_extension("asm.register", register)
                    .with_extension("target.triple", module.target.triple.as_str()),
                );
            }
            for diagnostic in &mut diagnostics[diagnostic_start..] {
                diagnostic
                    .extensions
                    .insert("mir.function".into(), asm.function.clone());
                diagnostic
                    .extensions
                    .insert("mir.expr_id".into(), asm.expr_id.to_string());
            }
        }
        for llvm_ir in &module.llvm_ir_uses {
            let diagnostic_start = diagnostics.len();
            audit.record_value("native.llvm_ir.used", &Value::Bool(true));
            audit.record("native.llvm_ir.expr_id", llvm_ir.expr_id.to_string());
            if let Some((start, end)) = llvm_ir.source_span {
                audit.record("native.llvm_ir.source_span", format!("{start}:{end}"));
            }
            audit.record("llvm_ir.template_hash", llvm_ir.template_hash.clone());
            let input_values =
                Value::Array(llvm_ir.inputs.iter().cloned().map(Value::String).collect());
            audit.record_value("llvm_ir.inputs", &input_values);
            if !llvm_ir.typed_contract_present {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.llvm_ir.typed_contract_missing",
                        "LLVM IR 埋め込みにfrontend確定済みのABI型契約がありません。",
                    )
                    .with_extension("llvm_ir.template_hash", llvm_ir.template_hash.clone()),
                );
            }
            if !llvm_ir.operand_type_mismatches.is_empty() {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.llvm_ir.operand_type_mismatch",
                        "LLVM IR templateのoperand型がReml ABI型と一致しません。",
                    )
                    .with_extension(
                        "llvm_ir.type_mismatches",
                        serde_json::to_string(&llvm_ir.operand_type_mismatches)
                            .unwrap_or_else(|_| format!("{:?}", llvm_ir.operand_type_mismatches)),
                    ),
                );
            }
            if let Some(mismatch) = &llvm_ir.result_type_mismatch {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.llvm_ir.result_type_mismatch",
                        "LLVM IR templateの結果型がReml ABI型と一致しません。",
                    )
                    .with_extension("llvm_ir.type_mismatch", mismatch.clone()),
                );
            }
            if !llvm_ir.invalid_placeholders.is_empty() {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.llvm_ir.invalid_placeholder",
                        "LLVM IR のプレースホルダが inputs と一致しません。",
                    )
                    .with_extension("llvm_ir.template_hash", llvm_ir.template_hash.clone())
                    .with_extension(
                        "llvm_ir.inputs",
                        serde_json::to_string(&llvm_ir.inputs)
                            .unwrap_or_else(|_| format!("{:?}", llvm_ir.inputs)),
                    ),
                );
            }
            if !llvm_ir.has_result && !is_void_llvm_ir_result(&llvm_ir.result_type) {
                diagnostics.push(
                    Diagnostic::new(
                        "Native",
                        "native.llvm_ir.verify_failed",
                        "LLVM IR テンプレートから結果 SSA を取得できません。",
                    )
                    .with_extension("llvm_ir.template_hash", llvm_ir.template_hash.clone())
                    .with_extension(
                        "llvm_ir.inputs",
                        serde_json::to_string(&llvm_ir.inputs)
                            .unwrap_or_else(|_| format!("{:?}", llvm_ir.inputs)),
                    ),
                );
            }
            for diagnostic in &mut diagnostics[diagnostic_start..] {
                diagnostic
                    .extensions
                    .insert("mir.function".into(), llvm_ir.function.clone());
                diagnostic
                    .extensions
                    .insert("mir.expr_id".into(), llvm_ir.expr_id.to_string());
            }
        }
        audit.record(
            "audit.verdict",
            if diagnostics.is_empty() {
                "pass"
            } else {
                "fail"
            },
        );
        if let Some(toolchain) = &module.windows_toolchain {
            audit.record("audit.toolchain", &toolchain.toolchain_name);
            audit.record("audit.llc_path", &toolchain.llc_path);
            audit.record("audit.opt_path", &toolchain.opt_path);
        }
        VerificationResult {
            passed: diagnostics.is_empty(),
            diagnostics,
            audit_log: audit,
        }
    }
}

fn wasm_external_symbol_diagnostic(symbol: &str, triple: &Triple) -> Option<&'static str> {
    if symbol.starts_with("llvm.") {
        return None;
    }
    if matches!(triple, Triple::Wasm32UnknownUnknown | Triple::Wasm32WasiP2) {
        if symbol.starts_with("reml_official_parse_tooling_")
            || symbol == "reml_official_parse_descriptor_bundle_v1"
        {
            return Some("official.parse.unsupported_target");
        }
        if symbol.starts_with("reml_official_text_") {
            return Some("official.text.unsupported_target");
        }
    }
    let Some(class) = runtime_symbol_target_class(symbol) else {
        return Some("target.wasm.native_ffi_unsupported");
    };
    let allowed = match triple {
        Triple::Wasm32UnknownUnknown => class == RuntimeSymbolTargetClass::PortableCore,
        Triple::Wasm32WasiP2 => {
            class == RuntimeSymbolTargetClass::PortableCore
                || (class == RuntimeSymbolTargetClass::WasiImport
                    && reml_contracts::execution::initial_wasi_runtime_symbol_supported(symbol))
        }
        _ => true,
    };
    (!allowed).then_some("target.wasm.runtime_symbol_unavailable")
}

fn is_reml_constructor_declaration(symbol: &str) -> bool {
    symbol
        .chars()
        .next()
        .is_some_and(|first| first.is_uppercase())
        && symbol.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
}

/// Checks whether an inline assembly constraint string is suitable for verification.
fn is_asm_constraint_valid(constraint: &str, triple: &Triple) -> bool {
    if matches!(triple, Triple::Wasm32UnknownUnknown | Triple::Wasm32WasiP2) {
        return false;
    }
    let trimmed = constraint.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().any(|ch| ch.is_whitespace() || ch == ',') {
        return false;
    }
    if let Some(clobber) = trimmed
        .strip_prefix("~{")
        .and_then(|value| value.strip_suffix('}'))
    {
        return matches!(clobber, "memory" | "cc" | "dirflag" | "fpsr" | "flags")
            || match triple {
                Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64 => {
                    clobber == "sp"
                        || clobber
                            .strip_prefix(['x', 'w', 'v'])
                            .is_some_and(|index| index.parse::<u8>().is_ok_and(|index| index <= 31))
                }
                _ => is_x86_explicit_register(clobber),
            };
    }
    let core = trimmed.trim_start_matches(['=', '+', '&', '%', '*', '?', '!']);
    if core.chars().all(|ch| ch.is_ascii_digit()) {
        return !core.is_empty();
    }
    if let Some(register) = core
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
    {
        return match triple {
            Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64 => {
                register == "sp"
                    || register
                        .strip_prefix(['x', 'w', 'v'])
                        .is_some_and(|index| index.parse::<u8>().is_ok_and(|index| index <= 31))
            }
            _ => is_x86_explicit_register(register),
        };
    }
    match triple {
        Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64 => matches!(
            core,
            "r" | "w" | "x" | "I" | "J" | "K" | "L" | "M" | "N" | "m" | "Q"
        ),
        _ => matches!(
            core,
            "r" | "q"
                | "a"
                | "b"
                | "c"
                | "d"
                | "S"
                | "D"
                | "A"
                | "i"
                | "n"
                | "m"
                | "o"
                | "V"
                | "g"
                | "X"
        ),
    }
}

fn asm_reserved_register(
    constraints: &[String],
    clobbers: &[String],
    triple: &Triple,
) -> Option<String> {
    constraints
        .iter()
        .filter_map(|constraint| explicit_constraint_register(constraint))
        .chain(clobbers.iter().map(String::as_str))
        .find(|register| is_reserved_register(register, triple))
        .map(str::to_string)
}

fn asm_register_conflict(
    constraints: &[String],
    clobbers: &[String],
    triple: &Triple,
) -> Option<String> {
    // An input and an output may name the same register: the first gives it a value and the
    // second reads what the assembly leaves there. A `+` output is both.
    let mut read = HashSet::new();
    let mut written = HashSet::new();
    let operands = constraints.iter().filter_map(|constraint| {
        let register = explicit_constraint_register(constraint)?;
        let constraint = constraint.trim();
        let output = constraint.starts_with(['=', '+']);
        Some((register, !constraint.starts_with('='), output))
    });
    let clobbers = clobbers
        .iter()
        .map(|register| (register.as_str(), true, true));
    for (register, reads, writes) in operands.chain(clobbers) {
        if matches!(register, "memory" | "cc" | "dirflag" | "fpsr" | "flags") {
            continue;
        }
        let canonical = canonical_register(register, triple);
        let repeated = (reads && !read.insert(canonical.clone()))
            | (writes && !written.insert(canonical.clone()));
        if repeated {
            return Some(canonical);
        }
    }
    None
}

fn explicit_constraint_register(constraint: &str) -> Option<&str> {
    constraint
        .trim()
        .trim_start_matches(['=', '+', '&', '%', '*', '?', '!'])
        .strip_prefix('{')?
        .strip_suffix('}')
}

fn is_reserved_register(register: &str, triple: &Triple) -> bool {
    match triple {
        Triple::AppleDarwinArm64 => matches!(register, "sp" | "wsp" | "x18" | "w18"),
        Triple::LinuxGNUArm64 => matches!(register, "sp" | "wsp"),
        _ => matches!(register, "sp" | "esp" | "rsp"),
    }
}

fn canonical_register(register: &str, triple: &Triple) -> String {
    if matches!(triple, Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64) {
        if let Some(index) = register
            .strip_prefix(['x', 'w'])
            .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return format!("x{index}");
        }
        return register.to_string();
    }
    match register {
        "ax" | "eax" | "rax" => "rax",
        "bx" | "ebx" | "rbx" => "rbx",
        "cx" | "ecx" | "rcx" => "rcx",
        "dx" | "edx" | "rdx" => "rdx",
        "si" | "esi" | "rsi" => "rsi",
        "di" | "edi" | "rdi" => "rdi",
        "sp" | "esp" | "rsp" => "rsp",
        "bp" | "ebp" | "rbp" => "rbp",
        other => other,
    }
    .to_string()
}

fn is_x86_explicit_register(register: &str) -> bool {
    matches!(
        register,
        "ax" | "bx"
            | "cx"
            | "dx"
            | "si"
            | "di"
            | "sp"
            | "bp"
            | "eax"
            | "ebx"
            | "ecx"
            | "edx"
            | "esi"
            | "edi"
            | "esp"
            | "ebp"
            | "rax"
            | "rbx"
            | "rcx"
            | "rdx"
            | "rsi"
            | "rdi"
            | "rsp"
            | "rbp"
    ) || register.strip_prefix('r').is_some_and(|index| {
        index
            .parse::<u8>()
            .is_ok_and(|index| (8..=15).contains(&index))
    }) || register
        .strip_prefix("xmm")
        .is_some_and(|index| index.parse::<u8>().is_ok_and(|index| index <= 31))
}

/// Checks whether the LLVM IR return type represents void.
fn is_void_llvm_ir_result(result_type: &str) -> bool {
    matches!(
        result_type.trim().to_ascii_lowercase().as_str(),
        "void" | "unit"
    )
}

fn wasm_unstable_diagnostic_code(kind: &crate::unstable::UnstableKind) -> &'static str {
    match kind {
        crate::unstable::UnstableKind::Asm => "target.wasm.asm_unsupported",
        crate::unstable::UnstableKind::LlvmIr => "target.wasm.llvm_ir_unsupported",
    }
}

#[cfg(test)]
mod native_constraint_tests {
    use super::*;

    #[test]
    fn asm_constraints_are_target_aware() {
        assert!(is_asm_constraint_valid("a", &Triple::LinuxGNU));
        assert!(!is_asm_constraint_valid("a", &Triple::AppleDarwinArm64));
        assert!(is_asm_constraint_valid("{x0}", &Triple::AppleDarwinArm64));
        assert!(!is_asm_constraint_valid("{x0}", &Triple::LinuxGNU));
        assert!(is_asm_constraint_valid("~{memory}", &Triple::LinuxGNU));
        assert_eq!(
            asm_register_conflict(&["{ax}".into()], &["rax".into()], &Triple::LinuxGNU).as_deref(),
            Some("rax")
        );
        assert_eq!(
            asm_register_conflict(
                &["{w0}".into(), "{x0}".into()],
                &[],
                &Triple::AppleDarwinArm64
            )
            .as_deref(),
            Some("x0")
        );
        for (operands, conflict) in [
            (["={x0}", "{x0}"], None),
            (["=&{x0}", "{w1}"], None),
            (["={x0}", "={w0}"], Some("x0")),
            (["{x0}", "{x0}"], Some("x0")),
            (["+{x0}", "{x0}"], Some("x0")),
        ] {
            assert_eq!(
                asm_register_conflict(&operands.map(String::from), &[], &Triple::AppleDarwinArm64)
                    .as_deref(),
                conflict,
                "{operands:?}"
            );
        }
        assert_eq!(
            asm_reserved_register(&["{rsp}".into()], &[], &Triple::LinuxGNU).as_deref(),
            Some("rsp")
        );
    }

    #[test]
    fn wasm_native_embedding_diagnostics_are_stable() {
        assert_eq!(
            wasm_unstable_diagnostic_code(&crate::unstable::UnstableKind::Asm),
            "target.wasm.asm_unsupported"
        );
        assert_eq!(
            wasm_unstable_diagnostic_code(&crate::unstable::UnstableKind::LlvmIr),
            "target.wasm.llvm_ir_unsupported"
        );
    }

    #[test]
    fn compiler_runtime_symbol_registry_covers_non_reml_wasm_declarations() {
        assert_eq!(
            runtime_symbol_target_class("mem_alloc"),
            Some(RuntimeSymbolTargetClass::PortableCore)
        );
        assert_eq!(runtime_symbol_target_class("printf"), None);
        assert!(is_reml_constructor_declaration("Number"));
        assert!(!is_reml_constructor_declaration("printf"));
        assert_eq!(
            wasm_external_symbol_diagnostic("mem_alloc", &Triple::Wasm32UnknownUnknown),
            None
        );
        for triple in [Triple::Wasm32UnknownUnknown, Triple::Wasm32WasiP2] {
            assert_eq!(
                wasm_external_symbol_diagnostic("reml_std_text_unicode_find_canonical_v1", &triple),
                Some("target.wasm.runtime_symbol_unavailable")
            );
            assert_eq!(
                wasm_external_symbol_diagnostic("reml_official_parse_tooling_update_v1", &triple),
                Some("official.parse.unsupported_target")
            );
            assert_eq!(
                wasm_external_symbol_diagnostic("reml_official_text_template_compile_v1", &triple),
                Some("official.text.unsupported_target")
            );
        }
        assert_eq!(
            wasm_external_symbol_diagnostic("printf", &Triple::Wasm32UnknownUnknown),
            Some("target.wasm.native_ffi_unsupported")
        );
        assert_eq!(
            wasm_external_symbol_diagnostic("llvm.dbg.value", &Triple::Wasm32UnknownUnknown),
            None
        );
        for symbol in ["inc_ref", "dec_ref"] {
            assert_eq!(
                wasm_external_symbol_diagnostic(symbol, &Triple::Wasm32WasiP2),
                None,
                "portable managed-value lifecycle symbol: {symbol}"
            );
        }
    }
}
