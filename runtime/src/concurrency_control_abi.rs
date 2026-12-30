//! Ownership of deadline and cancellation state, borrowed views, and checks.
use super::{
    p50_foreign_payload, p50_receive_error, reml_adt_payload, reml_foreign_owner_new,
    reml_get_type_tag, reml_std_concurrency_task_cancel_token_is_cancelled_handle, REML_TAG_ADT,
    REML_TAG_INT,
};
use crate::time::{monotonic_clock_snapshot, ClockProvider, Instant as ClockInstant};
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Weak,
    },
    time::{Duration as StdDuration, Instant},
};

const P50_DEADLINE_MAGIC: u64 = 0x5245_4d4c_444c_494e;
const P50_CANCELLATION_MAGIC: u64 = 0x5245_4d4c_4341_4e43;

struct RuntimeP50Deadline {
    magic: u64,
    expires_at: Instant,
    monotonic_expiration: Option<MonotonicExpiration>,
}

struct MonotonicExpiration {
    instant: ClockInstant,
    origin: Weak<dyn ClockProvider>,
}

impl MonotonicExpiration {
    fn belongs_to(&self, provider: &Arc<dyn ClockProvider>) -> bool {
        self.origin.ptr_eq(&Arc::downgrade(provider))
    }
}

struct RuntimeP50Cancellation {
    magic: u64,
    cancelled: Arc<AtomicBool>,
}

pub(crate) enum P50DeadlineGate {
    Open,
    Expired,
    Invalid,
}

extern "C" fn release_p50_cancellation(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Cancellation) });
    }
}

extern "C" fn release_p50_deadline(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeP50Deadline) });
    }
}

pub(super) fn p50_deadline_from_value(value: *mut c_void) -> Option<DeadlineView<'static>> {
    let value = if !value.is_null() && unsafe { reml_get_type_tag(value) } == REML_TAG_ADT {
        unsafe { reml_adt_payload(value) }
    } else {
        value
    };
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Deadline;
    (unsafe { (*payload).magic } == P50_DEADLINE_MAGIC).then(|| DeadlineView {
        deadline: unsafe { &*payload },
    })
}

pub(super) fn p50_cancellation_from_value(value: *mut c_void) -> Option<CancellationView<'static>> {
    let payload = p50_foreign_payload(value)? as *mut RuntimeP50Cancellation;
    (unsafe { (*payload).magic } == P50_CANCELLATION_MAGIC).then(|| CancellationView {
        token: unsafe { &*payload },
    })
}

pub(super) fn p50_cancellation_owner(cancelled: Arc<AtomicBool>) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Cancellation {
        magic: P50_CANCELLATION_MAGIC,
        cancelled,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_cancellation as *mut c_void) }
}

pub(crate) fn p50_deadline_gate(deadline: *mut c_void) -> P50DeadlineGate {
    if deadline.is_null() {
        return P50DeadlineGate::Open;
    }
    let Some(deadline) = p50_deadline_from_value(deadline) else {
        return P50DeadlineGate::Invalid;
    };
    let expired = match deadline.deadline.monotonic_expiration.as_ref() {
        None => Instant::now() >= deadline.expires_at(),
        Some(expiration) => {
            let Ok((provider, now)) = monotonic_clock_snapshot() else {
                return P50DeadlineGate::Invalid;
            };
            if !expiration.belongs_to(&provider) {
                return P50DeadlineGate::Invalid;
            }
            now >= expiration.instant
        }
    };
    if expired {
        P50DeadlineGate::Expired
    } else {
        P50DeadlineGate::Open
    }
}

pub(crate) fn p50_deadline_owner(after: StdDuration) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Deadline {
        magic: P50_DEADLINE_MAGIC,
        expires_at: Instant::now() + after,
        monotonic_expiration: None,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_deadline as *mut c_void) }
}

pub(crate) fn p50_monotonic_deadline_owner(
    expires_at: ClockInstant,
    after: StdDuration,
    provider: &Arc<dyn ClockProvider>,
) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeP50Deadline {
        magic: P50_DEADLINE_MAGIC,
        expires_at: Instant::now() + after,
        monotonic_expiration: Some(MonotonicExpiration {
            instant: expires_at,
            origin: Arc::downgrade(provider),
        }),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_deadline as *mut c_void) }
}

pub(crate) fn p50_monotonic_deadline_instant(
    deadline: *mut c_void,
    provider: &Arc<dyn ClockProvider>,
) -> Option<ClockInstant> {
    let expires = p50_deadline_from_value(deadline)?
        .deadline
        .monotonic_expiration
        .as_ref()?;
    expires.belongs_to(provider).then_some(expires.instant)
}

pub(super) fn p50_cancellation_requested(value: *mut c_void) -> bool {
    if let Some(cancellation) = p50_cancellation_from_value(value) {
        return cancellation.is_cancelled();
    }
    !value.is_null()
        && unsafe { reml_get_type_tag(value) } == REML_TAG_INT
        && unsafe { reml_std_concurrency_task_cancel_token_is_cancelled_handle(value) } != 0
}

/// 待機を打ち切るべきかを返す。明示された `Cancellation` に加え、実行中のタスクへの取消しも見る。
pub(super) fn p50_wait_cancelled(cancellation: *mut c_void) -> bool {
    p50_cancellation_requested(cancellation) || current_task_cancelled()
}

/// 実行中のタスクが取り消されたかを返す。タスクの外と後始末の実行中は偽になる。
pub(super) fn current_task_cancelled() -> bool {
    unsafe extern "C" {
        fn reml_native_task_cancel_requested_v1() -> bool;
    }
    unsafe { reml_native_task_cancel_requested_v1() }
}

/// 現在のスレッドがタスクを実行中かを返す。
pub(super) fn runs_task() -> bool {
    unsafe extern "C" {
        fn reml_native_task_is_running_v1() -> bool;
    }
    unsafe { reml_native_task_is_running_v1() }
}

pub(super) fn p50_sync_deadline_error(
    deadline: *mut c_void,
    operation: &str,
) -> Option<*mut c_void> {
    match p50_deadline_gate(deadline) {
        P50DeadlineGate::Open => None,
        P50DeadlineGate::Expired => {
            Some(unsafe { p50_receive_error(2, &format!("{operation} deadline expired")) })
        }
        P50DeadlineGate::Invalid => {
            Some(unsafe { p50_receive_error(4, &format!("invalid {operation} deadline")) })
        }
    }
}

pub(super) struct DeadlineView<'a> {
    deadline: &'a RuntimeP50Deadline,
}
impl DeadlineView<'_> {
    pub(super) fn expires_at(&self) -> Instant {
        self.deadline.expires_at
    }
}
pub(super) struct CancellationView<'a> {
    token: &'a RuntimeP50Cancellation,
}
impl CancellationView<'_> {
    pub(super) fn is_cancelled(&self) -> bool {
        self.token.cancelled.load(Ordering::Acquire)
    }

    pub(super) fn shared_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.token.cancelled)
    }
}
