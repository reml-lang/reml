//! 呼び出し元のOSスレッドで署名済みRealTimeスケジューラーを使う。

use crate::{reml_adt_new, reml_result_err_payload, system_realtime_abi::realtime_error};
use std::ffi::c_void;

#[repr(i32)]
enum Failure {
    Setup,
    #[cfg(reml_native_plugin_host)]
    Body,
    #[cfg(reml_native_plugin_host)]
    Restore,
    #[cfg(reml_native_plugin_host)]
    BodyAndRestore,
}

fn failure(kind: Failure, payload: *mut c_void) -> *mut c_void {
    unsafe { reml_result_err_payload(reml_adt_new(kind as i32, payload)) }
}

fn unavailable() -> *mut c_void {
    failure(
        Failure::Setup,
        realtime_error(0, "起動済みのスケジューラー提供元を利用できません"),
    )
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_with_scheduler_v1(
    policy: *mut c_void,
    priority: i32,
    body: *mut c_void,
) -> *mut c_void {
    #[cfg(reml_native_plugin_host)]
    {
        native::schedule(policy, priority, body)
    }
    #[cfg(not(reml_native_plugin_host))]
    {
        let _ = (policy, priority, body);
        unavailable()
    }
}

#[cfg(reml_native_plugin_host)]
mod native {
    use super::*;
    use crate::launch_capability_abi::record_native_capability_check;
    use crate::native_value_codec::runtime_box_string;
    use crate::runtime::plugin_public_native::with_scheduler_api;
    use crate::{
        dec_ref, inc_ref, reml_adt_payload, reml_call_propagating, reml_get_type_tag,
        reml_is_ctor_tag, reml_panic_generation, reml_tuple_from, REML_TAG_CLOSURE, RESULT_TAG_ERR,
        RESULT_TAG_OK,
    };
    use reml_contracts::realtime_plugin as abi;
    use std::ptr;

    unsafe extern "C" {
        fn reml_native_task_poll_cancellation_v1() -> bool;
        fn reml_panic_record_scheduler_restore_failure_v1(message: *mut c_void);
    }

    struct Body {
        closure: *mut c_void,
        result: *mut c_void,
    }

    unsafe extern "C" fn call_body(context: *mut c_void) {
        let body = unsafe { &mut *context.cast::<Body>() };
        body.result = unsafe { reml_call_propagating(body.closure, 0, ptr::null_mut()) };
    }

    fn status_error(status: abi::SchedulerStatus) -> (i32, String) {
        match status.kind {
            abi::SCHED_UNSUPPORTED => (0, "OSがスケジューリング方針に対応していません".into()),
            abi::SCHED_PERMISSION_DENIED => {
                (1, "OSスレッドのスケジューリング権限がありません".into())
            }
            abi::SCHED_INVALID_POLICY => (2, "スケジューリング方針または優先度が不正です".into()),
            _ => {
                let source = if cfg!(windows) { "Win32" } else { "errno" };
                (
                    11,
                    format!(
                        "OSのスケジューラー操作に失敗しました ({source} {})",
                        status.os_error
                    ),
                )
            }
        }
    }

    fn record_outcome(outcome: abi::SchedulerOutcome) {
        let code = match (outcome.setup.kind, outcome.restore.kind) {
            (abi::SCHED_OK, abi::SCHED_OK) => None,
            (abi::SCHED_OK, _) => Some("runtime.realtime.scheduler.restore_failed"),
            (abi::SCHED_PERMISSION_DENIED, _) => {
                Some("runtime.realtime.scheduler.permission_denied")
            }
            (abi::SCHED_UNSUPPORTED, _) => Some("runtime.realtime.scheduler.unsupported"),
            (abi::SCHED_INVALID_POLICY, _) => Some("runtime.realtime.scheduler.invalid_policy"),
            _ => Some("runtime.realtime.scheduler.setup_failed"),
        };
        record_native_capability_check(
            "realtime",
            "stable",
            (outcome.setup.kind == abi::SCHED_OK).then_some("stable"),
            "os-thread-scheduler",
            code,
        );
    }

    pub(super) fn schedule(policy: *mut c_void, priority: i32, body: *mut c_void) -> *mut c_void {
        if unsafe { reml_native_task_poll_cancellation_v1() } {
            return ptr::null_mut();
        }
        let native_policy = [abi::SCHED_NORMAL, abi::SCHED_FIFO, abi::SCHED_ROUND_ROBIN]
            .into_iter()
            .find(|tag| unsafe { reml_is_ctor_tag(policy, *tag as i32) });
        let Some(policy) = native_policy else {
            return failure(
                Failure::Setup,
                realtime_error(2, "スケジューリング方針が不正です"),
            );
        };
        if body.is_null() || unsafe { reml_get_type_tag(body) } != REML_TAG_CLOSURE {
            return failure(Failure::Setup, realtime_error(10, "本体の関数が必要です"));
        }

        let before = unsafe { reml_panic_generation() };
        let mut call = Body {
            closure: body,
            result: ptr::null_mut(),
        };
        let Ok(outcome) = with_scheduler_api(|api| unsafe {
            (api.with_scheduler)(policy, priority, (&mut call as *mut Body).cast(), call_body)
        }) else {
            return unavailable();
        };
        record_outcome(outcome);
        finish(call.result, before, outcome)
    }

    fn finish(result: *mut c_void, before: u64, outcome: abi::SchedulerOutcome) -> *mut c_void {
        let restore =
            (outcome.restore.kind != abi::SCHED_OK).then(|| status_error(outcome.restore));
        if unsafe { reml_panic_generation() } != before {
            if let Some((_, message)) = restore {
                unsafe {
                    let message = runtime_box_string(&message);
                    reml_panic_record_scheduler_restore_failure_v1(message);
                    dec_ref(message);
                }
            }
            unsafe { dec_ref(result) };
            return ptr::null_mut();
        }
        if outcome.setup.kind != abi::SCHED_OK {
            unsafe { dec_ref(result) };
            let (tag, message) = status_error(outcome.setup);
            return failure(Failure::Setup, realtime_error(tag, &message));
        }
        if unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
            return match restore {
                None => result,
                Some((tag, message)) => {
                    unsafe { dec_ref(result) };
                    failure(Failure::Restore, realtime_error(tag, &message))
                }
            };
        }
        if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) } {
            unsafe { dec_ref(result) };
            return failure(
                Failure::Setup,
                realtime_error(10, "本体からResultを取得できません"),
            );
        }
        unsafe {
            let body = reml_adt_payload(result);
            inc_ref(body);
            dec_ref(result);
            match restore {
                None => failure(Failure::Body, body),
                Some((tag, message)) => {
                    let cleanup = realtime_error(tag, &message);
                    let pair = reml_tuple_from(2, [body, cleanup].as_mut_ptr());
                    dec_ref(body);
                    dec_ref(cleanup);
                    failure(Failure::BodyAndRestore, pair)
                }
            }
        }
    }
}
