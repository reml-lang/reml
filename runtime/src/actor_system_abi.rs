//! Actor system token registry, owned callbacks and messages, and native ABI.
use super::{
    dec_ref, inc_ref, p50_foreign_payload, p50_receive_error, reml_adt_payload,
    reml_foreign_owner_new, reml_get_type_tag, reml_is_ctor_tag, reml_result_err_payload,
    reml_result_ok_payload, runtime_box_string, REML_TAG_CLOSURE, RESULT_TAG_OK,
};
use crate::concurrency_duration_abi::actor_duration_from_value;
use crate::concurrency_task_abi::{p50_actor_request_future, p50_future_take_ready};
use crate::runtime::async_scheduler::worker_for_sync_wait;
use once_cell::sync::Lazy;
use std::{
    collections::HashSet,
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex, Weak,
    },
    time::{Duration, Instant},
};
#[cfg(target_pointer_width = "64")]
const ACTOR_SYSTEM_HANDLE_TOKEN_PREFIX: usize = 0xA57A_0000_0000_0000;
#[cfg(target_pointer_width = "64")]
const ACTOR_SYSTEM_HANDLE_TOKEN_MASK: usize = 0x0000_FFFF_FFFF_FFFF;
#[cfg(target_pointer_width = "32")]
const ACTOR_SYSTEM_HANDLE_TOKEN_PREFIX: usize = 0xA57A_0000;
#[cfg(target_pointer_width = "32")]
const ACTOR_SYSTEM_HANDLE_TOKEN_MASK: usize = 0x0000_FFFF;

const ACTOR_REF_HANDLE_MAGIC: u64 = 0x4143545245464844; // "ACTREFHD"

const ACTOR_CONTEXT_HANDLE_MAGIC: u64 = 0x4143544354584844; // "ACTCTXHD"

struct RuntimeActorOwnedValue {
    value: usize,
}

struct RuntimeActorHandlerState {
    callback: usize,
    state: RuntimeActorOwnedValue,
}

impl Drop for RuntimeActorHandlerState {
    fn drop(&mut self) {
        unsafe { dec_ref(self.callback as *mut c_void) };
    }
}

impl RuntimeActorOwnedValue {
    fn from_owned(value: *mut c_void) -> Self {
        Self {
            value: value as usize,
        }
    }

    fn into_raw(self) -> *mut c_void {
        let value = self.value as *mut c_void;
        std::mem::forget(self);
        value
    }
}

impl Drop for RuntimeActorOwnedValue {
    fn drop(&mut self) {
        unsafe { dec_ref(self.value as *mut c_void) };
    }
}

impl RuntimeActorOwnedValue {
    fn from_borrowed(value: *mut c_void) -> Self {
        unsafe { inc_ref(value) };
        Self::from_owned(value)
    }

    fn as_ptr(&self) -> *mut c_void {
        self.value as *mut c_void
    }
}

const ACTOR_REPLY_HANDLE_MAGIC: u64 = 0x41435452504c5953;
const MAILBOX_CAPACITY: usize = 1024;

#[repr(C)]
struct RuntimeActorRefHandle {
    magic: u64,
    mailbox: Arc<ActorMailbox>,
}

#[repr(C)]
struct RuntimeActorContextHandle {
    magic: u64,
    actor: Arc<ActorStatus>,
    active: AtomicBool,
}

#[repr(C)]
struct RuntimeActorReplyHandle {
    magic: u64,
    slot: Arc<ActorReplySlot>,
}

#[derive(Default)]
struct ActorStatus {
    state: Mutex<ActorState>,
    in_flight: AtomicUsize,
}

#[derive(Default)]
struct ActorState {
    stopped: bool,
    replies: Vec<Weak<ActorReplySlot>>,
}

struct ActorMailbox {
    messages: SyncSender<ActorMessage>,
    status: Arc<ActorStatus>,
}

struct ActorMessage {
    value: RuntimeActorOwnedValue,
    actor: Arc<ActorStatus>,
}

impl Drop for ActorMessage {
    fn drop(&mut self) {
        self.actor.in_flight.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy)]
enum ActorRequestError {
    ActorStopped,
    Timeout,
    Backpressure,
    Cancelled,
    WaitUnavailable,
}

impl ActorRequestError {
    fn value(self) -> *mut c_void {
        let (tag, message) = match self {
            Self::ActorStopped => (10, "actor is stopped"),
            Self::Timeout => (2, "actor ask timeout"),
            Self::Backpressure => (6, "actor mailbox capacity exceeded"),
            Self::Cancelled => (1, "actor ask is cancelled"),
            Self::WaitUnavailable => (
                13,
                "could not leave a scheduling slot available during actor ask",
            ),
        };
        unsafe { p50_receive_error(tag, message) }
    }

    fn future_value(self) -> *mut c_void {
        unsafe { reml_native_async_error_to_structural_v1(self.value()) }
    }
}

type ActorReplyResult = Result<RuntimeActorOwnedValue, ActorRequestError>;

struct ActorReplySlot {
    started: Instant,
    timeout: Duration,
    reply: Mutex<Option<SyncSender<ActorReplyResult>>>,
}

impl ActorReplySlot {
    fn is_pending(&self) -> bool {
        self.started.elapsed() < self.timeout && self.reply.lock().unwrap().is_some()
    }

    fn finish(&self, result: ActorReplyResult) -> bool {
        let mut reply = self.reply.lock().unwrap();
        if self.started.elapsed() >= self.timeout {
            return false;
        }
        reply
            .take()
            .is_some_and(|send| send.try_send(result).is_ok())
    }

    fn wait(&self, result: Receiver<ActorReplyResult>) -> ActorReplyResult {
        unsafe extern "C" {
            fn reml_native_task_cancel_requested_v1() -> bool;
        }
        if let Ok(ready) = result.try_recv() {
            return ready;
        }
        let Ok(_worker) = worker_for_sync_wait() else {
            self.reply.lock().unwrap().take();
            return Err(ActorRequestError::WaitUnavailable);
        };
        loop {
            let remaining = self.timeout.saturating_sub(self.started.elapsed());
            if unsafe { reml_native_task_cancel_requested_v1() } {
                self.reply.lock().unwrap().take();
                return Err(ActorRequestError::Cancelled);
            }
            match result.recv_timeout(remaining.min(Duration::from_millis(10))) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) if !remaining.is_zero() => continue,
                Err(_) => {
                    let mut sender = self.reply.lock().unwrap();
                    // 期限と返信が競合したとき、先に受理済みの返信を回収する。
                    if let Ok(result) = result.try_recv() {
                        return result;
                    }
                    sender.take();
                    return Err(ActorRequestError::Timeout);
                }
            }
        }
    }
}

impl ActorStatus {
    fn stop(&self) {
        let mut state = self.state.lock().unwrap();
        state.stopped = true;
        for slot in state.replies.drain(..).filter_map(|slot| slot.upgrade()) {
            slot.finish(Err(ActorRequestError::ActorStopped));
        }
    }

    fn register_reply(&self, slot: &Arc<ActorReplySlot>) -> Result<(), ActorRequestError> {
        let mut state = self.state.lock().unwrap();
        if state.stopped {
            return Err(ActorRequestError::ActorStopped);
        }
        state
            .replies
            .retain(|reply| reply.upgrade().is_some_and(|reply| reply.is_pending()));
        state.replies.push(Arc::downgrade(slot));
        Ok(())
    }
}

impl ActorMailbox {
    fn send(&self, value: RuntimeActorOwnedValue) -> Result<(), ActorRequestError> {
        let state = self.status.state.lock().unwrap();
        if state.stopped {
            return Err(ActorRequestError::ActorStopped);
        }
        if self.status.in_flight.load(Ordering::Relaxed) >= MAILBOX_CAPACITY {
            return Err(ActorRequestError::Backpressure);
        }
        self.status.in_flight.fetch_add(1, Ordering::Relaxed);
        let message = ActorMessage {
            value,
            actor: Arc::clone(&self.status),
        };
        let sent = self.messages.try_send(message);
        drop(state);
        sent.map_err(|error| match error {
            mpsc::TrySendError::Full(_) => ActorRequestError::Backpressure,
            mpsc::TrySendError::Disconnected(_) => ActorRequestError::ActorStopped,
        })
    }
}

static ACTOR_SYSTEM_HANDLE_COUNTER: AtomicUsize = AtomicUsize::new(1);
static ACTOR_SYSTEM_HANDLES: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));

fn actor_system_handle_from_value(value: *mut c_void) -> Option<()> {
    ACTOR_SYSTEM_HANDLES
        .lock()
        .unwrap()
        .contains(&(value as usize))
        .then_some(())
}

fn release_actor_system_handle(value: *mut c_void) -> bool {
    if value.is_null() {
        return false;
    }
    ACTOR_SYSTEM_HANDLES
        .lock()
        .unwrap()
        .remove(&(value as usize))
}

fn next_actor_system_handle_token() -> Option<usize> {
    let sequence = ACTOR_SYSTEM_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    (sequence != 0 && sequence <= ACTOR_SYSTEM_HANDLE_TOKEN_MASK)
        .then_some(ACTOR_SYSTEM_HANDLE_TOKEN_PREFIX | sequence)
}

fn actor_ref_handle_from_value(value: *mut c_void) -> Option<&'static RuntimeActorRefHandle> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeActorRefHandle;
    let handle = unsafe { &*payload };
    (handle.magic == ACTOR_REF_HANDLE_MAGIC).then_some(handle)
}

extern "C" fn release_actor_ref_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeActorRefHandle) });
    }
}

fn actor_ref_owner(mailbox: Arc<ActorMailbox>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeActorRefHandle {
        magic: ACTOR_REF_HANDLE_MAGIC,
        mailbox,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_actor_ref_handle as *mut c_void) }
}

extern "C" fn release_actor_context_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeActorContextHandle) });
    }
}

fn actor_context_owner(actor: Arc<ActorStatus>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeActorContextHandle {
        magic: ACTOR_CONTEXT_HANDLE_MAGIC,
        actor,
        active: AtomicBool::new(true),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_actor_context_handle as *mut c_void) }
}

#[export_name = "Actor_u002Ein_memory_system"]
pub extern "C" fn reml_runtime_actor_in_memory_system() -> *mut c_void {
    let Some(id) = next_actor_system_handle_token() else {
        return std::ptr::null_mut();
    };
    ACTOR_SYSTEM_HANDLES.lock().unwrap().insert(id);
    id as *mut c_void
}

#[export_name = "reml_std_concurrency_actor_in_memory_system"]
pub extern "C" fn reml_std_concurrency_actor_in_memory_system() -> *mut c_void {
    reml_runtime_actor_in_memory_system()
}

/// Versioned lifecycle ABI for releasing a unique `ActorSystem` owner.
///
/// Removes only registered tokens. Null, wrong-kind handles, and repeated releases fail without side effects.
#[export_name = "reml_std_concurrency_actor_system_release_v1"]
pub extern "C" fn reml_std_concurrency_actor_system_release(system: *mut c_void) -> bool {
    release_actor_system_handle(system)
}

/// Idempotent fallback called when the backend drops a value at the end of its lexical scope.
#[export_name = "reml_std_concurrency_actor_system_drop_v1"]
pub extern "C" fn reml_std_concurrency_actor_system_drop(system: *mut c_void) {
    let _ = release_actor_system_handle(system);
}

#[export_name = "Actor_u002Espawn_actor"]
pub extern "C" fn reml_runtime_actor_spawn_actor(
    system: *mut c_void,
    init: *mut c_void,
    on_message: *mut c_void,
) -> *mut c_void {
    reml_std_concurrency_actor_spawn_actor(system, init, on_message)
}

#[export_name = "reml_std_concurrency_actor_spawn_actor"]
pub extern "C" fn reml_std_concurrency_actor_spawn_actor(
    system: *mut c_void,
    init: *mut c_void,
    on_message: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if actor_system_handle_from_value(system).is_none() {
            return unsafe { p50_receive_error(9, "invalid actor system") };
        }
        let handler = match initialize_actor_handler(init, on_message) {
            Ok(handler) => handler,
            Err(error) => return error,
        };
        let (messages, incoming) = mpsc::sync_channel(MAILBOX_CAPACITY);
        let status = Arc::new(ActorStatus::default());
        let worker_status = Arc::clone(&status);
        if std::thread::Builder::new()
            .name("reml-actor-mailbox".into())
            .spawn(move || run_actor_mailbox(handler, worker_status, incoming))
            .is_err()
        {
            return unsafe { p50_receive_error(3, "actor mailbox worker is unavailable") };
        }
        let actor = actor_ref_owner(Arc::new(ActorMailbox { messages, status }));
        unsafe { reml_result_ok_payload(actor) }
    })
}

#[export_name = "reml_std_concurrency_actor_tell"]
pub extern "C" fn reml_std_concurrency_actor_tell(
    actor: *mut c_void,
    message: *mut c_void,
) -> *mut c_void {
    let message = RuntimeActorOwnedValue::from_owned(message);
    let Some(actor) = actor_ref_handle_from_value(actor) else {
        return ActorRequestError::ActorStopped.value();
    };
    match actor.mailbox.send(message) {
        Ok(()) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        Err(error) => error.value(),
    }
}

#[export_name = "Actor_u002Eask"]
pub extern "C" fn reml_runtime_actor_ask(
    actor: *mut c_void,
    _message: i64,
    _timeout_ms: *mut c_void,
) -> *mut c_void {
    let text = if actor_ref_handle_from_value(actor).is_none() {
        "actor ref handle unavailable"
    } else {
        "actor ask requires a typed reply destination"
    };
    unsafe { reml_result_err_payload(runtime_box_string(text)) }
}

#[export_name = "reml_std_concurrency_actor_ask"]
pub extern "C" fn reml_std_concurrency_actor_ask(
    actor: *mut c_void,
    make_message: *mut c_void,
    timeout: *mut c_void,
) -> *mut c_void {
    actor_request(actor, make_message, None, timeout)
}

#[export_name = "reml_std_concurrency_actor_ask_with"]
pub extern "C" fn reml_std_concurrency_actor_ask_with(
    actor: *mut c_void,
    make_message: *mut c_void,
    decode_reply: *mut c_void,
    timeout: *mut c_void,
) -> *mut c_void {
    actor_request(actor, make_message, Some(decode_reply), timeout)
}

pub(super) struct ActorRequest {
    mailbox: Arc<ActorMailbox>,
    make_message: RuntimeActorOwnedValue,
    decode_reply: Option<RuntimeActorOwnedValue>,
    timeout: Duration,
}

impl ActorRequest {
    pub(super) fn run(self) -> *mut c_void {
        let (send, received) = mpsc::sync_channel(1);
        let slot = Arc::new(ActorReplySlot {
            started: Instant::now(),
            timeout: self.timeout,
            reply: Mutex::new(Some(send)),
        });
        if let Err(error) = self.mailbox.status.register_reply(&slot) {
            return error.future_value();
        }
        let destination = RuntimeActorOwnedValue::from_owned(reply_owner(Arc::clone(&slot)));
        let mut arguments = [destination.as_ptr()];
        let generation = unsafe { reml_panic_generation() };
        let message = unsafe {
            reml_native_task_call_with_args_v1(
                self.make_message.as_ptr(),
                1,
                arguments.as_mut_ptr(),
            )
        };
        let message = RuntimeActorOwnedValue::from_owned(message);
        if unsafe { reml_panic_generation() } != generation {
            slot.reply.lock().unwrap().take();
            return std::ptr::null_mut();
        }
        if let Err(error) = self.mailbox.send(message) {
            slot.reply.lock().unwrap().take();
            return error.future_value();
        }
        let reply = match slot.wait(received) {
            Ok(reply) => reply,
            Err(error) => return error.future_value(),
        };
        if let Some(decoder) = self.decode_reply {
            let mut arguments = [reply.as_ptr()];
            unsafe {
                reml_native_task_call_with_args_v1(decoder.as_ptr(), 1, arguments.as_mut_ptr())
            }
        } else {
            unsafe { reml_result_ok_payload(reply.into_raw()) }
        }
    }
}

unsafe extern "C" {
    fn reml_native_task_call_with_args_v1(
        callback: *mut c_void,
        argc: i64,
        args: *mut *mut c_void,
    ) -> *mut c_void;
    fn reml_native_async_error_to_structural_v1(error: *mut c_void) -> *mut c_void;
    fn reml_panic_generation() -> u64;
    fn reml_native_task_run_ready_v1(
        future: *mut c_void,
        poll: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32,
        output: *mut *mut c_void,
    ) -> i32;
}

enum ActorFuture {
    Request(ActorRequest),
    Invalid { tag: i32, message: &'static str },
}

fn actor_request(
    actor: *mut c_void,
    make_message: *mut c_void,
    decode_reply: Option<*mut c_void>,
    timeout: *mut c_void,
) -> *mut c_void {
    fn build(
        actor: *mut c_void,
        make_message: *mut c_void,
        decode_reply: Option<*mut c_void>,
        timeout: *mut c_void,
    ) -> ActorFuture {
        if decode_reply.is_some_and(|decode| !is_actor_callback(decode)) {
            return ActorFuture::Invalid {
                tag: 9,
                message: "invalid actor reply decoder",
            };
        }
        let Some(actor) = actor_ref_handle_from_value(actor) else {
            return ActorFuture::Invalid {
                tag: 10,
                message: "invalid actor reference",
            };
        };
        let Some(timeout) = actor_duration_from_value(timeout) else {
            return ActorFuture::Invalid {
                tag: 4,
                message: "invalid actor timeout",
            };
        };
        if !is_actor_callback(make_message) {
            return ActorFuture::Invalid {
                tag: 4,
                message: "invalid actor message builder",
            };
        }
        ActorFuture::Request(ActorRequest {
            mailbox: Arc::clone(&actor.mailbox),
            make_message: RuntimeActorOwnedValue::from_borrowed(make_message),
            decode_reply: decode_reply.map(RuntimeActorOwnedValue::from_borrowed),
            timeout,
        })
    }
    match build(actor, make_message, decode_reply, timeout) {
        ActorFuture::Request(request) => p50_actor_request_future(request),
        ActorFuture::Invalid { tag, message } => unsafe {
            let error = reml_native_async_error_to_structural_v1(p50_receive_error(tag, message));
            let future = crate::concurrency_task_abi::p50_future_ready_owner(error);
            dec_ref(error);
            future
        },
    }
}

fn is_actor_callback(value: *mut c_void) -> bool {
    !value.is_null() && unsafe { reml_get_type_tag(value) == REML_TAG_CLOSURE }
}

extern "C" fn release_reply_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<RuntimeActorReplyHandle>()) });
    }
}

fn reply_owner(slot: Arc<ActorReplySlot>) -> *mut c_void {
    let handle = Box::into_raw(Box::new(RuntimeActorReplyHandle {
        magic: ACTOR_REPLY_HANDLE_MAGIC,
        slot,
    }));
    unsafe { reml_foreign_owner_new(handle.cast(), release_reply_handle as *mut c_void) }
}

#[export_name = "reml_std_concurrency_actor_reply"]
pub extern "C" fn reml_std_concurrency_actor_reply(
    target: *mut c_void,
    value: *mut c_void,
) -> bool {
    let value = RuntimeActorOwnedValue::from_owned(value);
    let Some(payload) = p50_foreign_payload(target) else {
        return false;
    };
    let handle = payload.cast::<RuntimeActorReplyHandle>();
    if unsafe { (*handle).magic } != ACTOR_REPLY_HANDLE_MAGIC {
        return false;
    }
    unsafe { &*handle }.slot.finish(Ok(value))
}

#[export_name = "reml_std_concurrency_actor_stop"]
pub extern "C" fn reml_std_concurrency_actor_stop(context: *mut c_void) -> *mut c_void {
    let Some(payload) = p50_foreign_payload(context) else {
        return ActorRequestError::ActorStopped.value();
    };
    let handle = payload.cast::<RuntimeActorContextHandle>();
    if unsafe { (*handle).magic } != ACTOR_CONTEXT_HANDLE_MAGIC {
        return ActorRequestError::ActorStopped.value();
    }
    let handle = unsafe { &*handle };
    if !handle.active.load(Ordering::Acquire) {
        return ActorRequestError::ActorStopped.value();
    }
    handle.actor.stop();
    unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
}

fn initialize_actor_handler(
    init: *mut c_void,
    on_message: *mut c_void,
) -> Result<Arc<RuntimeActorHandlerState>, *mut c_void> {
    if init.is_null()
        || on_message.is_null()
        || unsafe { reml_get_type_tag(init) } != REML_TAG_CLOSURE
        || unsafe { reml_get_type_tag(on_message) } != REML_TAG_CLOSURE
    {
        return Err(unsafe { p50_receive_error(9, "invalid actor callback") });
    }
    let state = unsafe { crate::callback::call(init, &mut []) };
    if state.is_null() {
        return Err(unsafe { p50_receive_error(9, "actor initializer returned null") });
    }
    unsafe { inc_ref(on_message) };
    Ok(Arc::new(RuntimeActorHandlerState {
        callback: on_message as usize,
        state: RuntimeActorOwnedValue::from_owned(state),
    }))
}

fn run_actor_mailbox(
    handler: Arc<RuntimeActorHandlerState>,
    actor: Arc<ActorStatus>,
    incoming: Receiver<ActorMessage>,
) {
    // ハンドラ本体が待機しても、後続のメッセージを処理できる。
    for message in incoming {
        let context = RuntimeActorOwnedValue::from_owned(actor_context_owner(Arc::clone(&actor)));
        let mut arguments = [
            message.value.as_ptr(),
            handler.state.as_ptr(),
            context.as_ptr(),
        ];
        let future = run_actor_callback(|| {
            let future = unsafe {
                reml_native_task_call_with_args_v1(
                    handler.callback as *mut c_void,
                    arguments.len() as i64,
                    arguments.as_mut_ptr(),
                )
            };
            (!future.is_null()).then_some(future)
        });
        let Some(future) = future else {
            finish_actor_context(&context);
            actor.stop();
            continue;
        };
        let worker = Arc::clone(&actor);
        let handler_owner = Arc::clone(&handler);
        if std::thread::Builder::new()
            .name("reml-actor-handler".into())
            .spawn(move || {
                run_actor_handler(worker, future, context);
                drop(message);
                drop(handler_owner);
            })
            .is_err()
        {
            actor.stop();
        }
    }
}

fn run_actor_handler(
    actor: Arc<ActorStatus>,
    future: RuntimeActorOwnedValue,
    context: RuntimeActorOwnedValue,
) {
    if run_actor_callback(|| p50_future_take_ready(future.as_ptr())).is_none() {
        actor.stop();
    }
    finish_actor_context(&context);
}

fn finish_actor_context(context: &RuntimeActorOwnedValue) {
    if let Some(handle) = p50_foreign_payload(context.as_ptr()) {
        unsafe { &*handle.cast::<RuntimeActorContextHandle>() }
            .active
            .store(false, Ordering::Release);
    }
}

fn run_actor_callback<F: FnOnce() -> Option<*mut c_void>>(
    call: F,
) -> Option<RuntimeActorOwnedValue> {
    unsafe extern "C" fn poll<F: FnOnce() -> Option<*mut c_void>>(
        call: *mut c_void,
        output: *mut *mut c_void,
    ) -> i32 {
        let call = unsafe { &mut *call.cast::<Option<F>>() };
        let Some(value) = call.take().and_then(|call| call()) else {
            return 0;
        };
        unsafe { output.write(value) };
        1
    }
    let mut call = Some(call);
    let mut output = std::ptr::null_mut();
    let status = unsafe {
        reml_native_task_run_ready_v1((&mut call as *mut Option<F>).cast(), poll::<F>, &mut output)
    };
    let output = RuntimeActorOwnedValue::from_owned(output);
    (status == 1).then_some(output)
}

#[cfg(all(test, not(feature = "metrics")))]
mod lifecycle_tests {
    use super::*;
    use crate::runtime_abi_tests::{decode_err_payload, decode_ok_payload};
    use crate::{reml_box_i64, reml_is_ctor_tag, reml_record_from, reml_unbox_i64, RESULT_TAG_ERR};
    unsafe extern "C" {
        fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
        fn Actor_u002Ein_memory_system() -> *mut c_void;
        fn Actor_u002Espawn_actor(
            system: *mut c_void,
            init: *mut c_void,
            on_message: *mut c_void,
        ) -> *mut c_void;
    }
    #[test]
    fn actor_spawn_bridge_rejects_noop_callback_lane() {
        let system = unsafe { Actor_u002Ein_memory_system() };
        assert!(
            !system.is_null(),
            "in_memory_system should return an opaque runtime handle"
        );

        let spawned =
            unsafe { Actor_u002Espawn_actor(system, std::ptr::null_mut(), std::ptr::null_mut()) };
        let _ = decode_err_payload(spawned);
        assert!(super::reml_std_concurrency_actor_system_release(system));
        assert!(!super::ACTOR_SYSTEM_HANDLES
            .lock()
            .unwrap()
            .contains(&(system as usize)));
    }
    #[test]
    fn actor_ask_bridge_requires_connected_spawn_callback_lane() {
        let system = unsafe { Actor_u002Ein_memory_system() };
        assert!(
            !system.is_null(),
            "in_memory_system should return an opaque runtime handle"
        );

        let spawned =
            unsafe { Actor_u002Espawn_actor(system, std::ptr::null_mut(), std::ptr::null_mut()) };
        let _ = decode_err_payload(spawned);
        super::reml_std_concurrency_actor_system_drop(system);
        assert!(!super::ACTOR_SYSTEM_HANDLES
            .lock()
            .unwrap()
            .contains(&(system as usize)));
    }
    #[test]
    fn actor_system_handle_rejects_double_release_and_stale_access() {
        let system = unsafe { Actor_u002Ein_memory_system() };
        assert_eq!(
            system as usize & !super::ACTOR_SYSTEM_HANDLE_TOKEN_MASK,
            super::ACTOR_SYSTEM_HANDLE_TOKEN_PREFIX,
            "ActorSystem token must stay in its reserved handle domain"
        );
        assert!(super::actor_system_handle_from_value(system).is_some());
        assert!(super::ACTOR_SYSTEM_HANDLES
            .lock()
            .unwrap()
            .contains(&(system as usize)));

        assert!(super::reml_std_concurrency_actor_system_release(system));
        assert!(!super::reml_std_concurrency_actor_system_release(system));
        assert!(super::actor_system_handle_from_value(system).is_none());
        assert!(!super::reml_std_concurrency_actor_system_release(
            std::ptr::null_mut()
        ));
        assert!(!super::reml_std_concurrency_actor_system_release(
            usize::MAX as *mut std::ffi::c_void
        ));
        assert!(!super::reml_std_concurrency_actor_system_release(
            std::ptr::dangling_mut::<std::ffi::c_void>()
        ));
        assert!(!super::ACTOR_SYSTEM_HANDLES
            .lock()
            .unwrap()
            .contains(&(system as usize)));
    }
    #[test]
    fn p50_actor_core_processes_typed_replies_and_decoders_once() {
        unsafe extern "C" {
            fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
        }
        unsafe extern "C" fn init(_: *mut c_void, _: i64, _: *mut *mut c_void) -> *mut c_void {
            unsafe { reml_box_i64(21) }
        }
        unsafe extern "C" fn request(
            _: *mut c_void,
            argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            assert_eq!(argc, 1);
            let destination = unsafe { *argv };
            unsafe { inc_ref(destination) };
            destination
        }
        unsafe extern "C" fn reply(
            _: *mut c_void,
            argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            assert_eq!(argc, 3);
            let destination = unsafe { *argv };
            let answer = unsafe { *argv.add(1) };
            unsafe { inc_ref(answer) };
            assert!(reml_std_concurrency_actor_reply(destination, answer));
            let duplicate = unsafe { reml_box_i64(0) };
            assert!(!reml_std_concurrency_actor_reply(destination, duplicate));
            crate::concurrency_task_abi::p50_future_ready_owner(std::ptr::null_mut())
        }
        unsafe extern "C" fn decode_double(
            _: *mut c_void,
            argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            assert_eq!(argc, 1);
            let value = unsafe { reml_unbox_i64(*argv) };
            unsafe { reml_result_ok_payload(reml_box_i64(value * 2)) }
        }

        unsafe {
            let system = reml_std_concurrency_actor_in_memory_system();
            let init = reml_closure_new(std::ptr::null_mut(), init as *mut c_void);
            let handler = reml_closure_new(std::ptr::null_mut(), reply as *mut c_void);
            let spawned = reml_std_concurrency_actor_spawn_actor(system, init, handler);
            let actor = decode_ok_payload(spawned);
            let mut duration_fields = [reml_box_i64(1), reml_box_i64(0)];
            let duration = reml_record_from(2, duration_fields.as_mut_ptr());
            for field in duration_fields {
                dec_ref(field);
            }
            let builder = reml_closure_new(std::ptr::null_mut(), request as *mut c_void);
            let decoder = reml_closure_new(std::ptr::null_mut(), decode_double as *mut c_void);
            let first = reml_std_concurrency_actor_ask(actor, builder, duration);
            let second = reml_std_concurrency_actor_ask_with(actor, builder, decoder, duration);
            dec_ref(builder);
            dec_ref(decoder);
            for (future, expected) in [(first, 21), (second, 42)] {
                let result = p50_future_take_ready(future).expect("Actor ask future");
                assert_eq!(reml_unbox_i64(decode_ok_payload(result)), expected);
                assert!(p50_future_take_ready(future).is_none());
                dec_ref(result);
                dec_ref(future);
            }
            dec_ref(duration);
            dec_ref(spawned);
            dec_ref(init);
            dec_ref(handler);
            assert!(reml_std_concurrency_actor_system_release(system));
        }
    }
    #[test]
    fn p50_actor_spawn_and_tell_retain_the_callback_and_state_owner() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static INIT_CALLS: AtomicUsize = AtomicUsize::new(0);
        static HANDLER_CALLS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" {
            fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
        }
        unsafe extern "C" fn init_once(
            _env: *mut c_void,
            argc: i64,
            _argv: *mut *mut c_void,
        ) -> *mut c_void {
            assert_eq!(argc, 0);
            INIT_CALLS.fetch_add(1, Ordering::SeqCst);
            unsafe { reml_box_i64(41) }
        }
        unsafe extern "C" fn handle_once(
            _env: *mut c_void,
            argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            assert_eq!(argc, 3);
            assert_eq!(unsafe { reml_unbox_i64(*argv) }, 7);
            assert_eq!(unsafe { reml_unbox_i64(*argv.add(1)) }, 41);
            assert!(!unsafe { *argv.add(2) }.is_null());
            assert_eq!(
                unsafe { super::reml_get_type_tag(*argv.add(2)) },
                crate::REML_TAG_FOREIGN_OWNER
            );
            HANDLER_CALLS.fetch_add(1, Ordering::SeqCst);
            crate::concurrency_task_abi::p50_future_ready_owner(std::ptr::null_mut())
        }

        INIT_CALLS.store(0, Ordering::SeqCst);
        HANDLER_CALLS.store(0, Ordering::SeqCst);
        unsafe {
            let system = super::reml_std_concurrency_actor_in_memory_system();
            let init = reml_closure_new(std::ptr::null_mut(), init_once as *mut c_void);
            let handler = reml_closure_new(std::ptr::null_mut(), handle_once as *mut c_void);
            let spawned = super::reml_std_concurrency_actor_spawn_actor(system, init, handler);
            let actor = decode_ok_payload(spawned);
            super::inc_ref(actor);
            dec_ref(spawned);
            dec_ref(init);
            dec_ref(handler);
            assert_eq!(INIT_CALLS.load(Ordering::SeqCst), 1);

            let told = super::reml_std_concurrency_actor_tell(actor, reml_box_i64(7));
            assert!(reml_is_ctor_Ok(told));
            dec_ref(told);
            wait_until(|| HANDLER_CALLS.load(Ordering::SeqCst) == 1);

            let invalid = super::reml_std_concurrency_actor_spawn_actor(
                system,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            assert!(reml_is_ctor_tag(invalid, RESULT_TAG_ERR));
            dec_ref(invalid);
            assert!(super::reml_std_concurrency_actor_system_release(system));
            dec_ref(actor);
        }
    }
}

#[cfg(test)]
fn wait_until(predicate: impl Fn() -> bool) {
    let began = Instant::now();
    while !predicate() {
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "actor handler timed out"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[cfg(test)]
mod actor_boundary_tests {
    use super::*;
    use crate::{
        config_string_from_value, net_field_ptr, reml_box_i64, reml_object_register_finalizer,
        reml_unbox_i64, RESULT_TAG_ERR,
    };
    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn count_release(context: *mut c_void) -> i32 {
        RELEASED.fetch_add(context as usize, Ordering::SeqCst);
        0
    }
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    fn track(value: *mut c_void, weight: usize) -> *mut c_void {
        assert!(unsafe {
            reml_object_register_finalizer(value, weight as *mut c_void, count_release)
        });
        value
    }
    unsafe extern "C" fn initialize(
        _env: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 0);
        track(unsafe { reml_box_i64(41) }, 1)
    }
    unsafe extern "C" fn null_outcome(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 3);
        assert_eq!(unsafe { reml_unbox_i64(*argv) }, 7);
        assert_eq!(unsafe { reml_unbox_i64(*argv.add(1)) }, 41);
        track(unsafe { *argv.add(2) }, 4);
        CALLS.fetch_add(1, Ordering::SeqCst);
        std::ptr::null_mut()
    }
    fn assert_future_error(future: *mut c_void, kind: i32, text: &str) {
        let result = p50_future_take_ready(future).expect("Actor ask future");
        unsafe { dec_ref(future) };
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let payload = unsafe { reml_adt_payload(result) };
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(payload, 1), kind) });
        assert_eq!(
            unsafe { config_string_from_value(net_field_ptr(payload, 2)) }
                .unwrap()
                .as_deref(),
            Some(text)
        );
        unsafe { dec_ref(result) };
    }
    #[test]
    fn actor_null_outcome_releases_context_and_message_and_retains_state_and_callback() {
        RELEASED.store(0, Ordering::SeqCst);
        CALLS.store(0, Ordering::SeqCst);
        let system = reml_std_concurrency_actor_in_memory_system();
        let init = unsafe { reml_closure_new(std::ptr::null_mut(), initialize as *mut c_void) };
        let handler = track(
            unsafe { reml_closure_new(std::ptr::null_mut(), null_outcome as *mut c_void) },
            2,
        );
        let spawned = reml_std_concurrency_actor_spawn_actor(system, init, handler);
        assert!(unsafe { reml_is_ctor_tag(spawned, RESULT_TAG_OK) });
        let actor = unsafe { reml_adt_payload(spawned) };
        unsafe {
            inc_ref(actor);
            dec_ref(spawned);
            dec_ref(init);
            dec_ref(handler);
        }
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        let outcome = reml_std_concurrency_actor_tell(actor, track(unsafe { reml_box_i64(7) }, 8));
        assert!(unsafe { reml_is_ctor_tag(outcome, RESULT_TAG_OK) });
        unsafe { dec_ref(outcome) };
        wait_until(|| RELEASED.load(Ordering::SeqCst) == 12);
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        let after_stop = reml_std_concurrency_actor_tell(actor, unsafe { reml_box_i64(7) });
        assert!(unsafe { reml_is_ctor_tag(after_stop, RESULT_TAG_ERR) });
        unsafe { dec_ref(after_stop) };
        unsafe { dec_ref(actor) };
        wait_until(|| RELEASED.load(Ordering::SeqCst) == 15);
        assert!(reml_std_concurrency_actor_system_release(system));
        assert_eq!(RELEASED.load(Ordering::SeqCst), 15);
    }
    #[test]
    fn actor_invalid_requests_release_borrowed_builders_only_when_the_caller_releases_them() {
        let candidate = unsafe { reml_box_i64(5) };
        assert_future_error(
            reml_std_concurrency_actor_ask_with(
                std::ptr::null_mut(),
                candidate,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ),
            9,
            "invalid actor reply decoder",
        );
        assert_future_error(
            reml_std_concurrency_actor_ask(std::ptr::null_mut(), candidate, std::ptr::null_mut()),
            10,
            "invalid actor reference",
        );
        assert_eq!(unsafe { reml_unbox_i64(candidate) }, 5);
        unsafe { dec_ref(candidate) };
        let legacy = reml_runtime_actor_ask(std::ptr::null_mut(), 5, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(legacy, RESULT_TAG_ERR) });
        assert_eq!(
            unsafe { config_string_from_value(reml_adt_payload(legacy)) }
                .unwrap()
                .as_deref(),
            Some("actor ref handle unavailable")
        );
        unsafe { dec_ref(legacy) };
    }
}
