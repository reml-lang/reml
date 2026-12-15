//! Runtime API for `std.interop.c`.
//!
//! Provides the types and execution hooks required for Reml FFI calls
//! and exposes the minimal `std.interop.c.dsl` implementation.
//! Use [`dsl`](crate::ffi::dsl) to build FFI types and signatures.

use crate::{audit::AuditEnvelope, platform::TargetInfo};

pub(crate) mod callback;

/// Exposes the minimal runtime implementation of `std.interop.c.dsl`.
///
/// See `libraries/std/interop/reference.md` for the specification.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{fn_sig, FfiType, INT};
///
/// let sig = fn_sig(vec![INT, FfiType::Bool], FfiType::Void, false);
/// let _ = sig;
/// ```
pub mod dsl;
/// High-level provider boundary for `std.interop.ffi` and `std.interop.resource`.
pub mod platform;

/// Diagnostic code for an unsupported platform.
const FFI_UNSUPPORTED_PLATFORM_CODE: &str = "target.config.unsupported_value";

pub use dsl::{
    bind_library, const_ptr, fn_sig, insert_call_audit_metadata, insert_wrapper_audit_metadata,
    mark_call_wrapper, ptr, set_ffi_call_executor, wrap, wrap_with_mir_ownership, CallbackTransfer,
    FailureTransfer, FfiAllocationContract, FfiCallAuditInfo, FfiCallExecutor, FfiCallHandler,
    FfiCallSpec, FfiDestructor, FfiEnum, FfiError, FfiErrorKind, FfiField, FfiFnSig, FfiIntRepr,
    FfiLibrary, FfiManagedArg, FfiManagedPointer, FfiManagedResult, FfiNullability,
    FfiOwnershipContract, FfiRawFn, FfiRepr, FfiStruct, FfiType, FfiValue, FfiVariant,
    FfiWrapCallMode, FfiWrapSpec, FfiWrappedFn, Ownership, PublicFfiWrapSpec, DOUBLE, INT,
};

/// Calling convention for `std.interop.c`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallingConvention {
    C,
    StdCall,
    FastCall,
    SysV,
    WasmSystemV,
    Custom(String),
}

/// Metadata for a library used through FFI.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryMetadata {
    /// Library identifier.
    pub name: String,
    /// Calling convention required by the library.
    pub preferred_convention: Option<CallingConvention>,
}

/// Minimum information for a capability-checked FFI call.
#[derive(Debug, PartialEq, Eq)]
struct FfiCapabilityIdentity {
    id: String,
    stage: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfiCapability {
    identity: std::sync::Arc<FfiCapabilityIdentity>,
}

/// Opaque library handle for the safe facade.
#[derive(Debug, Clone)]
pub struct LibraryHandle {
    inner: FfiLibrary,
}

/// Opaque foreign function handle for the safe facade.
#[derive(Clone)]
pub struct ForeignFunction {
    inner: FfiRawFn,
}

impl std::fmt::Debug for ForeignFunction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ForeignFunction")
            .field("library", &self.inner.library_label())
            .field("symbol", &self.inner.symbol())
            .finish_non_exhaustive()
    }
}

impl ForeignFunction {
    /// Sets the call handler for embedding or tests.
    pub fn with_call_handler(mut self, handler: FfiCallHandler) -> Self {
        self.inner = self.inner.with_call_handler(handler);
        self
    }
}

/// Adapts the safe facade's `bind_library` to the DSL carrier.
pub fn bind_library_handle(name: impl AsRef<str>) -> Result<LibraryHandle, FfiError> {
    bind_library(name).map(|inner| LibraryHandle { inner })
}

impl FfiCapability {
    /// The registry or provider issues a validated capability.
    #[allow(dead_code)]
    pub(crate) fn issue(id: impl Into<String>, stage: Option<&str>) -> Self {
        Self {
            identity: std::sync::Arc::new(FfiCapabilityIdentity {
                id: id.into(),
                stage: stage.map(str::to_string),
            }),
        }
    }

    /// Capability ID for auditing.
    pub fn id(&self) -> &str {
        &self.identity.id
    }

    /// Stage for auditing.
    pub fn stage(&self) -> Option<&str> {
        self.identity.stage.as_deref()
    }
}

/// Adapter for the specification's `get_function` operation.
pub fn get_function(
    library: &LibraryHandle,
    name: impl AsRef<str>,
    signature: FfiFnSig,
) -> Result<ForeignFunction, FfiError> {
    library
        .inner
        .bind_fn(name, signature)
        .map(|inner| ForeignFunction { inner })
}

/// Adapter for the specification's `call_ffi` operation.
pub fn call_ffi(function: &ForeignFunction, args: &[FfiValue]) -> Result<FfiValue, FfiError> {
    function.inner.call(args)
}

/// Executes an FFI call with a capability.
///
/// Adds capability information to the `ffi.call` audit template.
pub fn call_with_capability(
    capability: &FfiCapability,
    function: &ForeignFunction,
    args: &[FfiValue],
    envelope: &mut AuditEnvelope,
    effect_flags: &[&str],
) -> Result<FfiValue, FfiError> {
    let result = function.inner.call(args);
    let status = if result.is_ok() { "success" } else { "failed" };
    insert_call_audit_metadata(
        envelope,
        &FfiCallAuditInfo {
            library: function.inner.library_label(),
            symbol: function.inner.symbol(),
            effect_flags,
            status,
            wrapper: None,
            call_site: None,
            capability: Some(capability.id()),
            capability_stage: capability.stage(),
            latency_ns: None,
        },
    );
    result
}

/// Resolves the calling convention from target information and library requirements.
///
/// The minimal implementation uses these defaults.
/// - `windows` + `x86_64` -> `StdCall`
/// - `unix` -> `SysV`
/// - `wasm` -> `WasmSystemV`
pub fn resolve_calling_convention(
    target: &TargetInfo,
    foreign: &LibraryMetadata,
) -> Result<CallingConvention, FfiError> {
    if let Some(preferred) = foreign.preferred_convention.as_ref() {
        if is_supported_convention(target, preferred) {
            return Ok(preferred.clone());
        }
        return Err(FfiError::new(
            FfiErrorKind::UnsupportedPlatform,
            format!(
                "ターゲット {}/{} では呼び出し規約 {:?} を利用できません",
                target.family, target.arch, preferred
            ),
        )
        .with_code(FFI_UNSUPPORTED_PLATFORM_CODE));
    }
    match (target.family, target.arch) {
        ("windows", "x86_64") => Ok(CallingConvention::StdCall),
        ("unix", _) => Ok(CallingConvention::SysV),
        ("wasm", _) => Ok(CallingConvention::WasmSystemV),
        _ => Err(FfiError::new(
            FfiErrorKind::UnsupportedPlatform,
            format!(
                "ターゲット {}/{} の既定 ABI は未対応です",
                target.family, target.arch
            ),
        )
        .with_code(FFI_UNSUPPORTED_PLATFORM_CODE)),
    }
}

fn is_supported_convention(target: &TargetInfo, convention: &CallingConvention) -> bool {
    match convention {
        CallingConvention::C => true,
        CallingConvention::SysV => target.family == "unix",
        CallingConvention::StdCall => target.family == "windows" && target.arch == "x86_64",
        CallingConvention::WasmSystemV => target.family == "wasm",
        CallingConvention::FastCall => target.family == "windows",
        CallingConvention::Custom(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::audit::AuditEnvelope;

    use super::{
        bind_library_handle, call_ffi, call_with_capability, fn_sig, get_function,
        resolve_calling_convention, CallingConvention, FfiCapability, FfiErrorKind, FfiValue,
        LibraryMetadata,
    };
    use crate::ffi::dsl::FfiType;
    use crate::platform::TargetInfo;

    #[test]
    fn adapters_get_function_and_call_ffi_work() {
        let lib = bind_library_handle("demo").expect("library");
        assert_eq!(lib.inner.handle().owner_count(), 1);
        let cloned_lib = lib.clone();
        assert_eq!(lib.inner.handle().owner_count(), 2);
        let raw = get_function(&lib, "answer", fn_sig(vec![], FfiType::I32, false))
            .expect("symbol should bind");
        assert_eq!(raw.inner.library_owner_count(), 3);
        let raw = raw.with_call_handler(Arc::new(|_| Ok(FfiValue::I32(42))));
        drop(cloned_lib);
        drop(lib);
        assert_eq!(raw.inner.library_owner_count(), 1);
        let value = call_ffi(&raw, &[]).expect("call should succeed");
        match value {
            FfiValue::I32(v) => assert_eq!(v, 42),
            _ => panic!("unexpected value"),
        }
    }

    #[test]
    fn facade_get_function_failure_releases_library_owner() {
        let lib = bind_library_handle("demo").expect("library");
        assert_eq!(lib.inner.handle().owner_count(), 1);
        let failure = get_function(&lib, "", fn_sig(vec![], FfiType::Void, false));
        assert!(failure.is_err());
        assert_eq!(lib.inner.handle().owner_count(), 1);
    }

    #[test]
    fn call_with_capability_records_audit_metadata() {
        let lib = bind_library_handle("demo").expect("library");
        let raw = get_function(&lib, "answer", fn_sig(vec![], FfiType::I32, false))
            .expect("symbol should bind")
            .with_call_handler(Arc::new(|_| Ok(FfiValue::I32(7))));
        let capability = FfiCapability::issue("ffi.crypto", Some("beta"));
        let mut envelope = AuditEnvelope::new();
        let _ = call_with_capability(
            &capability,
            &raw,
            &[],
            &mut envelope,
            &["ffi", "unsafe", "audit"],
        )
        .expect("capability call should succeed");
        let ffi = envelope
            .metadata
            .get("ffi")
            .and_then(|v| v.as_object())
            .expect("ffi metadata should exist");
        assert_eq!(
            ffi.get("capability").and_then(|v| v.as_str()),
            Some("ffi.crypto")
        );
        assert_eq!(
            ffi.get("capability_stage").and_then(|v| v.as_str()),
            Some("beta")
        );
        assert_eq!(ffi.get("status").and_then(|v| v.as_str()), Some("success"));
    }

    #[test]
    fn resolve_calling_convention_defaults() {
        let windows = TargetInfo {
            os: "windows",
            arch: "x86_64",
            family: "windows",
        };
        let unix = TargetInfo {
            os: "linux",
            arch: "x86_64",
            family: "unix",
        };
        let wasm = TargetInfo {
            os: "unknown",
            arch: "wasm32",
            family: "wasm",
        };
        let meta = LibraryMetadata::default();
        assert_eq!(
            resolve_calling_convention(&windows, &meta).expect("windows"),
            CallingConvention::StdCall
        );
        assert_eq!(
            resolve_calling_convention(&unix, &meta).expect("unix"),
            CallingConvention::SysV
        );
        assert_eq!(
            resolve_calling_convention(&wasm, &meta).expect("wasm"),
            CallingConvention::WasmSystemV
        );
    }

    #[test]
    fn resolve_calling_convention_reports_unsupported_platform() {
        let target = TargetInfo {
            os: "none",
            arch: "avr",
            family: "none",
        };
        let meta = LibraryMetadata::default();
        let err = resolve_calling_convention(&target, &meta).expect_err("unsupported target");
        assert_eq!(err.kind, FfiErrorKind::UnsupportedPlatform);
        assert_eq!(
            err.diagnostic_code(),
            Some("target.config.unsupported_value")
        );
    }
}
