//! Compares registry rejection, the last v2 session owner, and the original streaming start operations.
use super::*;
use crate::parse::ffi::{
    dec_ref, reml_box_i64, reml_parse_bytes_take, reml_parse_parser_release,
    reml_std_parse_string_v1, reml_unbox_i64, string_from_ptr, RunConfig,
};
extern "C" fn before_reml_parse_stream_run(
    parser: *mut reml_parse_parser_t,
    feeder: *const c_void,
    config: *const c_void,
) -> *mut c_void {
    let (Some(mut handle), Some(feeder), Some(config)) = (
        runtime_plan_from_ptr(parser),
        unsafe { runtime_stream_feeder_from_ptr(feeder) },
        unsafe { runtime_stream_config_v1(config) },
    ) else {
        return runtime_stream_error("parse.stream.argument_invalid");
    };
    let run_config = RunConfig::default();
    let plan = if run_config.require_eof {
        compose_binary(
            handle.plan().clone(),
            primitive_runtime_plan(PlanNode::Eof).into_plan(),
            |left, right| PlanNode::SkipRight { left, right },
        )
    } else {
        handle.plan().clone()
    };
    let (verify_limits, execution_limits) = runtime_stream_limits(&handle, config);
    let session = if feeder.byte_input {
        PlanStreamSession::new_owned_bytes(plan, verify_limits, execution_limits, config.config)
    } else {
        PlanStreamSession::new_owned(plan, verify_limits, execution_limits, config.config)
    };
    let Ok(mut session) = session else {
        return runtime_stream_error("parse.stream.config_invalid");
    };
    let Ok(outcome) = session.feed(&feeder.chunk) else {
        return runtime_stream_error("parse.stream.state_invalid");
    };
    let source = String::from_utf8_lossy(session.retained_input()).into_owned();
    if matches!(outcome, PlanStreamOutcome::Failed { .. }) {
        return runtime_stream_outcome(outcome, None, &handle, Some(&source));
    }
    if feeder.finished {
        let Ok(outcome) = session.finish(&mut RuntimePlanCallbackHost::from_handle(&mut handle))
        else {
            return runtime_stream_error("parse.stream.state_invalid");
        };
        return runtime_stream_outcome(outcome, None, &handle, Some(&source));
    }
    let id = PARSE_STREAM_IDENTITY.fetch_add(1, Ordering::Relaxed);
    parse_streams()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(
            id,
            RuntimeParseStreamSession {
                session,
                handle,
                byte_input: feeder.byte_input,
            },
        );
    runtime_stream_outcome(
        outcome,
        Some(id),
        &primitive_runtime_plan(PlanNode::Eof),
        None,
    )
}

extern "C" fn before_reml_parse_stream_run_v2_session(
    parser: *mut reml_parse_parser_t,
    feeder: *const c_void,
    config: *const c_void,
) -> *mut c_void {
    let (Some(mut handle), Some(feeder), Some(config)) = (
        runtime_plan_from_ptr(parser),
        unsafe { runtime_stream_feeder_from_ptr(feeder) },
        unsafe { runtime_stream_config_v2(config) },
    ) else {
        return runtime_stream_v2_error("parse.stream.argument_invalid");
    };
    let plan = if config.require_eof {
        compose_binary(
            handle.plan().clone(),
            primitive_runtime_plan(PlanNode::Eof).into_plan(),
            |left, right| PlanNode::SkipRight { left, right },
        )
    } else {
        handle.plan().clone()
    };
    let (verify_limits, execution_limits) = runtime_stream_v2_limits(&handle, config);
    let Ok(mut session) =
        PlanStreamV2Session::new_owned(plan, verify_limits, execution_limits, config.config)
    else {
        return runtime_stream_v2_error("parse.stream.v2.unsupported_plan");
    };
    let Ok(outcome) = session.feed(
        &feeder.chunk,
        &mut RuntimePlanCallbackHost::from_handle(&mut handle),
    ) else {
        return runtime_stream_v2_error("parse.stream.state_invalid");
    };
    if !matches!(outcome, PlanStreamV2Outcome::NeedMore { .. }) || feeder.finished {
        if feeder.finished && matches!(outcome, PlanStreamV2Outcome::NeedMore { .. }) {
            let Ok(finished) =
                session.finish(&mut RuntimePlanCallbackHost::from_handle(&mut handle))
            else {
                return runtime_stream_v2_error("parse.stream.state_invalid");
            };
            return runtime_stream_v2_outcome(finished, None, &handle);
        }
        return runtime_stream_v2_outcome(outcome, None, &handle);
    }
    let id = PARSE_STREAM_IDENTITY.fetch_add(1, Ordering::Relaxed);
    parse_streams_v2()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(
            id,
            RuntimeParseStreamV2Session {
                session,
                handle,
                byte_input: feeder.byte_input,
            },
        );
    runtime_stream_v2_outcome(outcome, Some(id), &primitive_runtime_plan(PlanNode::Eof))
}

#[test]
fn stream_handle_and_version_rejection_use_only_the_registry() {
    for pointer in [std::ptr::null_mut(), std::ptr::dangling_mut::<c_void>()] {
        assert!(!reml_parse_stream_config_release(pointer));
        assert!(!reml_parse_stream_feeder_release(pointer));
        assert!(!reml_parse_stream_outcome_release(pointer));
        assert!(!reml_parse_stream_continuation_release(pointer));
        assert!(!reml_parse_stream_continuation_release_v2(pointer));
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status(pointer)),
            "failed"
        );
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status_v2(pointer)),
            "failed"
        );
        assert!(reml_parse_stream_continuation(pointer).is_null());
        assert!(reml_parse_stream_continuation_v2(pointer).is_null());
    }
    let value = unsafe { reml_box_i64(42) };
    let outcome = reml_parse_stream_outcome(value);
    unsafe {
        dec_ref(value);
        reml_parse_stream_outcome_retain(outcome);
    }
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(outcome)),
        "failed"
    );
    assert!(reml_parse_stream_outcome_release(outcome));
    let result = reml_parse_stream_to_result(outcome);
    assert!(reml_parse_stream_outcome_release(outcome));
    assert!(!reml_parse_stream_outcome_release(outcome));
    unsafe {
        assert_eq!(reml_unbox_i64(result.value), 42);
    }
    reml_parse_result_release(result);
}

#[test]
fn last_pending_v2_outcome_reclaims_unclaimed_sessions() {
    let parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    });
    let config = reml_parse_stream_config_v2(64, 64, 0, 1024, true);
    assert!(!config.is_null());
    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    for has_token in [false, true] {
        let pending = reml_parse_stream_run_v2_session(parser, feeder, config);
        let owner = unsafe { runtime_stream_outcome_handle(pending) }.unwrap();
        let RuntimeStreamOutcomeHandle::V2(outcome) = &*owner else {
            panic!("v2 outcome");
        };
        let ContinuationClaim::Available(id) = *outcome
            .continuation
            .lock()
            .unwrap_or_else(|p| p.into_inner())
        else {
            panic!("pending continuation");
        };
        let token = if has_token {
            reml_parse_stream_continuation_v2(pending)
        } else {
            std::ptr::null_mut()
        };
        drop(owner);
        assert!(reml_parse_stream_outcome_release_v2(pending));
        assert_eq!(
            parse_streams_v2()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&id),
            has_token
        );
        if has_token {
            assert!(reml_parse_stream_continuation_release_v2(token));
            assert!(!reml_parse_stream_continuation_release_v2(token));
            assert!(!parse_streams_v2()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&id));
        }
    }
    assert!(reml_parse_stream_feeder_release(feeder));
    assert!(reml_parse_stream_config_release_v2(config));
    reml_parse_parser_release(parser);
}

#[test]
fn typed_state_distinguishes_generation_and_null_handles() {
    use crate::{reml_adt_payload, reml_is_ctor_tag, reml_tuple_get};

    let value = unsafe { reml_box_i64(42) };
    let outcome = reml_parse_stream_outcome(value);
    unsafe { dec_ref(value) };
    let state = reml_parse_stream_state(outcome);
    let wrong_generation = reml_parse_stream_received_bytes_checked_v2(outcome);
    assert!(reml_parse_stream_outcome_release(outcome));
    let invalid = reml_parse_stream_state(std::ptr::null());

    unsafe {
        assert!(reml_is_ctor_tag(state, crate::RESULT_TAG_OK));
        let complete = reml_adt_payload(state);
        assert!(reml_is_ctor_tag(complete, StreamStateTag::Complete as i32));
        let payload = reml_adt_payload(complete);
        let parsed = reml_tuple_get(payload, 0);
        assert_eq!(reml_unbox_i64(super::super::field_ptr(parsed, 4)), 42);
        assert!(crate::net_bytes_from_value(reml_tuple_get(payload, 1))
            .unwrap()
            .is_empty());

        assert!(reml_is_ctor_tag(wrong_generation, crate::RESULT_TAG_ERR));
        let reason = reml_adt_payload(wrong_generation);
        assert!(reml_is_ctor_tag(
            reason,
            StreamAccessErrorTag::WrongGeneration as i32
        ));
        let generations = reml_adt_payload(reason);
        assert_eq!(reml_unbox_i64(reml_tuple_get(generations, 0)), 2);
        assert_eq!(reml_unbox_i64(reml_tuple_get(generations, 1)), 1);

        assert!(reml_is_ctor_tag(invalid, crate::RESULT_TAG_ERR));
        assert!(reml_is_ctor_tag(
            reml_adt_payload(invalid),
            StreamAccessErrorTag::InvalidHandle as i32
        ));
        dec_ref(state);
        dec_ref(wrong_generation);
        dec_ref(invalid);
    }
}

#[test]
fn typed_continuation_transfers_once_and_reclaims_unopened_result() {
    use crate::{reml_adt_payload, reml_is_ctor_tag};

    let parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    });
    let config = reml_parse_stream_config(64, 64, 64, 64, 8);
    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    let pending = reml_parse_stream_run(parser, feeder, config);
    let id = unsafe { inspect_stream_outcome(pending) }
        .and_then(|outcome| outcome.pending_v1_id())
        .expect("pending continuation id");
    let claimed = reml_parse_stream_take_continuation(pending);
    let duplicate = reml_parse_stream_take_continuation(pending);
    assert!(reml_parse_stream_continuation(pending).is_null());
    assert!(reml_parse_stream_outcome_release(pending));
    assert!(stream_v1_is_active(id));
    unsafe {
        assert!(reml_is_ctor_tag(claimed, crate::RESULT_TAG_OK));
        assert!(reml_is_ctor_tag(duplicate, crate::RESULT_TAG_ERR));
        assert!(reml_is_ctor_tag(
            reml_adt_payload(duplicate),
            StreamAccessErrorTag::ContinuationAlreadyTaken as i32
        ));
        dec_ref(duplicate);
        dec_ref(claimed);
    }
    assert!(!stream_v1_is_active(id));
    assert!(reml_parse_stream_feeder_release(feeder));
    assert!(reml_parse_stream_config_release(config));
    reml_parse_parser_release(parser);
}

#[test]
fn owned_terminal_reclaims_the_session_when_the_generation_is_wrong() {
    let parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    });
    let config = reml_parse_stream_config(64, 64, 64, 64, 8);
    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    let pending = reml_parse_stream_run(parser, feeder, config);
    let id = unsafe { inspect_stream_outcome(pending) }
        .and_then(|outcome| outcome.pending_v1_id())
        .expect("pending continuation id");
    let continuation = reml_parse_stream_continuation(pending);
    assert!(stream_v1_is_active(id));
    let rejected = reml_parse_stream_finish_v2_owned(continuation);
    assert!(!stream_v1_is_active(id));
    assert!(!reml_parse_stream_continuation_release(continuation));
    assert!(reml_parse_stream_outcome_release_v2(rejected));
    assert!(reml_parse_stream_outcome_release(pending));
    assert!(reml_parse_stream_feeder_release(feeder));
    assert!(reml_parse_stream_config_release(config));
    reml_parse_parser_release(parser);
}

#[test]
fn v2_initial_backpressure_preserves_binary_retry_and_owned_rest() {
    let parser = reml_parse_bytes_take(2);
    let config = reml_parse_stream_config_v2(8, 4, 0, 32, false);
    let initial = unsafe { crate::net_box_bytes(&[0, 1, 2, 3, 4]) };
    let feeder = reml_parse_stream_feeder_bytes(initial, true);
    unsafe { dec_ref(initial) };

    let blocked = reml_parse_stream_run_v2_session(parser, feeder, config);
    assert_eq!(reml_parse_stream_received_bytes_v2(blocked), 0);
    let continuation = reml_parse_stream_continuation_v2(blocked);
    assert!(!continuation.is_null());
    assert!(reml_parse_stream_continuation_v2(blocked).is_null());
    assert!(reml_parse_stream_outcome_release_v2(blocked));
    assert!(reml_parse_stream_feeder_release(feeder));
    assert!(reml_parse_stream_config_release_v2(config));
    reml_parse_parser_release(parser);

    let retry = unsafe { crate::net_box_bytes(&[0, 1, 0xff, 0]) };
    let complete = reml_parse_stream_resume_bytes_v2(continuation, retry);
    unsafe { dec_ref(retry) };
    assert_eq!(reml_parse_stream_received_bytes_v2(complete), 4);
    assert!(reml_parse_stream_continuation_release_v2(continuation));
    let rest = reml_parse_stream_rest_v2(complete);
    assert!(reml_parse_stream_outcome_release_v2(complete));
    assert_eq!(
        unsafe { crate::net_bytes_from_value(rest) }.unwrap(),
        [0xff, 0]
    );
    unsafe { dec_ref(rest) };
}

#[test]
fn stream_v1_and_v2_start_timing_comparison_preserves_returned_values() {
    use std::{hint::black_box, time::Instant};
    let parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    });
    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"abc".as_ptr(),
            length: 3,
        },
        true,
    );
    let v1 = reml_parse_stream_config(64, 64, 64, 64, 8);
    let v2 = reml_parse_stream_config_v2(64, 64, 0, 1024, true);
    assert!(!v1.is_null() && !v2.is_null());
    for version in [1, 2] {
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut sums = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..500 {
                    let outcome = match (version, index) {
                        (1, 0) => before_reml_parse_stream_run(parser, feeder, v1),
                        (1, _) => reml_parse_stream_run(parser, feeder, v1),
                        (2, 0) => before_reml_parse_stream_run_v2_session(parser, feeder, v2),
                        _ => reml_parse_stream_run_v2_session(parser, feeder, v2),
                    };
                    let status = if version == 1 {
                        reml_parse_stream_status(outcome)
                    } else {
                        reml_parse_stream_status_v2(outcome)
                    };
                    assert_eq!(string_from_ptr(&status), "complete");
                    let result = if version == 1 {
                        reml_parse_stream_to_result(outcome)
                    } else {
                        reml_parse_stream_to_result_v2(outcome)
                    };
                    assert!(result.diagnostics.is_null());
                    assert!(reml_parse_stream_outcome_release(outcome));
                    let value = super::super::string_from_value(result.value).unwrap();
                    assert_eq!(value, "abc");
                    sums[index] += black_box(value.len());
                    reml_parse_result_release(result);
                }
                times[index] = start.elapsed().as_nanos();
            }
            assert_eq!(sums, [1500, 1500]);
            println!(
                "CMR_STREAM_START_PERF version={version} round={round} before_ns={} current_ns={}",
                times[0], times[1]
            );
        }
    }
    assert!(reml_parse_stream_feeder_release(feeder));
    assert!(reml_parse_stream_config_release(v1));
    assert!(reml_parse_stream_config_release_v2(v2));
    reml_parse_parser_release(parser);
}
