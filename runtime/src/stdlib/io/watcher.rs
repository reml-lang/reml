use crate::collections_list_abi::runtime_collect_ptr_list;
use crate::io::{
    prepare_watch, IoError, IoErrorKind, IoResult, WatchDelivery, WatchEvent, WatchLimits,
    WatchQueue,
};
use crate::launch_capability_abi::native_launch_grant;
use crate::native_value_access::p50_record_field;
use crate::native_value_codec::net_string_from_value;
use crate::parse::ffi::reml_string_t;
use crate::runtime::io_handler::io_error_record;
use crate::{
    dec_ref, inc_ref, reml_adt_new, reml_box_bool, reml_call_propagating, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_panic_generation,
    reml_result_err_payload, reml_result_ok_payload, reml_unbox_i64, runtime_owned_list,
    REML_TAG_ARRAY, REML_TAG_CLOSURE, REML_TAG_INT, REML_TAG_LIST, REML_TAG_STRING,
};
use reml_mir::CapabilityStage;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::{self, ThreadId};
use std::time::Duration;

use super::rooted::{check_provider, read_path};

type Value = *mut c_void;

unsafe extern "C" {
    fn reml_std_path_from_string(value: reml_string_t) -> Value;
}

struct NativeWatcher {
    owner: ThreadId,
    queue: Arc<WatchQueue>,
    delivery: Mutex<Option<CallbackDelivery>>,
}

struct CallbackDelivery {
    watch: WatchDelivery,
    callback: Value,
}

impl Drop for CallbackDelivery {
    fn drop(&mut self) {
        unsafe { dec_ref(self.callback) };
    }
}

fn invalid(message: &'static str) -> IoError {
    IoError::new(IoErrorKind::InvalidInput, message)
}

fn outcome(result: IoResult<Value>, operation: &str) -> Value {
    unsafe {
        match result {
            Ok(value) => reml_result_ok_payload(value),
            Err(error) => {
                let message = error.to_string();
                reml_result_err_payload(io_error_record(
                    error.kind(),
                    &message,
                    None,
                    Some(operation),
                    None,
                ))
            }
        }
    }
}

unsafe extern "C" fn release_watch(payload: Value) {
    let watch = unsafe { Box::from_raw(payload.cast::<NativeWatcher>()) };
    watch.queue.request_stop();
}

unsafe extern "C" fn release_stop(payload: Value) {
    drop(unsafe { Box::from_raw(payload.cast::<Arc<WatchQueue>>()) });
}

fn watch_payload(value: Value) -> IoResult<*const NativeWatcher> {
    let pointer = unsafe { reml_foreign_owner_payload_for(value, release_watch as Value) };
    if pointer.is_null() {
        Err(invalid("expected a Watcher"))
    } else {
        Ok(pointer.cast())
    }
}

fn owned<T>(payload: T, release: unsafe extern "C" fn(Value)) -> IoResult<Value> {
    let payload = Box::into_raw(Box::new(payload)).cast();
    let owner = unsafe { reml_foreign_owner_new(payload, release as Value) };
    if owner.is_null() {
        unsafe { release(payload) };
        Err(IoError::new(
            IoErrorKind::OutOfMemory,
            "could not allocate watcher resource",
        ))
    } else {
        Ok(owner)
    }
}

fn borrowed_list(value: Value) -> IoResult<Vec<Value>> {
    if value.is_null()
        || matches!(
            unsafe { reml_get_type_tag(value) },
            REML_TAG_ARRAY | REML_TAG_LIST
        )
    {
        Ok(unsafe { runtime_collect_ptr_list(value) })
    } else {
        Err(invalid("expected a List"))
    }
}

fn read_limits(value: Value) -> IoResult<WatchLimits> {
    let field =
        |index| p50_record_field(value, index, 4).ok_or_else(|| invalid("expected WatchLimits"));
    let uint = |value: Value| {
        if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_INT {
            return Err(invalid("expected a nonnegative integer in WatchLimits"));
        }
        u32::try_from(unsafe { reml_unbox_i64(value) })
            .map_err(|_| invalid("watch limit is out of range"))
    };
    let optional = |value: Value| (!value.is_null()).then(|| uint(value)).transpose();
    let max_depth = optional(field(2)?)?
        .map(u8::try_from)
        .transpose()
        .map_err(|_| invalid("watch depth is out of range"))?;
    let exclude_patterns = borrowed_list(field(1)?)?
        .into_iter()
        .map(|item| {
            if item.is_null() || unsafe { reml_get_type_tag(item) } != REML_TAG_STRING {
                return Err(invalid("expected watch exclude pattern"));
            }
            unsafe { net_string_from_value(item) }
                .ok_or_else(|| invalid("expected watch exclude pattern"))
        })
        .collect::<IoResult<_>>()?;
    Ok(WatchLimits {
        max_events_per_second: optional(field(3)?)?,
        max_depth,
        exclude_patterns,
        event_queue_capacity: uint(field(0)?)? as usize,
    })
}

fn start(paths: Value, limits: WatchLimits, callback: Value, launch: u64) -> IoResult<Value> {
    if !native_launch_grant(launch, "io.watch")
        .flatten()
        .is_some_and(|stage| stage >= CapabilityStage::Beta)
    {
        return Err(IoError::new(
            IoErrorKind::PermissionDenied,
            "watch requires io.watch@beta",
        ));
    }
    check_provider().map_err(|_| {
        IoError::new(
            IoErrorKind::UnsupportedPlatform,
            "watcher provider is unavailable",
        )
    })?;
    if callback.is_null() || unsafe { reml_get_type_tag(callback) } != REML_TAG_CLOSURE {
        return Err(invalid("expected watcher callback"));
    }
    let paths = borrowed_list(paths)?
        .into_iter()
        .map(|p| {
            unsafe { read_path(p) }
                .map(PathBuf::from)
                .map_err(|error| IoError::new(error.kind().into(), error.to_string()))
        })
        .collect::<IoResult<Vec<_>>>()?;
    let watch = prepare_watch(paths, limits)?;
    let queue = watch.queue();
    unsafe { inc_ref(callback) };
    owned(
        NativeWatcher {
            owner: thread::current().id(),
            queue,
            delivery: Mutex::new(Some(CallbackDelivery { watch, callback })),
        },
        release_watch,
    )
}

#[export_name = "reml_std_io_watch"]
pub extern "C" fn watch(paths: Value, callback: Value, launch: u64) -> Value {
    outcome(
        start(paths, WatchLimits::default(), callback, launch),
        "watch",
    )
}

#[export_name = "reml_std_io_watch_with_limits"]
pub extern "C" fn watch_with_limits(
    paths: Value,
    limits: Value,
    callback: Value,
    launch: u64,
) -> Value {
    outcome(
        read_limits(limits).and_then(|limits| start(paths, limits, callback, launch)),
        "watch_with_limits",
    )
}

fn box_path(path: &Path) -> IoResult<Value> {
    let path = path
        .to_str()
        .ok_or_else(|| invalid("watch event path is not UTF-8"))?;
    Ok(unsafe {
        reml_std_path_from_string(reml_string_t {
            data: path.as_ptr(),
            length: path.len() as i64,
        })
    })
}

fn box_event(event: WatchEvent) -> IoResult<Value> {
    let (tag, payload) = match event {
        WatchEvent::Created(path) => (0, box_path(&path)?),
        WatchEvent::Modified(path) => (1, box_path(&path)?),
        WatchEvent::Deleted(path) => (2, box_path(&path)?),
        WatchEvent::RescanRequired(paths) => {
            if paths.iter().any(|path| path.to_str().is_none()) {
                return Err(invalid("watch event path is not UTF-8"));
            }
            let paths = paths
                .iter()
                .map(|path| box_path(path).expect("検査済みのUTF-8パス"))
                .collect();
            (3, unsafe { runtime_owned_list(paths) })
        }
    };
    unsafe {
        let value = reml_adt_new(tag, payload);
        dec_ref(payload);
        Ok(value)
    }
}

#[export_name = "reml_std_io_dispatch_watcher"]
pub extern "C" fn dispatch_watcher(watcher: Value, timeout_ms: u64) -> Value {
    let result = (|| {
        let watcher = unsafe { &*watch_payload(watcher)? };
        if watcher.owner != thread::current().id() {
            return Err(invalid(
                "watcher callbacks must run on the registering thread",
            ));
        }
        let mut delivery = watcher
            .delivery
            .try_lock()
            .map_err(|_| invalid("watcher is already dispatching a callback"))?;
        let Some(delivery) = delivery.as_mut() else {
            watcher.queue.result()?;
            return Ok(unsafe { reml_box_bool(0) });
        };
        let Some(event) = delivery
            .watch
            .next(Some(Duration::from_millis(timeout_ms)))?
        else {
            return Ok(unsafe { reml_box_bool(0) });
        };
        let event = match box_event(event) {
            Ok(event) => event,
            Err(error) => {
                watcher.queue.request_stop();
                return Err(error);
            }
        };
        let control = match owned(Arc::clone(&watcher.queue), release_stop) {
            Ok(control) => control,
            Err(error) => {
                unsafe { dec_ref(event) };
                watcher.queue.request_stop();
                return Err(error);
            }
        };
        let mut args = [event, control];
        unsafe {
            let before = reml_panic_generation();
            let value = reml_call_propagating(delivery.callback, 2, args.as_mut_ptr());
            dec_ref(value);
            dec_ref(event);
            dec_ref(control);
            if before != reml_panic_generation() {
                watcher.queue.request_stop();
                return Err(IoError::new(
                    IoErrorKind::UnexpectedEof,
                    "watcher callback panicked",
                ));
            }
            Ok(reml_box_bool(1))
        }
    })();
    outcome(result, "dispatch_watcher")
}

#[export_name = "reml_std_io_request_watch_stop"]
pub extern "C" fn request_watch_stop(stop: Value) -> Value {
    let queue = unsafe { reml_foreign_owner_payload_for(stop, release_stop as Value) };
    let result = unsafe { queue.cast::<Arc<WatchQueue>>().as_ref() }
        .ok_or_else(|| invalid("expected a WatchStop"))
        .map(|queue| {
            queue.request_stop();
            null_mut()
        });
    outcome(result, "request_watch_stop")
}

#[export_name = "reml_std_io_close_watcher"]
pub extern "C" fn close_watcher(watcher: Value) -> Value {
    let result = (|| {
        let watcher = unsafe { &*watch_payload(watcher)? };
        watcher.queue.request_stop();
        let mut delivery = if watcher.owner == thread::current().id() {
            match watcher.delivery.try_lock() {
                Err(TryLockError::WouldBlock) => {
                    return Err(invalid(
                        "a watcher callback must request stop without waiting",
                    ));
                }
                other => other.expect("監視配送の終了ロック"),
            }
        } else {
            watcher.delivery.lock().unwrap()
        };
        delivery.take();
        watcher.queue.result()?;
        Ok(null_mut())
    })();
    outcome(result, "close_watcher")
}
