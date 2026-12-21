//! Token and ForeignOwner registry for platform processes, with borrowed access to host operations.
use super::{
    config_string_array_from_value, dec_ref, p50_record_field, reml_box_i64,
    reml_foreign_owner_new, reml_get_type_tag, reml_result_err_payload, reml_result_ok_payload,
    reml_unbox_bool, runtime_string_from_abi, REML_TAG_BOOL, REML_TAG_LIST,
};
use crate::concurrency_duration_abi::actor_duration_from_value;
use crate::parse::ffi::string_list_from_value;
use crate::platform::{
    posix::process as posix,
    process::{exit_status_value, posix_legacy_exit_code, wait_for_exit, PlatformChild},
};
use crate::system::audit::{record_process_outcome, ProcessAuditEvent};
use crate::system::process::{
    ensure_process_capability, process_io_error, request_process_stop, ProcessError,
    ProcessErrorKind, ProcessResult, EFFECTS_PROCESS, EFFECTS_PROCESS_BLOCKING,
    EFFECTS_PROCESS_SIGNAL,
};
use crate::system_process_error_abi::{
    runtime_box_declared_process_error, runtime_box_process_error,
};
use once_cell::sync::Lazy;
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};
#[cfg(target_pointer_width = "64")]
const PROCESS_HANDLE_TOKEN_PREFIX: usize = 0xA579_0000_0000_0000;
#[cfg(target_pointer_width = "64")]
const PROCESS_HANDLE_TOKEN_MASK: usize = 0x0000_FFFF_FFFF_FFFF;
#[cfg(target_pointer_width = "32")]
const PROCESS_HANDLE_TOKEN_PREFIX: usize = 0xA579_0000;
#[cfg(target_pointer_width = "32")]
const PROCESS_HANDLE_TOKEN_MASK: usize = 0x0000_FFFF;

#[cfg(not(target_family = "wasm"))]
mod output;
#[cfg(not(target_family = "wasm"))]
mod transfer;

type RuntimeProcessHandle = Arc<Mutex<Option<PlatformChild>>>;
static PROCESS_HANDLE_COUNTER: AtomicUsize = AtomicUsize::new(1);
static PROCESS_HANDLES: Lazy<Mutex<HashMap<usize, RuntimeProcessHandle>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static PROCESS_HANDLE_OWNERS: Lazy<Mutex<HashMap<usize, usize>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

struct RuntimePosixProcessOwner {
    token: usize,
    owner: usize,
}

extern "C" fn release_posix_process_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload = unsafe { Box::from_raw(payload as *mut RuntimePosixProcessOwner) };
    PROCESS_HANDLE_OWNERS.lock().unwrap().remove(&payload.owner);
    PROCESS_HANDLES.lock().unwrap().remove(&payload.token);
}

fn process_handle_token(handle: *mut c_void) -> Option<usize> {
    if handle.is_null() {
        return None;
    }
    let raw = handle as usize;
    if raw & !PROCESS_HANDLE_TOKEN_MASK == PROCESS_HANDLE_TOKEN_PREFIX {
        return Some(raw);
    }
    PROCESS_HANDLE_OWNERS.lock().unwrap().get(&raw).copied()
}

fn process_handle_owner(token: usize) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimePosixProcessOwner { token, owner: 0 }));
    let owner = unsafe {
        reml_foreign_owner_new(payload.cast(), release_posix_process_owner as *mut c_void)
    };
    if owner.is_null() {
        release_posix_process_owner(payload.cast());
        return std::ptr::null_mut();
    }
    unsafe { (*payload).owner = owner as usize };
    PROCESS_HANDLE_OWNERS
        .lock()
        .unwrap()
        .insert(owner as usize, token);
    owner
}

#[no_mangle]
pub extern "C" fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn(
    program: crate::parse::ffi::reml_string_t,
) -> i64 {
    let program = unsafe { runtime_string_from_abi(program) };
    match crate::platform::posix::process::spawn(&program, &[]) {
        Ok(mut child) => child.wait().map(i64::from).unwrap_or(-1),
        Err(_) => -1,
    }
}

fn next_process_handle_token() -> Option<usize> {
    let sequence = PROCESS_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    process_token_from_sequence(sequence)
}

fn process_handle(handle: *mut c_void) -> Option<RuntimeProcessHandle> {
    let token = process_handle_token(handle)?;
    PROCESS_HANDLES.lock().unwrap().get(&token).cloned()
}

fn with_process_handle_mut<T>(
    handle: *mut c_void,
    operation: impl FnOnce(&mut PlatformChild) -> T,
) -> Option<T> {
    let handle = process_handle(handle)?;
    let mut child = handle.lock().unwrap();
    child.as_mut().map(operation)
}

fn release_process_handle(handle: *mut c_void) -> bool {
    if handle.is_null() {
        return false;
    }
    let Some(token) = process_handle_token(handle) else {
        return false;
    };
    PROCESS_HANDLES.lock().unwrap().remove(&token).is_some()
}

#[no_mangle]
pub extern "C" fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle(
    program: crate::parse::ffi::reml_string_t,
    args: *mut c_void,
) -> *mut c_void {
    let program = unsafe { runtime_string_from_abi(program) };
    let args = match unsafe { config_string_array_from_value(args) } {
        Ok(args) => args,
        Err(_) => return std::ptr::null_mut(),
    };
    let arg_refs = args.iter().map(String::as_str).collect::<Vec<_>>();
    let Some(token) = next_process_handle_token() else {
        return std::ptr::null_mut();
    };
    let Ok(child) = posix::spawn(&program, &arg_refs) else {
        return std::ptr::null_mut();
    };
    register_process_handle(token, child.into_child());
    token as *mut c_void
}

#[export_name = "reml_std_platform_posix_process_spawn_handle_v2"]
pub extern "C" fn reml_platform_posix_process_spawn_handle_v2(
    program: crate::parse::ffi::reml_string_t,
    args: *mut c_void,
) -> *mut c_void {
    let program = unsafe { runtime_string_from_abi(program) };
    let args = match decode_v2_process_args(args) {
        Ok(args) => args,
        Err(error) => return error,
    };
    let arg_refs = args.iter().map(String::as_str).collect::<Vec<_>>();
    let context = "std.platform.posix.process.spawn_handle";
    let token = match required_process_handle_token(context) {
        Ok(token) => token,
        Err(error) => return unsafe { reml_result_err_payload(runtime_box_process_error(&error)) },
    };
    let child = match spawn_v2_process(&program, &arg_refs) {
        Ok(child) => child,
        Err(error) => return error,
    };
    register_process_handle(token, child.into_child());
    match registered_process_owner(token, context) {
        Ok(owner) => unsafe { reml_result_ok_payload(owner) },
        Err(error) => unsafe { reml_result_err_payload(runtime_box_process_error(&error)) },
    }
}

#[no_mangle]
pub extern "C" fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle: *mut c_void) -> i64 {
    if posix::guard_wait().is_err() {
        return -1;
    }
    let Some(handle) = process_handle(handle) else {
        return -1;
    };
    wait_for_exit(None, || {
        let mut child = handle.lock().unwrap();
        child
            .as_mut()
            .ok_or_else(process_transferred)?
            .try_wait_posix_legacy()
    })
    .map(|status| i64::from(posix_legacy_exit_code(status)))
    .unwrap_or(-1)
}

fn process_transferred() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "子プロセスの所有権は移転済みです",
    )
}

#[no_mangle]
pub extern "C" fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Ekill(handle: *mut c_void) -> i64 {
    if posix::guard_kill().is_err() {
        return -1;
    }
    with_process_handle_mut(handle, |process| process.kill().map(|()| 0).unwrap_or(-1))
        .unwrap_or(-1)
}

#[export_name = "reml_std_platform_posix_process_kill_v2"]
pub extern "C" fn reml_platform_posix_process_kill_v2(handle: *mut c_void) -> *mut c_void {
    let context = "std.platform.posix.process.kill";
    if let Err(error) = posix::guard_kill() {
        return boxed_platform_process_error(
            ProcessErrorKind::Unsupported,
            error.to_string(),
            context,
        );
    }
    match with_process_handle_mut(handle, PlatformChild::kill) {
        Some(Ok(())) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Some(Err(error)) => boxed_process_io_error(error, context),
        None => boxed_platform_process_error(
            ProcessErrorKind::SpawnFailed,
            "invalid or stale ProcessHandle",
            context,
        ),
    }
}

/// Versioned lifecycle ABI that closes a uniquely owned `ProcessHandle`.
///
/// Checks the token domain before removing the registry entry. Null, wrong-domain, and repeated releases
/// fail without side effects. Dropping the handle leaves the child running.
#[export_name = "reml_std_platform_process_handle_release_v1"]
pub extern "C" fn reml_std_platform_process_handle_release(handle: *mut c_void) -> bool {
    release_process_handle(handle)
}

/// Idempotent fallback called when the backend drops a value at the end of its lexical scope.
#[export_name = "reml_std_platform_process_handle_drop_v1"]
pub extern "C" fn reml_std_platform_process_handle_drop(handle: *mut c_void) {
    if PROCESS_HANDLE_OWNERS
        .lock()
        .unwrap()
        .contains_key(&(handle as usize))
    {
        unsafe { dec_ref(handle) };
    } else {
        let _ = release_process_handle(handle);
    }
}

const SYSTEM_SPAWN: &str = "std.platform.system.process.spawn";
const SYSTEM_WAIT: &str = "std.platform.system.process.wait";
const SYSTEM_KILL: &str = "std.platform.system.process.kill";

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_platform_system_process_spawn_v1"]
pub extern "C" fn reml_platform_system_process_spawn_v1(
    command: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    platform_process_result(spawn_system_process(command, options))
}

#[cfg(not(target_family = "wasm"))]
fn spawn_system_process(command: *mut c_void, options: *mut c_void) -> ProcessResult<*mut c_void> {
    guard_system_process(EFFECTS_PROCESS, SYSTEM_SPAWN)?;
    validate_spawn_options(options)?;
    let mut command = crate::system_process_abi::runtime_system_native_command(command, false)
        .map_err(|message| {
            ProcessError::new(ProcessErrorKind::SpawnFailed, message).with_context(SYSTEM_SPAWN)
        })?;
    let token = required_process_handle_token(SYSTEM_SPAWN)?;
    let child = PlatformChild::spawn(&mut command)
        .map_err(|error| process_io_error(error, SYSTEM_SPAWN))?;
    record_process_outcome(ProcessAuditEvent::Spawn, &child, None, None, None);
    register_process_handle(token, child);
    registered_process_owner(token, SYSTEM_SPAWN)
}

#[cfg(not(target_family = "wasm"))]
fn validate_spawn_options(options: *mut c_void) -> ProcessResult<()> {
    let detach = p50_record_field(options, 3, 4)
        .filter(|value| !value.is_null() && unsafe { reml_get_type_tag(*value) } == REML_TAG_BOOL)
        .ok_or_else(|| {
            ProcessError::new(ProcessErrorKind::SpawnFailed, "invalid SpawnOptions record")
                .with_context(SYSTEM_SPAWN)
        })?;
    let redirects = (0..3)
        .any(|index| p50_record_field(options, index, 4).is_some_and(|value| !value.is_null()));
    if unsafe { reml_unbox_bool(detach) } || redirects {
        return Err(ProcessError::new(
            ProcessErrorKind::Unsupported,
            "SpawnOptionsのdetachと入出力の指定は未対応です",
        )
        .with_context(SYSTEM_SPAWN));
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_platform_system_process_wait_v1"]
pub extern "C" fn reml_platform_system_process_wait_v1(
    handle: *mut c_void,
    timeout: *mut c_void,
) -> *mut c_void {
    platform_process_result(
        wait_system_process(handle, timeout).map(|status| unsafe { reml_box_i64(status) }),
    )
}

#[cfg(not(target_family = "wasm"))]
fn wait_system_process(handle: *mut c_void, timeout: *mut c_void) -> ProcessResult<i64> {
    guard_system_process(EFFECTS_PROCESS_BLOCKING, SYSTEM_WAIT)?;
    let handle = process_handle(handle).ok_or_else(|| stale_process_handle(SYSTEM_WAIT))?;
    let timeout = if timeout.is_null() {
        None
    } else {
        Some(actor_duration_from_value(timeout).ok_or_else(|| {
            ProcessError::new(ProcessErrorKind::SpawnFailed, "invalid timeout Duration")
                .with_context(SYSTEM_WAIT)
        })?)
    };
    let result = wait_for_exit(timeout, || {
        let mut child = handle.lock().unwrap();
        child.as_mut().ok_or_else(process_transferred)?.try_wait()
    })
    .map(exit_status_value)
    .map_err(|error| process_io_error(error, SYSTEM_WAIT));
    if let Some(child) = handle.lock().unwrap().as_ref() {
        record_process_outcome(
            ProcessAuditEvent::Wait,
            child,
            result.as_ref().ok().copied(),
            None,
            result.as_ref().err().map(|error| error.kind.as_str()),
        );
    }
    result
}

#[export_name = "reml_std_platform_system_process_kill_v1"]
pub extern "C" fn reml_platform_system_process_kill_v1(
    handle: *mut c_void,
    signal: i64,
) -> *mut c_void {
    match kill_system_process(handle, signal) {
        Ok(()) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => unsafe { reml_result_err_payload(runtime_box_process_error(&error)) },
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_platform_system_process_kill_v2"]
pub extern "C" fn reml_platform_system_process_kill_v2(
    handle: *mut c_void,
    signal: i64,
) -> *mut c_void {
    platform_process_result(kill_system_process(handle, signal).map(|()| std::ptr::null_mut()))
}

fn kill_system_process(handle: *mut c_void, signal: i64) -> ProcessResult<()> {
    guard_system_process(EFFECTS_PROCESS_SIGNAL, SYSTEM_KILL)?;
    with_process_handle_mut(handle, |process| {
        let result = request_process_stop(process, signal);
        record_process_outcome(
            ProcessAuditEvent::Kill,
            process,
            None,
            Some(signal),
            result.as_ref().err().map(|error| error.kind.as_str()),
        );
        result
    })
    .ok_or_else(|| stale_process_handle(SYSTEM_KILL))?
}

fn guard_system_process(effects: &[&str], context: &'static str) -> ProcessResult<()> {
    ensure_process_capability(effects).map_err(|error| error.with_context(context))
}

fn stale_process_handle(context: &'static str) -> ProcessError {
    ProcessError::new(
        ProcessErrorKind::SpawnFailed,
        "invalid or stale ProcessHandle",
    )
    .with_context(context)
}

#[cfg(not(target_family = "wasm"))]
fn platform_process_result(result: ProcessResult<*mut c_void>) -> *mut c_void {
    match result {
        Ok(value) => unsafe { reml_result_ok_payload(value) },
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_declared_process_error(&error))
        },
    }
}

fn boxed_process_io_error(error: std::io::Error, context: &'static str) -> *mut c_void {
    unsafe { reml_result_err_payload(runtime_box_process_error(&process_io_error(error, context))) }
}

fn decode_v2_process_args(args: *mut c_void) -> Result<Vec<String>, *mut c_void> {
    let decoded = if !args.is_null() && unsafe { reml_get_type_tag(args) } == REML_TAG_LIST {
        string_list_from_value(args).map_err(|error| format!("invalid argv List<Str>: {error:?}"))
    } else {
        unsafe { config_string_array_from_value(args) }
    };
    decoded.map_err(|message| {
        boxed_platform_process_error(
            crate::system::process::ProcessErrorKind::SpawnFailed,
            message,
            "std.platform.posix.process.spawn_handle",
        )
    })
}

fn spawn_v2_process(
    program: &str,
    args: &[&str],
) -> Result<crate::platform::posix::process::PosixProcess, *mut c_void> {
    match crate::platform::posix::process::spawn(program, args) {
        Ok(child) => Ok(child),
        Err(error) => {
            let error = process_error_from_spawn(&error);
            Err(unsafe { reml_result_err_payload(runtime_box_process_error(&error)) })
        }
    }
}

fn required_process_handle_token(context: &'static str) -> ProcessResult<usize> {
    next_process_handle_token().ok_or_else(|| {
        ProcessError::new(
            ProcessErrorKind::SpawnFailed,
            "process handle token space exhausted",
        )
        .with_context(context)
    })
}

fn registered_process_owner(token: usize, context: &'static str) -> ProcessResult<*mut c_void> {
    let owner = process_handle_owner(token);
    if owner.is_null() {
        return Err(ProcessError::new(
            ProcessErrorKind::SpawnFailed,
            "process handle owner allocation failed",
        )
        .with_context(context));
    }
    Ok(owner)
}

fn process_token_from_sequence(sequence: usize) -> Option<usize> {
    (sequence != 0 && sequence <= PROCESS_HANDLE_TOKEN_MASK)
        .then_some(PROCESS_HANDLE_TOKEN_PREFIX | sequence)
}

fn register_process_handle(token: usize, child: PlatformChild) {
    PROCESS_HANDLES
        .lock()
        .unwrap()
        .insert(token, Arc::new(Mutex::new(Some(child))));
}

fn process_error_from_spawn(
    error: &crate::platform::PlatformError,
) -> crate::system::process::ProcessError {
    crate::system::process::ProcessError::new(
        match error.kind {
            crate::platform::PlatformErrorKind::CapabilityDenied
            | crate::platform::PlatformErrorKind::Unsupported => {
                crate::system::process::ProcessErrorKind::Unsupported
            }
            crate::platform::PlatformErrorKind::InvalidInput
            | crate::platform::PlatformErrorKind::SystemFailure => {
                crate::system::process::ProcessErrorKind::SpawnFailed
            }
        },
        error.to_string(),
    )
    .with_context("std.platform.posix.process.spawn_handle")
}

fn boxed_platform_process_error(
    kind: crate::system::process::ProcessErrorKind,
    message: impl Into<String>,
    context: &'static str,
) -> *mut c_void {
    let error = ProcessError::new(kind, message).with_context(context);
    unsafe { reml_result_err_payload(runtime_box_process_error(&error)) }
}

#[cfg(all(test, not(feature = "metrics")))]
mod platform_process_runtime_tests {
    use super::*;
    use crate::runtime_abi_tests::{build_string_array, decode_err_payload, decode_ok_payload};
    unsafe extern "C" {
        fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn(
            program: crate::parse::ffi::reml_string_t,
        ) -> i64;
        fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle(
            program: crate::parse::ffi::reml_string_t,
            args: *mut c_void,
        ) -> *mut c_void;
        fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle: *mut c_void) -> i64;
        fn std_u002Eplatform_u002Eposix_u002Eprocess_u002Ekill(handle: *mut c_void) -> i64;
    }
    #[cfg(unix)]
    #[test]
    fn platform_posix_process_spawn_bridge_observes_success_exit_code() {
        let program = "/usr/bin/true";
        let exit_code = unsafe {
            std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn(crate::parse::ffi::reml_string_t {
                data: program.as_ptr(),
                length: program.len() as i64,
            })
        };
        assert_eq!(
            exit_code, 0,
            "POSIX process spawn success-only lane should observe /usr/bin/true exit code"
        );
    }

    #[cfg(unix)]
    #[test]
    fn platform_posix_process_wait_bridge_observes_success_exit_code() {
        let program = "/usr/bin/true";
        let handle = unsafe {
            std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle(
                crate::parse::ffi::reml_string_t {
                    data: program.as_ptr(),
                    length: program.len() as i64,
                },
                build_string_array(&[]),
            )
        };
        assert!(
            !handle.is_null(),
            "POSIX process spawn_handle should return an opaque process handle"
        );
        let exit_code = unsafe { std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle) };
        assert_eq!(
            exit_code, 0,
            "POSIX process wait should observe /usr/bin/true exit code"
        );
        assert!(super::reml_std_platform_process_handle_release(handle));
    }

    #[cfg(unix)]
    #[test]
    fn platform_posix_process_kill_bridge_observes_success_status() {
        let program = "/bin/sleep";
        let handle = unsafe {
            std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle(
                crate::parse::ffi::reml_string_t {
                    data: program.as_ptr(),
                    length: program.len() as i64,
                },
                build_string_array(&["5"]),
            )
        };
        assert!(
            !handle.is_null(),
            "POSIX process spawn_handle should return a killable process handle"
        );
        let kill_status = unsafe { std_u002Eplatform_u002Eposix_u002Eprocess_u002Ekill(handle) };
        assert_eq!(kill_status, 0, "POSIX process kill should report success");
        let _ = unsafe { std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle) };
        assert!(super::reml_std_platform_process_handle_release(handle));
    }

    #[cfg(unix)]
    #[test]
    fn platform_posix_process_v2_returns_results_and_borrows_handles() {
        let program = "/bin/sleep";
        let spawned = super::reml_platform_posix_process_spawn_handle_v2(
            crate::parse::ffi::reml_string_t {
                data: program.as_ptr(),
                length: program.len() as i64,
            },
            build_string_array(&["5"]),
        );
        let handle = decode_ok_payload(spawned);
        assert!(!handle.is_null());
        let killed = super::reml_platform_posix_process_kill_v2(handle);
        assert!(decode_ok_payload(killed).is_null());
        unsafe { super::dec_ref(killed) };
        let _ = unsafe { std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle) };
        assert!(super::reml_std_platform_process_handle_release(handle));

        let stale = super::reml_platform_posix_process_kill_v2(handle);
        let error = decode_err_payload(stale);
        assert!(!error.is_null(), "stale handle must return ProcessError");
        unsafe {
            super::dec_ref(stale);
            super::dec_ref(spawned);
        }
    }

    #[test]
    fn platform_posix_process_v2_borrows_argv_in_list_order() {
        let values = ["a", "b c"].map(|text| unsafe { crate::runtime_box_string(text) });
        let list = unsafe { crate::runtime_build_ptr_list_payload(&values) };
        for value in values {
            unsafe { dec_ref(value) };
        }
        for _ in 0..2 {
            assert_eq!(decode_v2_process_args(list).unwrap(), ["a", "b c"]);
        }
        unsafe { dec_ref(list) };
    }

    #[test]
    fn platform_system_process_kill_v1_reports_stale_handles_as_errors() {
        let result = super::reml_platform_system_process_kill_v1(std::ptr::null_mut(), 15);
        assert!(!decode_err_payload(result).is_null());
        unsafe { super::dec_ref(result) };
    }

    #[cfg(unix)]
    #[test]
    fn platform_process_handles_use_typed_tokens_and_reject_double_release() {
        let program = "/usr/bin/true";
        let handle = unsafe {
            std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle(
                crate::parse::ffi::reml_string_t {
                    data: program.as_ptr(),
                    length: program.len() as i64,
                },
                build_string_array(&[]),
            )
        };
        assert_eq!(
            handle as usize & !super::PROCESS_HANDLE_TOKEN_MASK,
            super::PROCESS_HANDLE_TOKEN_PREFIX,
            "ProcessHandle token must stay in its reserved domain"
        );
        assert!(super::PROCESS_HANDLES
            .lock()
            .unwrap()
            .contains_key(&(handle as usize)));
        assert_eq!(
            unsafe { std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle) },
            0
        );
        assert!(super::reml_std_platform_process_handle_release(handle));
        assert!(!super::reml_std_platform_process_handle_release(handle));
        assert_eq!(
            unsafe { std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle) },
            -1,
            "released token must not be dereferenced"
        );
        assert!(!super::reml_std_platform_process_handle_release(
            std::ptr::null_mut()
        ));
        assert!(!super::reml_std_platform_process_handle_release(
            std::ptr::dangling_mut::<std::ffi::c_void>()
        ));
    }
}

#[cfg(test)]
mod process_boundary_tests {
    use super::*;
    use crate::{
        config_string_from_value, p50_errors_record_fields, reml_adt_payload, reml_box_i64,
        reml_is_ctor_tag, RESULT_TAG_ERR,
    };
    #[cfg(unix)]
    use std::time::{Duration, Instant};
    fn text(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }
    fn error(result: *mut c_void, context: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(result), 3) }.unwrap();
        assert_eq!(
            unsafe { config_string_from_value(fields[0]) }
                .unwrap()
                .as_deref(),
            Some(context)
        );
        assert!(unsafe { reml_is_ctor_tag(fields[1], 0) });
        unsafe { dec_ref(result) };
    }
    #[test]
    fn invalid_tokens_preserve_legacy_and_v2_errors_without_accessing_the_child() {
        for handle in [
            std::ptr::null_mut(),
            std::ptr::dangling_mut::<c_void>(),
            PROCESS_HANDLE_TOKEN_PREFIX as *mut c_void,
        ] {
            assert_eq!(
                std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(handle),
                -1
            );
            assert_eq!(
                std_u002Eplatform_u002Eposix_u002Eprocess_u002Ekill(handle),
                -1
            );
            let mut called = false;
            assert!(with_process_handle_mut(handle, |_| {
                called = true;
            })
            .is_none());
            assert!(!called);
            assert!(!reml_std_platform_process_handle_release(handle));
            reml_std_platform_process_handle_drop(handle);
            // POSIX の操作は Unix 以外ではハンドルを調べる前に Unsupported になる。
            #[cfg(unix)]
            error(
                reml_platform_posix_process_kill_v2(handle),
                "std.platform.posix.process.kill",
            );
            error(
                reml_platform_system_process_kill_v1(handle, 15),
                "std.platform.system.process.kill",
            );
        }
    }
    #[test]
    fn spawn_rejects_invalid_args_before_allocating_a_handle() {
        let before = PROCESS_HANDLE_COUNTER.load(Ordering::Relaxed);
        let invalid = unsafe { reml_box_i64(1) };
        assert!(std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn_handle(
            text("/missing/cmr-program"),
            invalid
        )
        .is_null());
        error(
            reml_platform_posix_process_spawn_handle_v2(text("/missing/cmr-program"), invalid),
            "std.platform.posix.process.spawn_handle",
        );
        assert_eq!(PROCESS_HANDLE_COUNTER.load(Ordering::Relaxed), before);
        unsafe { dec_ref(invalid) };
    }
    #[cfg(unix)]
    #[test]
    fn foreign_owner_releases_the_registry_entry_only_on_last_drop() {
        let child = crate::platform::posix::process::spawn("/usr/bin/true", &[]).unwrap();
        let token = next_process_handle_token().unwrap();
        register_process_handle(token, child.into_child());
        let owner = process_handle_owner(token);
        assert!(!owner.is_null());
        assert_eq!(process_handle_token(owner), Some(token));
        unsafe { crate::inc_ref(owner) };
        reml_std_platform_process_handle_drop(owner);
        assert!(PROCESS_HANDLES.lock().unwrap().contains_key(&token));
        assert!(PROCESS_HANDLE_OWNERS
            .lock()
            .unwrap()
            .contains_key(&(owner as usize)));
        assert_eq!(
            std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait(owner),
            0
        );
        assert!(reml_std_platform_process_handle_release(owner));
        assert!(!reml_std_platform_process_handle_release(owner));
        assert!(PROCESS_HANDLE_OWNERS
            .lock()
            .unwrap()
            .contains_key(&(owner as usize)));
        reml_std_platform_process_handle_drop(owner);
        assert!(!PROCESS_HANDLES.lock().unwrap().contains_key(&token));
        assert!(!PROCESS_HANDLE_OWNERS
            .lock()
            .unwrap()
            .contains_key(&(owner as usize)));
        assert_eq!(process_handle_token(owner), None);
        reml_std_platform_process_handle_drop(owner);
        assert!(!reml_std_platform_process_handle_release(owner));
    }
    #[test]
    fn process_token_boundaries_reject_invalid_ids_and_preserve_the_prefix() {
        assert_eq!(process_token_from_sequence(0), None);
        assert_eq!(
            process_token_from_sequence(1),
            Some(PROCESS_HANDLE_TOKEN_PREFIX | 1)
        );
        assert_eq!(
            process_token_from_sequence(PROCESS_HANDLE_TOKEN_MASK),
            Some(PROCESS_HANDLE_TOKEN_PREFIX | PROCESS_HANDLE_TOKEN_MASK)
        );
        assert_eq!(
            process_token_from_sequence(PROCESS_HANDLE_TOKEN_MASK + 1),
            None
        );
    }

    #[cfg(unix)]
    fn spawn_platform_command(program: &str, args: &[&str]) -> *mut c_void {
        let strings = args
            .iter()
            .map(|arg| unsafe { crate::runtime_box_string(arg) })
            .collect::<Vec<_>>();
        let argv = unsafe { crate::runtime_build_ptr_list_payload(&strings) };
        let mut command_fields = [
            unsafe { crate::runtime_box_string(program) },
            argv,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        ];
        let mut option_fields = [
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            unsafe { crate::reml_box_bool(0) },
        ];
        let command = unsafe { crate::reml_record_from(5, command_fields.as_mut_ptr()) };
        let options = unsafe { crate::reml_record_from(4, option_fields.as_mut_ptr()) };
        let result = reml_platform_system_process_spawn_v1(command, options);
        for value in strings
            .into_iter()
            .chain(command_fields)
            .chain(option_fields)
            .chain([command, options])
        {
            unsafe { dec_ref(value) };
        }
        assert!(unsafe { reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
        let handle = unsafe { reml_adt_payload(result) };
        assert!(!handle.is_null());
        unsafe {
            crate::inc_ref(handle);
            dec_ref(result);
        }
        handle
    }

    #[cfg(unix)]
    fn wait_status(handle: *mut c_void) -> i64 {
        let result = reml_platform_system_process_wait_v1(handle, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
        let status = unsafe { crate::reml_unbox_i64(reml_adt_payload(result)) };
        unsafe { dec_ref(result) };
        status
    }

    #[cfg(unix)]
    fn process_transfer_launch() -> u64 {
        crate::with_native_launch_capabilities("process@experimental".into(), || {
            crate::launch_capability_abi::reml_capture_launch_capabilities_v1()
        })
    }

    #[cfg(unix)]
    #[test]
    fn process_transfer_invalidates_both_former_owners_and_keeps_the_cached_exit() {
        use crate::system_process_abi::{
            reml_runtime_system_process_wait_v3, runtime_system_child_from_value,
        };

        let original = spawn_platform_command("/bin/sh", &["-c", "exit 23"]);
        assert_eq!(wait_status(original), 23);
        // ABI呼出し後も元の参照を検査できるように、この試験だけで参照を残す。
        unsafe { crate::inc_ref(original) };
        let launch = process_transfer_launch();
        let converted = transfer::into_child(original, launch);
        assert!(unsafe { reml_is_ctor_tag(converted, crate::RESULT_TAG_OK) });
        assert!(process_handle(original).is_none());
        let child = unsafe { reml_adt_payload(converted) };
        let waited = reml_runtime_system_process_wait_v3(child, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(waited, crate::RESULT_TAG_OK) });
        assert_eq!(
            unsafe { crate::reml_unbox_i64(reml_adt_payload(waited)) },
            23
        );

        unsafe { crate::inc_ref(child) };
        let returned = transfer::from_child(child, launch);
        crate::launch_capability_abi::reml_release_launch_capabilities_v1(launch);
        assert!(unsafe { reml_is_ctor_tag(returned, crate::RESULT_TAG_OK) });
        assert!(runtime_system_child_from_value(child)
            .unwrap()
            .with_child(PlatformChild::try_wait)
            .is_err());
        assert_eq!(wait_status(unsafe { reml_adt_payload(returned) }), 23);
        for value in [returned, waited, converted, original] {
            unsafe { dec_ref(value) };
        }
    }

    #[cfg(unix)]
    #[test]
    fn process_transfer_returns_the_same_scoped_owner_on_unsupported_conversion() {
        use crate::system_process_abi::{new_system_child_slot, runtime_system_child_from_value};

        let owner = new_system_child_slot(true);
        let scoped = runtime_system_child_from_value(owner).unwrap();
        scoped.set_child(
            PlatformChild::spawn(&mut std::process::Command::new("/usr/bin/true")).unwrap(),
        );
        let launch = process_transfer_launch();
        let rejected = transfer::from_child(owner, launch);
        crate::launch_capability_abi::reml_release_launch_capabilities_v1(launch);
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        let tuple = unsafe { reml_adt_payload(rejected) };
        assert_eq!(unsafe { crate::reml_tuple_get(tuple, 0) }, owner);
        let error = unsafe { crate::reml_tuple_get(tuple, 1) };
        let fields = unsafe { p50_errors_record_fields(error, 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[1], 4) });
        assert!(scoped.with_child(PlatformChild::wait).unwrap().success());
        unsafe { dec_ref(rejected) };
    }

    #[cfg(unix)]
    #[test]
    fn denied_process_transfer_preserves_the_standard_owner() {
        use crate::system_process_abi::{new_system_child_slot, runtime_system_child_from_value};

        let owner = new_system_child_slot(false);
        let source = runtime_system_child_from_value(owner).unwrap();
        source.set_child(
            PlatformChild::spawn(std::process::Command::new("/bin/sh").args(["-c", "exit 7"]))
                .unwrap(),
        );
        let launch = crate::with_native_launch_capabilities(String::new(), || {
            crate::launch_capability_abi::reml_capture_launch_capabilities_v1()
        });
        let rejected = transfer::from_child(owner, launch);
        crate::launch_capability_abi::reml_release_launch_capabilities_v1(launch);
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        let tuple = unsafe { reml_adt_payload(rejected) };
        assert_eq!(unsafe { crate::reml_tuple_get(tuple, 0) }, owner);
        let error = unsafe { crate::reml_tuple_get(tuple, 1) };
        let fields = unsafe { p50_errors_record_fields(error, 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[1], 1) });
        assert_eq!(
            source.with_child(PlatformChild::wait).unwrap().code(),
            Some(7)
        );
        unsafe { dec_ref(rejected) };
    }

    #[cfg(unix)]
    #[test]
    fn platform_wait_timeout_preserves_the_handle_and_terminal_status() {
        let handle = spawn_platform_command("/bin/sleep", &["15"]);
        let mut fields = [unsafe { reml_box_i64(0) }, unsafe { reml_box_i64(0) }];
        let duration = unsafe { crate::reml_record_from(2, fields.as_mut_ptr()) };
        let timeout = reml_platform_system_process_wait_v1(handle, duration);
        assert!(unsafe { reml_is_ctor_tag(timeout, RESULT_TAG_ERR) });
        let error_fields =
            unsafe { p50_errors_record_fields(reml_adt_payload(timeout), 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(error_fields[0], 2) });
        for value in fields.into_iter().chain([duration, timeout]) {
            unsafe { dec_ref(value) };
        }
        let stopped = reml_platform_system_process_kill_v2(handle, i64::from(libc::SIGTERM));
        assert!(unsafe { reml_is_ctor_tag(stopped, crate::RESULT_TAG_OK) });
        unsafe { dec_ref(stopped) };
        assert_eq!(wait_status(handle), -i64::from(libc::SIGTERM));
        assert_eq!(wait_status(handle), -i64::from(libc::SIGTERM));
        error(
            reml_platform_system_process_kill_v1(handle, 15),
            SYSTEM_KILL,
        );
        reml_std_platform_process_handle_drop(handle);

        let natural = spawn_platform_command("/bin/sh", &["-c", "exit 23"]);
        assert_eq!(wait_status(natural), 23);
        reml_std_platform_process_handle_drop(natural);
    }

    #[cfg(unix)]
    #[test]
    fn platform_drop_returns_before_exit_and_reaps_after_natural_exit() {
        let workspace = tempfile::tempdir().unwrap();
        let dir = workspace.path().to_str().unwrap();
        let handle = spawn_platform_command(
            "/bin/sh",
            &[
                "-c",
                "while [ ! -e \"$1/finish\" ]; do /bin/sleep 0.01; done; : > \"$1/completed\"",
                "reml-test",
                dir,
            ],
        );
        let pid = with_process_handle_mut(handle, |process| process.pid())
            .flatten()
            .unwrap() as libc::pid_t;
        let (dropped, observer) = std::sync::mpsc::channel();
        let finish = workspace.path().join("finish");
        let watchdog = std::thread::spawn(move || {
            let returned = observer.recv_timeout(Duration::from_secs(3)).is_ok();
            let child_live = unsafe { libc::kill(pid, 0) } == 0;
            std::fs::write(finish, b"").unwrap();
            (returned, child_live)
        });
        reml_std_platform_process_handle_drop(handle);
        let _ = dropped.send(());
        assert_eq!(watchdog.join().unwrap(), (true, true));
        let deadline = Instant::now() + Duration::from_secs(5);
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                Instant::now() < deadline,
                "自然終了した子の回収が完了していません"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
        assert!(workspace.path().join("completed").is_file());
        assert_eq!(
            unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) },
            -1
        );
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
        assert!(process_handle(handle).is_none());
    }
}
