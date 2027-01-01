//! Signals, and output that is collected while the child keeps running.

use super::*;
use crate::launch_capability_abi::{native_launch_grant, record_native_capability_check};
use crate::system::audit::{record_process_outcome, ProcessAuditEvent};
use crate::system::process::{
    ensure_process_capability, process_io_error, request_process_stop, ProcessResult,
    EFFECTS_PROCESS, EFFECTS_PROCESS_BLOCKING, EFFECTS_PROCESS_SIGNAL,
};

const KILL: &str = "std.os.process.kill";
const SPAWN_PIPED: &str = "std.os.process.spawn_piped";
const WAIT_OUTPUT: &str = "std.os.process.wait_output";

#[export_name = "reml_std_system_process_kill_v1"]
pub extern "C" fn kill(child: *mut c_void, signal: i64) -> *mut c_void {
    boxed_result(send_signal(child, signal).map(|()| std::ptr::null_mut()))
}

fn send_signal(child: *mut c_void, signal: i64) -> ProcessResult<()> {
    guard(EFFECTS_PROCESS_SIGNAL, KILL)?;
    let handle = child_handle(child, KILL)?;
    let sent = handle.with_child(|process| {
        let result = request_process_stop(process, signal);
        record_process_outcome(
            ProcessAuditEvent::Kill,
            process,
            None,
            Some(signal),
            result.as_ref().err().map(|error| error.kind.as_str()),
        );
        Ok(result)
    });
    sent.map_err(|error| process_io_error(error, KILL))?
}

#[export_name = "reml_std_system_process_spawn_piped_v1"]
pub extern "C" fn spawn_piped(command: *mut c_void, launch: u64) -> *mut c_void {
    boxed_result(start_piped(command, launch))
}

#[cfg(any(unix, windows))]
fn start_piped(command: *mut c_void, launch: u64) -> ProcessResult<*mut c_void> {
    authorize_collection(launch, SPAWN_PIPED, EFFECTS_PROCESS)?;
    let mut command = runtime_system_native_command(command, true)
        .map_err(|message| invalid_child_request(&message, SPAWN_PIPED))?;
    let child = PlatformChild::spawn_piped(&mut command)
        .map_err(|error| process_io_error(error, SPAWN_PIPED))?;
    record_process_outcome(ProcessAuditEvent::Spawn, &child, None, None, None);
    owned_child(child, SPAWN_PIPED)
}

#[cfg(not(any(unix, windows)))]
fn start_piped(_: *mut c_void, _: u64) -> ProcessResult<*mut c_void> {
    Err(ProcessError::new(
        ProcessErrorKind::Unsupported,
        "このターゲットでは出力付きの子プロセスを作成できません",
    )
    .with_context(SPAWN_PIPED))
}

#[export_name = "reml_std_system_process_wait_output_v1"]
pub extern "C" fn wait_output(
    child: *mut c_void,
    deadline: *mut c_void,
    launch: u64,
) -> *mut c_void {
    boxed_result(collect_output(child, deadline, launch))
}

fn collect_output(
    child: *mut c_void,
    deadline: *mut c_void,
    launch: u64,
) -> ProcessResult<*mut c_void> {
    let handle = child_handle(child, WAIT_OUTPUT)?;
    let deadline = decode_child_deadline(deadline, WAIT_OUTPUT)?;
    let status =
        authorize_collection(launch, WAIT_OUTPUT, EFFECTS_PROCESS_BLOCKING).and_then(|()| {
            wait_until_exit(deadline, || {
                handle.with_child(PlatformChild::try_wait_for_output)
            })
            .map_err(|error| process_io_error(error, WAIT_OUTPUT))
        });
    record_child_wait(handle, &status);
    let status = exit_status_value(status?);
    handle
        .with_child(|process| {
            let output = process
                .collected_output()?
                .expect("待機が終わった子プロセスは出力を保持している");
            Ok(boxed_process_output(status, output.stdout, output.stderr))
        })
        .map_err(|error| process_io_error(error, WAIT_OUTPUT))
}

pub(super) fn guard(effects: &[&str], context: &'static str) -> ProcessResult<()> {
    ensure_process_capability(effects).map_err(|error| error.with_context(context))
}

/// Holding the output of a child needs the `process` and `memory` grants of this launch.
fn authorize_collection(launch: u64, context: &'static str, effects: &[&str]) -> ProcessResult<()> {
    use crate::stage::{StageId, StageRequirement};

    for id in ["process", "memory"] {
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
    guard(effects, context)?;
    crate::runtime::api::guard_capability(
        "memory.buffered_io",
        StageRequirement::AtLeast(StageId::Stable),
        &["mem"],
    )
    .map(|_| ())
    .map_err(|error| {
        ProcessError::new(ProcessErrorKind::Unsupported, error.detail().to_string())
            .with_context(context)
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::launch_capability_abi::{
        reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
    };
    use crate::{
        p50_deadline_owner, p50_errors_record_fields, reml_adt_payload, reml_is_ctor_tag,
        RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    /// Builds `/bin/sh -c script`. The caller releases the command.
    fn shell(script: &str) -> *mut c_void {
        let strings = ["/bin/sh", "-c", script].map(|text| unsafe { runtime_box_string(text) });
        let bare = reml_runtime_system_process_command(strings[0]);
        let arguments = crate::runtime_box_iter_values_owned(strings[1..].to_vec());
        let command = reml_runtime_system_process_args(bare, arguments);
        for value in [strings[0], bare, arguments] {
            unsafe { dec_ref(value) };
        }
        command
    }

    fn launch(grants: &str) -> u64 {
        crate::with_native_launch_capabilities(grants.into(), || {
            reml_capture_launch_capabilities_v1()
        })
    }

    fn payload(result: *mut c_void) -> *mut c_void {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        unsafe { reml_adt_payload(result) }
    }

    fn assert_error(result: *mut c_void, kind: i32, context: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(result), 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[0], kind) });
        let text = |value| unsafe { config_string_from_value(value) }.unwrap();
        assert!(text(fields[1]).is_some());
        assert_eq!(text(fields[2]).as_deref(), Some(context));
        unsafe { dec_ref(result) };
    }

    fn bytes(value: *mut c_void) -> Vec<u8> {
        unsafe { runtime_collect_ptr_list(value) }
            .into_iter()
            .map(|byte| unsafe { reml_unbox_i64(byte) as u8 })
            .collect()
    }

    #[test]
    fn a_signal_ends_the_child_and_is_kept_in_its_status() {
        let command = shell("exec sleep 15");
        let spawned = reml_runtime_system_process_spawn(command);
        let child = payload(spawned);
        let probed = kill(child, 0);
        let stopped = kill(child, i64::from(libc::SIGTERM));
        payload(probed);
        payload(stopped);
        let waited = reml_runtime_system_process_wait_v3(child, std::ptr::null_mut());
        assert_eq!(
            unsafe { reml_unbox_i64(payload(waited)) },
            -i64::from(libc::SIGTERM)
        );
        // The process ID of a reaped child may already belong to another process.
        assert_error(kill(child, i64::from(libc::SIGTERM)), 0, KILL);
        for value in [waited, stopped, probed, spawned, command] {
            unsafe { dec_ref(value) };
        }
        assert_error(kill(std::ptr::null_mut(), 0), 0, KILL);
    }

    #[test]
    fn output_survives_a_deadline_that_expires_first() {
        let directory = tempfile::tempdir().unwrap();
        let release = directory.path().join("release");
        let command = shell(&format!(
            "printf first; while [ ! -f '{}' ]; do sleep 0.01; done; printf second; \
             printf problem >&2; exit 23",
            release.display()
        ));
        let launch = launch("process@experimental,memory@experimental");
        let spawned = spawn_piped(command, launch);
        let child = payload(spawned);
        for _ in 0..2 {
            let expired = p50_deadline_owner(StdDuration::from_millis(20));
            assert_error(wait_output(child, expired, launch), 2, WAIT_OUTPUT);
            unsafe { dec_ref(expired) };
        }
        std::fs::write(release, []).unwrap();
        for _ in 0..2 {
            let result = wait_output(child, std::ptr::null_mut(), launch);
            let fields = unsafe { p50_errors_record_fields(payload(result), 3) }.unwrap();
            assert_eq!(unsafe { reml_unbox_i64(fields[0]) }, 23);
            assert_eq!(bytes(fields[1]), b"firstsecond");
            assert_eq!(bytes(fields[2]), b"problem");
            unsafe { dec_ref(result) };
        }
        reml_release_launch_capabilities_v1(launch);
        for value in [spawned, command] {
            unsafe { dec_ref(value) };
        }
    }

    #[test]
    fn collection_needs_both_grants_and_a_piped_child() {
        let command = shell("exit 0");
        for grants in ["", "process@experimental", "memory@experimental"] {
            let launch = launch(grants);
            assert_error(spawn_piped(command, launch), 1, SPAWN_PIPED);
            reml_release_launch_capabilities_v1(launch);
        }
        let launch = launch("process@experimental,memory@experimental");
        let spawned = reml_runtime_system_process_spawn(command);
        let child = payload(spawned);
        assert_error(
            wait_output(child, std::ptr::null_mut(), launch),
            4,
            WAIT_OUTPUT,
        );
        payload(reml_runtime_system_process_wait_v3(
            child,
            std::ptr::null_mut(),
        ));
        reml_release_launch_capabilities_v1(launch);
        for value in [spawned, command] {
            unsafe { dec_ref(value) };
        }
    }

    #[test]
    fn a_detached_child_leads_its_own_session() {
        let attached = shell("exec sleep 15");
        let detached = reml_runtime_system_process_detach(attached);
        // The environment is set afterward, so a later builder keeps the choice.
        let text = |value: &str| crate::parse::ffi::reml_string_t {
            data: value.as_ptr().cast(),
            length: value.len() as i64,
        };
        let configured = reml_runtime_system_process_env(detached, text("KEY"), text("value"));
        for (command, own_session) in [(attached, false), (configured, true)] {
            let spawned = reml_runtime_system_process_spawn(command);
            let child = payload(spawned);
            let handle = child_handle(child, KILL).unwrap();
            let pid = handle
                .with_child(|process| Ok(process.pid().unwrap()))
                .unwrap() as libc::pid_t;
            assert_eq!(unsafe { libc::getsid(pid) } == pid, own_session);
            payload(kill(child, i64::from(libc::SIGKILL)));
            payload(reml_runtime_system_process_wait_v3(
                child,
                std::ptr::null_mut(),
            ));
            unsafe { dec_ref(spawned) };
        }
        for value in [configured, detached, attached] {
            unsafe { dec_ref(value) };
        }
    }
}
