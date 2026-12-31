//! Typed channel endpoint and queue ownership, native entry points, and borrowed views.
use super::{
    dec_ref, inc_ref, p50_cancellation_requested, reml_adt_new, reml_foreign_owner_new,
    reml_foreign_owner_payload, reml_get_type_tag, reml_result_ok_payload, reml_tuple_from,
    REML_TAG_FOREIGN_OWNER,
};
use crate::async_error_abi::{p50_receive_error, p50_send_error};
use crate::runtime::async_scheduler::worker_for_sync_wait;
use std::{
    collections::VecDeque,
    ffi::c_void,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::Duration,
};

const P50_CHANNEL_ENDPOINT_MAGIC: u64 = 0x5245_4d4c_4348_4e4c;
const TRY_RECEIVE_ITEM: i32 = 0;
const TRY_RECEIVE_PENDING: i32 = 1;
const TRY_RECEIVE_CLOSED: i32 = 2;

extern "C" {
    fn reml_option_some(value: *mut c_void) -> *mut c_void;
}

struct RuntimeP50ChannelInner {
    queue: VecDeque<usize>,
    closed: bool,
    receiver_alive: bool,
}

pub(super) struct RuntimeP50ChannelState {
    capacity: usize,
    senders: AtomicUsize,
    inner: Mutex<RuntimeP50ChannelInner>,
    changed: Condvar,
}

impl RuntimeP50ChannelState {
    fn close(&self) {
        self.inner
            .lock()
            .expect("P50 channel mutex poisoned")
            .closed = true;
        self.changed.notify_all();
    }
}

impl Drop for RuntimeP50ChannelState {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().expect("P50 channel mutex poisoned");
        for value in inner.queue.drain(..) {
            unsafe { dec_ref(value as *mut c_void) };
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum RuntimeP50ChannelEndpointKind {
    Sender,
    Receiver,
}

struct RuntimeP50ChannelEndpoint {
    magic: u64,
    kind: RuntimeP50ChannelEndpointKind,
    state: Arc<RuntimeP50ChannelState>,
}

impl Drop for RuntimeP50ChannelEndpoint {
    fn drop(&mut self) {
        match self.kind {
            RuntimeP50ChannelEndpointKind::Sender => {
                if self.state.senders.fetch_sub(1, Ordering::AcqRel) == 1 {
                    self.state.close();
                }
            }
            RuntimeP50ChannelEndpointKind::Receiver => {
                let mut inner = self.state.inner.lock().expect("P50 channel mutex poisoned");
                inner.receiver_alive = false;
                inner.closed = true;
                let unread = std::mem::take(&mut inner.queue);
                self.state.changed.notify_all();
                drop(inner);
                for value in unread {
                    unsafe { dec_ref(value as *mut c_void) };
                }
            }
        }
    }
}

extern "C" fn release_p50_channel_endpoint(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50ChannelEndpoint) });
    }
}

fn p50_channel_endpoint_from_value(
    value: *mut c_void,
    expected: RuntimeP50ChannelEndpointKind,
) -> Option<&'static RuntimeP50ChannelEndpoint> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *mut RuntimeP50ChannelEndpoint;
    if payload.is_null()
        || unsafe { (*payload).magic } != P50_CHANNEL_ENDPOINT_MAGIC
        || unsafe { (*payload).kind } != expected
    {
        return None;
    }
    Some(unsafe { &*payload })
}

#[export_name = "reml_std_concurrency_channel_bounded"]
pub extern "C" fn reml_std_concurrency_channel_bounded(capacity: i64) -> *mut c_void {
    if capacity <= 0 {
        return std::ptr::null_mut();
    }
    let state = Arc::new(RuntimeP50ChannelState {
        capacity: capacity as usize,
        senders: AtomicUsize::new(1),
        inner: Mutex::new(RuntimeP50ChannelInner {
            queue: VecDeque::new(),
            closed: false,
            receiver_alive: true,
        }),
        changed: Condvar::new(),
    });
    box_channel_endpoints(channel_endpoint_payloads(state))
}

#[export_name = "reml_std_concurrency_channel_capacity"]
pub extern "C" fn reml_std_concurrency_channel_capacity(sender: *mut c_void) -> i64 {
    p50_channel_endpoint_from_value(sender, RuntimeP50ChannelEndpointKind::Sender)
        .and_then(|endpoint| i64::try_from(endpoint.state.capacity).ok())
        .unwrap_or(-1)
}

#[export_name = "reml_std_concurrency_channel_close"]
pub extern "C" fn reml_std_concurrency_channel_close(sender: *mut c_void) {
    if let Some(endpoint) =
        p50_channel_endpoint_from_value(sender, RuntimeP50ChannelEndpointKind::Sender)
    {
        endpoint.state.close();
    }
}

#[export_name = "reml_std_concurrency_channel_is_closed"]
pub extern "C" fn reml_std_concurrency_channel_is_closed(receiver: *mut c_void) -> bool {
    p50_channel_endpoint_from_value(receiver, RuntimeP50ChannelEndpointKind::Receiver)
        .map(|endpoint| {
            endpoint
                .state
                .inner
                .lock()
                .expect("P50 channel mutex poisoned")
                .closed
        })
        .unwrap_or(true)
}

#[export_name = "reml_std_concurrency_channel_send"]
pub extern "C" fn reml_std_concurrency_channel_send(
    sender: *mut c_void,
    value: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    if p50_cancellation_requested(cancellation) {
        return unsafe { p50_send_error(1, "channel send cancelled", value) };
    }
    let Some(endpoint) =
        p50_channel_endpoint_from_value(sender, RuntimeP50ChannelEndpointKind::Sender)
    else {
        return unsafe { p50_send_error(9, "invalid channel sender", value) };
    };
    let mut inner = endpoint
        .state
        .inner
        .lock()
        .expect("P50 channel mutex poisoned");
    send_borrowed_value(&mut inner, &endpoint.state, value)
}

#[export_name = "reml_std_concurrency_channel_receive"]
pub extern "C" fn reml_std_concurrency_channel_receive(
    receiver: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    if channel_receive_cancelled(cancellation) {
        return unsafe { p50_receive_error(1, "channel receive cancelled") };
    }
    let Some(endpoint) =
        p50_channel_endpoint_from_value(receiver, RuntimeP50ChannelEndpointKind::Receiver)
    else {
        return unsafe { p50_receive_error(9, "invalid channel receiver") };
    };
    let state = &endpoint.state;
    let mut inner = state.inner.lock().expect("P50 channel mutex poisoned");
    if let Some(result) = receive_queued_value(&mut inner, cancellation) {
        return result;
    }
    let Ok(_worker) = worker_for_sync_wait() else {
        return unsafe {
            p50_receive_error(12, "チャネル受信の待機用ワーカーを確保できません")
        };
    };
    loop {
        // 値の追加と閉鎖で起床する。通知元を持たない取消しも定期的に確認する。
        (inner, _) = state
            .changed
            .wait_timeout(inner, Duration::from_millis(5))
            .expect("P50 channel mutex poisoned");
        if let Some(result) = receive_queued_value(&mut inner, cancellation) {
            return result;
        }
    }
}

#[export_name = "reml_std_concurrency_channel_try_receive"]
pub extern "C" fn reml_std_concurrency_channel_try_receive(receiver: *mut c_void) -> *mut c_void {
    let Some(endpoint) =
        p50_channel_endpoint_from_value(receiver, RuntimeP50ChannelEndpointKind::Receiver)
    else {
        return unsafe { p50_receive_error(9, "invalid channel receiver") };
    };
    let mut inner = endpoint
        .state
        .inner
        .lock()
        .expect("P50 channel mutex poisoned");
    let (tag, payload) = match inner.queue.pop_front() {
        Some(value) => (TRY_RECEIVE_ITEM, value as *mut c_void),
        None if inner.closed => (TRY_RECEIVE_CLOSED, std::ptr::null_mut()),
        None => (TRY_RECEIVE_PENDING, std::ptr::null_mut()),
    };
    unsafe {
        let outcome = reml_adt_new(tag, payload);
        dec_ref(payload);
        reml_result_ok_payload(outcome)
    }
}

#[export_name = "reml_std_concurrency_channel_try_send"]
pub extern "C" fn reml_std_concurrency_channel_try_send(
    sender: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    reml_std_concurrency_channel_send(sender, value, std::ptr::null_mut())
}

/// Borrows an endpoint without retaining its `Arc` or taking another queue lock.
pub(super) struct ChannelEndpointView<'a> {
    endpoint: &'a RuntimeP50ChannelEndpoint,
}

pub(super) fn sender_view(value: *mut c_void) -> Option<ChannelEndpointView<'static>> {
    p50_channel_endpoint_from_value(value, RuntimeP50ChannelEndpointKind::Sender)
        .map(|endpoint| ChannelEndpointView { endpoint })
}

pub(super) fn receiver_view(value: *mut c_void) -> Option<ChannelEndpointView<'static>> {
    p50_channel_endpoint_from_value(value, RuntimeP50ChannelEndpointKind::Receiver)
        .map(|endpoint| ChannelEndpointView { endpoint })
}

impl ChannelEndpointView<'_> {
    pub(super) fn queue_guard(&self) -> ChannelQueueGuard<'_> {
        ChannelQueueGuard {
            inner: self
                .endpoint
                .state
                .inner
                .lock()
                .expect("P50 channel mutex poisoned"),
            capacity: self.endpoint.state.capacity,
            changed: &self.endpoint.state.changed,
        }
    }
}

/// Queue access boundary. The caller retains the guard until the native result is built.
pub(super) struct ChannelQueueGuard<'a> {
    inner: std::sync::MutexGuard<'a, RuntimeP50ChannelInner>,
    capacity: usize,
    changed: &'a Condvar,
}

impl ChannelQueueGuard<'_> {
    pub(super) fn pop_owned(&mut self) -> Option<usize> {
        self.inner.queue.pop_front()
    }
    pub(super) fn is_closed(&self) -> bool {
        self.inner.closed
    }
    pub(super) fn closed_for_send(&self) -> bool {
        self.inner.closed || !self.inner.receiver_alive
    }
    pub(super) fn len(&self) -> usize {
        self.inner.queue.len()
    }
    pub(super) fn capacity(&self) -> usize {
        self.capacity
    }
    pub(super) fn push_owned(&mut self, value: *mut c_void) {
        self.inner.queue.push_back(value as usize);
        self.changed.notify_all();
    }

    pub(super) fn discard_owned(&mut self, value: usize) {
        unsafe { dec_ref(value as *mut c_void) };
    }
}

fn channel_endpoint_payloads(state: Arc<RuntimeP50ChannelState>) -> (*mut c_void, *mut c_void) {
    let sender_payload = Box::into_raw(Box::new(RuntimeP50ChannelEndpoint {
        magic: P50_CHANNEL_ENDPOINT_MAGIC,
        kind: RuntimeP50ChannelEndpointKind::Sender,
        state: state.clone(),
    })) as *mut c_void;
    let receiver_payload = Box::into_raw(Box::new(RuntimeP50ChannelEndpoint {
        magic: P50_CHANNEL_ENDPOINT_MAGIC,
        kind: RuntimeP50ChannelEndpointKind::Receiver,
        state,
    })) as *mut c_void;
    (sender_payload, receiver_payload)
}

fn box_channel_endpoints(
    (sender_payload, receiver_payload): (*mut c_void, *mut c_void),
) -> *mut c_void {
    let sender = unsafe {
        reml_foreign_owner_new(sender_payload, release_p50_channel_endpoint as *mut c_void)
    };
    let receiver = unsafe {
        reml_foreign_owner_new(
            receiver_payload,
            release_p50_channel_endpoint as *mut c_void,
        )
    };
    let mut fields = [sender, receiver];
    let endpoints = unsafe { reml_tuple_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(sender);
        dec_ref(receiver);
    }
    endpoints
}

fn send_borrowed_value(
    inner: &mut RuntimeP50ChannelInner,
    state: &RuntimeP50ChannelState,
    value: *mut c_void,
) -> *mut c_void {
    let error = if inner.closed || !inner.receiver_alive {
        Some((8, "channel is closed"))
    } else if inner.queue.len() >= state.capacity {
        Some((6, "channel is full"))
    } else {
        None
    };
    if let Some((kind, message)) = error {
        return unsafe { p50_send_error(kind, message, value) };
    }
    unsafe { inc_ref(value) };
    inner.queue.push_back(value as usize);
    state.changed.notify_all();
    unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
}

fn channel_receive_cancelled(cancellation: *mut c_void) -> bool {
    crate::p50_wait_cancelled(cancellation)
}

fn receive_queued_value(
    inner: &mut RuntimeP50ChannelInner,
    cancellation: *mut c_void,
) -> Option<*mut c_void> {
    if channel_receive_cancelled(cancellation) {
        return Some(unsafe { p50_receive_error(1, "channel receive cancelled") });
    }
    if let Some(value) = inner.queue.pop_front() {
        return Some(unsafe { reml_result_ok_payload(reml_option_some(value as *mut c_void)) });
    }
    inner
        .closed
        .then(|| unsafe { reml_result_ok_payload(std::ptr::null_mut()) })
}

#[cfg(test)]
mod channel_boundary_tests {
    use super::*;
    use crate::{reml_adt_payload, reml_box_i64, reml_is_ctor_tag, reml_tuple_get, reml_unbox_i64};

    #[test]
    fn closed_channel_drains_fifo_before_reporting_normal_end() {
        let endpoints = reml_std_concurrency_channel_bounded(1);
        let sender = unsafe { reml_tuple_get(endpoints, 0) };
        let receiver = unsafe { reml_tuple_get(endpoints, 1) };
        let value = unsafe { reml_box_i64(7) };
        let sent = reml_std_concurrency_channel_try_send(sender, value);
        assert!(unsafe { reml_is_ctor_tag(sent, 0) });
        unsafe {
            dec_ref(value);
            dec_ref(sent);
        }
        reml_std_concurrency_channel_close(sender);
        let received = reml_std_concurrency_channel_receive(receiver, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(received, 0) });
        assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(received)) }, 7);
        unsafe { dec_ref(received) };
        let closed = reml_std_concurrency_channel_receive(receiver, std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(closed, 0) });
        assert!(unsafe { reml_adt_payload(closed) }.is_null());
        unsafe { dec_ref(closed) };
        let empty = reml_std_concurrency_channel_try_receive(receiver);
        assert!(unsafe { reml_is_ctor_tag(empty, 0) });
        assert!(unsafe { reml_is_ctor_tag(reml_adt_payload(empty), TRY_RECEIVE_CLOSED) });
        unsafe {
            dec_ref(empty);
            dec_ref(endpoints);
        }
    }

    #[test]
    fn sleeping_receive_wakes_when_a_value_arrives() {
        let endpoints = reml_std_concurrency_channel_bounded(1);
        let sender = unsafe { reml_tuple_get(endpoints, 0) };
        let receiver = unsafe { reml_tuple_get(endpoints, 1) } as usize;
        let received = std::thread::scope(|scope| {
            let (entered, ready) = std::sync::mpsc::sync_channel(0);
            let waiting = scope.spawn(move || {
                entered.send(()).unwrap();
                reml_std_concurrency_channel_receive(receiver as *mut c_void, std::ptr::null_mut())
                    as usize
            });
            ready.recv().unwrap();
            let value = unsafe { reml_box_i64(42) };
            let sent = reml_std_concurrency_channel_try_send(sender, value);
            unsafe {
                assert!(reml_is_ctor_tag(sent, 0));
                dec_ref(sent);
                dec_ref(value);
            }
            waiting.join().unwrap() as *mut c_void
        });
        unsafe {
            assert!(reml_is_ctor_tag(received, 0));
            assert_eq!(reml_unbox_i64(reml_adt_payload(received)), 42);
            dec_ref(received);
            dec_ref(endpoints);
        }
    }

    #[test]
    fn cancellation_releases_a_waiter_without_consuming_the_next_value() {
        use std::sync::atomic::AtomicBool;

        let endpoints = reml_std_concurrency_channel_bounded(1);
        let sender = unsafe { reml_tuple_get(endpoints, 0) };
        let receiver = unsafe { reml_tuple_get(endpoints, 1) } as usize;
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancellation = crate::p50_cancellation_owner(cancelled.clone()) as usize;
        let result = std::thread::scope(|scope| {
            let (entered, ready) = std::sync::mpsc::sync_channel(0);
            let waiting = scope.spawn(move || {
                entered.send(()).unwrap();
                reml_std_concurrency_channel_receive(
                    receiver as *mut c_void,
                    cancellation as *mut c_void,
                ) as usize
            });
            ready.recv().unwrap();
            cancelled.store(true, Ordering::Release);
            let value = unsafe { reml_box_i64(42) };
            let sent = reml_std_concurrency_channel_try_send(sender, value);
            unsafe {
                assert!(reml_is_ctor_tag(sent, 0));
                dec_ref(sent);
                dec_ref(value);
            }
            waiting.join().unwrap() as *mut c_void
        });
        let remaining = reml_std_concurrency_channel_try_receive(receiver as *mut c_void);
        unsafe {
            assert!(reml_is_ctor_tag(result, 1));
            let error =
                crate::native_value_access::p50_errors_record_fields(reml_adt_payload(result), 5)
                    .unwrap();
            assert!(reml_is_ctor_tag(error[0], 1));
            assert!(reml_is_ctor_tag(remaining, 0));
            let item = reml_adt_payload(remaining);
            assert!(reml_is_ctor_tag(item, TRY_RECEIVE_ITEM));
            assert_eq!(reml_unbox_i64(reml_adt_payload(item)), 42);
            dec_ref(result);
            dec_ref(remaining);
            dec_ref(cancellation as *mut c_void);
            dec_ref(endpoints);
        }
    }
}
