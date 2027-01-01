//! Borrowed Command values, Child registry and ownership, and host process control.
use super::{
    config_string_from_value, dec_ref, inc_ref, p50_record_field, reml_array_from, reml_box_bool,
    reml_box_i64, reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag,
    reml_record_from, reml_result_err_payload, reml_result_ok_payload, reml_unbox_bool,
    reml_unbox_i64, runtime_box_string, runtime_collect_ptr_list, runtime_iter_values_from_input,
    runtime_map_entries, runtime_map_insert_owned_local, runtime_string_from_abi,
    List_u002Epush_back, Map_u002Eempty_map, RemlArray, RemlRecord, REML_TAG_ARRAY, REML_TAG_BOOL,
    REML_TAG_FOREIGN_OWNER, REML_TAG_INT, REML_TAG_LIST, REML_TAG_RECORD, REML_TAG_STRING,
};
use crate::bytes_array_abi::runtime_box_bytes_array;
use crate::platform::process::{exit_status_value, wait_until_exit, PlatformChild};
use crate::system::audit::{record_process_outcome, ProcessAuditEvent};
use crate::system::process::{
    ProcessError, ProcessErrorKind, EFFECTS_PROCESS, EFFECTS_PROCESS_BLOCKING,
    EFFECTS_PROCESS_SIGNAL,
};
use crate::{
    concurrency_control_abi::p50_deadline_from_value,
    concurrency_duration_abi::actor_duration_from_value,
    system_process_error_abi::{runtime_box_declared_process_error, runtime_box_process_error},
};
use once_cell::sync::Lazy;
use std::{
    collections::BTreeSet,
    ffi::c_void,
    io::Read,
    sync::Mutex,
    time::{Duration as StdDuration, Instant},
};

#[cfg(not(target_family = "wasm"))]
mod child_scope;
#[cfg(not(target_family = "wasm"))]
mod control;

const SYSTEM_CHILD_HANDLE_MAGIC: u64 = 0x5359534348494C44; // "SYSCHILD"
const PROCESS_OUTPUT_CONTEXT: &str = "std.os.process.output";

#[repr(C)]
struct RuntimeSystemChildHandle {
    magic: u64,
    child: Mutex<Option<PlatformChild>>,
}

static SYSTEM_CHILD_PAYLOADS: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_arg"]
pub extern "C" fn reml_runtime_system_process_arg(
    command: *mut c_void,
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let Some([program, args, cwd, env, stdio, detach]) = runtime_system_command_fields(command)
    else {
        return std::ptr::null_mut();
    };
    if program.is_null() {
        return std::ptr::null_mut();
    }
    let value = unsafe { runtime_box_string(&runtime_string_from_abi(value)) };
    let Some(next_args) = append_system_arg(args, value) else {
        return std::ptr::null_mut();
    };
    let next =
        unsafe { runtime_system_owned_command([program, next_args, cwd, env, stdio, detach]) };
    unsafe {
        dec_ref(next_args);
        dec_ref(value);
    }
    next
}

/// Returns `program`, `args`, `cwd`, `env`, `stdio`, and `detach` without retaining them.
fn runtime_system_command_fields(value: *mut c_void) -> Option<[*mut c_void; 6]> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(value as *const RemlRecord) };
    if record.field_count != 6 || record.values.is_null() {
        return None;
    }
    Some(std::array::from_fn(|index| unsafe {
        *record.values.add(index)
    }))
}

unsafe fn runtime_system_owned_command(fields: [*mut c_void; 6]) -> *mut c_void {
    let mut fields = fields;
    unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

fn system_io_error(error: std::io::Error, context: &'static str) -> ProcessError {
    let kind = match error.kind() {
        std::io::ErrorKind::PermissionDenied => ProcessErrorKind::PermissionDenied,
        std::io::ErrorKind::TimedOut => ProcessErrorKind::TimedOut,
        _ => ProcessErrorKind::SpawnFailed,
    };
    ProcessError::new(kind, error.to_string()).with_context(context)
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_command"]
pub extern "C" fn reml_runtime_system_process_command(program: *mut c_void) -> *mut c_void {
    if runtime_system_string_value(program).is_none() {
        return std::ptr::null_mut();
    }
    let absent = std::ptr::null_mut();
    unsafe {
        let detach = reml_box_bool(0);
        let command =
            runtime_system_owned_command([program, absent, absent, absent, absent, detach]);
        dec_ref(detach);
        command
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_args"]
pub extern "C" fn reml_runtime_system_process_args(
    command: *mut c_void,
    values: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some([program, args, cwd, env, stdio, detach]) = runtime_system_command_fields(command)
        else {
            return std::ptr::null_mut();
        };
        let Some(values) = (unsafe { runtime_iter_values_from_input(values) }) else {
            return std::ptr::null_mut();
        };
        let mut combined = unsafe { runtime_collect_ptr_list(args) };
        for value in values {
            if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_STRING {
                return std::ptr::null_mut();
            }
            combined.push(value);
        }
        let next_args = unsafe { reml_array_from(combined.len() as i64, combined.as_mut_ptr()) };
        let next =
            unsafe { runtime_system_owned_command([program, next_args, cwd, env, stdio, detach]) };
        unsafe { dec_ref(next_args) };
        next
    })
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_cwd"]
pub extern "C" fn reml_runtime_system_process_cwd(
    command: *mut c_void,
    path: *mut c_void,
) -> *mut c_void {
    let Some([program, args, _, env, stdio, detach]) = runtime_system_command_fields(command)
    else {
        return std::ptr::null_mut();
    };
    if runtime_system_string_value(path).is_none() {
        return std::ptr::null_mut();
    }
    unsafe { runtime_system_owned_command([program, args, path, env, stdio, detach]) }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_env"]
pub extern "C" fn reml_runtime_system_process_env(
    command: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let Some([program, args, cwd, env, stdio, detach]) = runtime_system_command_fields(command)
    else {
        return std::ptr::null_mut();
    };
    let key_text = unsafe { runtime_string_from_abi(key) };
    let value_text = unsafe { runtime_string_from_abi(value) };
    // `configure_system_env` reports an invalid pair when the command starts.
    let map = updated_system_env(env, &key_text, &value_text);
    let next = unsafe { runtime_system_owned_command([program, args, cwd, map, stdio, detach]) };
    unsafe { dec_ref(map) };
    next
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_stdio"]
pub extern "C" fn reml_runtime_system_process_stdio(
    command: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    let Some([program, args, cwd, env, _, detach]) = runtime_system_command_fields(command) else {
        return std::ptr::null_mut();
    };
    if options.is_null() || (0..3).any(|index| p50_record_field(options, index, 3).is_none()) {
        return std::ptr::null_mut();
    }
    unsafe { runtime_system_owned_command([program, args, cwd, env, options, detach]) }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_detach_v1"]
pub extern "C" fn reml_runtime_system_process_detach(command: *mut c_void) -> *mut c_void {
    let Some([program, args, cwd, env, stdio, _]) = runtime_system_command_fields(command) else {
        return std::ptr::null_mut();
    };
    unsafe {
        let detach = reml_box_bool(1);
        let next = runtime_system_owned_command([program, args, cwd, env, stdio, detach]);
        dec_ref(detach);
        next
    }
}

fn runtime_system_string_value(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    unsafe { config_string_from_value(value).ok().flatten() }
}

fn runtime_system_native_command(
    command: *mut c_void,
    capture: bool,
) -> Result<std::process::Command, String> {
    let [program, args, cwd, env, stdio, detach] =
        runtime_system_command_fields(command).ok_or("invalid Command record")?;
    if !unsafe {
        crate::reml_path_has_native_style(program) && crate::reml_path_has_native_style(cwd)
    } {
        return Err("path style does not match the host".into());
    }
    let program = runtime_system_string_value(program).ok_or("Command.program must be Path")?;
    if program.is_empty() || program.contains('\0') {
        return Err("Command.program is invalid".into());
    }
    let mut native = std::process::Command::new(program);
    configure_system_args(&mut native, args)?;
    if let Some(cwd) = runtime_system_string_value(cwd) {
        native.current_dir(cwd);
    }
    configure_system_env(&mut native, env)?;
    configure_system_stdio(&mut native, capture, stdio)?;
    if detach.is_null() || unsafe { reml_get_type_tag(detach) } != REML_TAG_BOOL {
        return Err("Command.detach must be Bool".into());
    }
    if unsafe { reml_unbox_bool(detach) } {
        detach_system_child(&mut native)?;
    }
    Ok(native)
}

/// Starts the child outside the session and console of this process.
fn detach_system_child(native: &mut std::process::Command) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // `setsid` is async-signal-safe, so it may run between `fork` and `exec`.
        unsafe {
            native.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        native.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        Ok(())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = native;
        Err("detach is not available on this target".into())
    }
}

extern "C" fn release_runtime_system_child(payload: *mut c_void) {
    if payload.is_null()
        || !SYSTEM_CHILD_PAYLOADS
            .lock()
            .expect("system child registry poisoned")
            .remove(&(payload as usize))
    {
        return;
    }
    drop(unsafe { Box::from_raw(payload as *mut RuntimeSystemChildHandle) });
}

fn runtime_system_child_owner(mut child: PlatformChild) -> *mut c_void {
    let owner = new_system_child_slot();
    if let Some(handle) = runtime_system_child_from_value(owner) {
        handle.set_child(child);
    } else {
        let _ = child.kill();
    }
    owner
}

fn new_system_child_slot() -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeSystemChildHandle {
        magic: SYSTEM_CHILD_HANDLE_MAGIC,
        child: Mutex::new(None),
    })) as *mut c_void;
    SYSTEM_CHILD_PAYLOADS
        .lock()
        .expect("system child registry poisoned")
        .insert(payload as usize);
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_runtime_system_child as *mut c_void) };
    if owner.is_null() {
        release_runtime_system_child(payload);
    }
    owner
}

fn runtime_system_child_from_value(
    value: *mut c_void,
) -> Option<&'static RuntimeSystemChildHandle> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) };
    if payload.is_null()
        || !SYSTEM_CHILD_PAYLOADS
            .lock()
            .expect("system child registry poisoned")
            .contains(&(payload as usize))
    {
        return None;
    }
    let handle = unsafe { &*(payload as *const RuntimeSystemChildHandle) };
    (handle.magic == SYSTEM_CHILD_HANDLE_MAGIC).then_some(handle)
}

impl RuntimeSystemChildHandle {
    fn set_child(&self, child: PlatformChild) {
        let mut slot = self.child.lock().expect("system child mutex poisoned");
        assert!(slot.is_none(), "新しいChildには子プロセスがいません");
        *slot = Some(child);
    }

    fn take_child(&self) -> Option<PlatformChild> {
        self.child
            .lock()
            .expect("system child mutex poisoned")
            .take()
    }

    fn with_child<T>(
        &self,
        operation: impl FnOnce(&mut PlatformChild) -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        let mut child = self.child.lock().expect("system child mutex poisoned");
        let child = child.as_mut().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "子プロセスの管理スコープは終了済みです",
            )
        })?;
        operation(child)
    }
}

#[cfg(not(target_family = "wasm"))]
fn spawn_system_child(
    command: *mut c_void,
    context: &'static str,
) -> Result<PlatformChild, ProcessError> {
    let mut native = runtime_system_native_command(command, false).map_err(|message| {
        ProcessError::new(ProcessErrorKind::SpawnFailed, message).with_context(context)
    })?;
    PlatformChild::spawn(&mut native).map_err(|error| system_io_error(error, context))
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_spawn_v2"]
pub extern "C" fn reml_runtime_system_process_spawn(command: *mut c_void) -> *mut c_void {
    const CONTEXT: &str = "std.os.process.spawn";
    let start = || {
        control::guard(EFFECTS_PROCESS, CONTEXT)?;
        let child = spawn_system_child(command, CONTEXT)?;
        record_process_outcome(ProcessAuditEvent::Spawn, &child, None, None, None);
        owned_child(child, CONTEXT)
    };
    boxed_result(start())
}

fn owned_child(child: PlatformChild, context: &'static str) -> Result<*mut c_void, ProcessError> {
    let owner = runtime_system_child_owner(child);
    if owner.is_null() {
        return Err(invalid_child_request(
            "Childの所有ハンドルを確保できませんでした",
            context,
        ));
    }
    Ok(owner)
}

/// Returns the payload, or the error with its fields in the declared order.
fn boxed_result(result: Result<*mut c_void, ProcessError>) -> *mut c_void {
    unsafe {
        match result {
            Ok(value) => reml_result_ok_payload(value),
            Err(error) => reml_result_err_payload(runtime_box_declared_process_error(&error)),
        }
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_output"]
pub extern "C" fn reml_runtime_system_process_output(
    command: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    system_process_output(
        command,
        options,
        legacy_exit_status,
        runtime_box_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_output_v2"]
pub extern "C" fn reml_runtime_system_process_output_v2(
    command: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    system_process_output(
        command,
        options,
        exit_status_value,
        runtime_box_declared_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
fn system_process_output(
    command: *mut c_void,
    options: *mut c_void,
    encode_status: fn(std::process::ExitStatus) -> i64,
    box_error: unsafe fn(&ProcessError) -> *mut c_void,
) -> *mut c_void {
    match collect_system_process_output(command, options) {
        Ok((status, stdout, stderr)) => unsafe {
            reml_result_ok_payload(boxed_process_output(
                encode_status(status),
                &stdout,
                &stderr,
            ))
        },
        Err(error) => unsafe { reml_result_err_payload(box_error(&error)) },
    }
}

#[cfg(not(target_family = "wasm"))]
fn collect_system_process_output(
    command: *mut c_void,
    options: *mut c_void,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), ProcessError> {
    let options = decode_process_output_options(options)?;
    let mut native = runtime_system_native_command(command, true)
        .map_err(|message| invalid_child_request(&message, PROCESS_OUTPUT_CONTEXT))?;
    let mut child = native
        .spawn()
        .map_err(|error| system_io_error(error, PROCESS_OUTPUT_CONTEXT))?;
    let readers = start_process_output_readers(&mut child);
    let (status, readers) = wait_process_output(&mut child, options.timeout, readers)?;
    let (stdout, stderr) = join_process_output(readers)?;
    if stdout.len() > options.max_stdout || stderr.len() > options.max_stderr {
        return Err(invalid_child_request(
            "process output exceeded configured limit",
            PROCESS_OUTPUT_CONTEXT,
        ));
    }
    Ok((status, stdout, stderr))
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_exit_code_v1"]
pub extern "C" fn reml_runtime_system_process_exit_code(value: *mut c_void) -> *mut c_void {
    decode_status_value(value)
        .and_then(|status| u32::try_from(status).ok())
        .map_or(std::ptr::null_mut(), |code| unsafe {
            crate::reml_box_u64(u64::from(code))
        })
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_exit_signal_v1"]
pub extern "C" fn reml_runtime_system_process_exit_signal(value: *mut c_void) -> *mut c_void {
    decode_status_value(value)
        .filter(|status| (-i64::from(i32::MAX)..=-1).contains(status))
        .map_or(std::ptr::null_mut(), |status| unsafe {
            reml_box_i64(-status)
        })
}

#[cfg(not(target_family = "wasm"))]
fn decode_status_value(value: *mut c_void) -> Option<i64> {
    (!value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_INT)
        .then(|| unsafe { reml_unbox_i64(value) })
}

#[cfg(not(target_family = "wasm"))]
fn legacy_exit_status(status: std::process::ExitStatus) -> i64 {
    status.code().map(i64::from).unwrap_or(-1)
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_terminate_v3"]
pub extern "C" fn reml_runtime_system_process_terminate_v3(
    child: *mut c_void,
    grace: *mut c_void,
) -> *mut c_void {
    box_child_status(
        system_child_terminate(child, grace).map(Some),
        exit_status_value,
        runtime_box_declared_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_terminate"]
pub extern "C" fn reml_runtime_system_process_terminate(
    child: *mut c_void,
    grace: *mut c_void,
) -> *mut c_void {
    box_child_status(
        system_child_terminate(child, grace).map(Some),
        legacy_exit_status,
        runtime_box_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_terminate_v2"]
pub extern "C" fn reml_runtime_system_process_terminate_v2(
    child: *mut c_void,
    grace: *mut c_void,
) -> *mut c_void {
    box_child_status(
        system_child_terminate(child, grace).map(Some),
        legacy_exit_status,
        runtime_box_declared_process_error,
    )
}

fn system_child_terminate(
    child: *mut c_void,
    grace: *mut c_void,
) -> Result<std::process::ExitStatus, ProcessError> {
    const CONTEXT: &str = "std.os.process.terminate";
    let handle = child_handle(child, CONTEXT)?;
    let grace = actor_duration_from_value(grace)
        .ok_or_else(|| invalid_child_request("invalid grace Duration", CONTEXT))?;
    control::guard(EFFECTS_PROCESS_SIGNAL, CONTEXT)?;
    let result = handle
        .with_child(|process| {
            if process.try_wait()?.is_some() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "子プロセスは終了済みです",
                ));
            }
            terminate_system_child(process, grace)
        })
        .map_err(|error| system_io_error(error, CONTEXT));
    record_child_wait(handle, &result);
    result
}

fn child_handle(
    child: *mut c_void,
    context: &'static str,
) -> Result<&'static RuntimeSystemChildHandle, ProcessError> {
    runtime_system_child_from_value(child)
        .ok_or_else(|| invalid_child_request("invalid Child handle", context))
}

fn decode_child_deadline(
    deadline: *mut c_void,
    context: &'static str,
) -> Result<Option<Instant>, ProcessError> {
    if deadline.is_null() {
        return Ok(None);
    }
    p50_deadline_from_value(deadline)
        .map(|deadline| Some(deadline.expires_at()))
        .ok_or_else(|| invalid_child_request("invalid Deadline", context))
}

fn record_child_wait(
    handle: &RuntimeSystemChildHandle,
    result: &Result<std::process::ExitStatus, ProcessError>,
) {
    // A closed scope leaves no child to describe.
    let _ = handle.with_child(|process| {
        record_process_outcome(
            ProcessAuditEvent::Wait,
            process,
            result
                .as_ref()
                .ok()
                .map(|status| exit_status_value(*status)),
            None,
            result.as_ref().err().map(|error| error.kind.as_str()),
        );
        Ok(())
    });
}

fn invalid_child_request(message: &str, context: &'static str) -> ProcessError {
    ProcessError::new(ProcessErrorKind::SpawnFailed, message).with_context(context)
}

fn box_child_status(
    status: Result<Option<std::process::ExitStatus>, ProcessError>,
    encode_status: fn(std::process::ExitStatus) -> i64,
    box_error: unsafe fn(&ProcessError) -> *mut c_void,
) -> *mut c_void {
    unsafe {
        match status {
            Ok(Some(status)) => reml_result_ok_payload(reml_box_i64(encode_status(status))),
            Ok(None) => reml_result_ok_payload(std::ptr::null_mut()),
            Err(error) => reml_result_err_payload(box_error(&error)),
        }
    }
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_try_wait"]
pub extern "C" fn reml_runtime_system_process_try_wait(child: *mut c_void) -> *mut c_void {
    box_child_status(
        system_child_try_wait(child),
        legacy_exit_status,
        runtime_box_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_try_wait_v2"]
pub extern "C" fn reml_runtime_system_process_try_wait_v2(child: *mut c_void) -> *mut c_void {
    box_child_status(
        system_child_try_wait(child),
        legacy_exit_status,
        runtime_box_declared_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_try_wait_v3"]
pub extern "C" fn reml_runtime_system_process_try_wait_v3(child: *mut c_void) -> *mut c_void {
    box_child_status(
        system_child_try_wait(child),
        exit_status_value,
        runtime_box_declared_process_error,
    )
}

fn system_child_try_wait(
    child: *mut c_void,
) -> Result<Option<std::process::ExitStatus>, ProcessError> {
    const CONTEXT: &str = "std.os.process.try_wait";
    let handle = child_handle(child, CONTEXT)?;
    handle
        .with_child(PlatformChild::try_wait)
        .map_err(|error| system_io_error(error, CONTEXT))
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_wait"]
pub extern "C" fn reml_runtime_system_process_wait(
    child: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    box_child_status(
        system_child_wait(child, deadline).map(Some),
        legacy_exit_status,
        runtime_box_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_wait_v2"]
pub extern "C" fn reml_runtime_system_process_wait_v2(
    child: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    box_child_status(
        system_child_wait(child, deadline).map(Some),
        legacy_exit_status,
        runtime_box_declared_process_error,
    )
}

#[cfg(not(target_family = "wasm"))]
#[export_name = "reml_std_system_process_wait_v3"]
pub extern "C" fn reml_runtime_system_process_wait_v3(
    child: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    box_child_status(
        system_child_wait(child, deadline).map(Some),
        exit_status_value,
        runtime_box_declared_process_error,
    )
}

fn system_child_wait(
    child: *mut c_void,
    deadline: *mut c_void,
) -> Result<std::process::ExitStatus, ProcessError> {
    const CONTEXT: &str = "std.os.process.wait";
    let handle = child_handle(child, CONTEXT)?;
    let deadline = decode_child_deadline(deadline, CONTEXT)?;
    control::guard(EFFECTS_PROCESS_BLOCKING, CONTEXT)?;
    let result = wait_until_exit(deadline, || handle.with_child(PlatformChild::try_wait))
        .map_err(|error| system_io_error(error, CONTEXT));
    record_child_wait(handle, &result);
    result
}

#[export_name = "reml_std_system_process_child_release_v1"]
pub unsafe extern "C" fn reml_runtime_system_process_child_release(child: *mut c_void) {
    if runtime_system_child_from_value(child).is_some() {
        unsafe { dec_ref(child) };
    }
}
fn configure_system_args(
    native: &mut std::process::Command,
    args: *mut c_void,
) -> Result<(), String> {
    for argument in unsafe { runtime_collect_ptr_list(args) } {
        let argument =
            runtime_system_string_value(argument).ok_or("Command.args contains non-Str")?;
        if argument.contains('\0') {
            return Err("Command.args contains NUL".into());
        }
        native.arg(argument);
    }
    Ok(())
}

fn valid_system_env_pair(key: &str, value: &str) -> bool {
    !(key.is_empty() || key.contains('\0') || key.contains('=') || value.contains('\0'))
}
fn updated_system_env(env: *mut c_void, key_text: &str, value_text: &str) -> *mut c_void {
    let map = if env.is_null() {
        unsafe { Map_u002Eempty_map() }
    } else {
        unsafe { inc_ref(env) };
        env
    };
    let key = unsafe { runtime_box_string(key_text) };
    let value = unsafe { runtime_box_string(value_text) };
    unsafe { runtime_map_insert_owned_local(map, key, value) }
}

fn configure_system_env(
    native: &mut std::process::Command,
    env: *mut c_void,
) -> Result<(), String> {
    if !env.is_null() {
        let entries =
            unsafe { runtime_map_entries(env) }.ok_or("Command.env must be Map<Str,Str>")?;
        for (key, value) in entries {
            let key = runtime_system_string_value(key).ok_or("Command.env key must be Str")?;
            let value =
                runtime_system_string_value(value).ok_or("Command.env value must be Str")?;
            if !valid_system_env_pair(&key, &value) {
                return Err("Command.env contains invalid native string".into());
            }
            native.env(key, value);
        }
    }
    Ok(())
}

fn configure_system_stdio(
    native: &mut std::process::Command,
    capture: bool,
    stdio: *mut c_void,
) -> Result<(), String> {
    if capture {
        if !stdio.is_null() {
            return Err("output does not accept stdio redirects".into());
        }
        native
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
    } else if !stdio.is_null() {
        let stdin = p50_record_field(stdio, 0, 3).ok_or("invalid StdioOptions")?;
        let stdout = p50_record_field(stdio, 1, 3).ok_or("invalid StdioOptions")?;
        let stderr = p50_record_field(stdio, 2, 3).ok_or("invalid StdioOptions")?;
        if [stdin, stdout, stderr]
            .into_iter()
            .any(|path| !unsafe { crate::reml_path_has_native_style(path) })
        {
            return Err("path style does not match the host".into());
        }
        if let Some(path) = runtime_system_string_value(stdin) {
            native.stdin(std::process::Stdio::from(
                std::fs::File::open(path).map_err(|error| error.to_string())?,
            ));
        }
        if let Some(path) = runtime_system_string_value(stdout) {
            native.stdout(std::process::Stdio::from(
                std::fs::File::create(path).map_err(|error| error.to_string())?,
            ));
        }
        if let Some(path) = runtime_system_string_value(stderr) {
            native.stderr(std::process::Stdio::from(
                std::fs::File::create(path).map_err(|error| error.to_string())?,
            ));
        }
    }
    Ok(())
}

fn decode_process_output_limit(
    options: *mut c_void,
    index: usize,
    message: &'static str,
) -> Result<i64, ProcessError> {
    p50_record_field(options, index, 3)
        .filter(|value| !value.is_null() && unsafe { reml_get_type_tag(*value) } == REML_TAG_INT)
        .map(|value| unsafe { reml_unbox_i64(value) })
        .ok_or_else(|| invalid_child_request(message, PROCESS_OUTPUT_CONTEXT))
}
fn decode_process_output_timeout(
    options: *mut c_void,
) -> Result<Option<StdDuration>, ProcessError> {
    let timeout = p50_record_field(options, 2, 3)
        .ok_or_else(|| invalid_child_request("invalid timeout option", PROCESS_OUTPUT_CONTEXT))?;
    if timeout.is_null() {
        return Ok(None);
    }
    actor_duration_from_value(timeout)
        .map(Some)
        .ok_or_else(|| invalid_child_request("invalid timeout Duration", PROCESS_OUTPUT_CONTEXT))
}

struct ProcessOutputOptions {
    max_stdout: usize,
    max_stderr: usize,
    timeout: Option<StdDuration>,
}
fn decode_process_output_options(
    options: *mut c_void,
) -> Result<ProcessOutputOptions, ProcessError> {
    let max_stdout = decode_process_output_limit(options, 0, "invalid max_stdout_bytes")?;
    let max_stderr = decode_process_output_limit(options, 1, "invalid max_stderr_bytes")?;
    let (Ok(max_stdout), Ok(max_stderr)) =
        (usize::try_from(max_stdout), usize::try_from(max_stderr))
    else {
        return Err(invalid_child_request(
            "output limits must fit usize",
            PROCESS_OUTPUT_CONTEXT,
        ));
    };
    let timeout = decode_process_output_timeout(options)?;
    Ok(ProcessOutputOptions {
        max_stdout,
        max_stderr,
        timeout,
    })
}

struct ProcessOutputReaders {
    stdout: std::thread::JoinHandle<std::io::Result<Vec<u8>>>,
    stderr: std::thread::JoinHandle<std::io::Result<Vec<u8>>>,
}
fn start_process_output_readers(child: &mut std::process::Child) -> ProcessOutputReaders {
    let mut stdout = child.stdout.take().expect("piped stdout");
    let mut stderr = child.stderr.take().expect("piped stderr");
    let stdout_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).map(|_| bytes)
    });
    ProcessOutputReaders {
        stdout: stdout_reader,
        stderr: stderr_reader,
    }
}

fn wait_process_output(
    child: &mut std::process::Child,
    timeout: Option<StdDuration>,
    readers: ProcessOutputReaders,
) -> Result<(std::process::ExitStatus, ProcessOutputReaders), ProcessError> {
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if timeout.is_some_and(|limit| started.elapsed() >= limit) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = readers.stdout.join();
                let _ = readers.stderr.join();
                return Err(ProcessError::new(
                    ProcessErrorKind::TimedOut,
                    "process output timed out",
                )
                .with_context(PROCESS_OUTPUT_CONTEXT));
            }
            Ok(None) => std::thread::sleep(StdDuration::from_millis(5)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = readers.stdout.join();
                let _ = readers.stderr.join();
                return Err(system_io_error(error, PROCESS_OUTPUT_CONTEXT));
            }
        }
    };
    Ok((status, readers))
}

fn join_process_output(readers: ProcessOutputReaders) -> Result<(Vec<u8>, Vec<u8>), ProcessError> {
    let stdout = match readers.stdout.join() {
        Ok(Ok(bytes)) => bytes,
        _ => {
            return Err(invalid_child_request(
                "stdout reader failed",
                PROCESS_OUTPUT_CONTEXT,
            ));
        }
    };
    let stderr = match readers.stderr.join() {
        Ok(Ok(bytes)) => bytes,
        _ => {
            return Err(invalid_child_request(
                "stderr reader failed",
                PROCESS_OUTPUT_CONTEXT,
            ));
        }
    };
    Ok((stdout, stderr))
}

fn boxed_process_output(status: i64, stdout: &[u8], stderr: &[u8]) -> *mut c_void {
    let status = unsafe { reml_box_i64(status) };
    let stdout = unsafe { runtime_box_bytes_array(stdout) };
    let stderr = unsafe { runtime_box_bytes_array(stderr) };
    let mut fields = [status, stdout, stderr];
    let output = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(status);
        dec_ref(stdout);
        dec_ref(stderr);
    }
    output
}

fn terminate_system_child(
    process: &mut PlatformChild,
    grace: StdDuration,
) -> std::io::Result<std::process::ExitStatus> {
    let started = Instant::now();
    loop {
        match process.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() >= grace => {
                let stopped = process.kill();
                record_process_outcome(
                    ProcessAuditEvent::Kill,
                    process,
                    None,
                    Some(9),
                    stopped
                        .as_ref()
                        .err()
                        .map(|_| ProcessErrorKind::SpawnFailed.as_str()),
                );
                if let Err(error) = stopped {
                    break Err(error);
                }
                break process.wait();
            }
            Ok(None) => std::thread::sleep(StdDuration::from_millis(5)),
            Err(error) => break Err(error),
        }
    }
}

fn append_system_arg(args: *mut c_void, value: *mut c_void) -> Option<*mut c_void> {
    Some(
        if args.is_null() || unsafe { reml_get_type_tag(args) } == REML_TAG_LIST {
            unsafe { List_u002Epush_back(args, value) }
        } else if unsafe { reml_get_type_tag(args) } == REML_TAG_ARRAY {
            let array = unsafe { &*(args as *const RemlArray) };
            if array.len < 0 || (array.len > 0 && array.items.is_null()) {
                unsafe { dec_ref(value) };
                return None;
            }
            let mut values = (0..array.len as usize)
                .map(|index| unsafe { *array.items.add(index) })
                .collect::<Vec<_>>();
            values.push(value);
            unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) }
        } else {
            unsafe { dec_ref(value) };
            return None;
        },
    )
}

#[cfg(all(test, not(target_family = "wasm")))]
mod p50_system_process_third_runtime_tests {
    use super::*;
    use crate::{
        reml_adt_payload, reml_is_ctor_tag, runtime_box_iter_values_owned, RESULT_TAG_ERR,
        RESULT_TAG_OK,
    };

    static PROCESS_TEST_LOCK: Mutex<()> = Mutex::new(());

    unsafe fn path(value: &str) -> *mut c_void {
        unsafe { runtime_box_string(value) }
    }

    unsafe fn string_iter(values: &[&str]) -> *mut c_void {
        let items = values
            .iter()
            .map(|value| unsafe { runtime_box_string(value) })
            .collect::<Vec<_>>();
        runtime_box_iter_values_owned(items)
    }

    unsafe fn output_options(limit: i64) -> *mut c_void {
        let stdout = unsafe { reml_box_i64(limit) };
        let stderr = unsafe { reml_box_i64(limit) };
        let mut fields = [stdout, stderr, std::ptr::null_mut()];
        let options = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
        unsafe {
            dec_ref(stdout);
            dec_ref(stderr);
        }
        options
    }

    fn process_builder_returns_bounded_stdout_without_mutating_input() {
        let _guard = PROCESS_TEST_LOCK
            .lock()
            .expect("process test lock poisoned");
        let program = unsafe { path("/bin/echo") };
        let command = reml_runtime_system_process_command(program);
        let values = unsafe { string_iter(&["hello"]) };
        let configured = reml_runtime_system_process_args(command, values);
        assert_eq!(p50_record_field(command, 1, 6), Some(std::ptr::null_mut()));
        assert_eq!(
            unsafe { runtime_collect_ptr_list(p50_record_field(configured, 1, 6).expect("args")) }
                .len(),
            1
        );

        let options = unsafe { output_options(64) };
        let result = reml_runtime_system_process_output(configured, options);
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        let output = unsafe { reml_adt_payload(result) };
        let status = p50_record_field(output, 0, 3).expect("status");
        let stdout = p50_record_field(output, 1, 3).expect("stdout");
        assert_eq!(unsafe { reml_unbox_i64(status) }, 0);
        let stdout = unsafe { runtime_collect_ptr_list(stdout) };
        let bytes = stdout
            .iter()
            .map(|value| unsafe { reml_unbox_i64(*value) as u8 })
            .collect::<Vec<_>>();
        assert_eq!(bytes, b"hello\n");

        unsafe {
            dec_ref(result);
            dec_ref(options);
            dec_ref(configured);
            dec_ref(values);
            dec_ref(command);
            dec_ref(program);
        }
    }

    fn terminated_child_handle_becomes_stale() {
        let _guard = PROCESS_TEST_LOCK
            .lock()
            .expect("process test lock poisoned");
        let program = unsafe { path("/bin/sh") };
        let command = reml_runtime_system_process_command(program);
        let values = unsafe { string_iter(&["-c", "sleep 1"]) };
        let configured = reml_runtime_system_process_args(command, values);
        let spawned = reml_runtime_system_process_spawn(configured);
        assert!(unsafe { reml_is_ctor_tag(spawned, RESULT_TAG_OK) });
        let child = unsafe { reml_adt_payload(spawned) };

        let seconds = unsafe { reml_box_i64(0) };
        let nanos = unsafe { reml_box_i64(0) };
        let mut fields = [seconds, nanos];
        let grace = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
        unsafe {
            dec_ref(seconds);
            dec_ref(nanos);
        }
        let terminated = reml_runtime_system_process_terminate(child, grace);
        assert!(unsafe { reml_is_ctor_tag(terminated, RESULT_TAG_OK) });
        let stale = reml_runtime_system_process_terminate(child, grace);
        assert!(unsafe { reml_is_ctor_tag(stale, RESULT_TAG_ERR) });

        unsafe { reml_runtime_system_process_child_release(child) };
        unsafe { dec_ref(program) };
        // The current ABI does not automatically release Result ADT payloads,
        // so keep the remaining owners alive until this process-level smoke test ends.
    }

    #[cfg(unix)]
    #[test]
    fn process_termination_and_bounded_output_preserve_the_abi_contract() {
        terminated_child_handle_becomes_stale();
        process_builder_returns_bounded_stdout_without_mutating_input();
    }
}
#[cfg(all(test, not(target_family = "wasm")))]
mod p50_system_process_fourth_runtime_tests {
    use super::*;
    use crate::{
        p50_deadline_owner, p50_errors_record_fields, reml_adt_payload, reml_is_ctor_tag,
        runtime_box_iter_values_owned, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    unsafe fn command(
        program: &str,
        arguments: &[&str],
    ) -> (*mut c_void, *mut c_void, *mut c_void) {
        let program = unsafe { runtime_box_string(program) };
        let command = reml_runtime_system_process_command(program);
        let items = arguments
            .iter()
            .map(|value| unsafe { runtime_box_string(value) })
            .collect::<Vec<_>>();
        let values = runtime_box_iter_values_owned(items);
        let configured = reml_runtime_system_process_args(command, values);
        (program, command, configured)
    }
    #[cfg(unix)]
    #[test]
    fn try_wait_and_timeout_keep_child_live_until_terminal_status() {
        let (program, command, configured) =
            unsafe { command("/bin/sh", &["-c", "sleep 0.1; exit 7"]) };
        let spawned = reml_runtime_system_process_spawn(configured);
        assert!(unsafe { reml_is_ctor_tag(spawned, RESULT_TAG_OK) });
        let child = unsafe { reml_adt_payload(spawned) };

        #[cfg(unix)]
        let pid = runtime_system_child_from_value(child)
            .unwrap()
            .child
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .pid()
            .unwrap() as libc::pid_t;
        let pending = reml_runtime_system_process_try_wait_v2(child);
        assert!(unsafe { reml_is_ctor_tag(pending, RESULT_TAG_OK) });
        assert!(unsafe { reml_adt_payload(pending) }.is_null());

        let expired = p50_deadline_owner(StdDuration::ZERO);
        let timed_out = reml_runtime_system_process_wait_v2(child, expired);
        assert!(unsafe { reml_is_ctor_tag(timed_out, RESULT_TAG_ERR) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(timed_out), 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[0], 2) });

        let completed = reml_runtime_system_process_wait_v2(child, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(completed, RESULT_TAG_OK) });
        assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(completed)) }, 7);
        let observed = reml_runtime_system_process_try_wait_v2(child);
        let observed_legacy = reml_runtime_system_process_try_wait(child);
        let repeated = reml_runtime_system_process_wait(child, expired);
        for result in [observed, observed_legacy, repeated] {
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
            assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(result)) }, 7);
        }
        #[cfg(unix)]
        {
            assert_eq!(
                unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) },
                -1
            );
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::ECHILD)
            );
        }
        let mut duration_fields = [unsafe { reml_box_i64(0) }, unsafe { reml_box_i64(0) }];
        let duration = unsafe { reml_record_from(2, duration_fields.as_mut_ptr()) };
        let stopped = reml_runtime_system_process_terminate_v2(child, duration);
        let stopped_legacy = reml_runtime_system_process_terminate(child, duration);
        for (result, kind_index) in [(stopped, 0), (stopped_legacy, 1)] {
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
            let fields = unsafe { p50_errors_record_fields(reml_adt_payload(result), 3) }.unwrap();
            assert!(unsafe { reml_is_ctor_tag(fields[kind_index], 0) });
        }
        let after_stop = reml_runtime_system_process_wait_v2(child, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(after_stop, RESULT_TAG_OK) });
        assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(after_stop)) }, 7);

        for value in duration_fields.into_iter().chain([
            program,
            command,
            configured,
            spawned,
            pending,
            expired,
            timed_out,
            completed,
            observed,
            observed_legacy,
            repeated,
            duration,
            stopped,
            stopped_legacy,
            after_stop,
        ]) {
            unsafe { dec_ref(value) };
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod process_boundary_tests {
    use super::*;
    use crate::{
        p50_errors_record_fields, reml_adt_payload, reml_is_ctor_tag, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn record(mut fields: Vec<*mut c_void>) -> *mut c_void {
        let value = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
        for field in fields {
            unsafe { dec_ref(field) };
        }
        value
    }
    fn options(out: i64, err: i64, timeout: *mut c_void) -> *mut c_void {
        record(vec![
            unsafe { reml_box_i64(out) },
            unsafe { reml_box_i64(err) },
            timeout,
        ])
    }
    fn error(result: *mut c_void, kind: i32, message: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(result), 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[1], kind) });
        assert_eq!(
            unsafe { config_string_from_value(fields[2]) }
                .unwrap()
                .as_deref(),
            Some(message)
        );
        unsafe { dec_ref(result) };
    }
    fn command(program: &str, args: &[&str]) -> *mut c_void {
        let program = unsafe { runtime_box_string(program) };
        let command = reml_runtime_system_process_command(program);
        unsafe { dec_ref(program) };
        let items = args
            .iter()
            .map(|s| unsafe { runtime_box_string(s) })
            .collect::<Vec<_>>();
        let values = crate::runtime_box_iter_values_owned(items);
        let configured = reml_runtime_system_process_args(command, values);
        unsafe {
            dec_ref(command);
            dec_ref(values)
        };
        configured
    }
    #[cfg(unix)]
    #[test]
    fn process_status_keeps_the_signal_in_the_new_abi_and_the_old_integer_in_v2() {
        for (script, normalized, old) in [
            ("exit 7", 7, 7),
            ("kill -TERM $$", -i64::from(libc::SIGTERM), -1),
            ("kill -KILL $$", -i64::from(libc::SIGKILL), -1),
        ] {
            let command = command("/bin/sh", &["-c", script]);
            let spawned = reml_runtime_system_process_spawn(command);
            assert!(unsafe { reml_is_ctor_tag(spawned, RESULT_TAG_OK) });
            let child = unsafe { reml_adt_payload(spawned) };
            let v3 = reml_runtime_system_process_wait_v3(child, std::ptr::null_mut());
            let v2 = reml_runtime_system_process_wait_v2(child, std::ptr::null_mut());
            let ready = reml_runtime_system_process_try_wait_v3(child);
            for (result, expected) in [(v3, normalized), (v2, old), (ready, normalized)] {
                assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
                assert_eq!(
                    unsafe { reml_unbox_i64(reml_adt_payload(result)) },
                    expected
                );
            }
            let status = unsafe { reml_adt_payload(v3) };
            let exit_code = reml_runtime_system_process_exit_code(status);
            let exit_signal = reml_runtime_system_process_exit_signal(status);
            if normalized >= 0 {
                assert!(exit_signal.is_null());
                assert_eq!(unsafe { reml_unbox_i64(exit_code) }, normalized);
            } else {
                assert!(exit_code.is_null());
                assert_eq!(unsafe { reml_unbox_i64(exit_signal) }, -normalized);
            }
            for value in [exit_signal, exit_code, ready, v2, v3, spawned, command] {
                unsafe { dec_ref(value) };
            }
        }
    }
    #[test]
    fn process_output_validates_stream_limits_timeout_and_command_in_order() {
        let invalid_stderr = record(vec![
            unsafe { reml_box_i64(-1) },
            unsafe { runtime_box_string("bad") },
            std::ptr::null_mut(),
        ]);
        error(
            reml_runtime_system_process_output(std::ptr::null_mut(), invalid_stderr),
            0,
            "invalid max_stderr_bytes",
        );
        unsafe { dec_ref(invalid_stderr) };
        let negative = options(-1, 0, std::ptr::null_mut());
        error(
            reml_runtime_system_process_output(std::ptr::null_mut(), negative),
            0,
            "output limits must fit usize",
        );
        unsafe { dec_ref(negative) };
        let bad_timeout = options(0, 0, unsafe { reml_box_i64(1) });
        error(
            reml_runtime_system_process_output(std::ptr::null_mut(), bad_timeout),
            0,
            "invalid timeout Duration",
        );
        unsafe { dec_ref(bad_timeout) };
        let valid = options(0, 0, std::ptr::null_mut());
        error(
            reml_runtime_system_process_output(std::ptr::null_mut(), valid),
            0,
            "invalid Command record",
        );
        unsafe { dec_ref(valid) };
        let directory = tempfile::tempdir().unwrap();
        let out = directory.path().join("out");
        let missing = directory.path().join("missing");
        let io = record(vec![
            unsafe { runtime_box_string(missing.to_str().unwrap()) },
            unsafe { runtime_box_string(out.to_str().unwrap()) },
            std::ptr::null_mut(),
        ]);
        let command = command("/bin/echo", &[]);
        let configured = reml_runtime_system_process_stdio(command, io);
        assert_eq!(
            runtime_system_native_command(configured, true).unwrap_err(),
            "output does not accept stdio redirects"
        );
        assert!(!out.exists());
        assert!(runtime_system_native_command(configured, false).is_err());
        assert!(!out.exists());
        unsafe {
            dec_ref(configured);
            dec_ref(command);
            dec_ref(io)
        };
    }
    #[cfg(unix)]
    #[test]
    fn process_output_returns_errors_for_stream_limits_and_timeout() {
        let echo = command("/bin/sh", &["-c", "printf out; printf err >&2"]);
        for (out, err) in [(2, 3), (3, 2)] {
            let limits = options(out, err, std::ptr::null_mut());
            error(
                reml_runtime_system_process_output(echo, limits),
                0,
                "process output exceeded configured limit",
            );
            unsafe { dec_ref(limits) };
        }
        let limits = options(3, 3, std::ptr::null_mut());
        let result = reml_runtime_system_process_output(echo, limits);
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(result), 3) }.unwrap();
        assert_eq!(unsafe { reml_unbox_i64(fields[0]) }, 0);
        for (field, expected) in [(fields[1], b"out"), (fields[2], b"err")] {
            let bytes = unsafe { runtime_collect_ptr_list(field) }
                .into_iter()
                .map(|p| unsafe { reml_unbox_i64(p) as u8 })
                .collect::<Vec<_>>();
            assert_eq!(bytes, expected);
        }
        unsafe {
            dec_ref(result);
            dec_ref(limits);
            dec_ref(echo)
        };
        let sleeper = command("/bin/sleep", &["0.1"]);
        let duration = record(vec![unsafe { reml_box_i64(0) }, unsafe { reml_box_i64(0) }]);
        let limits = options(0, 0, duration);
        error(
            reml_runtime_system_process_output(sleeper, limits),
            2,
            "process output timed out",
        );
        unsafe {
            dec_ref(limits);
            dec_ref(sleeper)
        };
    }
    #[cfg(unix)]
    #[test]
    fn last_child_drop_releases_the_registry_and_reaps_after_natural_exit() {
        let child =
            PlatformChild::spawn(std::process::Command::new("/bin/sleep").arg("0.3")).unwrap();
        let pid = child.pid().unwrap() as libc::pid_t;
        let owner = runtime_system_child_owner(child);
        let payload = unsafe { reml_foreign_owner_payload(owner) };
        assert!(SYSTEM_CHILD_PAYLOADS
            .lock()
            .unwrap()
            .contains(&(payload as usize)));
        unsafe { dec_ref(owner) };
        assert!(!SYSTEM_CHILD_PAYLOADS
            .lock()
            .unwrap()
            .contains(&(payload as usize)));
        assert_eq!(unsafe { libc::kill(pid, 0) }, 0);
        let deadline = Instant::now() + StdDuration::from_secs(5);
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                Instant::now() < deadline,
                "子プロセスが回収されませんでした"
            );
            std::thread::sleep(StdDuration::from_millis(10));
        }
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH)
        );
        assert_eq!(
            unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) },
            -1
        );
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ECHILD)
        );
        release_runtime_system_child(payload);
        assert!(!SYSTEM_CHILD_PAYLOADS
            .lock()
            .unwrap()
            .contains(&(payload as usize)));
    }
}
