//! core.processの期限付き待機と出力回収を公開platform経路へ接続する。

use super::*;
use crate::launch_capability_abi::{native_launch_grant, record_native_capability_check};
use crate::platform::process::wait_for_exit_with_interval;
use crate::system_process_abi::boxed_process_output;
use std::time::Duration;

const SPAWN: &str = "std.platform.system.process.spawn_piped";
const WAIT: &str = "std.platform.system.process.wait_with_options";
const OUTPUT: &str = "std.platform.system.process.collected_output";

#[export_name = "reml_std_platform_system_process_spawn_piped_v1"]
pub extern "C" fn spawn_piped(command: *mut c_void, launch: u64) -> *mut c_void {
    platform_process_result(start(command, launch))
}

#[cfg(any(unix, windows))]
fn start(command: *mut c_void, launch: u64) -> ProcessResult<*mut c_void> {
    authorize(launch, SPAWN, EFFECTS_PROCESS, true)?;
    let mut command = crate::system_process_abi::runtime_system_native_command(command, true)
        .map_err(|message| invalid_input(SPAWN, &message))?;
    let token = required_process_handle_token(SPAWN)?;
    let owner = registered_process_owner(token, SPAWN)?;
    let child = match PlatformChild::spawn_piped(&mut command) {
        Ok(child) => child,
        Err(error) => {
            unsafe { dec_ref(owner) };
            return Err(process_io_error(error, SPAWN));
        }
    };
    record_process_outcome(ProcessAuditEvent::Spawn, &child, None, None, None);
    register_process_handle(token, child);
    Ok(owner)
}

#[cfg(not(any(unix, windows)))]
fn start(_: *mut c_void, _: u64) -> ProcessResult<*mut c_void> {
    Err(ProcessError::new(
        ProcessErrorKind::Unsupported,
        "この提供元は出力付きの子プロセスを作成できません",
    )
    .with_context(SPAWN))
}

#[export_name = "reml_std_platform_system_process_wait_with_options_v1"]
pub extern "C" fn wait_with_options(
    handle: *mut c_void,
    options: *mut c_void,
    launch: u64,
) -> *mut c_void {
    platform_process_result(
        wait(handle, options, launch).map(|status| unsafe { reml_box_i64(status) }),
    )
}

struct WaitOptions {
    timeout: Option<Duration>,
    interval: Duration,
    collect: bool,
}

impl WaitOptions {
    fn decode(options: *mut c_void) -> ProcessResult<Self> {
        let invalid = || invalid_input(WAIT, "WaitOptionsのフィールドが不正です");
        let read = |index| p50_record_field(options, index, 3).ok_or_else(invalid);
        let interval = actor_duration_from_value(read(0)?)
            .filter(|interval| !interval.is_zero())
            .ok_or_else(|| invalid_input(WAIT, "check_intervalは正のDurationが必要です"))?;
        let collect = read(1)?;
        if collect.is_null() || unsafe { reml_get_type_tag(collect) } != REML_TAG_BOOL {
            return Err(invalid());
        }
        let timeout = read(2)?;
        let timeout = if timeout.is_null() {
            None
        } else {
            Some(actor_duration_from_value(timeout).ok_or_else(invalid)?)
        };
        Ok(Self {
            interval,
            collect: unsafe { reml_unbox_bool(collect) },
            timeout,
        })
    }
}

fn wait(handle: *mut c_void, options: *mut c_void, launch: u64) -> ProcessResult<i64> {
    let options = WaitOptions::decode(options)?;
    let slot = process_handle(handle).ok_or_else(|| stale_process_handle(WAIT))?;
    let result =
        authorize(launch, WAIT, EFFECTS_PROCESS_BLOCKING, options.collect).and_then(|()| {
            wait_for_exit_with_interval(options.timeout, options.interval, || {
                let mut slot = slot.lock().unwrap();
                let child = slot.as_mut().ok_or_else(process_transferred)?;
                if options.collect {
                    child.try_wait_for_output()
                } else {
                    child.try_wait()
                }
            })
            .map(exit_status_value)
            .map_err(|error| process_io_error(error, WAIT))
        });
    if let Some(child) = slot.lock().unwrap().as_ref() {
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

#[export_name = "reml_std_platform_system_process_collected_output_v1"]
pub extern "C" fn collected_output(handle: *mut c_void, launch: u64) -> *mut c_void {
    platform_process_result(output(handle, launch))
}

fn output(handle: *mut c_void, launch: u64) -> ProcessResult<*mut c_void> {
    authorize(launch, OUTPUT, EFFECTS_PROCESS, true)?;
    with_process_handle_mut(handle, |child| {
        let output = child
            .collected_output()
            .map_err(|error| process_io_error(error, OUTPUT))?
            .ok_or_else(|| {
                ProcessError::new(ProcessErrorKind::TimedOut, "出力の回収が完了していません")
                    .with_context(OUTPUT)
            })?;
        Ok(boxed_process_output(
            exit_status_value(output.status),
            output.stdout,
            output.stderr,
        ))
    })
    .ok_or_else(|| stale_process_handle(OUTPUT))?
}

fn invalid_input(context: &'static str, message: &str) -> ProcessError {
    ProcessError::new(ProcessErrorKind::SpawnFailed, message).with_context(context)
}

fn authorize(
    launch: u64,
    context: &'static str,
    effects: &[&str],
    collect: bool,
) -> ProcessResult<()> {
    let capabilities = ["process", "memory"];
    for id in capabilities.into_iter().take(if collect { 2 } else { 1 }) {
        let stage = native_launch_grant(launch, id).flatten();
        record_native_capability_check(
            id,
            "experimental",
            stage.map(|stage| stage.as_str()),
            "native-launch",
            stage.is_none().then_some("execution.capability.denied"),
        );
        if stage.is_none() {
            return Err(ProcessError::new(
                ProcessErrorKind::PermissionDenied,
                format!("{id}の起動時許可が必要です"),
            )
            .with_context(context));
        }
    }
    guard_system_process(effects, context)?;
    if collect {
        use crate::stage::{StageId, StageRequirement};
        crate::runtime::api::guard_capability(
            "memory.buffered_io",
            StageRequirement::AtLeast(StageId::Stable),
            &["mem"],
        )
        .map_err(|error| {
            ProcessError::new(ProcessErrorKind::Unsupported, error.detail().to_string())
                .with_context(context)
        })?;
    }
    Ok(())
}
