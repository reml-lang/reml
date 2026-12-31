//! Tests diagnostic results, rejection behavior, and ownership.
use super::*;

#[test]
fn runtime_abi_default_checked_diagnostic_handle_lifecycle() {
    let message = "default checked diagnostic";
    let builder = reml_runtime_diagnostics_builder_checked_v1(RuntimeAbiString {
        data: message.as_ptr().cast(),
        length: message.len() as i64,
    });
    assert_eq!(builder.status, 0);
    let diagnostic = reml_runtime_diagnostics_finish_checked_v1(builder.value);
    assert_eq!(diagnostic.status, 0);
    assert_eq!(
        reml_runtime_diagnostics_release_v1(diagnostic.value).status,
        0
    );
}

#[test]
fn runtime_abi_default_build_diag_shim_builds_guard_diagnostic() {
    let _ = take_runtime_abi_diagnostics();
    let builder = reml_runtime_diag_builder(RuntimeAbiString {
        data: "runtime_abi message".as_ptr() as *const i8,
        length: "runtime_abi message".len() as i64,
    });
    let builder = reml_runtime_diag_with_code(
        builder,
        RuntimeAbiString {
            data: "runtime_abi.code".as_ptr() as *const i8,
            length: "runtime_abi.code".len() as i64,
        },
    );
    let builder = reml_runtime_diag_add_hint(
        builder,
        RuntimeAbiString {
            data: "hint".as_ptr() as *const i8,
            length: "hint".len() as i64,
        },
    );
    let diagnostic = reml_runtime_diag_finish(builder);
    let diagnostic = unsafe { Box::from_raw(diagnostic as *mut GuardDiagnostic) };
    assert_eq!(diagnostic.code, "runtime_abi.code");
    assert_eq!(diagnostic.message, "runtime_abi message");
    assert_eq!(diagnostic.notes.len(), 1);

    let captured = take_runtime_abi_diagnostics();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0].code, "runtime_abi.code");
    assert_eq!(captured[0].message, "runtime_abi message");
}
