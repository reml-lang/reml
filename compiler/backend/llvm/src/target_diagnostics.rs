//! Collects requested and detected target information for diagnostics.
//!
//! Compares the settings requested through `std.system.runtime` with observations from `std.system.inspect`
//! and builds a report for `std.system.diagnostics` and `std.system.audit`.
//! Use [`TargetDiagnosticContext`] and [`TargetDiagnosticEmitter::emit`](crate::target_diagnostics::TargetDiagnosticEmitter::emit).

use serde_json::{json, Map, Value};
use std::collections::HashMap;

use crate::target_machine::{TargetMachine, TargetMachineBuilder, Triple};

/// Context containing the LLVM backend's equivalents of `std.system.runtime` and `std.system.inspect` data.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{TargetDiagnosticContext, TargetMachineBuilder};
///
/// let machine = TargetMachineBuilder::new().build();
/// let context = TargetDiagnosticContext::from_target_machine(&machine);
/// let _ = context;
/// ```
///
/// # Notes
///
/// - `TargetDiagnosticContext` owns its configuration values and stores no borrows.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetDiagnosticContext {
    /// Target requested through CLI arguments or a configuration file.
    /// Requested target information corresponding to `std.system.runtime`.
    pub run_config: RunConfigTarget,
    /// Platform information detected from the execution environment.
    /// Observed platform information corresponding to `std.system.inspect`.
    pub platform_info: PlatformInfo,
}

impl TargetDiagnosticContext {
    /// Creates a diagnostic context from a target machine.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{TargetDiagnosticContext, TargetMachineBuilder};
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let context = TargetDiagnosticContext::from_target_machine(&machine);
    /// let _ = context;
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows `target_machine` without taking ownership.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value is immutable and can be shared safely between threads.
    pub fn from_target_machine(target_machine: &TargetMachine) -> Self {
        Self {
            run_config: RunConfigTarget::from_target_machine(target_machine),
            platform_info: PlatformInfo::detect(),
        }
    }

    /// Replaces the target configuration with the settings supplied by the CLI.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{RunConfigTarget, TargetDiagnosticContext, TargetMachineBuilder};
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let context = TargetDiagnosticContext::from_target_machine(&machine);
    /// let run_config = RunConfigTarget::default();
    /// let context = context.with_run_config(run_config);
    /// let _ = context;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `run_config` into `TargetDiagnosticContext`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The context has no shared mutable state and can be shared safely between threads.
    pub fn with_run_config(mut self, run_config: RunConfigTarget) -> Self {
        self.run_config = run_config;
        self
    }

    /// Replaces the platform information detected from the execution environment.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{PlatformInfo, TargetDiagnosticContext, TargetMachineBuilder};
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let context = TargetDiagnosticContext::from_target_machine(&machine);
    /// let platform_info = PlatformInfo::detect();
    /// let context = context.with_platform_info(platform_info);
    /// let _ = context;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `platform_info` into `TargetDiagnosticContext`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The context has no shared mutable state and can be shared safely between threads.
    pub fn with_platform_info(mut self, platform_info: PlatformInfo) -> Self {
        self.platform_info = platform_info;
        self
    }
}

/// Target configuration requested through the CLI or environment.
///
/// Backend representation of the requested target and capability metadata from `std.system.runtime`.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::RunConfigTarget;
///
/// let config = RunConfigTarget::default();
/// let _ = config;
/// ```
///
/// # Notes
///
/// - `RunConfigTarget` owns its settings and stores no borrows.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct RunConfigTarget {
    /// Operating system name, such as `linux` or `macos`.
    pub os: String,
    /// Operating system family, such as `unix` or `windows`.
    pub family: String,
    /// CPU architecture, such as `x86_64` or `arm64`.
    pub arch: String,
    /// ABI name, or `None` if unspecified.
    pub abi: Option<String>,
    /// Vendor name, or `None` if unspecified.
    pub vendor: Option<String>,
    /// Optional environment name.
    pub env: Option<String>,
    /// ID of the applied target profile.
    pub profile_id: Option<String>,
    /// Explicitly requested target triple.
    pub triple: Option<String>,
    /// Enabled CPU feature strings.
    pub features: Vec<String>,
    /// Feature requirements used in later validation.
    pub feature_requirements: Vec<String>,
    /// Requested capabilities.
    pub capabilities: Vec<String>,
    /// Expected standard library version.
    pub stdlib_version: Option<String>,
    /// Expected runtime revision.
    pub runtime_revision: Option<String>,
    /// Whether diagnostics are enabled.
    pub diagnostics: bool,
    /// Additional parameters for extensions.
    pub extra: HashMap<String, String>,
}

impl Default for RunConfigTarget {
    fn default() -> Self {
        Self {
            os: "unknown".to_string(),
            family: "other".to_string(),
            arch: "unknown".to_string(),
            abi: None,
            vendor: None,
            env: None,
            profile_id: None,
            triple: None,
            features: Vec::new(),
            feature_requirements: Vec::new(),
            capabilities: Vec::new(),
            stdlib_version: None,
            runtime_revision: None,
            diagnostics: true,
            extra: HashMap::new(),
        }
    }
}

impl RunConfigTarget {
    /// Returns the configuration as a JSON payload.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::RunConfigTarget;
    ///
    /// let config = RunConfigTarget::default();
    /// let payload = config.requested_payload();
    /// assert!(payload.is_object());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value is immutable and can be shared safely between threads.
    pub fn requested_payload(&self) -> Value {
        json!({
            "os": self.os,
            "family": self.family,
            "arch": self.arch,
            "abi": self.abi,
            "vendor": self.vendor,
            "env": self.env,
            "profile_id": self.profile_id,
            "triple": self.triple,
            "features": self.features,
            "feature_requirements": self.feature_requirements,
            "capabilities": self.capabilities,
            "stdlib_version": self.stdlib_version,
            "runtime_revision": self.runtime_revision,
            "diagnostics": self.diagnostics,
            "extra": self.extra,
        })
    }

    /// Creates a `RunConfigTarget` from a target machine.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{RunConfigTarget, TargetMachineBuilder};
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let config = RunConfigTarget::from_target_machine(&machine);
    /// let _ = config;
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows `machine` without taking ownership.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn from_target_machine(machine: &TargetMachine) -> Self {
        let (os, family, arch) = match machine.triple {
            Triple::LinuxGNU => ("linux", "unix", "x86_64"),
            Triple::LinuxGNUArm64 => ("linux", "unix", "arm64"),
            Triple::AppleDarwin => ("macos", "unix", "x86_64"),
            Triple::AppleDarwinArm64 => ("macos", "unix", "arm64"),
            Triple::WindowsGNU | Triple::WindowsMSVC => ("windows", "windows", "x86_64"),
            Triple::Wasm32UnknownUnknown => ("unknown", "wasm", "wasm32"),
            Triple::Wasm32WasiP2 => ("wasip2", "wasm", "wasm32"),
        };
        Self {
            os: os.to_string(),
            family: family.to_string(),
            arch: arch.to_string(),
            vendor: None,
            env: match machine.triple {
                Triple::Wasm32WasiP2 => Some("wasip2".to_string()),
                _ => None,
            },
            profile_id: None,
            triple: Some(machine.triple.to_string()),
            features: machine
                .features
                .split(',')
                .filter(|segment| !segment.trim().is_empty())
                .map(|feature| feature.trim().to_string())
                .collect(),
            feature_requirements: Vec::new(),
            capabilities: Vec::new(),
            stdlib_version: None,
            runtime_revision: None,
            diagnostics: true,
            extra: HashMap::new(),
            abi: Some(machine.backend_abi().to_string()),
        }
    }
}

/// Platform information collected from the execution environment.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::PlatformInfo;
///
/// let info = PlatformInfo::detect();
/// let _ = info;
/// ```
///
/// # Notes
///
/// - `PlatformInfo` owns the detected values and stores no borrows.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct PlatformInfo {
    /// Operating system name in the execution environment.
    pub os: String,
    /// CPU architecture in the execution environment.
    pub arch: String,
    /// Operating system family in the execution environment.
    pub family: String,
    /// Additional variant name, such as `musl`.
    pub variant: Option<String>,
    /// Features provided by the execution environment.
    pub features: Vec<String>,
    /// Runtime-specific capabilities.
    pub runtime_capabilities: Vec<String>,
    /// Target-specific capabilities.
    pub target_capabilities: Vec<String>,
    /// Profile ID associated with the execution environment.
    pub profile_id: Option<String>,
    /// Target triple of the execution environment.
    pub triple: Option<String>,
    /// Detected standard library version.
    pub stdlib_version: Option<String>,
    /// Detected runtime revision.
    pub runtime_revision: Option<String>,
}

impl PlatformInfo {
    /// Detects `PlatformInfo` from the execution environment.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::PlatformInfo;
    ///
    /// let info = PlatformInfo::detect();
    /// let _ = info;
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn detect() -> Self {
        let os = std::env::consts::OS.to_string();
        let family = match os.as_str() {
            "linux" | "macos" | "freebsd" | "openbsd" | "android" | "ios" => "unix",
            "windows" => "windows",
            "wasm" => "wasm",
            _ => "other",
        }
        .to_string();
        Self {
            os,
            arch: std::env::consts::ARCH.to_string(),
            family,
            variant: None,
            features: Vec::new(),
            runtime_capabilities: Vec::new(),
            target_capabilities: Vec::new(),
            profile_id: None,
            triple: None,
            stdlib_version: None,
            runtime_revision: None,
        }
    }

    /// Returns the detected information as a JSON payload.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::PlatformInfo;
    ///
    /// let info = PlatformInfo::detect();
    /// let payload = info.detected_payload();
    /// assert!(payload.is_object());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value is immutable and can be shared safely between threads.
    pub fn detected_payload(&self) -> Value {
        json!({
            "os": self.os,
            "arch": self.arch,
            "family": self.family,
            "variant": self.variant,
            "features": self.features,
            "runtime_capabilities": self.runtime_capabilities,
            "target_capabilities": self.target_capabilities,
            "profile_id": self.profile_id,
            "triple": self.triple,
            "stdlib_version": self.stdlib_version,
            "runtime_revision": self.runtime_revision,
        })
    }
}

/// Target diagnostic record.
///
/// # Notes
///
/// - `TargetDiagnostic` owns `message`.
/// - It owns `extension` as a JSON value and stores no borrows.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetDiagnostic {
    /// Diagnostic code, such as `target.config.mismatch`.
    pub code: &'static str,
    /// Diagnostic message for users.
    pub message: String,
    /// Extension payload containing additional information.
    pub extension: Value,
}

/// Target audit log entry.
///
/// # Notes
///
/// - `TargetAudit` owns `key` and `value`.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetAudit {
    /// Identifier for the audited item.
    pub key: String,
    /// Value of the audited item.
    pub value: Value,
}

/// Pass or fail verdict for target diagnostics.
///
/// # Notes
///
/// - `TargetVerdict` is a copyable enum.
/// - It stores its value independently of any borrowed lifetime.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetVerdict {
    /// The target checks found no issues.
    Pass,
    /// The target checks found a mismatch or missing information.
    Fail,
}

impl TargetVerdict {
    /// Returns the string representation used in audit logs.
    fn as_str(&self) -> &'static str {
        match self {
            TargetVerdict::Pass => "pass",
            TargetVerdict::Fail => "fail",
        }
    }
}

/// Aggregated results of the target checks.
///
/// # Notes
///
/// - `TargetDiagnosticReport` owns `diagnostics` and `audit`.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetDiagnosticReport {
    /// Diagnostics produced by the checks.
    pub diagnostics: Vec<TargetDiagnostic>,
    /// Audit log entries.
    pub audit: Vec<TargetAudit>,
    /// Overall pass or fail verdict.
    pub verdict: TargetVerdict,
}

/// Produces target diagnostics.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{
///     target_diagnostics::TargetDiagnosticEmitter, TargetDiagnosticContext, TargetMachineBuilder,
/// };
///
/// let machine = TargetMachineBuilder::new().build();
/// let context = TargetDiagnosticContext::from_target_machine(&machine);
/// let emitter = TargetDiagnosticEmitter::new(context);
/// let _ = emitter;
/// ```
///
/// # Notes
///
/// - `TargetDiagnosticEmitter` owns its `TargetDiagnosticContext`.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetDiagnosticEmitter {
    context: TargetDiagnosticContext,
}

impl TargetDiagnosticEmitter {
    /// Creates an emitter from a diagnostic context.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{
    ///     target_diagnostics::TargetDiagnosticEmitter, TargetDiagnosticContext, TargetMachineBuilder,
    /// };
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let context = TargetDiagnosticContext::from_target_machine(&machine);
    /// let emitter = TargetDiagnosticEmitter::new(context);
    /// let _ = emitter;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `context` into `TargetDiagnosticEmitter`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn new(context: TargetDiagnosticContext) -> Self {
        Self { context }
    }

    /// Generates the diagnostic report.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{
    ///     target_diagnostics::TargetDiagnosticEmitter, TargetDiagnosticContext, TargetMachineBuilder,
    /// };
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let context = TargetDiagnosticContext::from_target_machine(&machine);
    /// let report = TargetDiagnosticEmitter::new(context).emit();
    /// let _ = report;
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned value.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value is immutable and can be shared safely between threads.
    pub fn emit(&self) -> TargetDiagnosticReport {
        self.emit_compared_with(None)
    }

    pub(crate) fn emit_for_machine(&self, machine: &TargetMachine) -> TargetDiagnosticReport {
        let requested = self.context.run_config.triple.as_deref();
        let compilation_target = match (machine.triple, requested) {
            (Triple::Wasm32UnknownUnknown, Some("wasm32-unknown-wasip2")) => {
                // WASI ライブラリ Component は Core モジュールを経由して生成する。
                let component = TargetMachineBuilder::for_triple(Triple::Wasm32WasiP2).build();
                Some(RunConfigTarget::from_target_machine(&component))
            }
            (Triple::Wasm32UnknownUnknown | Triple::Wasm32WasiP2, Some(target))
                if target == machine.triple.as_str() =>
            {
                Some(RunConfigTarget::from_target_machine(machine))
            }
            _ => None,
        };
        self.emit_compared_with(compilation_target.as_ref())
    }

    fn emit_compared_with(
        &self,
        compilation_target: Option<&RunConfigTarget>,
    ) -> TargetDiagnosticReport {
        let requested = self.context.run_config.requested_payload();
        let detected = self.context.platform_info.detected_payload();
        let host = &self.context.platform_info;
        let (os, family, arch, triple) = match compilation_target {
            Some(target) => (
                &target.os,
                &target.family,
                &target.arch,
                target.triple.as_deref(),
            ),
            None => (&host.os, &host.family, &host.arch, host.triple.as_deref()),
        };
        let mismatches = self.collect_mismatches(os, family, arch, triple);
        let mut diagnostics = Vec::new();

        if self.context.run_config.profile_id.is_none() {
            diagnostics.push(self.build_profile_missing(&requested, &detected, &mismatches));
        }

        if !mismatches.is_empty() {
            diagnostics.push(self.build_config_mismatch(
                &requested,
                &detected,
                &mismatches,
                compilation_target,
            ));
        }

        let verdict = if diagnostics.is_empty() {
            TargetVerdict::Pass
        } else {
            TargetVerdict::Fail
        };

        let mut audit = vec![
            TargetAudit::new("target.requested", requested.clone()),
            TargetAudit::new("target.detected", detected.clone()),
        ];
        if let Some(target) = compilation_target {
            audit.push(TargetAudit::new(
                "target.compilation",
                target.requested_payload(),
            ));
        }
        audit.push(TargetAudit::new("target.verdict", json!(verdict.as_str())));

        TargetDiagnosticReport {
            diagnostics,
            audit,
            verdict,
        }
    }

    /// Creates a diagnostic for a missing profile.
    fn build_profile_missing(
        &self,
        requested: &Value,
        detected: &Value,
        mismatches: &[TargetMismatch],
    ) -> TargetDiagnostic {
        let message = "ターゲットプロファイルが指定されていません";
        TargetDiagnostic {
            code: "target.profile.missing",
            message: message.to_string(),
            extension: self.build_extension(requested, detected, mismatches),
        }
    }

    /// Creates a diagnostic for mismatches with detected values.
    fn build_config_mismatch(
        &self,
        requested: &Value,
        detected: &Value,
        mismatches: &[TargetMismatch],
        compilation_target: Option<&RunConfigTarget>,
    ) -> TargetDiagnostic {
        let fields = mismatches
            .iter()
            .map(|entry| entry.field)
            .collect::<Vec<_>>()
            .join(", ");
        let comparison = if compilation_target.is_some() {
            "コンパイル先"
        } else {
            "実行環境"
        };
        let message =
            format!("要求されたターゲットフィールド ({fields}) が{comparison}と一致しません");
        let mut extension = self.build_extension(requested, detected, mismatches);
        if let (Some(target), Some(extension)) = (compilation_target, extension.as_object_mut()) {
            extension.insert("compilation_target".into(), target.requested_payload());
        }
        TargetDiagnostic {
            code: "target.config.mismatch",
            message,
            extension,
        }
    }

    /// Builds the extension payload.
    fn build_extension(
        &self,
        requested: &Value,
        detected: &Value,
        mismatches: &[TargetMismatch],
    ) -> Value {
        let mut extension = Map::new();
        if let Some(profile_id) = &self.context.run_config.profile_id {
            extension.insert("profile_id".to_string(), json!(profile_id));
        }
        if let Some(triple) = &self.context.run_config.triple {
            extension.insert("triple".to_string(), json!(triple));
        }
        extension.insert("requested".to_string(), requested.clone());
        extension.insert("detected".to_string(), detected.clone());
        if !mismatches.is_empty() {
            let compared = mismatches
                .iter()
                .map(|entry| {
                    json!({
                        "field": entry.field,
                        "requested": entry.requested,
                        "detected": entry.detected,
                    })
                })
                .collect::<Vec<_>>();
            extension.insert("compared_with".to_string(), Value::Array(compared));
        }
        Value::Object(extension)
    }

    /// Collects differences from the execution environment.
    fn collect_mismatches(
        &self,
        os: &str,
        family: &str,
        arch: &str,
        triple: Option<&str>,
    ) -> Vec<TargetMismatch> {
        let mut mismatches = Vec::new();
        mismatches.extend(self.compare_field("os", &self.context.run_config.os, os));
        mismatches.extend(self.compare_field("family", &self.context.run_config.family, family));
        mismatches.extend(self.compare_field("arch", &self.context.run_config.arch, arch));
        if let Some(requested_triple) = &self.context.run_config.triple {
            if let Some(detected_triple) = triple {
                if requested_triple != detected_triple {
                    mismatches.push(TargetMismatch::new(
                        "triple",
                        Value::String(requested_triple.clone()),
                        Value::String(detected_triple.to_owned()),
                    ));
                }
            }
        }
        mismatches
    }

    /// Compares the specified field and returns its difference.
    fn compare_field(
        &self,
        name: &'static str,
        requested: &str,
        detected: &str,
    ) -> Vec<TargetMismatch> {
        if !requested.is_empty() && !detected.is_empty() && requested != detected {
            vec![TargetMismatch::new(
                name,
                Value::String(requested.to_string()),
                Value::String(detected.to_string()),
            )]
        } else {
            Vec::new()
        }
    }
}

impl TargetAudit {
    /// Creates an audit log entry.
    fn new(key: &'static str, value: Value) -> Self {
        Self {
            key: key.to_string(),
            value,
        }
    }
}

/// A field whose requested and detected values differ.
#[derive(Clone, Debug)]
struct TargetMismatch {
    /// Name of the compared field.
    field: &'static str,
    /// Requested value.
    requested: Value,
    /// Detected value.
    detected: Value,
}

impl TargetMismatch {
    /// Creates a field mismatch record.
    fn new(field: &'static str, requested: Value, detected: Value) -> Self {
        Self {
            field,
            requested,
            detected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasi_component_target_is_checked_without_replacing_the_detected_host() {
        let core = TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build();
        let component = TargetMachineBuilder::for_triple(Triple::Wasm32WasiP2).build();
        let mut requested = RunConfigTarget::from_target_machine(&component);
        requested.profile_id = Some("component-test".into());
        let host = PlatformInfo {
            os: "linux".into(),
            family: "unix".into(),
            arch: "x86_64".into(),
            ..PlatformInfo::detect()
        };
        let context = TargetDiagnosticContext::from_target_machine(&core).with_platform_info(host);
        let report =
            TargetDiagnosticEmitter::new(context.clone().with_run_config(requested.clone()))
                .emit_for_machine(&core);
        assert_eq!(report.verdict, TargetVerdict::Pass);
        assert_eq!(report.audit[1].key, "target.detected");
        assert_eq!(report.audit[1].value["arch"], "x86_64");
        assert_eq!(report.audit[2].key, "target.compilation");
        assert_eq!(report.audit[2].value["arch"], "wasm32");

        requested.arch = "x86_64".into();
        let report = TargetDiagnosticEmitter::new(context.with_run_config(requested))
            .emit_for_machine(&core);
        assert_eq!(report.verdict, TargetVerdict::Fail);
        assert_eq!(report.diagnostics[0].code, "target.config.mismatch");
        assert_eq!(
            report.diagnostics[0].extension["compared_with"][0]["field"],
            "arch"
        );
    }
}
