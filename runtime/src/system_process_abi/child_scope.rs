//! 明示的な子プロセス管理スコープの開始、退出と失敗の保持。

use super::*;
use crate::platform::process::{exit_status_value, wait_for_exit};
use crate::system::audit::{record_process_outcome, ProcessAuditEvent};
use crate::system::process::{ensure_process_capability, EFFECTS_PROCESS_BLOCKING};
use crate::{
    reml_adt_new, reml_adt_payload, reml_call_propagating, reml_is_ctor_tag, reml_panic_generation,
    reml_tuple_from, REML_TAG_CLOSURE, RESULT_TAG_ERR, RESULT_TAG_OK,
};
use std::{io, ptr};

unsafe extern "C" {
    fn reml_native_task_poll_cancellation_v1() -> bool;
    fn reml_panic_raise(message: *const u8, length: i64);
    fn reml_panic_record_process_cleanup_incomplete_v1(message: *mut c_void);
}

const SCOPE: &str = "std.system.process.with_child";
const WAIT: &str = "std.system.process.with_child.wait";
const CLEANUP: &str = "std.system.process.with_child.cleanup";

// ChildScopeErrorの内部は、生成コードが直接読むソース側のフィールド順を使う。
#[repr(i32)]
enum Failure {
    Start,
    Body,
    Wait,
}

#[export_name = "reml_std_system_process_with_child_v1"]
pub extern "C" fn with_child(
    command: *mut c_void,
    wait_timeout: *mut c_void,
    cleanup_timeout: *mut c_void,
    body: *mut c_void,
) -> *mut c_void {
    if unsafe { reml_native_task_poll_cancellation_v1() } {
        return ptr::null_mut();
    }
    let start = || {
        let wait_timeout = actor_duration_from_value(wait_timeout)
            .ok_or_else(|| invalid_child_request("終了待ちの期間が不正です", SCOPE))?;
        let cleanup_timeout = actor_duration_from_value(cleanup_timeout)
            .ok_or_else(|| invalid_child_request("後始末の期間が不正です", SCOPE))?;
        if body.is_null() || unsafe { reml_get_type_tag(body) } != REML_TAG_CLOSURE {
            return Err(invalid_child_request("本体の関数が不正です", SCOPE));
        }
        ensure_process_capability(EFFECTS_PROCESS_BLOCKING)
            .map_err(|error| error.with_context(SCOPE))?;
        let process = spawn_system_child(command, SCOPE)?;
        record_process_outcome(ProcessAuditEvent::Spawn, &process, None, None, None);
        let owner = runtime_system_child_owner(process, true);
        if owner.is_null() {
            return Err(invalid_child_request(
                "Childの所有ハンドルを確保できませんでした",
                SCOPE,
            ));
        }
        Ok((owner, wait_timeout, cleanup_timeout))
    };
    let (owner, wait_timeout, cleanup_timeout) = match start() {
        Ok(started) => started,
        Err(error) => unsafe {
            return failure_value(Failure::Start, runtime_box_process_error(&error));
        },
    };
    let handle = runtime_system_child_from_value(owner).expect("生成したChildを参照できる");
    let before = unsafe { reml_panic_generation() };
    let mut args = [owner];
    let result = unsafe { reml_call_propagating(body, 1, args.as_mut_ptr()) };
    let mut child = handle
        .take_child()
        .expect("スコープが子プロセスを所有している");
    unsafe { dec_ref(owner) };
    finish_scope(&mut child, result, before, wait_timeout, cleanup_timeout)
}

fn finish_scope(
    child: &mut PlatformChild,
    result: *mut c_void,
    before: u64,
    wait_timeout: StdDuration,
    cleanup_timeout: StdDuration,
) -> *mut c_void {
    let body_failed = unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) };
    let wait_error = if unsafe { reml_panic_generation() } != before || body_failed {
        None
    } else if unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        let waited = wait_for_exit(Some(wait_timeout), || {
            if unsafe { reml_native_task_poll_cancellation_v1() } {
                return Err(io::Error::other("子プロセスの終了待ちを取り消しました"));
            }
            child.try_wait()
        });
        let waited = waited.map_err(|error| system_io_error(error, WAIT));
        let audit_error = if unsafe { reml_panic_generation() } != before {
            Some("cancelled")
        } else {
            waited.as_ref().err().map(|error| error.kind.as_str())
        };
        record_process_outcome(
            ProcessAuditEvent::Wait,
            child,
            waited
                .as_ref()
                .ok()
                .map(|status| exit_status_value(*status)),
            None,
            audit_error,
        );
        match waited {
            Ok(_) => return result,
            Err(error) => Some(error),
        }
    } else {
        let message = "子プロセス管理スコープの本体がResultを返しませんでした";
        unsafe { reml_panic_raise(message.as_ptr(), message.len() as i64) };
        None
    };

    let cleanup = stop_and_reap(child, cleanup_timeout).err();
    if unsafe { reml_panic_generation() } != before {
        if let Some(error) = cleanup {
            unsafe {
                let message = runtime_box_string(&error.message);
                reml_panic_record_process_cleanup_incomplete_v1(message);
                dec_ref(message);
            }
        }
        unsafe { dec_ref(result) };
        return ptr::null_mut();
    }

    unsafe {
        let secondary = cleanup
            .as_ref()
            .map_or(ptr::null_mut(), |error| runtime_box_process_error(error));
        let (failure, primary) = if body_failed {
            let primary = reml_adt_payload(result);
            inc_ref(primary);
            (Failure::Body, primary)
        } else {
            let error = wait_error.expect("本体の成功後に子プロセスの待機が失敗した");
            (Failure::Wait, runtime_box_process_error(&error))
        };
        dec_ref(result);
        let payload = reml_tuple_from(2, [primary, secondary].as_mut_ptr());
        dec_ref(primary);
        dec_ref(secondary);
        failure_value(failure, payload)
    }
}

fn stop_and_reap(child: &mut PlatformChild, timeout: StdDuration) -> Result<(), ProcessError> {
    let start = Instant::now();
    let result = child
        .try_wait()
        .map_err(|error| system_io_error(error, CLEANUP))?;
    if result.is_some() {
        return Ok(());
    }
    let stopped = child
        .kill()
        .map_err(|error| system_io_error(error, CLEANUP));
    record_process_outcome(
        ProcessAuditEvent::Kill,
        child,
        None,
        Some(9),
        stopped.as_ref().err().map(|error| error.kind.as_str()),
    );
    let remaining = timeout.saturating_sub(start.elapsed());
    let reaped = wait_for_exit(Some(remaining), || child.try_wait())
        .map_err(|error| system_io_error(error, CLEANUP));
    record_process_outcome(
        ProcessAuditEvent::Wait,
        child,
        reaped
            .as_ref()
            .ok()
            .map(|status| exit_status_value(*status)),
        None,
        reaped.as_ref().err().map(|error| error.kind.as_str()),
    );
    match (stopped, reaped) {
        (_, Ok(_)) => Ok(()),
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

unsafe fn failure_value(failure: Failure, payload: *mut c_void) -> *mut c_void {
    unsafe {
        let boxed = reml_adt_new(failure as i32, payload);
        dec_ref(payload);
        reml_result_err_payload(boxed)
    }
}
