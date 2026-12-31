//! Checked arithmetic and the monotonic deadline ABI for portable `std.time`.

use std::cmp::Ordering;
use std::ffi::{c_int, c_void};
use std::sync::Arc;

use super::{
    carrier, instant_now, monotonic_clock_snapshot, now, sleep_deadline, ClockProvider, Duration,
    Instant, TimeError, TimeResult, Timestamp, WaitOutcome,
};
use crate::text::Str;

const NANOS_PER_SECOND: i128 = 1_000_000_000;
const TIMER_MAGIC: u64 = 0x5245_4D4C_5449_4D52;

struct TimerOwner {
    _magic: u64,
    _interval: Duration,
    _next_deadline: Instant,
}

extern "C" fn release_timer(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut TimerOwner) });
    }
}

fn timer_owner(interval: Duration, next_deadline: Instant) -> *mut c_void {
    let payload = Box::into_raw(Box::new(TimerOwner {
        _magic: TIMER_MAGIC,
        _interval: interval,
        _next_deadline: next_deadline,
    })) as *mut c_void;
    unsafe { crate::reml_foreign_owner_new(payload, release_timer as *mut c_void) }
}

#[cfg(test)]
fn timer_from_abi(value: *mut c_void) -> Option<&'static TimerOwner> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *mut TimerOwner;
    (!payload.is_null() && unsafe { (*payload)._magic } == TIMER_MAGIC)
        .then(|| unsafe { &*payload })
}

fn duration_from_abi(value: *mut c_void) -> TimeResult<Duration> {
    unsafe { carrier::duration_from_record(value) }
}

fn instant_from_abi(value: *mut c_void) -> TimeResult<Instant> {
    unsafe { carrier::instant_from_record(value) }
}

fn timestamp_from_abi(value: *mut c_void) -> TimeResult<Timestamp> {
    unsafe { carrier::timestamp_from_record(value) }
}

fn result(value: TimeResult<*mut c_void>) -> *mut c_void {
    unsafe {
        match value {
            Ok(value) => crate::reml_result_ok_payload(value),
            Err(error) => crate::reml_result_err_payload(carrier::error_into_record(error)),
        }
    }
}

fn unit_result(value: TimeResult<()>) -> *mut c_void {
    result(value.map(|()| std::ptr::null_mut()))
}

fn cancellation_gate(cancellation: *mut c_void, operation: &str) -> Option<*mut c_void> {
    if crate::p50_cancellation_from_value(cancellation).is_none() {
        return Some(unsafe {
            crate::p50_receive_error(4, &format!("{operation} requires a valid Cancellation"))
        });
    }
    crate::p50_cancellation_requested(cancellation)
        .then(|| unsafe { crate::p50_receive_error(1, &format!("{operation} cancelled")) })
}

/// Gets an owned `Instant` from the active monotonic clock provider.
#[export_name = "reml_std_time_instant_now_v1"]
pub extern "C" fn instant_now_v1() -> *mut c_void {
    result(instant_now().map(carrier::instant_into_record))
}

/// Gets an owned `Timestamp` from the active wall-clock provider.
#[export_name = "reml_std_time_now"]
pub extern "C" fn now_v1() -> *mut c_void {
    result(now().map(carrier::timestamp_into_record))
}

/// Uses the active clock and the same typed carrier for the Time effect.
#[no_mangle]
pub extern "C" fn reml_runtime_time_effect_now(monotonic: c_int) -> *mut c_void {
    if monotonic == 0 {
        now_v1()
    } else {
        instant_now_v1()
    }
}

/// Builds an owned, normalized duration from integer seconds.
#[export_name = "reml_std_time_duration_seconds"]
pub extern "C" fn duration_seconds(value: i64) -> *mut c_void {
    carrier::duration_into_record(Duration::from_seconds(value))
}

/// Builds an owned duration from integer milliseconds using floor normalization for negative values.
#[export_name = "reml_std_time_duration_from_millis"]
pub extern "C" fn duration_from_millis(value: i64) -> *mut c_void {
    carrier::duration_into_record(Duration::from_millis(value))
}

fn diagnostic_result(value: TimeResult<*mut c_void>) -> *mut c_void {
    unsafe {
        match value {
            Ok(value) => crate::reml_result_ok_payload(value),
            Err(error) => {
                crate::reml_result_err_payload(carrier::error_into_diagnostic_record(error))
            }
        }
    }
}

/// Formats a timestamp as an owned string using the specified time format.
#[export_name = "reml_std_time_format_v1"]
pub extern "C" fn format_v1(timestamp: *mut c_void, format: *mut c_void) -> *mut c_void {
    diagnostic_result((|| {
        let timestamp = timestamp_from_abi(timestamp)?;
        let format = unsafe { carrier::time_format_from_value(format) }?;
        super::format(timestamp, &format)
            .map(|text| unsafe { crate::runtime_box_string(text.as_str()) })
    })())
}

/// Parses borrowed UTF-8 text into a timestamp using the specified time format.
#[export_name = "reml_std_time_parse_v1"]
pub unsafe extern "C" fn parse_v1(
    text: crate::parse::ffi::reml_string_t,
    format: *mut c_void,
) -> *mut c_void {
    diagnostic_result((|| {
        if text.length < 0 || (text.data.is_null() && text.length != 0) {
            return Err(TimeError::invalid_format("invalid time parse string"));
        }
        let bytes = if text.length == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(text.data, text.length as usize) }
        };
        let text = std::str::from_utf8(bytes)
            .map_err(|_| TimeError::invalid_format("time parse string is not UTF-8"))?;
        let format = unsafe { carrier::time_format_from_value(format) }?;
        super::parse(&Str::from(text), &format).map(carrier::timestamp_into_record)
    })())
}

/// Applies the difference between the source and destination offsets to a wall-clock timestamp with range checking.
#[export_name = "reml_std_time_convert_timezone_v1"]
pub extern "C" fn convert_timezone_v1(
    timestamp: *mut c_void,
    from: *mut c_void,
    to: *mut c_void,
) -> *mut c_void {
    result((|| {
        let timestamp = timestamp_from_abi(timestamp)?;
        let from = unsafe { carrier::timezone_from_record(from) }?;
        let to = unsafe { carrier::timezone_from_record(to) }?;
        super::convert_timezone(timestamp, from, to).map(carrier::timestamp_into_record)
    })())
}

/// Waits on the active provider and respects explicit cancellation.
#[export_name = "reml_std_time_sleep_v1"]
pub extern "C" fn sleep_v1(duration: *mut c_void, cancellation: *mut c_void) -> *mut c_void {
    wait_with_cancellation("time sleep", cancellation, || {
        duration_from_abi(duration).and_then(sleep_deadline)
    })
}

/// Waits until the deadline on the active provider.
#[export_name = "reml_std_time_sleep_until_v1"]
pub extern "C" fn sleep_until_v1(deadline: *mut c_void, cancellation: *mut c_void) -> *mut c_void {
    wait_with_cancellation("time sleep_until", cancellation, || {
        deadline_snapshot(deadline).map(|(provider, _, expires_at)| (provider, expires_at))
    })
}

fn wait_with_cancellation(
    operation: &str,
    cancellation: *mut c_void,
    resolve_deadline: impl FnOnce() -> TimeResult<(Arc<dyn ClockProvider>, Instant)>,
) -> *mut c_void {
    if let Some(error) = cancellation_gate(cancellation, operation) {
        return error;
    }
    let outcome = resolve_deadline().and_then(|(provider, deadline)| {
        let waiting = crate::runtime::async_scheduler::PolledWait::default();
        provider.wait_until(deadline, &|| {
            waiting.check();
            crate::p50_wait_cancelled(cancellation)
        })
    });
    match outcome {
        Ok(WaitOutcome::Completed) => unsafe {
            crate::reml_result_ok_payload(std::ptr::null_mut())
        },
        Ok(WaitOutcome::Cancelled) => unsafe {
            crate::p50_receive_error(1, &format!("{operation} cancelled"))
        },
        Err(error) => unsafe {
            let result = crate::async_error_abi::p50_timer_provider_error(
                &format!("{operation}: {}", error.message()),
                error.message(),
            );
            carrier::attach_time_diagnostic(crate::reml_adt_payload(result), error);
            result
        },
    }
}

/// Creates a detached fixture with the existing `std.testing.fixture.FakeClock` identity.
#[export_name = "reml_std_time_testing_fake_clock_v1"]
pub extern "C" fn testing_fake_clock_v1(start: *mut c_void) -> *mut c_void {
    result((|| {
        let start = instant_from_abi(start)?;
        let nanos = i64::try_from(start.total_nanoseconds())
            .map_err(|_| TimeError::time_overflow("fake clock start is out of range"))?;
        Ok(crate::testing::time_fake_clock(nanos))
    })())
}

/// Advances a detached fake clock without letting it move backward.
#[export_name = "reml_std_time_testing_advance_v1"]
pub extern "C" fn testing_advance_v1(clock: *mut c_void, duration: *mut c_void) -> *mut c_void {
    unit_result((|| {
        let duration = duration_from_abi(duration)?;
        let nanos = i64::try_from(duration.total_nanoseconds())
            .map_err(|_| TimeError::time_overflow("fake clock advance is out of range"))?;
        crate::testing::time_advance_fake_clock(clock, nanos).map_err(TimeError::invalid_format)
    })())
}

/// Creates an owned timer with a positive interval.
#[export_name = "reml_std_time_timer_v1"]
pub extern "C" fn timer_v1(interval: *mut c_void) -> *mut c_void {
    result((|| {
        let interval = duration_from_abi(interval)?;
        if interval.is_negative() || interval.is_zero() {
            return Err(TimeError::time_overflow(
                "timer interval must be a positive duration",
            ));
        }
        let next_deadline = instant_now()?.checked_add_duration(interval)?;
        Ok(timer_owner(interval, next_deadline))
    })())
}

/// Adds a `Duration` to an `Instant` with overflow checking.
#[export_name = "reml_std_time_add_v1"]
pub extern "C" fn add_v1(instant: *mut c_void, duration: *mut c_void) -> *mut c_void {
    result((|| {
        let instant = instant_from_abi(instant)?;
        let duration = duration_from_abi(duration)?;
        let next = instant.checked_add_duration(duration)?;
        Ok(carrier::instant_into_record(next))
    })())
}

/// Adds a `Duration` to a `Timestamp` while preserving its clock domain.
#[export_name = "reml_std_time_add_timestamp_v1"]
pub extern "C" fn add_timestamp_v1(timestamp: *mut c_void, duration: *mut c_void) -> *mut c_void {
    result((|| {
        let timestamp = timestamp_from_abi(timestamp)?;
        let duration = duration_from_abi(duration)?;
        let next = timestamp.checked_add_duration(duration)?;
        Ok(carrier::timestamp_into_record(next))
    })())
}

/// Maps the total ordering of `Instant` values to `Ordering` constructor tags.
#[export_name = "reml_std_time_compare_v1"]
pub extern "C" fn compare_v1(left: *mut c_void, right: *mut c_void) -> *mut c_void {
    let ordering = instant_from_abi(left).and_then(|left| {
        let right = instant_from_abi(right)?;
        Ok(left.cmp(&right))
    });
    let tag = match ordering.unwrap_or(Ordering::Equal) {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    };
    unsafe { crate::reml_adt_new(tag, std::ptr::null_mut()) }
}

/// Builds a checked duration from a `TimeUnit` tag.
#[export_name = "reml_std_time_duration_v1"]
pub extern "C" fn duration_v1(value: i64, unit: i32) -> *mut c_void {
    let multiplier = match unit {
        0 => NANOS_PER_SECOND,
        1 => 1_000_000,
        2 => 1_000,
        3 => 1,
        _ => {
            return result(Err(TimeError::invalid_format(
                "unknown std.time.TimeUnit constructor tag",
            )))
        }
    };
    result(
        Duration::from_total_nanoseconds((value as i128) * multiplier)
            .map(carrier::duration_into_record),
    )
}

/// Gets elapsed time from the active monotonic clock provider.
#[export_name = "reml_std_time_elapsed_v1"]
pub extern "C" fn elapsed_v1(since: *mut c_void) -> *mut c_void {
    result((|| {
        let since = instant_from_abi(since)?;
        let now = instant_now()?;
        now.duration_since(since).map(carrier::duration_into_record)
    })())
}

/// Creates a deadline using the active monotonic clock provider.
#[export_name = "reml_std_time_deadline_after_v1"]
pub extern "C" fn deadline_after_v1(duration: *mut c_void) -> *mut c_void {
    result((|| {
        let duration = duration_from_abi(duration)?;
        if duration.is_negative() {
            return Err(TimeError::time_overflow(
                "negative Duration cannot be used for a deadline",
            ));
        }
        let (provider, now) = monotonic_clock_snapshot()?;
        let expires_at = now.checked_add_duration(duration)?;
        let after = duration.to_std()?;
        Ok(crate::p50_monotonic_deadline_owner(
            expires_at, after, &provider,
        ))
    })())
}

fn deadline_remaining(deadline: *mut c_void) -> TimeResult<Duration> {
    let (_, now, expires_at) = deadline_snapshot(deadline)?;
    if now >= expires_at {
        Ok(Duration::from_seconds(0))
    } else {
        expires_at.duration_since(now)
    }
}

fn deadline_snapshot(
    deadline: *mut c_void,
) -> TimeResult<(Arc<dyn ClockProvider>, Instant, Instant)> {
    let (provider, now) = monotonic_clock_snapshot()?;
    let expires_at =
        crate::p50_monotonic_deadline_instant(deadline, &provider).ok_or_else(|| {
            TimeError::invalid_format(
                "deadline does not belong to the active monotonic clock provider",
            )
        })?;
    Ok((provider, now, expires_at))
}

/// Checks whether the deadline has passed on the active monotonic clock provider.
#[export_name = "reml_std_time_deadline_has_expired_v1"]
pub extern "C" fn deadline_has_expired_v1(deadline: *mut c_void) -> *mut c_void {
    result(deadline_remaining(deadline).map(|remaining| unsafe {
        crate::reml_box_bool(u8::from(remaining.total_nanoseconds() == 0))
    }))
}

/// Returns the time remaining until the deadline, clamping elapsed deadlines to zero.
#[export_name = "reml_std_time_deadline_remaining_v1"]
pub extern "C" fn deadline_remaining_v1(deadline: *mut c_void) -> *mut c_void {
    result(deadline_remaining(deadline).map(carrier::duration_into_record))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{ClockMode, ClockProvider, VirtualClock};
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use std::sync::{Arc, Mutex};

    unsafe fn ok_payload(result: *mut c_void) -> *mut c_void {
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK) });
        let payload = unsafe { crate::reml_adt_payload(result) };
        unsafe { crate::inc_ref(payload) };
        unsafe { crate::dec_ref(result) };
        payload
    }

    #[test]
    fn both_sleep_entries_preserve_the_first_outcome_and_the_clock_diagnostic() {
        extern "C" {
            fn reml_perform1(effect: *const std::ffi::c_char, value: *mut c_void) -> *mut c_void;
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Scenario {
            Complete,
            AlreadyCancelled,
            CancelDuring,
            CancelAfter,
            ProviderFailure,
        }

        struct ControlledClock {
            clock: VirtualClock,
            cancelled: Arc<AtomicBool>,
            scenario: Scenario,
        }

        impl ClockProvider for ControlledClock {
            fn now(&self) -> TimeResult<Timestamp> {
                self.clock.now()
            }

            fn instant_now(&self) -> TimeResult<Instant> {
                self.clock.instant_now()
            }

            fn sleep_until(&self, deadline: Instant) -> TimeResult<()> {
                if self.scenario == Scenario::ProviderFailure {
                    return Err(TimeError::system_clock_unavailable(
                        "fixture clock is offline",
                    ));
                }
                self.clock.sleep_until(deadline)?;
                if matches!(
                    self.scenario,
                    Scenario::CancelDuring | Scenario::CancelAfter
                ) {
                    self.cancelled.store(true, AtomicOrdering::Release);
                }
                Ok(())
            }
        }

        for use_effect in [false, true] {
            for (scenario, millis, expected_kind, advanced_ns) in [
                (Scenario::Complete, 9, None, 9_000_000),
                (Scenario::AlreadyCancelled, 9, Some(1), 0),
                (Scenario::CancelDuring, 9, Some(1), 2_000_000),
                (Scenario::CancelAfter, 2, None, 2_000_000),
                (Scenario::ProviderFailure, 9, Some(3), 0),
            ] {
                let cancelled = Arc::new(AtomicBool::new(scenario == Scenario::AlreadyCancelled));
                let provider = Arc::new(ControlledClock {
                    clock: VirtualClock::with_start(Timestamp::unix_epoch()),
                    cancelled: Arc::clone(&cancelled),
                    scenario,
                });
                crate::time::install_clock_provider(provider.clone(), ClockMode::Virtual).unwrap();
                let duration = carrier::duration_into_record(Duration::from_millis(millis));
                let token = crate::p50_cancellation_owner(cancelled);
                unsafe {
                    let result = if use_effect {
                        let mut fields = [
                            crate::p50_record_field(duration, 1, 2).unwrap(),
                            crate::p50_record_field(duration, 0, 2).unwrap(),
                        ];
                        let source_duration = crate::reml_record_from(2, fields.as_mut_ptr());
                        let mut arguments = [source_duration, token];
                        let pair = crate::reml_tuple_from(2, arguments.as_mut_ptr());
                        let result = reml_perform1(c"Time::sleep".as_ptr(), pair);
                        crate::dec_ref(pair);
                        crate::dec_ref(source_duration);
                        result
                    } else {
                        sleep_v1(duration, token)
                    };
                    if let Some(kind) = expected_kind {
                        assert!(
                            crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR),
                            "{scenario:?}"
                        );
                        let error = crate::reml_adt_payload(result);
                        let kind_index = usize::from(use_effect);
                        assert!(crate::reml_is_ctor_tag(
                            crate::p50_record_field(error, kind_index, 5).unwrap(),
                            kind
                        ));
                        if scenario == Scenario::ProviderFailure {
                            let diagnostic = carrier::error_diagnostic_snapshot(error).unwrap();
                            assert_eq!(diagnostic["message"], "fixture clock is offline");
                            assert_eq!(diagnostic["code"], "time.system_clock_unavailable");
                            let cause_index = if use_effect { 0 } else { 3 };
                            let cause = crate::p50_record_field(error, cause_index, 5).unwrap();
                            let links =
                                crate::collections_list_abi::runtime_collect_ptr_list(cause);
                            assert_eq!(links.len(), 1);
                            let message = crate::p50_record_field(links[0], 1, 5).unwrap();
                            assert_eq!(
                                crate::native_value_codec::net_string_from_value(message)
                                    .as_deref(),
                                Some("fixture clock is offline")
                            );
                        }
                    } else {
                        assert!(
                            crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK),
                            "{scenario:?}"
                        );
                    }
                    crate::dec_ref(result);
                    crate::dec_ref(duration);
                    crate::dec_ref(token);
                }
                assert_eq!(
                    provider.instant_now().unwrap().total_nanoseconds(),
                    advanced_ns
                );
            }
        }
        crate::time::install_system_clock().unwrap();
    }

    #[test]
    fn duration_unit_conversion_returns_a_typed_overflow_error() {
        assert_eq!(
            Duration::from_total_nanoseconds(2_000).unwrap().nanos(),
            2_000
        );
        assert!(Duration::from_total_nanoseconds(i128::MAX).is_err());
    }

    #[test]
    fn opaque_clock_carriers_reject_values_from_the_other_clock() {
        let wall = carrier::timestamp_into_record(Timestamp::from_parts(0, 0));
        let point = carrier::instant_into_record(Instant::try_from_parts(0, 0).unwrap());
        unsafe {
            assert!(carrier::instant_from_record(wall).is_err());
            assert!(carrier::timestamp_from_record(point).is_err());
            crate::dec_ref(wall);
            crate::dec_ref(point);
        }
    }

    #[test]
    fn portable_abi_checks_unit_arithmetic_comparison_and_invalid_units() {
        let duration_result = duration_v1(2, 2);
        let duration = unsafe { ok_payload(duration_result) };
        let decoded = unsafe { carrier::duration_from_record(duration) }.unwrap();
        assert_eq!(decoded.total_nanoseconds(), 2_000);

        let instant = carrier::instant_into_record(Instant::try_from_parts(4, 500).unwrap());
        let added_result = add_v1(instant, duration);
        let added = unsafe { ok_payload(added_result) };
        let decoded = unsafe { carrier::instant_from_record(added) }.unwrap();
        assert_eq!(decoded.seconds(), 4);
        assert_eq!(decoded.nanos(), 2_500);

        let ordering = compare_v1(instant, added);
        assert!(unsafe { crate::reml_is_ctor_tag(ordering, 0) });

        let invalid_unit = duration_v1(1, 99);
        assert!(unsafe { crate::reml_is_ctor_tag(invalid_unit, crate::RESULT_TAG_ERR) });

        unsafe {
            crate::dec_ref(duration);
            crate::dec_ref(instant);
            crate::dec_ref(added);
            crate::dec_ref(ordering);
            crate::dec_ref(invalid_unit);
        }
    }

    #[test]
    fn test_only_third_checks_typed_abi_and_failures() {
        crate::capability::registry::reset_for_tests();
        unsafe {
            let seconds = duration_seconds(-1);
            let millis = duration_from_millis(-1);
            assert_eq!(
                carrier::duration_from_record(seconds).unwrap().seconds(),
                -1
            );
            let decoded_millis = carrier::duration_from_record(millis).unwrap();
            assert_eq!(decoded_millis.seconds(), -1);
            assert_eq!(decoded_millis.nanos(), 999_000_000);

            let timestamp = carrier::timestamp_into_record(Timestamp::from_parts(1, 500_000_000));
            let unix = crate::reml_adt_new(1, std::ptr::null_mut());
            let formatted = format_v1(timestamp, unix);
            assert!(crate::reml_is_ctor_tag(formatted, crate::RESULT_TAG_OK));
            assert_eq!(
                crate::net_string_from_value(crate::reml_adt_payload(formatted)).as_deref(),
                Some("1.5")
            );

            let input = "-0.25";
            let parsed = parse_v1(
                crate::parse::ffi::reml_string_t {
                    data: input.as_ptr(),
                    length: input.len() as i64,
                },
                unix,
            );
            assert!(crate::reml_is_ctor_tag(parsed, crate::RESULT_TAG_OK));
            let parsed_timestamp =
                carrier::timestamp_from_record(crate::reml_adt_payload(parsed)).unwrap();
            assert_eq!(parsed_timestamp.seconds(), -1);
            assert_eq!(parsed_timestamp.nanos(), 750_000_000);

            let utc = carrier::timezone_into_record(&super::super::timezone("UTC").unwrap());
            let plus_nine =
                carrier::timezone_into_record(&super::super::timezone("UTC+09:00").unwrap());
            let converted = convert_timezone_v1(timestamp, utc, plus_nine);
            assert!(crate::reml_is_ctor_tag(converted, crate::RESULT_TAG_OK));
            assert_eq!(
                carrier::timestamp_from_record(crate::reml_adt_payload(converted))
                    .unwrap()
                    .seconds(),
                32_401
            );

            let invalid_format = crate::reml_adt_new(99, std::ptr::null_mut());
            let failure = format_v1(timestamp, invalid_format);
            assert!(crate::reml_is_ctor_tag(failure, crate::RESULT_TAG_ERR));
            let diagnostic = crate::reml_adt_payload(failure);
            assert_eq!(
                (*diagnostic.cast::<crate::RemlRecord>()).field_count,
                crate::diagnostic_payload_abi::PUBLIC_DIAGNOSTIC_FIELDS as i64
            );

            for value in [
                seconds,
                millis,
                timestamp,
                unix,
                formatted,
                parsed,
                utc,
                plus_nine,
                converted,
                invalid_format,
                failure,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn virtual_provider_shares_clock_for_elapsed_time_and_deadlines() {
        struct AdjustableClock {
            wall: Mutex<Timestamp>,
            monotonic: VirtualClock,
        }

        impl ClockProvider for AdjustableClock {
            fn now(&self) -> TimeResult<Timestamp> {
                Ok(*self.wall.lock().unwrap())
            }

            fn instant_now(&self) -> TimeResult<Instant> {
                self.monotonic.instant_now()
            }

            fn sleep_until(&self, deadline: Instant) -> TimeResult<()> {
                self.monotonic.sleep_until(deadline)
            }
        }

        let start = Timestamp::from_parts(1_000, 0);
        let clock = Arc::new(AdjustableClock {
            wall: Mutex::new(start),
            monotonic: VirtualClock::new(start, Instant::try_from_parts(10, 0).unwrap()),
        });
        crate::time::install_clock_provider(clock.clone(), ClockMode::Virtual).unwrap();

        let since = unsafe { ok_payload(instant_now_v1()) };
        let five = carrier::duration_into_record(Duration::from_seconds(5));
        let deadline = unsafe { ok_payload(deadline_after_v1(five)) };

        let wall_before = unsafe { ok_payload(now_v1()) };
        *clock.wall.lock().unwrap() = Timestamp::from_parts(900, 0);
        let wall_after = unsafe { ok_payload(now_v1()) };
        assert_eq!(
            unsafe { carrier::timestamp_from_record(wall_before) }
                .unwrap()
                .seconds(),
            1_000
        );
        assert_eq!(
            unsafe { carrier::timestamp_from_record(wall_after) }
                .unwrap()
                .seconds(),
            900
        );
        let unchanged = unsafe { ok_payload(deadline_remaining_v1(deadline)) };
        assert_eq!(
            unsafe { carrier::duration_from_record(unchanged) }.unwrap(),
            Duration::from_seconds(5)
        );

        clock.monotonic.advance(Duration::from_seconds(2)).unwrap();
        let elapsed = unsafe { ok_payload(elapsed_v1(since)) };
        assert_eq!(
            unsafe { carrier::duration_from_record(elapsed) }
                .unwrap()
                .seconds(),
            2
        );
        let remaining = unsafe { ok_payload(deadline_remaining_v1(deadline)) };
        assert_eq!(
            unsafe { carrier::duration_from_record(remaining) }
                .unwrap()
                .seconds(),
            3
        );
        let expired = unsafe { ok_payload(deadline_has_expired_v1(deadline)) };
        assert!(!unsafe { crate::reml_unbox_bool(expired) });

        let cancellation =
            crate::p50_cancellation_owner(Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let waited = sleep_until_v1(deadline, cancellation);
        assert!(unsafe { crate::reml_is_ctor_tag(waited, crate::RESULT_TAG_OK) });
        let expired_at_boundary = unsafe { ok_payload(deadline_has_expired_v1(deadline)) };
        assert!(unsafe { crate::reml_unbox_bool(expired_at_boundary) });
        let zero = unsafe { ok_payload(deadline_remaining_v1(deadline)) };
        assert_eq!(
            unsafe { carrier::duration_from_record(zero) }
                .unwrap()
                .total_nanoseconds(),
            0
        );

        let negative = carrier::duration_into_record(Duration::from_seconds(-1));
        let rejected = deadline_after_v1(negative);
        assert!(unsafe { crate::reml_is_ctor_tag(rejected, crate::RESULT_TAG_ERR) });
        let foreign_deadline = crate::p50_deadline_owner(std::time::Duration::from_secs(1));
        let foreign_rejected = deadline_remaining_v1(foreign_deadline);
        assert!(unsafe { crate::reml_is_ctor_tag(foreign_rejected, crate::RESULT_TAG_ERR) });

        let replacement = Arc::new(VirtualClock::new(
            Timestamp::from_parts(1_000, 0),
            Instant::try_from_parts(1, 0).unwrap(),
        ));
        crate::time::install_clock_provider(replacement, ClockMode::Virtual).unwrap();
        let stale_remaining = deadline_remaining_v1(deadline);
        let stale_has_expired = deadline_has_expired_v1(deadline);
        assert!(unsafe { crate::reml_is_ctor_tag(stale_remaining, crate::RESULT_TAG_ERR) });
        assert!(unsafe { crate::reml_is_ctor_tag(stale_has_expired, crate::RESULT_TAG_ERR) });
        assert!(matches!(
            crate::p50_deadline_gate(deadline),
            crate::P50DeadlineGate::Invalid
        ));

        crate::time::install_clock_provider(clock, ClockMode::Virtual).unwrap();
        let restored = unsafe { ok_payload(deadline_remaining_v1(deadline)) };
        assert_eq!(
            unsafe { carrier::duration_from_record(restored) }.unwrap(),
            Duration::from_seconds(0)
        );

        crate::time::install_system_clock().unwrap();
        unsafe {
            for value in [
                since,
                wall_before,
                wall_after,
                unchanged,
                five,
                deadline,
                elapsed,
                remaining,
                expired,
                cancellation,
                waited,
                expired_at_boundary,
                zero,
                negative,
                rejected,
                foreign_deadline,
                foreign_rejected,
                stale_remaining,
                stale_has_expired,
                restored,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn second_slice_shares_fake_clock_identity_across_clocks_sleeps_and_timers() {
        let clock = Arc::new(VirtualClock::new(
            Timestamp::from_parts(50, 0),
            Instant::try_from_parts(20, 0).unwrap(),
        ));
        crate::time::install_clock_provider(clock.clone(), ClockMode::Virtual).unwrap();

        let instant = unsafe { ok_payload(instant_now_v1()) };
        assert_eq!(
            unsafe { carrier::instant_from_record(instant) }
                .unwrap()
                .seconds(),
            20
        );
        let timestamp = unsafe { ok_payload(now_v1()) };
        assert_eq!(
            unsafe { carrier::timestamp_from_record(timestamp) }
                .unwrap()
                .seconds(),
            50
        );

        let fake = unsafe { ok_payload(testing_fake_clock_v1(instant)) };
        let two = carrier::duration_into_record(Duration::from_seconds(2));
        let advanced = testing_advance_v1(fake, two);
        assert!(unsafe { crate::reml_is_ctor_tag(advanced, crate::RESULT_TAG_OK) });
        assert_eq!(
            crate::testing::clock_advance_fixture_v1(fake, 20_000_000_000, 0),
            22_000_000_000
        );

        let timer = unsafe { ok_payload(timer_v1(two)) };
        let timer_state = timer_from_abi(timer).expect("timer owner");
        assert_eq!(timer_state._interval.seconds(), 2);
        assert_eq!(timer_state._next_deadline.seconds(), 22);

        let cancellation =
            crate::p50_cancellation_owner(Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let slept = sleep_v1(two, cancellation);
        assert!(unsafe { crate::reml_is_ctor_tag(slept, crate::RESULT_TAG_OK) });
        assert_eq!(clock.instant_now().unwrap().seconds(), 22);

        let deadline_duration = carrier::duration_into_record(Duration::from_seconds(3));
        let deadline = unsafe { ok_payload(deadline_after_v1(deadline_duration)) };
        let slept_until = sleep_until_v1(deadline, cancellation);
        assert!(unsafe { crate::reml_is_ctor_tag(slept_until, crate::RESULT_TAG_OK) });
        assert_eq!(clock.instant_now().unwrap().seconds(), 25);

        crate::time::install_system_clock().unwrap();
        unsafe {
            for value in [
                instant,
                timestamp,
                fake,
                two,
                advanced,
                timer,
                cancellation,
                slept,
                deadline_duration,
                deadline,
                slept_until,
            ] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn second_slice_returns_typed_cancellation_and_clock_timer_errors() {
        let one = carrier::duration_into_record(Duration::from_seconds(1));
        let zero = carrier::duration_into_record(Duration::from_seconds(0));
        let negative = carrier::duration_into_record(Duration::from_seconds(-1));
        let instant = carrier::instant_into_record(
            Instant::try_from_parts(9_223_372_036, 854_775_807).unwrap(),
        );
        let fake = unsafe { ok_payload(testing_fake_clock_v1(instant)) };

        let null_cancellation = sleep_v1(one, std::ptr::null_mut());
        assert!(unsafe { crate::reml_is_ctor_tag(null_cancellation, crate::RESULT_TAG_ERR) });
        let foreign = crate::p50_deadline_owner(std::time::Duration::from_secs(1));
        let foreign_cancellation = sleep_v1(one, foreign);
        assert!(unsafe { crate::reml_is_ctor_tag(foreign_cancellation, crate::RESULT_TAG_ERR) });
        let cancelled =
            crate::p50_cancellation_owner(Arc::new(std::sync::atomic::AtomicBool::new(true)));
        let cancelled_sleep = sleep_v1(one, cancelled);
        assert!(unsafe { crate::reml_is_ctor_tag(cancelled_sleep, crate::RESULT_TAG_ERR) });

        let zero_timer = timer_v1(zero);
        let negative_timer = timer_v1(negative);
        assert!(unsafe { crate::reml_is_ctor_tag(zero_timer, crate::RESULT_TAG_ERR) });
        assert!(unsafe { crate::reml_is_ctor_tag(negative_timer, crate::RESULT_TAG_ERR) });
        let negative_advance = testing_advance_v1(fake, negative);
        let overflowing_advance = testing_advance_v1(fake, one);
        let foreign_advance = testing_advance_v1(foreign, one);
        assert!(unsafe { crate::reml_is_ctor_tag(negative_advance, crate::RESULT_TAG_ERR) });
        assert!(unsafe { crate::reml_is_ctor_tag(overflowing_advance, crate::RESULT_TAG_ERR) });
        assert!(unsafe { crate::reml_is_ctor_tag(foreign_advance, crate::RESULT_TAG_ERR) });

        unsafe {
            for value in [
                one,
                zero,
                negative,
                instant,
                fake,
                null_cancellation,
                foreign,
                foreign_cancellation,
                cancelled,
                cancelled_sleep,
                zero_timer,
                negative_timer,
                negative_advance,
                overflowing_advance,
                foreign_advance,
            ] {
                crate::dec_ref(value);
            }
        }
    }
}
