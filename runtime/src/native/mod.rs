//! Minimal API for `std.interop.native`.
//!
//! Builds audit metadata for intrinsic calls and embedding entry points
//! that use `effect {native}`.
//! Add audit information with [`insert_inline_asm_audit_metadata`](crate::native::insert_inline_asm_audit_metadata)
//! and perform operations through intrinsic helpers such as [`sqrt_f64`](crate::native::sqrt_f64).

use serde_json::Value;

use crate::audit::AuditEnvelope;

/// Identifier for the square root intrinsic.
pub const INTRINSIC_SQRT_F64: &str = "llvm.sqrt.f64";
/// Identifier for the i64 population count intrinsic.
pub const INTRINSIC_CTPOP_I64: &str = "llvm.ctpop.i64";
/// Identifier for the i32 population count intrinsic.
pub const INTRINSIC_CTPOP_I32: &str = "llvm.ctpop.i32";
/// Identifier for the memory copy intrinsic.
pub const INTRINSIC_MEMCPY_P0_P0_I64: &str = "llvm.memcpy.p0.p0.i64";

/// Type signature of the square root intrinsic.
pub const SIGNATURE_SQRT_F64: &str = "(f64) -> f64";
/// Type signature of the i64 population count intrinsic.
pub const SIGNATURE_CTPOP_I64: &str = "(i64) -> i64";
/// Type signature of the i32 population count intrinsic.
pub const SIGNATURE_CTPOP_I32: &str = "(i32) -> i32";
/// Type signature of the memory copy intrinsic.
pub const SIGNATURE_MEMCPY_P0_P0_I64: &str = "(ptr, ptr, i64) -> void";

/// Inserts `native.inline_asm.*` audit metadata into an `AuditEnvelope`.
///
/// Records the inline assembly template hash and constraint string.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::native::insert_inline_asm_audit_metadata;
/// use serde_json::Value;
///
/// let mut envelope = AuditEnvelope::new();
/// let constraints = ["=r", "r"];
/// insert_inline_asm_audit_metadata(&mut envelope, "hash123", &constraints);
///
/// assert_eq!(
///     envelope.metadata.get("native.inline_asm.used"),
///     Some(&Value::Bool(true))
/// );
/// ```
///
/// # Notes
///
/// - The operation borrows the `AuditEnvelope` mutably.
/// - Borrows `constraints` only for the duration of the call.
/// - The operation is thread-safe as long as the caller does not share the `AuditEnvelope`.
pub fn insert_inline_asm_audit_metadata<S: AsRef<str>>(
    envelope: &mut AuditEnvelope,
    template_hash: &str,
    constraints: &[S],
) {
    record_inline_asm_audit_metadata(envelope, template_hash, constraints);
}

/// Inserts `native.llvm_ir.*` audit metadata into an `AuditEnvelope`.
///
/// Records the LLVM IR template hash and input values.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::native::insert_llvm_ir_audit_metadata;
/// use serde_json::Value;
///
/// let mut envelope = AuditEnvelope::new();
/// let inputs = ["%0", "%1"];
/// insert_llvm_ir_audit_metadata(&mut envelope, "ir-hash", &inputs);
///
/// assert_eq!(
///     envelope.metadata.get("native.llvm_ir.used"),
///     Some(&Value::Bool(true))
/// );
/// ```
///
/// # Notes
///
/// - The operation borrows the `AuditEnvelope` mutably.
/// - Borrows `inputs` only for the duration of the call.
/// - The operation is thread-safe as long as the caller does not share the `AuditEnvelope`.
pub fn insert_llvm_ir_audit_metadata<S: AsRef<str>>(
    envelope: &mut AuditEnvelope,
    template_hash: &str,
    inputs: &[S],
) {
    record_llvm_ir_audit_metadata(envelope, template_hash, inputs);
}

/// Inserts `native.intrinsic.*` audit metadata into an `AuditEnvelope`.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::native::{
///     insert_intrinsic_audit_metadata, INTRINSIC_SQRT_F64, SIGNATURE_SQRT_F64,
/// };
/// use serde_json::Value;
///
/// let mut envelope = AuditEnvelope::new();
/// insert_intrinsic_audit_metadata(&mut envelope, INTRINSIC_SQRT_F64, SIGNATURE_SQRT_F64);
///
/// assert_eq!(
///     envelope.metadata.get("intrinsic.name"),
///     Some(&Value::String(INTRINSIC_SQRT_F64.to_string()))
/// );
/// ```
///
/// # Notes
///
/// - The operation borrows the `AuditEnvelope` mutably.
/// - Borrows `name` and `signature` only for the duration of the call.
/// - The operation is thread-safe as long as the caller does not share the `AuditEnvelope`.
pub fn insert_intrinsic_audit_metadata(envelope: &mut AuditEnvelope, name: &str, signature: &str) {
    record_intrinsic_audit_metadata(envelope, name, signature);
}

/// Inserts `native.embed.*` audit metadata into an `AuditEnvelope`.
///
/// Records the embedding entry point and ABI version.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::native::insert_embed_entrypoint_audit_metadata;
/// use serde_json::Value;
///
/// let mut envelope = AuditEnvelope::new();
/// insert_embed_entrypoint_audit_metadata(&mut envelope, "reml.entry", "0.1");
///
/// assert_eq!(
///     envelope.metadata.get("embed.abi.version"),
///     Some(&Value::String("0.1".to_string()))
/// );
/// ```
///
/// # Notes
///
/// - The operation borrows the `AuditEnvelope` mutably.
/// - Borrows strings only for the duration of the call.
/// - The operation is thread-safe as long as the caller does not share the `AuditEnvelope`.
pub fn insert_embed_entrypoint_audit_metadata(
    envelope: &mut AuditEnvelope,
    entrypoint: &str,
    abi_version: &str,
) {
    record_embed_entrypoint_metadata(envelope, entrypoint, abi_version);
}

/// Records audit metadata for an intrinsic call.
pub(crate) fn record_intrinsic_audit_metadata(
    envelope: &mut AuditEnvelope,
    name: &str,
    signature: &str,
) {
    envelope
        .metadata
        .insert("native.intrinsic.used".into(), Value::Bool(true));
    envelope
        .metadata
        .insert("intrinsic.name".into(), Value::String(name.to_string()));
    envelope.metadata.insert(
        "intrinsic.signature".into(),
        Value::String(signature.to_string()),
    );
}

/// Records audit metadata for an inline assembly call.
pub(crate) fn record_inline_asm_audit_metadata<S: AsRef<str>>(
    envelope: &mut AuditEnvelope,
    template_hash: &str,
    constraints: &[S],
) {
    envelope
        .metadata
        .insert("native.inline_asm.used".into(), Value::Bool(true));
    envelope.metadata.insert(
        "asm.template_hash".into(),
        Value::String(template_hash.to_string()),
    );
    envelope.metadata.insert(
        "asm.constraints".into(),
        Value::Array(
            constraints
                .iter()
                .map(|value| Value::String(value.as_ref().to_string()))
                .collect(),
        ),
    );
}

/// Records audit metadata for an LLVM IR call.
pub(crate) fn record_llvm_ir_audit_metadata<S: AsRef<str>>(
    envelope: &mut AuditEnvelope,
    template_hash: &str,
    inputs: &[S],
) {
    envelope
        .metadata
        .insert("native.llvm_ir.used".into(), Value::Bool(true));
    envelope.metadata.insert(
        "llvm_ir.template_hash".into(),
        Value::String(template_hash.to_string()),
    );
    envelope.metadata.insert(
        "llvm_ir.inputs".into(),
        Value::Array(
            inputs
                .iter()
                .map(|value| Value::String(value.as_ref().to_string()))
                .collect(),
        ),
    );
}

/// Records audit metadata for an embedding entry point.
pub(crate) fn record_embed_entrypoint_metadata(
    envelope: &mut AuditEnvelope,
    entrypoint: &str,
    abi_version: &str,
) {
    envelope.metadata.insert(
        "native.embed.entrypoint".into(),
        Value::String(entrypoint.to_string()),
    );
    envelope.metadata.insert(
        "embed.abi.version".into(),
        Value::String(abi_version.to_string()),
    );
}

/// Executes the square root intrinsic, which requires `effect {native}`.
///
/// With no `audit` envelope, only computes the result.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::native::sqrt_f64;
/// use serde_json::Value;
///
/// let mut envelope = AuditEnvelope::new();
/// let value = sqrt_f64(9.0, Some(&mut envelope));
/// assert_eq!(value, 3.0);
/// assert_eq!(
///     envelope.metadata.get("native.intrinsic.used"),
///     Some(&Value::Bool(true))
/// );
/// ```
///
/// # Notes
///
/// - Borrows the `AuditEnvelope` mutably when present.
/// - The audit envelope is borrowed only for the duration of the call.
/// - Concurrent calls are safe with separate audit envelopes.
pub fn sqrt_f64(value: f64, audit: Option<&mut AuditEnvelope>) -> f64 {
    if let Some(envelope) = audit {
        record_intrinsic_audit_metadata(envelope, INTRINSIC_SQRT_F64, SIGNATURE_SQRT_F64);
    }
    value.sqrt()
}

/// Executes the i64 population count intrinsic, which requires `effect {native}`.
///
/// # Examples
///
/// ```
/// use reml_runtime::native::ctpop_i64;
///
/// let value = ctpop_i64(0b1011_i64, None);
/// assert_eq!(value, 3);
/// ```
///
/// # Notes
///
/// - Returns the `i64` by value.
/// - The audit envelope is borrowed only for the duration of the call.
/// - Concurrent calls are safe with separate audit envelopes.
pub fn ctpop_i64(value: i64, audit: Option<&mut AuditEnvelope>) -> i64 {
    if let Some(envelope) = audit {
        record_intrinsic_audit_metadata(envelope, INTRINSIC_CTPOP_I64, SIGNATURE_CTPOP_I64);
    }
    value.count_ones() as i64
}

/// Executes the i32 population count intrinsic, which requires `effect {native}`.
///
/// # Examples
///
/// ```
/// use reml_runtime::native::ctpop_i32;
///
/// let value = ctpop_i32(0b1011_i32, None);
/// assert_eq!(value, 3);
/// ```
///
/// # Notes
///
/// - Returns the `i32` by value.
/// - The audit envelope is borrowed only for the duration of the call.
/// - Concurrent calls are safe with separate audit envelopes.
pub fn ctpop_i32(value: i32, audit: Option<&mut AuditEnvelope>) -> i32 {
    if let Some(envelope) = audit {
        record_intrinsic_audit_metadata(envelope, INTRINSIC_CTPOP_I32, SIGNATURE_CTPOP_I32);
    }
    value.count_ones() as i32
}

/// Memory copy intrinsic requiring `effect {native}`.
///
/// `count` is the number of elements, and `T` must implement `Copy`.
///
/// # Examples
///
/// ```
/// use reml_runtime::native::memcpy;
///
/// let mut dst = [0_u8; 3];
/// let src = [1_u8, 2, 3];
/// unsafe {
///     memcpy(dst.as_mut_ptr(), src.as_ptr(), dst.len(), None);
/// }
/// assert_eq!(dst, src);
/// ```
///
/// # Safety
///
/// - `dst` must be valid for writing `count` values of type `T`.
/// - `src` must be valid for reading `count` values of type `T`.
/// - The source and destination ranges must be disjoint.
/// - Both ranges must remain allocated throughout the call.
///
/// # Notes
///
/// - Returns no value and transfers no ownership.
/// - Uses `dst` and `src` only for the duration of the call.
/// - Concurrent use is safe when callers ensure exclusive access as required by the pointers.
pub unsafe fn memcpy<T: Copy>(
    dst: *mut T,
    src: *const T,
    count: usize,
    audit: Option<&mut AuditEnvelope>,
) {
    if count == 0 {
        return;
    }
    if let Some(envelope) = audit {
        record_intrinsic_audit_metadata(
            envelope,
            INTRINSIC_MEMCPY_P0_P0_I64,
            SIGNATURE_MEMCPY_P0_P0_I64,
        );
    }
    std::ptr::copy_nonoverlapping(src, dst, count);
}
