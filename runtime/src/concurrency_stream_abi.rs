//! Stream sources, bounded buffers, native owners, opaque batches, and public entry points.
use super::concurrency_channel_abi::{receiver_view, sender_view, ChannelQueueGuard};
use super::concurrency_resource_abi::memory_limit_from_value;
use super::{
    dec_ref, inc_ref, p50_cancellation_requested, p50_receive_error, p50_record_field,
    reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag, reml_is_ctor_tag,
    reml_result_ok_payload, reml_unbox_bool, runtime_build_ptr_list_payload,
    runtime_collect_ptr_list, runtime_config_unit_payload, runtime_list_push_back_owned_local,
    List_u002Eempty, REML_TAG_ARRAY, REML_TAG_FOREIGN_OWNER, REML_TAG_LIST,
};
use std::{collections::VecDeque, ffi::c_void, sync::Mutex};

const P50_STREAM_MAGIC: u64 = 0x5245_4d4c_5354_524d;
const P50_STREAM_BATCH_MAGIC: u64 = 0x5354524D42415443; // "STRMBATC"

enum RuntimeP50StreamSource {
    Finite(VecDeque<usize>),
    Receiver(usize),
    Map {
        upstream: usize,
        closure: usize,
    },
    Filter {
        upstream: usize,
        closure: usize,
    },
    Buffered {
        upstream: usize,
        capacity: usize,
        preserve_order: bool,
    },
    Closed,
}

#[derive(Clone, Copy)]
enum RuntimeP50Backpressure {
    DropNewest,
    DropOldest,
    Block,
}

struct RuntimeP50StreamInner {
    source: RuntimeP50StreamSource,
    buffered: VecDeque<usize>,
    cancelled: bool,
    dropped: usize,
    max_buffered: usize,
    policy: RuntimeP50Backpressure,
    memory_limit: Option<usize>,
}

struct RuntimeP50Stream {
    magic: u64,
    inner: Mutex<RuntimeP50StreamInner>,
}

#[allow(dead_code)] // Four other getters expose additional fields of the same opaque snapshot.
struct RuntimeP50StreamBatch {
    magic: u64,
    items: Vec<usize>,
    dropped: usize,
    pending: usize,
    completed: bool,
    max_buffered: usize,
}

impl Drop for RuntimeP50StreamBatch {
    fn drop(&mut self) {
        for value in self.items.drain(..) {
            unsafe { dec_ref(value as *mut c_void) };
        }
    }
}

fn release_p50_stream_source(source: &mut RuntimeP50StreamSource) {
    match source {
        RuntimeP50StreamSource::Finite(values) => {
            for value in values.drain(..) {
                unsafe { dec_ref(value as *mut c_void) };
            }
        }
        RuntimeP50StreamSource::Receiver(owner) => unsafe { dec_ref(*owner as *mut c_void) },
        RuntimeP50StreamSource::Map { upstream, closure }
        | RuntimeP50StreamSource::Filter { upstream, closure } => unsafe {
            dec_ref(*upstream as *mut c_void);
            dec_ref(*closure as *mut c_void);
        },
        RuntimeP50StreamSource::Buffered { upstream, .. } => unsafe {
            dec_ref(*upstream as *mut c_void)
        },
        RuntimeP50StreamSource::Closed => {}
    }
}

impl Drop for RuntimeP50Stream {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().expect("P50 stream mutex poisoned");
        release_p50_stream_source(&mut inner.source);
        for value in inner.buffered.drain(..) {
            unsafe { dec_ref(value as *mut c_void) };
        }
        if let Some(memory_limit) = inner.memory_limit.take() {
            unsafe { dec_ref(memory_limit as *mut c_void) };
        }
    }
}

enum P50StreamNext {
    Item(*mut c_void),
    Complete,
    Pending,
    Invalid,
    Cancelled,
}

extern "C" fn release_p50_stream(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Stream) });
    }
}

extern "C" fn release_p50_stream_batch(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50StreamBatch) });
    }
}

fn p50_stream_from_value(value: *mut c_void) -> Option<&'static RuntimeP50Stream> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *mut RuntimeP50Stream;
    if payload.is_null() || unsafe { (*payload).magic } != P50_STREAM_MAGIC {
        return None;
    }
    Some(unsafe { &*payload })
}

fn p50_stream_owner(source: RuntimeP50StreamSource) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Stream {
        magic: P50_STREAM_MAGIC,
        inner: Mutex::new(RuntimeP50StreamInner {
            source,
            buffered: VecDeque::new(),
            cancelled: false,
            dropped: 0,
            max_buffered: 0,
            policy: RuntimeP50Backpressure::Block,
            memory_limit: None,
        }),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_stream as *mut c_void) }
}

pub(crate) fn finite_stream_from_owned_values(
    values: impl IntoIterator<Item = *mut c_void>,
) -> *mut c_void {
    p50_stream_owner(RuntimeP50StreamSource::Finite(
        values.into_iter().map(|value| value as usize).collect(),
    ))
}

fn p50_stream_batch_owner(
    items: Vec<usize>,
    dropped: usize,
    pending: usize,
    completed: bool,
    max_buffered: usize,
) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50StreamBatch {
        magic: P50_STREAM_BATCH_MAGIC,
        items,
        dropped,
        pending,
        completed,
        max_buffered,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_stream_batch as *mut c_void) }
}

fn p50_stream_batch_from_value(value: *mut c_void) -> Option<&'static RuntimeP50StreamBatch> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *mut RuntimeP50StreamBatch;
    if payload.is_null() || unsafe { (*payload).magic } != P50_STREAM_BATCH_MAGIC {
        return None;
    }
    Some(unsafe { &*payload })
}

fn p50_stream_next(stream_value: *mut c_void) -> P50StreamNext {
    let Some(stream) = p50_stream_from_value(stream_value) else {
        return P50StreamNext::Invalid;
    };
    let mut inner = stream.inner.lock().expect("P50 stream mutex poisoned");
    if inner.cancelled {
        return P50StreamNext::Cancelled;
    }
    if matches!(inner.source, RuntimeP50StreamSource::Finite(_)) {
        if let Some(value) = inner.buffered.pop_front() {
            return P50StreamNext::Item(value as *mut c_void);
        }
    }
    match &mut inner.source {
        RuntimeP50StreamSource::Finite(values) => finite_next(values),
        RuntimeP50StreamSource::Receiver(receiver) => receiver_next(*receiver as *mut c_void),
        RuntimeP50StreamSource::Map { upstream, closure } => {
            let (upstream, closure) = (*upstream as *mut c_void, *closure as *mut c_void);
            drop(inner);
            mapped_next(upstream, closure)
        }
        RuntimeP50StreamSource::Filter { upstream, closure } => {
            let (upstream, closure) = (*upstream as *mut c_void, *closure as *mut c_void);
            drop(inner);
            filtered_next(upstream, closure)
        }
        RuntimeP50StreamSource::Buffered {
            upstream,
            capacity,
            preserve_order,
        } => {
            let (upstream, capacity, preserve_order) =
                (*upstream as *mut c_void, *capacity, *preserve_order);
            buffered_next(inner, upstream, capacity, preserve_order)
        }
        RuntimeP50StreamSource::Closed => P50StreamNext::Invalid,
    }
}

fn finite_next(values: &mut VecDeque<usize>) -> P50StreamNext {
    values
        .pop_front()
        .map(|value| P50StreamNext::Item(value as *mut c_void))
        .unwrap_or(P50StreamNext::Complete)
}

fn receiver_next(receiver: *mut c_void) -> P50StreamNext {
    let Some(endpoint) = receiver_view(receiver) else {
        return P50StreamNext::Invalid;
    };
    let mut channel = endpoint.queue_guard();
    if let Some(value) = channel.pop_owned() {
        P50StreamNext::Item(value as *mut c_void)
    } else if channel.is_closed() {
        P50StreamNext::Complete
    } else {
        P50StreamNext::Pending
    }
}

fn mapped_next(upstream: *mut c_void, closure: *mut c_void) -> P50StreamNext {
    match p50_stream_next(upstream) {
        P50StreamNext::Item(value) => {
            let mut args = [value];
            let mapped = unsafe { crate::callback::call(closure, &mut args) };
            unsafe { dec_ref(value) };
            if mapped.is_null() {
                P50StreamNext::Invalid
            } else {
                P50StreamNext::Item(mapped)
            }
        }
        state => state,
    }
}

fn filtered_next(upstream: *mut c_void, closure: *mut c_void) -> P50StreamNext {
    loop {
        match p50_stream_next(upstream) {
            P50StreamNext::Item(value) => {
                let mut args = [value];
                let keep = unsafe { crate::callback::call(closure, &mut args) };
                if keep.is_null() {
                    unsafe { dec_ref(value) };
                    return P50StreamNext::Invalid;
                }
                let accepted = unsafe { reml_unbox_bool(keep) };
                unsafe { dec_ref(keep) };
                if accepted {
                    return P50StreamNext::Item(value);
                }
                unsafe { dec_ref(value) };
            }
            state => return state,
        }
    }
}

fn buffered_next(
    mut inner: std::sync::MutexGuard<'_, RuntimeP50StreamInner>,
    upstream: *mut c_void,
    capacity: usize,
    preserve_order: bool,
) -> P50StreamNext {
    while inner.buffered.len() < capacity {
        match p50_stream_next(upstream) {
            P50StreamNext::Item(value) => inner.buffered.push_back(value as usize),
            P50StreamNext::Complete => break,
            P50StreamNext::Pending => break,
            state @ (P50StreamNext::Invalid | P50StreamNext::Cancelled) => return state,
        }
    }
    let value = if preserve_order {
        inner.buffered.pop_front()
    } else {
        inner.buffered.pop_back()
    };
    if let Some(value) = value {
        P50StreamNext::Item(value as *mut c_void)
    } else {
        drop(inner);
        p50_stream_next(upstream)
    }
}

fn p50_stream_batch_count(batch: *mut c_void, field: fn(&RuntimeP50StreamBatch) -> usize) -> i64 {
    p50_stream_batch_from_value(batch)
        .map(field)
        .and_then(|value| i64::try_from(value).ok())
        .unwrap_or(-1)
}

#[export_name = "std_u002Econcurrency_u002Estream_u002Efrom_iter"]
pub extern "C" fn reml_runtime_std_concurrency_stream_from_iter(
    _iterable: *mut c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[export_name = "std_u002Econcurrency_u002Estream_u002Ewith_plan"]
pub extern "C" fn reml_runtime_std_concurrency_stream_with_plan(
    _stream: *mut c_void,
    _plan: *mut c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[export_name = "std_u002Econcurrency_u002Estream_u002Ewith_resource_limits"]
pub extern "C" fn reml_runtime_std_concurrency_stream_with_resource_limits(
    _stream: *mut c_void,
    _limits: *mut c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[export_name = "reml_std_concurrency_stream_from_receiver"]
pub extern "C" fn reml_std_concurrency_stream_from_receiver(receiver: *mut c_void) -> *mut c_void {
    if receiver_view(receiver).is_none() {
        return std::ptr::null_mut();
    }
    unsafe { inc_ref(receiver) };
    p50_stream_owner(RuntimeP50StreamSource::Receiver(receiver as usize))
}

#[export_name = "reml_std_concurrency_stream_from_iter"]
pub extern "C" fn reml_std_concurrency_stream_from_iter(values: *mut c_void) -> *mut c_void {
    if !values.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(values) },
            REML_TAG_ARRAY | REML_TAG_LIST
        )
    {
        return std::ptr::null_mut();
    }
    let values = unsafe { runtime_collect_ptr_list(values) };
    for value in &values {
        unsafe { inc_ref(*value) };
    }
    finite_stream_from_owned_values(values)
}

#[export_name = "reml_std_concurrency_stream_request"]
pub extern "C" fn reml_std_concurrency_stream_request(
    stream: *mut c_void,
    demand: i64,
    capacity: i64,
) -> *mut c_void {
    if demand < 0 {
        return unsafe { p50_receive_error(6, "stream capacity and demand are invalid") };
    }
    let action = if demand == 0 {
        FiniteBatchAction::Snapshot
    } else {
        FiniteBatchAction::Request(usize::try_from(demand).unwrap_or(usize::MAX))
    };
    finite_stream_batch(stream, capacity, action)
}

#[export_name = "reml_std_concurrency_stream_prefetch"]
pub extern "C" fn reml_std_concurrency_stream_prefetch(
    stream: *mut c_void,
    capacity: i64,
) -> *mut c_void {
    finite_stream_batch(stream, capacity, FiniteBatchAction::Prefetch)
}

enum FiniteBatchAction {
    Snapshot,
    Request(usize),
    Prefetch,
}

fn finite_stream_batch(
    stream: *mut c_void,
    capacity: i64,
    action: FiniteBatchAction,
) -> *mut c_void {
    if capacity <= 0 {
        return unsafe { p50_receive_error(6, "stream capacity and demand are invalid") };
    }
    let Some(stream_handle) = p50_stream_from_value(stream) else {
        return unsafe { p50_receive_error(12, "stream handle is invalid") };
    };
    let capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
    let mut inner = stream_handle
        .inner
        .lock()
        .expect("P50 stream mutex poisoned");
    if inner.cancelled || matches!(inner.source, RuntimeP50StreamSource::Closed) {
        return unsafe { p50_receive_error(12, "stream is closed or cancelled") };
    }
    let memory_limit_bytes = match resolve_stream_memory(inner.memory_limit) {
        Ok(bytes) => bytes,
        Err(error) => return error.payload(),
    };
    let mut buffer = match FiniteBuffer::borrow(&mut inner) {
        Ok(buffer) => buffer,
        Err(error) => return error.payload(),
    };
    if !matches!(action, FiniteBatchAction::Snapshot) {
        if let Err(error) = buffer.fill(capacity, memory_limit_bytes) {
            return error.payload();
        }
    }
    let batch = match action {
        FiniteBatchAction::Request(demand) => buffer.take_batch(demand),
        FiniteBatchAction::Snapshot | FiniteBatchAction::Prefetch => buffer.batch(Vec::new()),
    };
    unsafe { reml_result_ok_payload(batch) }
}

#[export_name = "reml_std_concurrency_stream_close"]
pub extern "C" fn reml_std_concurrency_stream_close(stream: *mut c_void) -> *mut c_void {
    let Some(stream_handle) = p50_stream_from_value(stream) else {
        return unsafe { p50_receive_error(12, "stream handle is invalid") };
    };
    let mut inner = stream_handle
        .inner
        .lock()
        .expect("P50 stream mutex poisoned");
    if matches!(inner.source, RuntimeP50StreamSource::Closed) {
        return unsafe { p50_receive_error(12, "stream is already closed") };
    }
    let mut source = std::mem::replace(&mut inner.source, RuntimeP50StreamSource::Closed);
    release_p50_stream_source(&mut source);
    for value in inner.buffered.drain(..) {
        unsafe { dec_ref(value as *mut c_void) };
    }
    unsafe { reml_result_ok_payload(runtime_config_unit_payload()) }
}

#[export_name = "reml_std_concurrency_stream_stream_batch_completed"]
pub extern "C" fn reml_std_concurrency_stream_stream_batch_completed(batch: *mut c_void) -> bool {
    p50_stream_batch_from_value(batch)
        .map(|batch| batch.completed)
        .unwrap_or(false)
}

#[export_name = "reml_std_concurrency_stream_stream_batch_items"]
pub extern "C" fn reml_std_concurrency_stream_stream_batch_items(
    batch: *mut c_void,
) -> *mut c_void {
    let Some(batch) = p50_stream_batch_from_value(batch) else {
        return std::ptr::null_mut();
    };
    let values = batch
        .items
        .iter()
        .map(|value| *value as *mut c_void)
        .collect::<Vec<_>>();
    unsafe { runtime_build_ptr_list_payload(&values) }
}

#[export_name = "reml_std_concurrency_stream_stream_batch_dropped"]
pub extern "C" fn reml_std_concurrency_stream_stream_batch_dropped(batch: *mut c_void) -> i64 {
    p50_stream_batch_count(batch, |batch| batch.dropped)
}

#[export_name = "reml_std_concurrency_stream_stream_batch_pending"]
pub extern "C" fn reml_std_concurrency_stream_stream_batch_pending(batch: *mut c_void) -> i64 {
    p50_stream_batch_count(batch, |batch| batch.pending)
}

#[export_name = "reml_std_concurrency_stream_stream_batch_max_buffered"]
pub extern "C" fn reml_std_concurrency_stream_stream_batch_max_buffered(batch: *mut c_void) -> i64 {
    p50_stream_batch_count(batch, |batch| batch.max_buffered)
}

#[export_name = "reml_std_concurrency_stream_with_plan"]
pub extern "C" fn reml_std_concurrency_stream_with_plan(
    stream: *mut c_void,
    plan: *mut c_void,
) -> *mut c_void {
    let Some(stream_handle) = p50_stream_from_value(stream) else {
        return std::ptr::null_mut();
    };
    // ExecutionPlan のネイティブ配置は strategy, backpressure, error, scheduling。
    let Some(backpressure) = p50_record_field(plan, 1, 4) else {
        return std::ptr::null_mut();
    };
    let policy = if unsafe { reml_is_ctor_tag(backpressure, 0) } {
        RuntimeP50Backpressure::DropNewest
    } else if unsafe { reml_is_ctor_tag(backpressure, 1) } {
        RuntimeP50Backpressure::DropOldest
    } else if unsafe { reml_is_ctor_tag(backpressure, 2) } {
        RuntimeP50Backpressure::Block
    } else {
        return std::ptr::null_mut();
    };
    stream_handle
        .inner
        .lock()
        .expect("P50 stream mutex poisoned")
        .policy = policy;
    unsafe { inc_ref(stream) };
    stream
}

#[export_name = "reml_std_concurrency_stream_with_resource_limits"]
pub extern "C" fn reml_std_concurrency_stream_with_resource_limits(
    stream: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    let Some(stream_handle) = p50_stream_from_value(stream) else {
        return std::ptr::null_mut();
    };
    let Some(memory) = p50_record_field(limits, 0, 3) else {
        return std::ptr::null_mut();
    };
    if !memory.is_null() && memory_limit_from_value(memory).is_none() {
        return std::ptr::null_mut();
    }
    let mut inner = stream_handle
        .inner
        .lock()
        .expect("P50 stream mutex poisoned");
    if !memory.is_null() {
        unsafe { inc_ref(memory) };
    }
    if let Some(previous) = inner.memory_limit.replace(memory as usize) {
        unsafe { dec_ref(previous as *mut c_void) };
    }
    if memory.is_null() {
        inner.memory_limit = None;
    }
    drop(inner);
    unsafe { inc_ref(stream) };
    stream
}

#[export_name = "reml_std_concurrency_stream_map"]
pub extern "C" fn reml_std_concurrency_stream_map(
    stream: *mut c_void,
    transform: *mut c_void,
) -> *mut c_void {
    if p50_stream_from_value(stream).is_none() || transform.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        inc_ref(stream);
        inc_ref(transform);
    }
    p50_stream_owner(RuntimeP50StreamSource::Map {
        upstream: stream as usize,
        closure: transform as usize,
    })
}

#[export_name = "reml_std_concurrency_stream_filter"]
pub extern "C" fn reml_std_concurrency_stream_filter(
    stream: *mut c_void,
    predicate: *mut c_void,
) -> *mut c_void {
    if p50_stream_from_value(stream).is_none() || predicate.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        inc_ref(stream);
        inc_ref(predicate);
    }
    p50_stream_owner(RuntimeP50StreamSource::Filter {
        upstream: stream as usize,
        closure: predicate as usize,
    })
}

#[export_name = "reml_std_concurrency_stream_buffer"]
pub extern "C" fn reml_std_concurrency_stream_buffer(
    stream: *mut c_void,
    capacity: i64,
    ordering: *mut c_void,
) -> *mut c_void {
    if p50_stream_from_value(stream).is_none() || capacity <= 0 {
        return std::ptr::null_mut();
    }
    let preserve_order = if unsafe { reml_is_ctor_tag(ordering, 0) } {
        true
    } else if unsafe { reml_is_ctor_tag(ordering, 1) } {
        false
    } else {
        return std::ptr::null_mut();
    };
    unsafe { inc_ref(stream) };
    p50_stream_owner(RuntimeP50StreamSource::Buffered {
        upstream: stream as usize,
        capacity: capacity as usize,
        preserve_order,
    })
}

#[export_name = "reml_std_concurrency_stream_cancel"]
pub extern "C" fn reml_std_concurrency_stream_cancel(stream: *mut c_void, _reason: *mut c_void) {
    if let Some(stream) = p50_stream_from_value(stream) {
        stream
            .inner
            .lock()
            .expect("P50 stream mutex poisoned")
            .cancelled = true;
    }
}

#[export_name = "reml_std_concurrency_stream_collect"]
pub extern "C" fn reml_std_concurrency_stream_collect(
    stream: *mut c_void,
    limit: i64,
    cancellation: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if limit < 0 {
            return unsafe { p50_receive_error(4, "stream collect limit must be non-negative") };
        }
        if p50_cancellation_requested(cancellation) {
            return unsafe { p50_receive_error(1, "stream collect cancelled") };
        }
        if p50_stream_from_value(stream).is_none() {
            return unsafe { p50_receive_error(12, "invalid stream") };
        }
        collect_owned_list(stream, limit, cancellation)
    })
}

#[export_name = "reml_std_concurrency_stream_next"]
pub extern "C" fn reml_std_concurrency_stream_next(
    stream: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if p50_cancellation_requested(cancellation) {
            return unsafe { p50_receive_error(1, "stream next cancelled") };
        }
        match read_stream_value(stream) {
            Ok(Some(value)) => unsafe { reml_result_ok_payload(value) },
            Ok(None) => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
            Err(error) => error.payload(),
        }
    })
}

#[export_name = "reml_std_concurrency_stream_pipe"]
pub extern "C" fn reml_std_concurrency_stream_pipe(
    stream: *mut c_void,
    sender: *mut c_void,
    cancellation: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if p50_stream_from_value(stream).is_none() {
            return unsafe { p50_receive_error(12, "invalid stream") };
        }
        let Some(endpoint) = sender_view(sender) else {
            return unsafe { p50_receive_error(9, "invalid pipe sender") };
        };
        loop {
            if p50_cancellation_requested(cancellation) {
                return unsafe { p50_receive_error(1, "stream pipe cancelled") };
            }
            match read_stream_value(stream) {
                Ok(Some(value)) => {
                    let mut inner = endpoint.queue_guard();
                    if let Some(error) = enqueue_pipe_value(&mut inner, value) {
                        return error;
                    }
                }
                Ok(None) => {
                    return unsafe { reml_result_ok_payload(std::ptr::null_mut()) };
                }
                Err(error) => {
                    return error.payload();
                }
            }
        }
    })
}
/// Registers element owners transferred from the caller in a finite source without retaining them again.
pub(super) fn owned_finite_stream(values: VecDeque<usize>) -> *mut c_void {
    p50_stream_owner(RuntimeP50StreamSource::Finite(values))
}

#[cfg(test)]
pub(super) fn stream_valid(value: *mut c_void) -> bool {
    p50_stream_from_value(value).is_some()
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn stream_batch_counts(value: *mut c_void) -> Option<(usize, usize)> {
    p50_stream_batch_from_value(value).map(|batch| (batch.items.len(), batch.pending))
}

#[derive(Clone, Copy)]
enum StreamRequestError {
    InvalidMemory,
    MissingBaseline,
    NonFinite,
    MemoryExceeded,
}

impl StreamRequestError {
    fn payload(self) -> *mut c_void {
        let (kind, message) = match self {
            Self::InvalidMemory => (4, "stream memory limit is invalid"),
            Self::MissingBaseline => (4, "stream memory limit baseline is unavailable"),
            Self::NonFinite => (12, "request requires a finite from_iter stream"),
            Self::MemoryExceeded => (13, "stream memory limit exceeded"),
        };
        unsafe { p50_receive_error(kind, message) }
    }
}

fn resolve_stream_memory(memory: Option<usize>) -> Result<Option<u64>, StreamRequestError> {
    match memory {
        Some(memory) => {
            let memory = memory_limit_from_value(memory as *mut c_void)
                .ok_or(StreamRequestError::InvalidMemory)?;
            use reml_contracts::resource_limits::ResourceLimitError;
            let resolved = memory.resolve(None).or_else(|error| {
                if error == ResourceLimitError::MissingBaseline {
                    memory.resolve_with_baselines(
                        reml_runtime_core::resource_limits::host_baselines().memory,
                    )
                } else {
                    Err(error)
                }
            });
            resolved
                .map(|limit| Some(limit.hard_bytes))
                .map_err(|error| {
                    if error == ResourceLimitError::MissingBaseline {
                        StreamRequestError::MissingBaseline
                    } else {
                        StreamRequestError::InvalidMemory
                    }
                })
        }
        None => Ok(None),
    }
}

/// Borrows only the finite source, buffer, and counters from the locked state.
struct FiniteBuffer<'a> {
    source: &'a mut VecDeque<usize>,
    buffered: &'a mut VecDeque<usize>,
    dropped: &'a mut usize,
    max_buffered: &'a mut usize,
    policy: RuntimeP50Backpressure,
}

enum BufferRoom {
    Available,
    Discarded,
    Blocked,
}

impl<'a> FiniteBuffer<'a> {
    fn borrow(inner: &'a mut RuntimeP50StreamInner) -> Result<Self, StreamRequestError> {
        let RuntimeP50StreamInner {
            source,
            buffered,
            dropped,
            max_buffered,
            policy,
            ..
        } = inner;
        let RuntimeP50StreamSource::Finite(source) = source else {
            return Err(StreamRequestError::NonFinite);
        };
        Ok(Self {
            source,
            buffered,
            dropped,
            max_buffered,
            policy: *policy,
        })
    }

    fn make_room(&mut self, value: usize, capacity: usize) -> BufferRoom {
        if self.buffered.len() < capacity {
            return BufferRoom::Available;
        }
        match self.policy {
            RuntimeP50Backpressure::Block => {
                self.source.push_front(value);
                BufferRoom::Blocked
            }
            RuntimeP50Backpressure::DropNewest => {
                unsafe { dec_ref(value as *mut c_void) };
                *self.dropped = self.dropped.saturating_add(1);
                BufferRoom::Discarded
            }
            RuntimeP50Backpressure::DropOldest => {
                if let Some(oldest) = self.buffered.pop_front() {
                    unsafe { dec_ref(oldest as *mut c_void) };
                }
                *self.dropped = self.dropped.saturating_add(1);
                BufferRoom::Available
            }
        }
    }

    fn fill(
        &mut self,
        capacity: usize,
        memory_limit_bytes: Option<u64>,
    ) -> Result<(), StreamRequestError> {
        while let Some(value) = self.source.pop_front() {
            match self.make_room(value, capacity) {
                BufferRoom::Blocked => break,
                BufferRoom::Discarded => continue,
                BufferRoom::Available => {}
            }
            let buffered_bytes = self
                .buffered
                .len()
                .saturating_add(1)
                .saturating_mul(std::mem::size_of::<usize>());
            if memory_limit_bytes.is_some_and(|limit| buffered_bytes as u64 > limit) {
                self.source.push_front(value);
                return Err(StreamRequestError::MemoryExceeded);
            }
            self.buffered.push_back(value);
            *self.max_buffered = (*self.max_buffered).max(self.buffered.len());
        }
        Ok(())
    }

    fn take_batch(&mut self, demand: usize) -> *mut c_void {
        let take = demand.min(self.buffered.len());
        let items = self.buffered.drain(..take).collect::<Vec<_>>();
        self.batch(items)
    }

    fn batch(&self, items: Vec<usize>) -> *mut c_void {
        let pending = self.source.len().saturating_add(self.buffered.len());
        p50_stream_batch_owner(
            items,
            *self.dropped,
            pending,
            pending == 0,
            *self.max_buffered,
        )
    }
}

fn collect_owned_list(stream: *mut c_void, limit: i64, cancellation: *mut c_void) -> *mut c_void {
    let mut values = Vec::new();
    for _ in 0..limit {
        if p50_cancellation_requested(cancellation) {
            for value in values {
                unsafe { dec_ref(value) };
            }
            return unsafe { p50_receive_error(1, "stream collect cancelled") };
        }
        match read_stream_value(stream) {
            Ok(Some(value)) => values.push(value),
            Ok(None) => {
                let list = unsafe { crate::runtime_build_ptr_list_payload(&values) };
                for value in values {
                    unsafe { dec_ref(value) };
                }
                return unsafe { reml_result_ok_payload(list) };
            }
            Err(error) => {
                for value in values {
                    unsafe { dec_ref(value) };
                }
                return error.payload();
            }
        }
    }
    let list = unsafe { crate::runtime_build_ptr_list_payload(&values) };
    for value in values {
        unsafe { dec_ref(value) };
    }
    unsafe { reml_result_ok_payload(list) }
}

fn enqueue_pipe_value(
    inner: &mut ChannelQueueGuard<'_>,
    value: *mut c_void,
) -> Option<*mut c_void> {
    if inner.closed_for_send() {
        inner.discard_owned(value as usize);
        return Some(unsafe { p50_receive_error(8, "pipe destination is closed") });
    }
    if inner.len() >= inner.capacity() {
        inner.discard_owned(value as usize);
        return Some(unsafe { p50_receive_error(6, "pipe destination is full") });
    }
    inner.push_owned(value);
    None
}

struct StreamStop {
    kind: i32,
    message: &'static str,
}

impl StreamStop {
    fn payload(self) -> *mut c_void {
        unsafe { p50_receive_error(self.kind, self.message) }
    }
}

fn read_stream_value(stream: *mut c_void) -> Result<Option<*mut c_void>, StreamStop> {
    match p50_stream_next(stream) {
        P50StreamNext::Item(value) => Ok(Some(value)),
        P50StreamNext::Complete => Ok(None),
        P50StreamNext::Pending => Err(StreamStop {
            kind: 7,
            message: "stream source is pending",
        }),
        P50StreamNext::Cancelled => Err(StreamStop {
            kind: 1,
            message: "stream is cancelled",
        }),
        P50StreamNext::Invalid => Err(StreamStop {
            kind: 12,
            message: "invalid stream state",
        }),
    }
}

#[cfg(test)]
mod stream_boundary_tests {
    use super::*;
    use crate::{reml_adt_payload, reml_box_i64, reml_field_access, reml_unbox_i64};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RELEASES: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn release_child(payload: *mut c_void) {
        let value = unsafe { Box::from_raw(payload.cast::<u8>()) };
        RELEASES.fetch_add(*value as usize, Ordering::SeqCst);
    }

    #[test]
    fn finite_stream_backpressure_preserves_order_pending_items_and_batch_ownership() {
        for (policy, first, pending, dropped) in [
            (RuntimeP50Backpressure::Block, 1, 2, 0),
            (RuntimeP50Backpressure::DropNewest, 1, 1, 1),
            (RuntimeP50Backpressure::DropOldest, 2, 1, 1),
        ] {
            let values = (1..=3)
                .map(|value| unsafe { reml_box_i64(value) } as usize)
                .collect();
            let stream = owned_finite_stream(values);
            p50_stream_from_value(stream)
                .unwrap()
                .inner
                .lock()
                .unwrap()
                .policy = policy;
            let result = reml_std_concurrency_stream_request(stream, 1, 2);
            assert!(unsafe { reml_is_ctor_tag(result, 0) });
            let batch = p50_stream_batch_from_value(unsafe { reml_adt_payload(result) }).unwrap();
            assert_eq!(
                (
                    batch.items.len(),
                    batch.pending,
                    batch.dropped,
                    batch.max_buffered
                ),
                (1, pending, dropped, 2)
            );
            unsafe { dec_ref(stream) };
            assert_eq!(
                unsafe { reml_unbox_i64(batch.items[0] as *mut c_void) },
                first
            );
            unsafe { dec_ref(result) };
        }
    }

    #[test]
    fn finite_stream_next_consumes_prefetched_values_before_reading_the_source() {
        let values = (1..=3)
            .map(|value| unsafe { reml_box_i64(value) } as usize)
            .collect();
        let stream = owned_finite_stream(values);
        let prefetched = reml_std_concurrency_stream_prefetch(stream, 2);
        assert!(unsafe { reml_is_ctor_tag(prefetched, 0) });
        let batch = p50_stream_batch_from_value(unsafe { reml_adt_payload(prefetched) }).unwrap();
        assert!(batch.items.is_empty());
        assert_eq!(
            (batch.pending, batch.dropped, batch.max_buffered),
            (3, 0, 2)
        );
        assert!(!batch.completed);
        unsafe { dec_ref(prefetched) };

        for expected in 1..=3 {
            let received = reml_std_concurrency_stream_next(stream, std::ptr::null_mut());
            assert!(unsafe { reml_is_ctor_tag(received, 0) });
            let item = unsafe { reml_adt_payload(received) };
            assert_eq!(unsafe { reml_unbox_i64(item) }, expected);
            unsafe { dec_ref(received) };
        }
        let completed = reml_std_concurrency_stream_request(stream, 0, 1);
        assert!(unsafe { reml_is_ctor_tag(completed, 0) });
        let batch = p50_stream_batch_from_value(unsafe { reml_adt_payload(completed) }).unwrap();
        assert!(batch.completed);
        assert!(batch.items.is_empty());
        assert_eq!(
            (batch.pending, batch.dropped, batch.max_buffered),
            (0, 0, 2)
        );
        unsafe {
            dec_ref(completed);
            dec_ref(stream);
        }
    }

    #[test]
    fn stream_restores_source_and_preserves_counter_order_on_memory_rejection() {
        RELEASES.store(0, Ordering::SeqCst);
        let old = unsafe {
            reml_foreign_owner_new(
                Box::into_raw(Box::new(10_u8)).cast(),
                release_child as *mut c_void,
            )
        };
        let new = unsafe {
            reml_foreign_owner_new(
                Box::into_raw(Box::new(20_u8)).cast(),
                release_child as *mut c_void,
            )
        };
        let stream = owned_finite_stream(VecDeque::from([new as usize]));
        let limit_result = crate::reml_std_concurrency_resource_memory_limit_hard(1);
        assert!(unsafe { reml_is_ctor_tag(limit_result, 0) });
        let memory = unsafe { reml_adt_payload(limit_result) };
        unsafe {
            inc_ref(memory);
            dec_ref(limit_result);
        }
        {
            let mut inner = p50_stream_from_value(stream).unwrap().inner.lock().unwrap();
            inner.buffered.push_back(old as usize);
            inner.memory_limit = Some(memory as usize);
            inner.policy = RuntimeP50Backpressure::DropOldest;
            inner.max_buffered = 7;
        }
        let rejected = reml_std_concurrency_stream_request(stream, 1, 1);
        assert!(unsafe { reml_is_ctor_tag(rejected, 1) });
        let error = unsafe { reml_adt_payload(rejected) };
        assert!(unsafe { reml_is_ctor_tag(reml_field_access(error, c"0".as_ptr()), 13) });
        assert_eq!(RELEASES.load(Ordering::SeqCst), 10);
        {
            let inner = p50_stream_from_value(stream).unwrap().inner.lock().unwrap();
            assert!(inner.buffered.is_empty());
            assert_eq!((inner.dropped, inner.max_buffered), (1, 7));
            let RuntimeP50StreamSource::Finite(source) = &inner.source else {
                panic!("有限source")
            };
            assert_eq!(
                source.iter().copied().collect::<Vec<_>>(),
                vec![new as usize]
            );
        }
        unsafe {
            dec_ref(rejected);
            dec_ref(stream);
        }
        assert_eq!(RELEASES.load(Ordering::SeqCst), 30);
    }
}
