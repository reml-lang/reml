//! 署名済みRealTime提供元へRemlのタイマー要求と所有済みハンドラーを渡す。

use crate::runtime::realtime_plugin_host::{
    self as realtime, RealTimeError, TimerEvent, TimerHandle,
};
use crate::time::carrier::{duration_from_record, duration_into_record, instant_into_record};
use crate::{
    dec_ref, inc_ref, reml_adt_new, reml_adt_payload, reml_box_u64, reml_get_type_tag,
    reml_result_err_payload, reml_result_ok_payload, reml_unbox_i64, runtime_box_string,
    runtime_owned_record, RemlArray, RemlRecord, RemlTuple, REML_TAG_ADT, REML_TAG_ARRAY,
    REML_TAG_BOOL, REML_TAG_CHAR, REML_TAG_CLOSURE, REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_LIST,
    REML_TAG_RECORD, REML_TAG_TUPLE,
};
use std::{cell::Cell, collections::HashSet, ffi::c_void, ptr};

const REML_TAG_STRING: u32 = 4;
const REML_TAG_PATH_POSIX: u32 = 25;
const REML_TAG_PATH_WINDOWS: u32 = 26;

thread_local! {
    static TIMER_WORKER: Cell<bool> = const { Cell::new(false) };
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_is_timer_worker_v1() -> bool {
    TIMER_WORKER.with(Cell::get)
}

unsafe extern "C" {
    fn reml_closure_env(closure: *mut c_void) -> *mut c_void;
    fn reml_closure_code_ptr(closure: *mut c_void) -> *mut c_void;
    fn reml_native_task_call_with_args_v1(
        closure: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void;
    fn reml_native_task_run_ready_v1(
        context: *mut c_void,
        run: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32,
        output: *mut *mut c_void,
    ) -> i32;
}

// Cのreml_list_node_tと同じレイアウト。headとtailを親が保持する。
#[repr(C)]
struct ListNode {
    head: *mut c_void,
    tail: *mut c_void,
}

struct Handler(*mut c_void);

// 登録時に到達可能な環境を確認する。Remlの不変値はatomicな参照カウントを使う。
unsafe impl Send for Handler {}

impl Handler {
    fn retain(callback: *mut c_void) -> Option<Self> {
        if callback.is_null()
            || unsafe { reml_get_type_tag(callback) } != REML_TAG_CLOSURE
            || !unsafe { transferable(callback) }
        {
            return None;
        }
        unsafe { inc_ref(callback) };
        Some(Self(callback))
    }

    fn call(self, event: TimerEvent) -> Result<(), ()> {
        struct Invocation {
            handler: *mut c_void,
            event: *mut c_void,
        }
        unsafe extern "C" fn invoke(context: *mut c_void, output: *mut *mut c_void) -> i32 {
            let invocation = unsafe { &mut *context.cast::<Invocation>() };
            let result = unsafe {
                reml_native_task_call_with_args_v1(invocation.handler, 1, &mut invocation.event)
            };
            // UnitのNULLも、正常に完了した値として扱う。
            unsafe { output.write(result) };
            1
        }
        let event = unsafe {
            runtime_owned_record(vec![
                instant_into_record(event.fired_at),
                instant_into_record(event.scheduled),
                reml_box_u64(event.timer_handle.id()),
            ])
        };
        let mut invocation = Invocation {
            handler: self.0,
            event,
        };
        let mut output = ptr::null_mut();
        let was_worker = TIMER_WORKER.with(|worker| worker.replace(true));
        let status = unsafe {
            reml_native_task_run_ready_v1(
                (&mut invocation as *mut Invocation).cast(),
                invoke,
                &mut output,
            )
        };
        TIMER_WORKER.with(|worker| worker.set(was_worker));
        unsafe {
            dec_ref(output);
            dec_ref(event);
        }
        (status == 1).then_some(()).ok_or(())
    }
}

impl Drop for Handler {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) }
    }
}

unsafe fn transferable(value: *mut c_void) -> bool {
    let mut remaining = vec![value];
    let mut visited = HashSet::new();
    while let Some(value) = remaining.pop() {
        if value.is_null() || !visited.insert(value) {
            continue;
        }
        let (fields, len) = unsafe {
            match reml_get_type_tag(value) {
                REML_TAG_INT
                | REML_TAG_FLOAT
                | REML_TAG_BOOL
                | REML_TAG_CHAR
                | REML_TAG_STRING
                | REML_TAG_PATH_POSIX
                | REML_TAG_PATH_WINDOWS => continue,
                REML_TAG_CLOSURE if !reml_closure_code_ptr(value).is_null() => {
                    remaining.push(reml_closure_env(value));
                    continue;
                }
                REML_TAG_ADT => {
                    remaining.push(reml_adt_payload(value));
                    continue;
                }
                REML_TAG_LIST => {
                    let node = &*value.cast::<ListNode>();
                    remaining.extend([node.head, node.tail]);
                    continue;
                }
                REML_TAG_RECORD => {
                    let record = &*value.cast::<RemlRecord>();
                    (record.values, record.field_count)
                }
                REML_TAG_TUPLE => {
                    let tuple = &*value.cast::<RemlTuple>();
                    (tuple.items, tuple.len)
                }
                REML_TAG_ARRAY => {
                    let array = &*value.cast::<RemlArray>();
                    (array.items, array.len)
                }
                _ => return false,
            }
        };
        if len != 0 {
            if len < 0 || fields.is_null() {
                return false;
            }
            remaining
                .extend_from_slice(unsafe { std::slice::from_raw_parts(fields, len as usize) });
        }
    }
    true
}

pub(super) fn realtime_error(tag: i32, message: &str) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            reml_adt_new(tag, ptr::null_mut()),
            runtime_box_string(message),
        ])
    }
}

fn error(tag: i32, message: &str) -> *mut c_void {
    unsafe { reml_result_err_payload(realtime_error(tag, message)) }
}

fn result(value: Result<*mut c_void, RealTimeError>) -> *mut c_void {
    let (tag, message) = match value {
        Ok(value) => return unsafe { reml_result_ok_payload(value) },
        Err(RealTimeError::Unsupported) => (0, "起動済みのRealTime提供元を利用できません"),
        Err(RealTimeError::TimerOverflow) => (3, "タイマーの期間が範囲外です"),
        Err(RealTimeError::SelfWait) => (5, "タイマーハンドラーから自身の終了は待機できません"),
        Err(RealTimeError::ClockFailed) => (6, "単調時計を取得できません"),
        Err(RealTimeError::WorkerFailed) => (7, "タイマーワーカーを開始できません"),
        Err(RealTimeError::HandlerFailed) => (8, "タイマーハンドラーが失敗しました"),
        Err(RealTimeError::UnknownTimer) => (9, "登録済みのタイマーがありません"),
    };
    error(tag, message)
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_sleep_precise_v1(duration: *mut c_void) -> *mut c_void {
    let Ok(duration) = (unsafe { duration_from_record(duration) }) else {
        return result(Err(RealTimeError::TimerOverflow));
    };
    result(realtime::sleep_precise(duration).map(duration_into_record))
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_create_timer_v1(
    duration: *mut c_void,
    handler: *mut c_void,
) -> *mut c_void {
    let Ok(duration) = (unsafe { duration_from_record(duration) }) else {
        return result(Err(RealTimeError::TimerOverflow));
    };
    let Some(handler) = Handler::retain(handler) else {
        return error(10, "ワーカーへ渡せないハンドラーまたは捕捉値です");
    };
    result(
        realtime::create_timer(duration, move |event| handler.call(event))
            .map(|handle| unsafe { reml_box_u64(handle.id()) }),
    )
}

fn timer_operation(
    value: *mut c_void,
    operation: fn(TimerHandle) -> Result<(), RealTimeError>,
) -> *mut c_void {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
        return result(Err(RealTimeError::UnknownTimer));
    }
    let id = unsafe { reml_unbox_i64(value) } as u64;
    result(operation(TimerHandle::from_id(id)).map(|()| ptr::null_mut()))
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_cancel_timer_v1(handle: *mut c_void) -> *mut c_void {
    timer_operation(handle, TimerHandle::cancel)
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_wait_timer_v1(handle: *mut c_void) -> *mut c_void {
    timer_operation(handle, TimerHandle::wait)
}

#[no_mangle]
pub extern "C" fn reml_std_system_realtime_release_timer_v1(handle: *mut c_void) -> *mut c_void {
    timer_operation(handle, TimerHandle::release)
}
