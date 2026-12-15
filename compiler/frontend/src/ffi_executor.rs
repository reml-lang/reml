//! FFI call executor for the CLI.
//!
//! Resolves a limited set of FFI calls for execution through the frontend.
//! The executor is registered globally and should be installed during initialization.

use std::sync::Arc;

use reml_runtime::ffi::dsl::{
    set_ffi_call_executor, FfiCallExecutor, FfiError, FfiErrorKind, FfiRawFn, FfiValue,
};

/// Diagnostic code for an executor that has already been registered.
const EXECUTOR_ALREADY_SET_CODE: &str = "ffi.call.executor_already_set";
/// Diagnostic code for a failed FFI call.
const FFI_CALL_FAILED_CODE: &str = "ffi.call.failed";

/// Registers the CLI FFI executor globally.
///
/// # Examples
///
/// ```
/// let _ = reml_frontend::ffi_executor::install_cli_ffi_executor();
/// ```
///
/// # Errors
///
/// Returns `Err` if another executor is already registered and replacement is disabled.
///
/// # Notes
///
/// - This writes to global state, so callers should account for repeated initialization.
/// - An existing registration of the CLI executor counts as success.
pub fn install_cli_ffi_executor() -> Result<(), FfiError> {
    let executor = Arc::new(CliFfiExecutor);
    match set_ffi_call_executor(executor) {
        Ok(()) => Ok(()),
        Err(err) => {
            if err.diagnostic_code() == Some(EXECUTOR_ALREADY_SET_CODE) {
                return Ok(());
            }
            Err(err)
        }
    }
}

/// Executor that resolves a limited set of FFI calls for the CLI.
struct CliFfiExecutor;

impl FfiCallExecutor for CliFfiExecutor {
    /// Executes only allowlisted FFI calls.
    fn call(&self, raw: &FfiRawFn, args: &[FfiValue]) -> Result<FfiValue, FfiError> {
        let library = raw.library_label();
        let symbol = raw.symbol();
        if matches!(library, "m" | "libm") && symbol == "cos" {
            return call_libm_cos(args);
        }
        Err(call_failed_error(format!(
            "FFI 呼び出しが未実装です: {library}::{symbol}"
        )))
    }
}

/// Calls `cos` from `libm`.
fn call_libm_cos(args: &[FfiValue]) -> Result<FfiValue, FfiError> {
    if args.len() != 1 {
        return Err(call_failed_error("cos は引数 1 つを要求します"));
    }
    match &args[0] {
        FfiValue::F64(value) => Ok(FfiValue::F64(value.cos())),
        FfiValue::F32(value) => Ok(FfiValue::F32(value.cos())),
        _ => Err(call_failed_error("cos の引数は F32/F64 が必要です")),
    }
}

/// Builds the `FfiError` for a failed call.
fn call_failed_error(message: impl Into<String>) -> FfiError {
    FfiError::new(FfiErrorKind::CallFailed, message).with_code(FFI_CALL_FAILED_CODE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType};

    fn build_raw(library: &str, symbol: &str) -> FfiRawFn {
        let lib = bind_library(library).expect("library should bind");
        lib.bind_fn(symbol, fn_sig(vec![FfiType::F64], FfiType::F64, false))
            .expect("symbol should bind")
    }

    #[test]
    fn cli_executor_accepts_libm_cos() {
        let raw = build_raw("libm", "cos");
        let executor = CliFfiExecutor;
        let value = executor
            .call(&raw, &[FfiValue::F64(0.0)])
            .expect("cos should be allowed");
        match value {
            FfiValue::F64(v) => assert_eq!(v, 1.0),
            _ => panic!("unexpected value"),
        }
    }

    #[test]
    fn cli_executor_rejects_unknown_function() {
        let raw = build_raw("demo", "noop");
        let executor = CliFfiExecutor;
        let err = executor
            .call(&raw, &[FfiValue::F64(0.0)])
            .expect_err("unknown symbol should fail");
        assert_eq!(err.diagnostic_code(), Some("ffi.call.failed"));
    }

    #[test]
    fn cli_executor_rejects_wrong_arity_for_libm_cos() {
        let raw = build_raw("libm", "cos");
        let executor = CliFfiExecutor;
        let err = executor
            .call(&raw, &[])
            .expect_err("arity mismatch should fail");
        assert_eq!(err.diagnostic_code(), Some("ffi.call.failed"));
    }

    #[test]
    fn install_cli_executor_is_idempotent() {
        install_cli_ffi_executor().expect("first install should succeed");
        install_cli_ffi_executor().expect("second install should be treated as success");
    }
}
