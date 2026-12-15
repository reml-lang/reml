//! Registration domains for legacy channels and typed and legacy metrics, including weak and native ownership.
use super::concurrency_channel_abi::{self, RuntimeP50ChannelState};
use super::{
    config_string_from_value, dec_ref, p50_foreign_payload, p50_receive_error, reml_adt_new,
    reml_box_float, reml_box_i64, reml_foreign_owner_new, reml_get_type_tag, reml_record_from,
    reml_result_err_payload, reml_result_ok_payload, reml_unbox_bool, runtime_box_string,
    REML_TAG_BOOL, REML_TAG_RECORD,
};
use once_cell::sync::Lazy;
use reml_contracts::channel_metrics::{
    ChannelMeasurements, Measurement, MetricOptions, Subscription, DISABLED_TAG, MEASURED_TAG,
    NO_SAMPLES_TAG,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::c_void,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex, Weak,
    },
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const ACTOR_CHANNEL_HANDLE_MAGIC: u64 = 0x4143544F5243484E; // "ACTORCHN"
#[cfg(target_pointer_width = "64")]
const ACTOR_CHANNEL_HANDLE_TOKEN_PREFIX: usize = 0xA57C_0000_0000_0000;
#[cfg(target_pointer_width = "64")]
const ACTOR_CHANNEL_HANDLE_TOKEN_MASK: usize = 0x0000_FFFF_FFFF_FFFF;
#[cfg(target_pointer_width = "32")]
const ACTOR_CHANNEL_HANDLE_TOKEN_PREFIX: usize = 0xA57C_0000;
#[cfg(target_pointer_width = "32")]
const ACTOR_CHANNEL_HANDLE_TOKEN_MASK: usize = 0x0000_FFFF;
const ACTOR_CHANNEL_METRICS_HANDLE_MAGIC: u64 = 0x4143544D45545258; // "ACTMETRX"
#[cfg(target_pointer_width = "64")]
const ACTOR_CHANNEL_METRICS_TOKEN_PREFIX: usize = 0xA57B_0000_0000_0000;
#[cfg(target_pointer_width = "64")]
const ACTOR_CHANNEL_METRICS_TOKEN_MASK: usize = 0x0000_FFFF_FFFF_FFFF;
#[cfg(target_pointer_width = "32")]
const ACTOR_CHANNEL_METRICS_TOKEN_PREFIX: usize = 0xA57B_0000;
#[cfg(target_pointer_width = "32")]
const ACTOR_CHANNEL_METRICS_TOKEN_MASK: usize = 0x0000_FFFF;

#[repr(C)]
struct RuntimeActorChannelHandle {
    magic: u64,
    channel_id: usize,
}

#[repr(C)]
struct RuntimeActorChannelMetricsHandle {
    magic: u64,
    source: RuntimeActorChannelMetricsSource,
}

struct RuntimeTypedActorChannelMetricsHandle {
    magic: u64,
    source: RuntimeActorChannelMetricsSource,
    owner: usize,
}

#[derive(Clone)]
enum RuntimeActorChannelMetricsSource {
    Legacy(usize),
    Typed {
        channel: Weak<RuntimeP50ChannelState>,
        subscription: Subscription,
    },
}

struct RuntimeActorChannelState {
    capacity: usize,
    queue: VecDeque<i64>,
    closed: bool,
    dropped: usize,
}

static ACTOR_CHANNEL_METRICS_COUNTER: AtomicUsize = AtomicUsize::new(1);

static ACTOR_CHANNEL_METRICS_HANDLES: Lazy<
    Mutex<HashMap<usize, RuntimeActorChannelMetricsHandle>>,
> = Lazy::new(|| Mutex::new(HashMap::new()));

static TYPED_ACTOR_CHANNEL_METRICS_HANDLES: Lazy<Mutex<HashSet<usize>>> =
    Lazy::new(|| Mutex::new(HashSet::new()));

static ACTOR_CHANNEL_HANDLE_COUNTER: AtomicUsize = AtomicUsize::new(1);

static ACTOR_CHANNEL_HANDLES: Lazy<Mutex<HashMap<usize, RuntimeActorChannelHandle>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

static ACTOR_CHANNEL_COUNTER: AtomicUsize = AtomicUsize::new(1);

static ACTOR_CHANNELS: Lazy<Mutex<HashMap<usize, RuntimeActorChannelState>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn actor_channel_handle_from_value(value: *mut c_void) -> Option<usize> {
    if value.is_null() {
        return None;
    }
    ACTOR_CHANNEL_HANDLES
        .lock()
        .unwrap()
        .get(&(value as usize))
        .filter(|handle| handle.magic == ACTOR_CHANNEL_HANDLE_MAGIC)
        .map(|handle| handle.channel_id)
}

fn release_actor_channel_handle(value: *mut c_void) -> bool {
    if value.is_null() {
        return false;
    }
    let Some(handle) = ACTOR_CHANNEL_HANDLES
        .lock()
        .unwrap()
        .remove(&(value as usize))
    else {
        return false;
    };
    ACTOR_CHANNELS.lock().unwrap().remove(&handle.channel_id);
    true
}

fn next_actor_channel_handle_token() -> Option<usize> {
    let sequence = ACTOR_CHANNEL_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    (sequence != 0 && sequence <= ACTOR_CHANNEL_HANDLE_TOKEN_MASK)
        .then_some(ACTOR_CHANNEL_HANDLE_TOKEN_PREFIX | sequence)
}

#[cfg(all(test, not(feature = "metrics")))]
fn actor_channel_metrics_handle_from_value(value: *mut c_void) -> Option<usize> {
    if value.is_null() {
        return None;
    }
    ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .get(&(value as usize))
        .filter(|handle| handle.magic == ACTOR_CHANNEL_METRICS_HANDLE_MAGIC)
        .and_then(|handle| match &handle.source {
            RuntimeActorChannelMetricsSource::Legacy(channel_id) => Some(*channel_id),
            RuntimeActorChannelMetricsSource::Typed { .. } => None,
        })
}

fn actor_channel_metrics_source_from_value(
    value: *mut c_void,
) -> Option<RuntimeActorChannelMetricsSource> {
    if value.is_null() {
        return None;
    }
    if let Some(source) = ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .get(&(value as usize))
        .filter(|handle| handle.magic == ACTOR_CHANNEL_METRICS_HANDLE_MAGIC)
        .map(|handle| handle.source.clone())
    {
        return Some(source);
    }
    if !TYPED_ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .contains(&(value as usize))
    {
        return None;
    }
    let payload = p50_foreign_payload(value)? as *mut RuntimeTypedActorChannelMetricsHandle;
    let handle = unsafe { &*payload };
    (handle.magic == ACTOR_CHANNEL_METRICS_HANDLE_MAGIC).then(|| handle.source.clone())
}

fn release_actor_channel_metrics_handle(value: *mut c_void) -> bool {
    if value.is_null() {
        return false;
    }
    if ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .remove(&(value as usize))
        .is_some()
    {
        return true;
    }
    if TYPED_ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .contains(&(value as usize))
    {
        unsafe { dec_ref(value) };
        true
    } else {
        false
    }
}

extern "C" fn release_typed_actor_channel_metrics_handle(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let handle = unsafe { Box::from_raw(payload as *mut RuntimeTypedActorChannelMetricsHandle) };
    TYPED_ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .remove(&handle.owner);
}

fn typed_actor_channel_metrics_owner(
    channel: Weak<RuntimeP50ChannelState>,
    subscription: Subscription,
) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeTypedActorChannelMetricsHandle {
        magic: ACTOR_CHANNEL_METRICS_HANDLE_MAGIC,
        source: RuntimeActorChannelMetricsSource::Typed {
            channel,
            subscription,
        },
        owner: 0,
    }));
    let owner = unsafe {
        reml_foreign_owner_new(
            payload.cast(),
            release_typed_actor_channel_metrics_handle as *mut c_void,
        )
    };
    unsafe { (*payload).owner = owner as usize };
    TYPED_ACTOR_CHANNEL_METRICS_HANDLES
        .lock()
        .unwrap()
        .insert(owner as usize);
    owner
}

fn next_actor_channel_metrics_token() -> Option<usize> {
    let sequence = ACTOR_CHANNEL_METRICS_COUNTER.fetch_add(1, Ordering::Relaxed);
    (sequence != 0 && sequence <= ACTOR_CHANNEL_METRICS_TOKEN_MASK)
        .then_some(ACTOR_CHANNEL_METRICS_TOKEN_PREFIX | sequence)
}

unsafe fn runtime_build_actor_channel_metrics_sample_payload(channel_id: usize) -> *mut c_void {
    let (queue_depth, dropped_messages) = {
        let channels = ACTOR_CHANNELS
            .lock()
            .expect("actor channel registry lock should not be poisoned");
        channels
            .get(&channel_id)
            .map(|state| (state.queue.len() as i64, state.dropped as i64))
            .unwrap_or_default()
    };
    let observed_at = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string());
    let mut fields = [
        reml_box_i64(queue_depth),
        reml_box_i64(dropped_messages),
        reml_box_float(0.0),
        runtime_box_string(&observed_at),
    ];
    reml_record_from(fields.len() as i64, fields.as_mut_ptr())
}

fn actor_channel_label(value: *mut c_void) -> Option<String> {
    let label = unsafe { config_string_from_value(value).ok().flatten()? };
    reml_contracts::channel_metrics::valid_label(&label).then_some(label)
}

fn actor_metric_options(value: *mut c_void) -> Option<MetricOptions> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let bool_field = |index| {
        let field = crate::native_value_access::p50_record_field(value, index, 4)?;
        (!field.is_null() && unsafe { reml_get_type_tag(field) } == REML_TAG_BOOL)
            .then(|| unsafe { reml_unbox_bool(field) })
    };
    Some(MetricOptions {
        dropped: bool_field(0)?,
        producer_latency: bool_field(1)?,
        consumer_latency: bool_field(2)?,
        throughput: bool_field(3)?,
    })
}

#[export_name = "reml_std_concurrency_actor_receive"]
pub extern "C" fn reml_std_concurrency_actor_receive(receiver: *mut c_void) -> *mut c_void {
    concurrency_channel_abi::actor_receive_now(receiver)
}

#[export_name = "reml_std_concurrency_actor_channel_metrics"]
pub extern "C" fn reml_std_concurrency_actor_channel_metrics(
    receiver: *mut c_void,
    channel_id: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    let Some(options) =
        actor_metric_options(options).filter(|_| actor_channel_label(channel_id).is_some())
    else {
        return unsafe { p50_receive_error(4, "invalid channel metrics configuration") };
    };
    let Some(endpoint) = concurrency_channel_abi::receiver_view(receiver) else {
        return unsafe { p50_receive_error(9, "invalid channel receiver") };
    };
    let Ok(subscription) = endpoint.subscribe_metrics(options) else {
        return unsafe { p50_receive_error(3, "channel metrics clock is unavailable") };
    };
    let metrics = typed_actor_channel_metrics_owner(endpoint.metrics_source(), subscription);
    unsafe { reml_result_ok_payload(metrics) }
}

#[export_name = "Actor_u002Ecreate_channel"]
pub extern "C" fn reml_runtime_actor_create_channel(
    buffer_size: i64,
    codec: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    if buffer_size <= 0 || codec.data.is_null() || codec.length < 0 {
        return unsafe {
            reml_result_err_payload(runtime_box_string("invalid channel configuration"))
        };
    }
    let codec_bytes = unsafe { std::slice::from_raw_parts(codec.data, codec.length as usize) };
    if codec_bytes != b"identity" {
        return unsafe { reml_result_err_payload(runtime_box_string("unsupported channel codec")) };
    }
    let Some(token) = register_legacy_channel(buffer_size as usize) else {
        return unsafe {
            reml_result_err_payload(runtime_box_string("channel handle capacity exhausted"))
        };
    };
    unsafe { reml_result_ok_payload(token as *mut c_void) }
}

#[export_name = "Actor_u002Esend"]
pub extern "C" fn reml_runtime_actor_send(channel: *mut c_void, message: i64) -> *mut c_void {
    let Some(channel_id) = actor_channel_handle_from_value(channel) else {
        return unsafe { reml_box_i64(-1) };
    };
    let mut channels = ACTOR_CHANNELS
        .lock()
        .expect("actor channel registry lock should not be poisoned");
    match channels.get_mut(&channel_id) {
        Some(state) if state.closed => unsafe { reml_box_i64(-3) },
        Some(state) if state.queue.len() >= state.capacity => unsafe { reml_box_i64(-2) },
        Some(state) => {
            state.queue.push_back(message);
            unsafe { reml_box_i64(0) }
        }
        None => unsafe { reml_box_i64(-1) },
    }
}

#[export_name = "Actor_u002Ereceive"]
pub extern "C" fn reml_runtime_actor_receive(channel: *mut c_void) -> *mut c_void {
    let Some(channel_id) = actor_channel_handle_from_value(channel) else {
        return unsafe { reml_box_i64(-1) };
    };
    let mut channels = ACTOR_CHANNELS
        .lock()
        .expect("actor channel registry lock should not be poisoned");
    match channels.get_mut(&channel_id) {
        Some(state) if !state.queue.is_empty() => {
            let value = state.queue.pop_front().expect("queue was checked");
            unsafe { reml_box_i64(value) }
        }
        Some(state) if state.closed => unsafe { reml_box_i64(-3) },
        Some(_) => unsafe { reml_box_i64(-2) },
        None => unsafe { reml_box_i64(-1) },
    }
}

#[export_name = "Actor_u002Eclose_channel"]
pub extern "C" fn reml_runtime_actor_close_channel(channel: *mut c_void) -> *mut c_void {
    let Some(channel_id) = actor_channel_handle_from_value(channel) else {
        return unsafe { reml_box_i64(-1) };
    };
    let mut channels = ACTOR_CHANNELS
        .lock()
        .expect("actor channel registry lock should not be poisoned");
    match channels.get_mut(&channel_id) {
        Some(state) if !state.closed => {
            state.closed = true;
            unsafe { reml_box_i64(0) }
        }
        Some(_) => unsafe { reml_box_i64(-3) },
        None => unsafe { reml_box_i64(-1) },
    }
}

#[export_name = "Actor_u002Echannel_metrics"]
pub extern "C" fn reml_runtime_actor_channel_metrics(
    _scope: *mut c_void,
    channel: *mut c_void,
    _channel_id: crate::parse::ffi::reml_string_t,
    _opts: *mut c_void,
) -> *mut c_void {
    if _channel_id.data.is_null()
        || _channel_id.length <= 0
        || _channel_id.length > 1024
        || _opts.is_null()
    {
        return unsafe { reml_result_err_payload(runtime_box_string("invalid metrics options")) };
    }
    let label =
        unsafe { std::slice::from_raw_parts(_channel_id.data, _channel_id.length as usize) };
    if label.contains(&0) {
        return unsafe { reml_result_err_payload(runtime_box_string("invalid channel label")) };
    }
    let Some(channel_id) = actor_channel_handle_from_value(channel) else {
        return unsafe { reml_result_err_payload(runtime_box_string("invalid channel")) };
    };
    if !ACTOR_CHANNELS.lock().unwrap().contains_key(&channel_id) {
        return unsafe { reml_result_err_payload(runtime_box_string("stale channel")) };
    }
    let Some(token) = next_actor_channel_metrics_token() else {
        return unsafe {
            reml_result_err_payload(runtime_box_string("metrics handle capacity exhausted"))
        };
    };
    ACTOR_CHANNEL_METRICS_HANDLES.lock().unwrap().insert(
        token,
        RuntimeActorChannelMetricsHandle {
            magic: ACTOR_CHANNEL_METRICS_HANDLE_MAGIC,
            source: RuntimeActorChannelMetricsSource::Legacy(channel_id),
        },
    );
    unsafe { reml_result_ok_payload(token as *mut c_void) }
}

#[export_name = "Actor_u002Esnapshot_channel_metrics"]
pub extern "C" fn reml_runtime_actor_snapshot_channel_metrics(metrics: *mut c_void) -> *mut c_void {
    let Some(source) = actor_channel_metrics_source_from_value(metrics) else {
        return unsafe { reml_result_err_payload(runtime_box_string("invalid metrics handle")) };
    };
    let payload = match metrics_snapshot_payload(&source) {
        Ok(payload) => payload,
        Err(MetricsSnapshotError::LegacyStale) => {
            return unsafe { reml_result_err_payload(runtime_box_string("stale channel")) }
        }
        Err(MetricsSnapshotError::TypedStale) => {
            return unsafe { p50_receive_error(8, "stale channel") }
        }
        Err(MetricsSnapshotError::ClockUnavailable) => {
            return unsafe { p50_receive_error(3, "channel metrics clock is unavailable") }
        }
    };
    unsafe { reml_result_ok_payload(payload) }
}

#[export_name = "reml_std_concurrency_actor_snapshot_channel_metrics"]
pub extern "C" fn reml_std_concurrency_actor_snapshot_channel_metrics(
    metrics: *mut c_void,
) -> *mut c_void {
    let Some(source) = actor_channel_metrics_source_from_value(metrics) else {
        return unsafe { p50_receive_error(9, "invalid metrics handle") };
    };
    let payload = match metrics_snapshot_payload(&source) {
        Ok(payload) => payload,
        Err(MetricsSnapshotError::LegacyStale) => {
            return unsafe { p50_receive_error(8, "stale channel") }
        }
        Err(MetricsSnapshotError::TypedStale) => {
            return unsafe { p50_receive_error(8, "stale channel") }
        }
        Err(MetricsSnapshotError::ClockUnavailable) => {
            return unsafe { p50_receive_error(3, "channel metrics clock is unavailable") }
        }
    };
    unsafe { reml_result_ok_payload(payload) }
}

#[export_name = "reml_std_concurrency_channel_release_v1"]
pub extern "C" fn reml_std_concurrency_channel_release(channel: *mut c_void) -> bool {
    release_actor_channel_handle(channel)
}

#[export_name = "reml_std_concurrency_channel_drop_v1"]
pub extern "C" fn reml_std_concurrency_channel_drop(channel: *mut c_void) {
    let _ = release_actor_channel_handle(channel);
}

#[export_name = "reml_std_concurrency_channel_metrics_release_v1"]
pub extern "C" fn reml_std_concurrency_channel_metrics_release(metrics: *mut c_void) -> bool {
    release_actor_channel_metrics_handle(metrics)
}

#[export_name = "reml_std_concurrency_channel_metrics_drop_v1"]
pub extern "C" fn reml_std_concurrency_channel_metrics_drop(metrics: *mut c_void) {
    let _ = release_actor_channel_metrics_handle(metrics);
}

fn register_legacy_channel(capacity: usize) -> Option<usize> {
    let channel_id = ACTOR_CHANNEL_COUNTER.fetch_add(1, Ordering::Relaxed);
    let token = next_actor_channel_handle_token()?;
    let mut channels = ACTOR_CHANNELS
        .lock()
        .expect("actor channel registry lock should not be poisoned");
    channels.insert(
        channel_id,
        RuntimeActorChannelState {
            capacity,
            queue: VecDeque::new(),
            closed: false,
            dropped: 0,
        },
    );
    drop(channels);
    ACTOR_CHANNEL_HANDLES.lock().unwrap().insert(
        token,
        RuntimeActorChannelHandle {
            magic: ACTOR_CHANNEL_HANDLE_MAGIC,
            channel_id,
        },
    );
    Some(token)
}

unsafe fn box_owned_metrics_record<const N: usize>(mut fields: [*mut c_void; N]) -> *mut c_void {
    let value = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    for field in fields {
        dec_ref(field);
    }
    value
}

unsafe fn box_duration(nanos: u128) -> *mut c_void {
    let seconds = i64::try_from(nanos / 1_000_000_000).unwrap_or(i64::MAX);
    let nanos = (nanos % 1_000_000_000) as i64;
    // Measurement はRemlの値を包むため、Durationのフィールドは構造的な順序で渡す。
    box_owned_metrics_record([reml_box_i64(nanos), reml_box_i64(seconds)])
}

unsafe fn box_observed_at(now: crate::time::Timestamp) -> *mut c_void {
    box_owned_metrics_record([
        reml_box_i64(0),
        reml_box_i64(i64::from(now.nanos())),
        reml_box_i64(now.seconds()),
    ])
}

unsafe fn box_measurement<T>(
    measurement: Measurement<T>,
    box_value: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    let (tag, payload) = match measurement {
        Measurement::Measured(value) => (MEASURED_TAG, box_value(value)),
        Measurement::Disabled => (DISABLED_TAG, std::ptr::null_mut()),
        Measurement::NoSamples => (NO_SAMPLES_TAG, std::ptr::null_mut()),
    };
    let value = reml_adt_new(tag, payload);
    dec_ref(payload);
    value
}

unsafe fn box_typed_sample(
    queue_depth: usize,
    sample: ChannelMeasurements,
    observed_at: crate::time::Timestamp,
) -> *mut c_void {
    box_owned_metrics_record([
        reml_box_i64(i64::try_from(queue_depth).unwrap_or(i64::MAX)),
        box_measurement(sample.dropped, |count| {
            reml_box_i64(i64::try_from(count).unwrap_or(i64::MAX))
        }),
        box_measurement(sample.producer_latency_ns, |nanos| box_duration(nanos)),
        box_measurement(sample.consumer_latency_ns, |nanos| box_duration(nanos)),
        box_measurement(sample.throughput, |rate| reml_box_float(rate)),
        box_observed_at(observed_at),
    ])
}

enum MetricsSnapshotError {
    LegacyStale,
    TypedStale,
    ClockUnavailable,
}

fn metrics_snapshot_payload(
    source: &RuntimeActorChannelMetricsSource,
) -> Result<*mut c_void, MetricsSnapshotError> {
    match source {
        RuntimeActorChannelMetricsSource::Legacy(channel_id) => {
            if !ACTOR_CHANNELS.lock().unwrap().contains_key(channel_id) {
                return Err(MetricsSnapshotError::LegacyStale);
            }
            Ok(unsafe { runtime_build_actor_channel_metrics_sample_payload(*channel_id) })
        }
        RuntimeActorChannelMetricsSource::Typed {
            channel,
            subscription,
        } => {
            let state = channel.upgrade().ok_or(MetricsSnapshotError::TypedStale)?;
            let (depth, sample) =
                concurrency_channel_abi::typed_metrics_snapshot(&state, subscription)
                    .map_err(|_| MetricsSnapshotError::ClockUnavailable)?;
            let observed_at =
                crate::time::now().map_err(|_| MetricsSnapshotError::ClockUnavailable)?;
            Ok(unsafe { box_typed_sample(depth, sample, observed_at) })
        }
    }
}

#[cfg(all(test, not(feature = "metrics")))]
mod registry_tests {
    use crate::runtime_abi_tests::{
        build_channel_metric_options_value, decode_err_payload, decode_ok_payload,
    };
    use std::ffi::c_void;
    extern "C" {
        fn Actor_u002Ecreate_channel(
            buffer_size: i64,
            codec: crate::parse::ffi::reml_string_t,
        ) -> *mut c_void;
        fn Actor_u002Esend(channel: *mut c_void, message: i64) -> *mut c_void;
        fn Actor_u002Ereceive(channel: *mut c_void) -> *mut c_void;
        fn Actor_u002Eclose_channel(channel: *mut c_void) -> *mut c_void;
        fn Actor_u002Echannel_metrics(
            scope: *mut c_void,
            channel: *mut c_void,
            channel_id: crate::parse::ffi::reml_string_t,
            opts: *mut c_void,
        ) -> *mut c_void;
        fn Actor_u002Esnapshot_channel_metrics(metrics: *mut c_void) -> *mut c_void;
        fn reml_unbox_i64(value: *mut c_void) -> i64;
    }
    #[test]
    fn actor_channel_metrics_handles_have_a_distinct_domain_and_versioned_drop() {
        let codec = crate::parse::ffi::reml_string_t {
            data: "identity".as_ptr(),
            length: "identity".len() as i64,
        };
        let channel = decode_ok_payload(unsafe { Actor_u002Ecreate_channel(1, codec) });
        let opts = build_channel_metric_options_value();
        let metrics = decode_ok_payload(unsafe {
            Actor_u002Echannel_metrics(
                std::ptr::null_mut(),
                channel,
                crate::parse::ffi::reml_string_t {
                    data: "channel.test".as_ptr(),
                    length: "channel.test".len() as i64,
                },
                opts,
            )
        });
        assert_eq!(
            metrics as usize & !super::ACTOR_CHANNEL_METRICS_TOKEN_MASK,
            super::ACTOR_CHANNEL_METRICS_TOKEN_PREFIX
        );
        assert!(super::actor_channel_metrics_handle_from_value(metrics).is_some());
        super::reml_std_concurrency_channel_metrics_drop(metrics);
        assert!(super::actor_channel_metrics_handle_from_value(metrics).is_none());
        assert!(!super::reml_std_concurrency_channel_metrics_release(
            metrics
        ));
        assert!(!super::reml_std_concurrency_channel_metrics_release(
            std::ptr::null_mut()
        ));
        assert!(!super::reml_std_concurrency_channel_metrics_release(
            std::ptr::dangling_mut::<std::ffi::c_void>()
        ));
        let invalid_snapshot = unsafe {
            Actor_u002Esnapshot_channel_metrics(std::ptr::dangling_mut::<std::ffi::c_void>())
        };
        let _ = decode_err_payload(invalid_snapshot);

        let options = build_channel_metric_options_value();
        let empty_label = crate::parse::ffi::reml_string_t {
            data: "".as_ptr(),
            length: 0,
        };
        let invalid_label = unsafe {
            Actor_u002Echannel_metrics(std::ptr::null_mut(), channel, empty_label, options)
        };
        let _ = decode_err_payload(invalid_label);

        let nul_label_bytes = b"channel\0test";
        let nul_label = crate::parse::ffi::reml_string_t {
            data: nul_label_bytes.as_ptr(),
            length: nul_label_bytes.len() as i64,
        };
        let nul_result = unsafe {
            Actor_u002Echannel_metrics(
                std::ptr::null_mut(),
                channel,
                nul_label,
                build_channel_metric_options_value(),
            )
        };
        let _ = decode_err_payload(nul_result);

        let valid_label = crate::parse::ffi::reml_string_t {
            data: "channel.test".as_ptr(),
            length: "channel.test".len() as i64,
        };
        let invalid_options = unsafe {
            Actor_u002Echannel_metrics(
                std::ptr::null_mut(),
                channel,
                valid_label,
                std::ptr::null_mut(),
            )
        };
        let _ = decode_err_payload(invalid_options);
        assert!(super::reml_std_concurrency_channel_release(channel));
    }

    #[test]
    fn actor_channel_handles_use_a_registered_domain_and_reject_stale_access() {
        let codec = crate::parse::ffi::reml_string_t {
            data: "identity".as_ptr(),
            length: "identity".len() as i64,
        };
        let channel = decode_ok_payload(unsafe { Actor_u002Ecreate_channel(2, codec) });
        assert_eq!(
            channel as usize & !super::ACTOR_CHANNEL_HANDLE_TOKEN_MASK,
            super::ACTOR_CHANNEL_HANDLE_TOKEN_PREFIX
        );
        let channel_id = super::actor_channel_handle_from_value(channel)
            .expect("registered channel token should resolve");
        assert!(super::ACTOR_CHANNELS
            .lock()
            .unwrap()
            .contains_key(&channel_id));
        assert_eq!(unsafe { reml_unbox_i64(Actor_u002Esend(channel, 9)) }, 0);

        assert!(super::reml_std_concurrency_channel_release(channel));
        assert!(!super::reml_std_concurrency_channel_release(channel));
        assert!(super::actor_channel_handle_from_value(channel).is_none());
        assert!(!super::ACTOR_CHANNELS
            .lock()
            .unwrap()
            .contains_key(&channel_id));
        assert_eq!(unsafe { reml_unbox_i64(Actor_u002Esend(channel, 10)) }, -1);
        assert_eq!(unsafe { reml_unbox_i64(Actor_u002Ereceive(channel)) }, -1);
        assert_eq!(
            unsafe { reml_unbox_i64(Actor_u002Eclose_channel(channel)) },
            -1
        );
        assert!(!super::reml_std_concurrency_channel_release(
            std::ptr::null_mut()
        ));
        assert!(!super::reml_std_concurrency_channel_release(
            std::ptr::dangling_mut::<std::ffi::c_void>()
        ));
        super::reml_std_concurrency_channel_drop(usize::MAX as *mut std::ffi::c_void);
    }
}

#[cfg(test)]
mod metrics_boundary_tests {
    use super::*;
    use crate::{
        inc_ref, net_field_ptr, reml_adt_payload, reml_is_ctor_tag, reml_tuple_get, reml_unbox_i64,
    };

    #[test]
    fn typed_metrics_distinguish_registry_borrows_owned_handles_and_stale_handles() {
        let endpoints = crate::reml_std_concurrency_channel_bounded(1);
        let receiver = unsafe { reml_tuple_get(endpoints, 1) };
        let source = concurrency_channel_abi::receiver_view(receiver)
            .unwrap()
            .metrics_source();
        let subscription = concurrency_channel_abi::receiver_view(receiver)
            .unwrap()
            .subscribe_metrics(MetricOptions::default())
            .unwrap();
        let metrics = typed_actor_channel_metrics_owner(source.clone(), subscription);
        assert!(matches!(
            actor_channel_metrics_source_from_value(metrics),
            Some(RuntimeActorChannelMetricsSource::Typed { .. })
        ));
        assert_eq!(source.strong_count(), 2);
        unsafe { inc_ref(metrics) };
        assert!(release_actor_channel_metrics_handle(metrics));
        assert!(actor_channel_metrics_source_from_value(metrics).is_some());
        let snapshot = reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
        assert!(unsafe { reml_is_ctor_tag(snapshot, 0) });
        let payload = unsafe { reml_adt_payload(snapshot) };
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(payload, 0)) }, 0);
        unsafe {
            dec_ref(snapshot);
            dec_ref(endpoints);
        }
        assert!(source.upgrade().is_none());
        let stale = reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
        assert!(unsafe { reml_is_ctor_tag(stale, 1) });
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(reml_adt_payload(stale), 0), 8) });
        unsafe {
            dec_ref(stale);
        }
        assert!(release_actor_channel_metrics_handle(metrics));
        assert!(!release_actor_channel_metrics_handle(metrics));
        assert!(actor_channel_metrics_source_from_value(metrics).is_none());
    }

    #[test]
    fn legacy_metrics_retain_four_fields_at_the_typed_snapshot_entry_point() {
        let codec = crate::parse::ffi::reml_string_t {
            data: b"identity".as_ptr(),
            length: 8,
        };
        let result = reml_runtime_actor_create_channel(1, codec);
        assert!(unsafe { reml_is_ctor_tag(result, 0) });
        let channel = unsafe { reml_adt_payload(result) };
        // The registry owns the legacy token without native reference counting. Detach it during wrapper cleanup.
        unsafe {
            (*(result as *mut crate::RemlAdt)).payload = std::ptr::null_mut();
        }
        let sent = reml_runtime_actor_send(channel, 23);
        assert_eq!(unsafe { reml_unbox_i64(sent) }, 0);
        let token = next_actor_channel_metrics_token().unwrap();
        ACTOR_CHANNEL_METRICS_HANDLES.lock().unwrap().insert(
            token,
            RuntimeActorChannelMetricsHandle {
                magic: ACTOR_CHANNEL_METRICS_HANDLE_MAGIC,
                source: RuntimeActorChannelMetricsSource::Legacy(
                    actor_channel_handle_from_value(channel).unwrap(),
                ),
            },
        );
        let metrics = token as *mut c_void;
        let snapshot = reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
        assert!(unsafe { reml_is_ctor_tag(snapshot, 0) });
        let payload = unsafe { reml_adt_payload(snapshot) };
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(payload, 0)) }, 1);
        assert_eq!(
            unsafe { (*(payload as *const crate::RemlRecord)).field_count },
            4
        );
        assert!(release_actor_channel_handle(channel));
        let stale = reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
        assert!(unsafe { reml_is_ctor_tag(stale, 1) });
        assert!(unsafe { reml_is_ctor_tag(net_field_ptr(reml_adt_payload(stale), 0), 8) });
        assert!(release_actor_channel_metrics_handle(metrics));
        unsafe {
            dec_ref(sent);
            dec_ref(snapshot);
            dec_ref(stale);
            dec_ref(result);
        }
    }
}
