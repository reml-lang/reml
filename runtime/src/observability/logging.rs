//! Bounded deterministic structured logging provider for `std.observability.log`.

use crate::collections_map_abi::{runtime_map_entries, runtime_map_insert_owned_local};
use crate::{
    config_string_from_value, inc_ref, p50_errors_record_fields, reml_adt_new, runtime_box_string,
    runtime_json_from_value, runtime_json_value, runtime_owned_record, Map_u002Eempty_map,
};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use super::logging_value::redact_field;
pub use super::logging_value::{
    error, event, field, LogBackpressure, LogBackpressureReason, LogError, LogEvent, LogLevel,
    MAX_EVENT_BYTES, MAX_FIELDS, MAX_FIELD_KEY_BYTES, MAX_FIELD_VALUE_BYTES, MAX_JSON_DEPTH,
    MAX_MESSAGE_BYTES,
};

pub const MAX_PENDING_EVENTS: usize = 1_024;
pub const MAX_PENDING_BYTES: usize = 1_048_576;
pub const MAX_PRODUCERS: usize = 64;

#[derive(Default)]
struct LogState {
    pending: VecDeque<Vec<u8>>,
    pending_bytes: usize,
    accepted: u64,
    delivered: Vec<Vec<u8>>,
    #[cfg(test)]
    fail_next_delivery: bool,
}

impl LogState {
    fn enqueue(&mut self, payload: Vec<u8>) -> Result<(), LogError> {
        if self.pending.len() == MAX_PENDING_EVENTS {
            return Err(pressure(
                LogBackpressureReason::QueueCount,
                self.pending.len(),
                MAX_PENDING_EVENTS,
            ));
        }
        if self.pending_bytes.saturating_add(payload.len()) > MAX_PENDING_BYTES {
            return Err(pressure(
                LogBackpressureReason::QueueBytes,
                self.pending_bytes,
                MAX_PENDING_BYTES,
            ));
        }
        self.accepted = self
            .accepted
            .checked_add(1)
            .ok_or_else(|| LogError::Internal("observe.queue.sequence_exhausted".into()))?;
        self.pending_bytes += payload.len();
        self.pending.push_back(payload);
        Ok(())
    }

    fn remaining(&self, accepted_at_start: u64) -> u64 {
        let confirmed = self.accepted - self.pending.len() as u64;
        accepted_at_start.saturating_sub(confirmed)
    }

    fn deliver_front(&mut self) -> Result<(), LogError> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_next_delivery) {
            return Err(LogError::SinkFailed("observe.sink.delivery".into()));
        }
        let payload = self
            .pending
            .pop_front()
            .ok_or_else(|| LogError::Internal("observe.queue.front.missing".into()))?;
        self.pending_bytes -= payload.len();
        self.delivered.push(payload);
        Ok(())
    }
}

static STATE: LazyLock<Mutex<LogState>> = LazyLock::new(|| Mutex::new(LogState::default()));
static ACTIVE_PRODUCERS: AtomicUsize = AtomicUsize::new(0);

fn pressure(reason: LogBackpressureReason, used: usize, limit: usize) -> LogError {
    LogError::Backpressure(LogBackpressure {
        reason,
        used: used as u64,
        limit: limit as u64,
    })
}

struct ProducerGuard<'a>(&'a AtomicUsize);

impl<'a> ProducerGuard<'a> {
    fn enter(active: &'a AtomicUsize) -> Result<Self, LogError> {
        let accepted = active.fetch_update(Ordering::AcqRel, Ordering::Acquire, |active| {
            (active < MAX_PRODUCERS).then_some(active + 1)
        });
        accepted
            .map(|_| Self(active))
            .map_err(|used| pressure(LogBackpressureReason::Producers, used, MAX_PRODUCERS))
    }
}

impl Drop for ProducerGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

pub fn emit(event: &LogEvent) -> Result<(), LogError> {
    #[cfg(target_family = "wasm")]
    return Err(LogError::SinkFailed("observe.host.unavailable".into()));

    #[cfg(not(target_family = "wasm"))]
    {
        let _producer = ProducerGuard::enter(&ACTIVE_PRODUCERS)?;
        let encoded = super::logging_value::encode_for_queue(event)?;
        lock_state()?.enqueue(encoded)
    }
}

pub fn debug(message: impl Into<String>) -> Result<(), LogError> {
    emit(&event(LogLevel::Debug, message)?)
}

pub fn info(message: impl Into<String>) -> Result<(), LogError> {
    emit(&event(LogLevel::Info, message)?)
}

pub fn warn(message: impl Into<String>) -> Result<(), LogError> {
    emit(&event(LogLevel::Warn, message)?)
}

pub fn flush_while(mut deadline_open: impl FnMut() -> bool) -> Result<(), LogError> {
    #[cfg(target_family = "wasm")]
    return Err(LogError::SinkFailed("observe.host.unavailable".into()));

    #[cfg(not(target_family = "wasm"))]
    {
        let accepted_at_start = lock_state()?.accepted;
        while lock_state()?.remaining(accepted_at_start) > 0 {
            let open = deadline_open();
            let mut state = lock_state()?;
            let remaining = state.remaining(accepted_at_start);
            if remaining == 0 {
                break;
            }
            if !open {
                return Err(LogError::DeadlineExpired(remaining));
            }
            state.deliver_front()?;
        }
        Ok(())
    }
}

fn lock_state() -> Result<std::sync::MutexGuard<'static, LogState>, LogError> {
    STATE
        .lock()
        .map_err(|_| LogError::Internal("observe.queue.poisoned".into()))
}

fn log_json_fields(value: *mut c_void) -> Option<BTreeMap<String, Value>> {
    unsafe { runtime_map_entries(value) }?
        .into_iter()
        .map(|(key, value)| {
            let key = unsafe { config_string_from_value(key) }.ok().flatten()?;
            let value = unsafe { runtime_json_from_value(value) }?;
            Some((key, value.as_serde().clone()))
        })
        .collect()
}

fn owned_log_json_fields(fields: BTreeMap<String, Value>) -> *mut c_void {
    let mut map = unsafe { Map_u002Eempty_map() };
    for (key, value) in fields {
        let value = runtime_json_value(crate::data::json::Json::from_serde(value));
        map = unsafe { runtime_map_insert_owned_local(map, runtime_box_string(&key), value) };
    }
    map
}

fn event_owner(value: LogEvent, owned_diagnostic: *mut c_void) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            reml_adt_new(value.level as i32, std::ptr::null_mut()),
            runtime_box_string(&value.message),
            owned_log_json_fields(value.fields),
            owned_diagnostic,
        ])
    }
}

fn event_from_record(value: *mut c_void) -> Result<(LogEvent, *mut c_void), LogError> {
    let invalid = || LogError::InvalidEvent("observe.event.type".into());
    let fields = unsafe { p50_errors_record_fields(value, 4) }.ok_or_else(invalid)?;
    let message = unsafe { config_string_from_value(fields[1]) }
        .ok()
        .flatten()
        .ok_or_else(invalid)?;
    let diagnostic = fields[3];
    let diagnostic_json = if diagnostic.is_null() {
        None
    } else {
        Some(project_diagnostic(diagnostic)?)
    };
    let event = LogEvent {
        level: level_from_value(fields[0])?,
        message,
        fields: log_json_fields(fields[2]).ok_or_else(invalid)?,
        diagnostic: diagnostic_json,
    };
    Ok((event, diagnostic))
}

fn project_diagnostic(source: *mut c_void) -> Result<Value, LogError> {
    let invalid = || LogError::InvalidEvent("observe.diagnostic.type".into());
    let fields = unsafe { p50_errors_record_fields(source, 23) }.ok_or_else(invalid)?;
    let string =
        |index: usize| unsafe { config_string_from_value(fields[index]) }.map_err(|_| invalid());
    let audit = unsafe { p50_errors_record_fields(fields[21], 4) };
    let metadata = audit
        .as_ref()
        .map(|audit| log_json_fields(audit[3]).ok_or_else(invalid))
        .transpose()?;
    Ok(serde_json::json!({
        "code": string(7)?,
        "message": string(2)?.ok_or_else(invalid)?,
        "extensions": log_json_fields(fields[19]).ok_or_else(invalid)?,
        "audit_metadata": log_json_fields(fields[20]).ok_or_else(invalid)?,
        "audit": metadata.map(|fields| serde_json::json!({"metadata": fields})),
    }))
}

fn sanitized_diagnostic(source: *mut c_void) -> Result<*mut c_void, LogError> {
    let invalid = || LogError::InvalidEvent("observe.diagnostic.type".into());
    let mut fields = unsafe { p50_errors_record_fields(source, 23) }.ok_or_else(invalid)?;
    let mut audit = unsafe { p50_errors_record_fields(fields[21], 4) };
    let redact_map = |value: *mut c_void| {
        let map = log_json_fields(value).ok_or_else(invalid)?;
        Ok::<_, LogError>(
            map.into_iter()
                .map(|(key, value)| {
                    let value = redact_field(&key, value);
                    (key, value)
                })
                .collect::<BTreeMap<_, _>>(),
        )
    };
    let extensions = redact_map(fields[19])?;
    let metadata = redact_map(fields[20])?;
    let audit_metadata = audit
        .as_ref()
        .map(|audit| redact_map(audit[3]))
        .transpose()?;
    unsafe {
        fields[19] = owned_log_json_fields(extensions);
        fields[20] = owned_log_json_fields(metadata);
        if let Some((audit, metadata)) = audit.as_mut().zip(audit_metadata) {
            audit[3] = owned_log_json_fields(metadata);
            for &value in &audit[..3] {
                inc_ref(value);
            }
            fields[21] = runtime_owned_record(std::mem::take(audit));
        } else {
            inc_ref(fields[21]);
        }
        for &value in fields[..19].iter().chain(&fields[22..]) {
            inc_ref(value);
        }
        Ok(runtime_owned_record(fields))
    }
}

fn error_owner(error: LogError, legacy_pressure: bool) -> *mut c_void {
    let (tag, payload) = match error {
        LogError::InvalidEvent(value) => (0, unsafe { super::super::runtime_box_string(&value) }),
        LogError::InvalidField(value) => (1, unsafe { super::super::runtime_box_string(&value) }),
        LogError::LimitExceeded(value) => (2, unsafe { super::super::runtime_box_string(&value) }),
        LogError::SerializationFailed(value) => {
            (3, unsafe { super::super::runtime_box_string(&value) })
        }
        LogError::Backpressure(pressure) => {
            let payload = if legacy_pressure {
                let count = if pressure.reason == LogBackpressureReason::QueueBytes {
                    lock_state().map_or(0, |state| state.pending.len() as u64)
                } else {
                    pressure.used
                };
                unsafe { super::super::reml_box_i64(count as i64) }
            } else {
                unsafe {
                    runtime_owned_record(vec![
                        super::super::reml_box_i64(pressure.limit as i64),
                        reml_adt_new(pressure.reason as i32, std::ptr::null_mut()),
                        super::super::reml_box_i64(pressure.used as i64),
                    ])
                }
            };
            (4, payload)
        }
        LogError::SinkFailed(value) => (5, unsafe { super::super::runtime_box_string(&value) }),
        LogError::DeadlineExpired(value) => {
            (6, unsafe { super::super::reml_box_i64(value as i64) })
        }
        LogError::Internal(value) => (7, unsafe { super::super::runtime_box_string(&value) }),
    };
    let error = unsafe { super::super::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { super::super::dec_ref(payload) };
    }
    error
}

fn result_owner(result: Result<*mut c_void, LogError>) -> *mut c_void {
    result_with_abi(result, false)
}

fn result_with_abi(result: Result<*mut c_void, LogError>, legacy_pressure: bool) -> *mut c_void {
    match result {
        Ok(value) => unsafe { super::super::reml_result_ok_payload(value) },
        Err(error) => unsafe {
            super::super::reml_result_err_payload(error_owner(error, legacy_pressure))
        },
    }
}

fn unit_result(result: Result<(), LogError>) -> *mut c_void {
    result_owner(result.map(|()| std::ptr::null_mut()))
}

fn message_from_abi(value: super::super::RuntimeAbiString) -> Result<String, LogError> {
    super::super::runtime_abi_string_from_abi_allow_empty(value)
        .ok_or_else(|| LogError::InvalidEvent("observe.message.type".into()))
}

fn level_from_value(value: *mut c_void) -> Result<LogLevel, LogError> {
    [
        LogLevel::Debug,
        LogLevel::Info,
        LogLevel::Warn,
        LogLevel::Error,
    ]
    .into_iter()
    .enumerate()
    .find_map(|(tag, level)| unsafe {
        super::super::reml_is_ctor_tag(value, tag as i32).then_some(level)
    })
    .ok_or_else(|| LogError::InvalidEvent("observe.level.type".into()))
}

#[export_name = "reml_std_observability_log_event_v1"]
pub extern "C" fn event_v1(
    level: *mut c_void,
    message: super::super::RuntimeAbiString,
) -> *mut c_void {
    result_owner((|| {
        let event = event(level_from_value(level)?, message_from_abi(message)?)?;
        Ok(event_owner(event, std::ptr::null_mut()))
    })())
}

#[export_name = "reml_std_observability_log_field_v1"]
pub extern "C" fn field_v1(
    source: *mut c_void,
    key: super::super::RuntimeAbiString,
    value: *mut c_void,
) -> *mut c_void {
    result_owner((|| {
        let (source, diagnostic) = event_from_record(source)?;
        let key = message_from_abi(key)
            .map_err(|_| LogError::InvalidField("observe.field.key.type".into()))?;
        let value = unsafe { super::super::runtime_json_from_value(value) }
            .ok_or_else(|| LogError::SerializationFailed("observe.field.value.type".into()))?;
        let next = field(&source, &key, value.as_serde().clone())?;
        unsafe { inc_ref(diagnostic) };
        Ok(event_owner(next, diagnostic))
    })())
}

#[export_name = "reml_std_observability_log_error_v1"]
pub extern "C" fn error_v1(source: *mut c_void, diagnostic: *mut c_void) -> *mut c_void {
    result_owner((|| {
        let (source, _) = event_from_record(source)?;
        let next = error(&source, project_diagnostic(diagnostic)?)?;
        Ok(event_owner(next, sanitized_diagnostic(diagnostic)?))
    })())
}

#[export_name = "reml_std_observability_log_emit_v1"]
pub extern "C" fn emit_v1(source: *mut c_void) -> *mut c_void {
    result_with_abi(emit_record(source), true)
}

#[export_name = "reml_std_observability_log_emit_v2"]
pub extern "C" fn emit_v2(source: *mut c_void) -> *mut c_void {
    result_owner(emit_record(source))
}

fn emit_record(source: *mut c_void) -> Result<*mut c_void, LogError> {
    event_from_record(source)
        .and_then(|(event, _)| emit(&event))
        .map(|()| std::ptr::null_mut())
}

fn convenience(
    level: LogLevel,
    message: super::super::RuntimeAbiString,
    legacy_pressure: bool,
) -> *mut c_void {
    let result = message_from_abi(message)
        .and_then(|message| event(level, message))
        .and_then(|event| emit(&event))
        .map(|()| std::ptr::null_mut());
    result_with_abi(result, legacy_pressure)
}

#[export_name = "reml_std_observability_log_debug_v1"]
pub extern "C" fn debug_v1(message: super::super::RuntimeAbiString) -> *mut c_void {
    convenience(LogLevel::Debug, message, true)
}

#[export_name = "reml_std_observability_log_info_v1"]
pub extern "C" fn info_v1(message: super::super::RuntimeAbiString) -> *mut c_void {
    convenience(LogLevel::Info, message, true)
}

#[export_name = "reml_std_observability_log_warn_v1"]
pub extern "C" fn warn_v1(message: super::super::RuntimeAbiString) -> *mut c_void {
    convenience(LogLevel::Warn, message, true)
}

#[export_name = "reml_std_observability_log_debug_v2"]
pub extern "C" fn debug_v2(message: super::super::RuntimeAbiString) -> *mut c_void {
    convenience(LogLevel::Debug, message, false)
}

#[export_name = "reml_std_observability_log_info_v2"]
pub extern "C" fn info_v2(message: super::super::RuntimeAbiString) -> *mut c_void {
    convenience(LogLevel::Info, message, false)
}

#[export_name = "reml_std_observability_log_warn_v2"]
pub extern "C" fn warn_v2(message: super::super::RuntimeAbiString) -> *mut c_void {
    convenience(LogLevel::Warn, message, false)
}

#[export_name = "reml_std_observability_log_flush_v1"]
pub extern "C" fn flush_v1(deadline: *mut c_void) -> *mut c_void {
    if deadline.is_null() {
        return unit_result(Err(LogError::InvalidEvent(
            "observe.deadline.required".into(),
        )));
    }
    unit_result(flush_while(|| {
        matches!(
            super::super::p50_deadline_gate(deadline),
            super::super::P50DeadlineGate::Open
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: Mutex<()> = Mutex::new(());
        let guard = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *STATE.lock().unwrap() = LogState::default();
        guard
    }

    #[test]
    fn log_builder_is_persistent_and_redacts_secrets_before_storage() {
        let original = event(LogLevel::Info, "hello").unwrap();
        let next = field(&original, "auth.token", Value::String("raw-secret".into())).unwrap();
        assert!(original.fields.is_empty());
        assert_eq!(
            next.fields["auth.token"],
            Value::String("[redacted]".into())
        );
    }

    #[test]
    fn log_limits_accept_boundary_values_and_classify_excess() {
        assert!(event(LogLevel::Info, "x".repeat(MAX_MESSAGE_BYTES)).is_ok());
        assert!(matches!(
            event(LogLevel::Info, "x".repeat(MAX_MESSAGE_BYTES + 1)),
            Err(LogError::LimitExceeded(_))
        ));
        let source = event(LogLevel::Info, "bounded").unwrap();
        assert!(field(&source, &"k".repeat(MAX_FIELD_KEY_BYTES), Value::Null).is_ok());
        assert!(matches!(
            field(&source, &"k".repeat(MAX_FIELD_KEY_BYTES + 1), Value::Null),
            Err(LogError::LimitExceeded(_))
        ));
    }

    #[test]
    fn logging_emits_and_flushes_in_fifo_order_and_keeps_failed_entries_for_retry() {
        let _serial = reset();
        info("first").unwrap();
        warn("second").unwrap();
        STATE.lock().unwrap().fail_next_delivery = true;
        assert!(matches!(flush_while(|| true), Err(LogError::SinkFailed(_))));
        assert_eq!(STATE.lock().unwrap().pending.len(), 2);
        flush_while(|| true).unwrap();
        let state = STATE.lock().unwrap();
        assert!(state.pending.is_empty());
        assert!(String::from_utf8_lossy(&state.delivered[0]).contains("first"));
        assert!(String::from_utf8_lossy(&state.delivered[1]).contains("second"));
    }

    #[test]
    fn expired_logging_deadline_leaves_the_queue_intact() {
        let _serial = reset();
        debug("pending").unwrap();
        assert_eq!(flush_while(|| false), Err(LogError::DeadlineExpired(1)));
        assert_eq!(STATE.lock().unwrap().pending.len(), 1);
    }

    #[test]
    fn native_event_record_projects_fields_and_uses_the_same_queue_as_info() {
        let _serial = reset();
        let level = unsafe { reml_adt_new(LogLevel::Info as i32, std::ptr::null_mut()) };
        let message = crate::RuntimeAbiString {
            data: "sample".as_ptr().cast(),
            length: 6,
        };
        let built = event_v1(level, message);
        let original = unsafe { crate::reml_adt_payload(built) };
        let event = event_from_record(original).unwrap().0;
        assert_eq!(event.level, LogLevel::Info);
        assert_eq!(event.message, "sample");
        assert!(event.fields.is_empty());
        assert!(event.diagnostic.is_none());

        let secret = runtime_json_value(crate::data::json::Json::string("sensitive"));
        let changed = field_v1(
            original,
            crate::RuntimeAbiString {
                data: "auth.token".as_ptr().cast(),
                length: 10,
            },
            secret,
        );
        let projected = unsafe { crate::reml_adt_payload(changed) };
        assert_eq!(
            event_from_record(projected).unwrap().0.fields["auth.token"],
            Value::String("[redacted]".into())
        );
        assert!(event_from_record(original).unwrap().0.fields.is_empty());

        let emitted = emit_v1(original);
        let info = info_v1(message);
        unsafe {
            assert!(crate::reml_is_ctor_tag(emitted, crate::RESULT_TAG_OK));
            assert!(crate::reml_is_ctor_tag(info, crate::RESULT_TAG_OK));
        }
        let state = STATE.lock().unwrap();
        assert_eq!(state.pending.len(), 2);
        assert_eq!(state.pending[0], state.pending[1]);
        drop(state);
        for value in [level, built, secret, changed, emitted, info] {
            unsafe { crate::dec_ref(value) };
        }
    }

    #[test]
    fn worker_exit_and_flush_boundaries_preserve_unconfirmed_entries() {
        let _serial = reset();
        for message in ["A", "B", "C"] {
            std::thread::spawn(move || info(message).unwrap())
                .join()
                .unwrap();
        }
        assert!(lock_state().unwrap().delivered.is_empty());
        let mut poll = 0;
        let expired = flush_while(|| {
            poll += 1;
            if poll == 2 {
                std::thread::spawn(|| info("D").unwrap()).join().unwrap();
            }
            poll < 2
        });
        assert_eq!(expired, Err(LogError::DeadlineExpired(2)));
        assert_eq!(lock_state().unwrap().pending.len(), 3);

        lock_state().unwrap().fail_next_delivery = true;
        assert!(matches!(flush_while(|| true), Err(LogError::SinkFailed(_))));
        let state = lock_state().unwrap();
        assert_eq!(state.delivered.len(), 1);
        assert_eq!(state.pending.len(), 3);
        drop(state);

        flush_while(|| true).unwrap();
        let state = lock_state().unwrap();
        assert_eq!(state.pending_bytes, 0);
        let actual = state
            .delivered
            .iter()
            .map(|entry| serde_json::from_slice::<LogEvent>(entry).unwrap().message)
            .collect::<Vec<_>>();
        assert_eq!(actual, ["A", "B", "C", "D"]);
    }

    #[test]
    fn queue_rejections_report_usage_in_the_unit_that_hit_its_limit() {
        let mut queue = LogState::default();
        for _ in 0..MAX_PENDING_EVENTS {
            queue.enqueue(vec![0]).unwrap();
        }
        assert_eq!(
            queue.enqueue(vec![0]),
            Err(pressure(LogBackpressureReason::QueueCount, 1024, 1024))
        );
        assert_eq!(queue.pending_bytes, MAX_PENDING_EVENTS);

        let mut queue = LogState::default();
        for _ in 0..16 {
            queue.enqueue(vec![0; MAX_EVENT_BYTES]).unwrap();
        }
        assert_eq!(
            queue.enqueue(vec![0]),
            Err(pressure(
                LogBackpressureReason::QueueBytes,
                1_048_576,
                1_048_576
            ))
        );
        assert_eq!(queue.pending.len(), 16);

        let producers = AtomicUsize::new(0);
        let mut guards = (0..MAX_PRODUCERS)
            .map(|_| ProducerGuard::enter(&producers).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            ProducerGuard::enter(&producers).err(),
            Some(pressure(LogBackpressureReason::Producers, 64, 64))
        );
        guards.pop();
        assert!(ProducerGuard::enter(&producers).is_ok());
    }

    #[test]
    fn canonical_json_counts_escaped_bytes_after_normalization_and_redaction() {
        use serde_json::json;
        let _serial = reset();
        let event = event(LogLevel::Info, "opaque-value").unwrap();
        let event = field(&event, "Count", json!(1)).unwrap();
        let event = field(&event, "COUNT", json!(2)).unwrap();
        let event = field(&event, "REQUEST.api_key", json!("opaque-value")).unwrap();
        let event = field(&event, "API_KEYRING", json!("visible")).unwrap();
        let event = field(&event, "headers", json!([{"Authorization":"opaque-value"}])).unwrap();
        let event = error(
            &event,
            json!({
                "message": "opaque-value",
                "extensions": {"Secret": "opaque-value"},
                "audit_metadata": {"nested": [{"X-API-Key":"opaque-value"}]},
            }),
        )
        .unwrap();
        let exact = format!("{}é\n", "a".repeat(4090));
        let event = field(&event, "sized", json!(exact)).unwrap();
        assert!(matches!(
            field(&event, "sized", json!(exact + "!")),
            Err(LogError::LimitExceeded(code)) if code == "observe.field.value.bytes"
        ));
        assert_eq!(
            serde_json::to_vec(&event.fields["sized"]).unwrap().len(),
            4096
        );
        emit(&event).unwrap();
        let state = lock_state().unwrap();
        let payload = state.pending.front().unwrap();
        assert_eq!(payload.len(), state.pending_bytes);
        assert_eq!(
            *payload,
            serde_json::to_vec(&serde_json::to_value(&event).unwrap()).unwrap()
        );
        let actual: Value = serde_json::from_slice(payload).unwrap();
        assert_eq!(actual["fields"]["count"], 2);
        assert_eq!(actual["fields"]["request.api_key"], "[redacted]");
        assert_eq!(actual["fields"]["api_keyring"], "visible");
        assert_eq!(
            actual["fields"]["headers"][0]["Authorization"],
            "[redacted]"
        );
        assert_eq!(actual["diagnostic"]["extensions"]["Secret"], "[redacted]");
        assert_eq!(
            actual["diagnostic"]["audit_metadata"]["nested"][0]["X-API-Key"],
            "[redacted]"
        );
        assert_eq!(actual["diagnostic"]["message"], "opaque-value");
        assert_eq!(actual["message"], "opaque-value");
    }
}
