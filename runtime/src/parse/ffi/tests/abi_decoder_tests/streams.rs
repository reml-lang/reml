//! Existing streaming ABI outputs, rejection rules, and ownership.
use super::*;

pub(super) fn unavailable_streaming_runtime_fails_closed_with_capability_diagnostic() {
    let run = reml_parse_run_stream(
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    assert!(run.value.is_null());
    let run_error = parse_error_ref_from_ptr(run.diagnostics.cast())
        .expect("run_stream should return a capability diagnostic");
    assert!(run_error.message.contains("runtime.capability.unavailable"));
    reml_parse_error_release(run.diagnostics.cast());

    let resume = reml_parse_resume(std::ptr::null_mut(), std::ptr::null());
    assert!(resume.value.is_null());
    let resume_error = parse_error_ref_from_ptr(resume.diagnostics.cast())
        .expect("resume should return a capability diagnostic");
    assert!(resume_error
        .message
        .contains("runtime.capability.unavailable"));
    reml_parse_error_release(resume.diagnostics.cast());

    let versioned = reml_parse_run_stream_v2(
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    assert_eq!(versioned.abi_version, 2);
    assert_eq!(versioned.status, reml_parse_status_t::CapabilityUnavailable);
    assert_eq!(versioned.diagnostic_count, 1);
    reml_parse_error_release(versioned.diagnostics.cast());
}

pub(super) fn canonical_streaming_handles_all_splits_finish_cancel_and_stale_handles() {
    let literal = reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    };
    let parser = reml_std_parse_string_v1(&literal);
    let config = reml_parse_stream_config(64, 64, 64, 64, 8);
    assert!(!config.is_null());

    for split in 0..=3 {
        let first = &b"abc"[..split];
        let feeder = reml_parse_stream_feeder(
            reml_string_t {
                data: first.as_ptr(),
                length: first.len() as i64,
            },
            false,
        );
        let pending = reml_parse_stream_run(parser, feeder, config);
        let status = reml_parse_stream_status(pending);
        assert_eq!(string_from_ptr(&status), "need_more");
        let continuation = reml_parse_stream_continuation(pending);
        assert!(!continuation.is_null());

        let second = &b"abc"[split..];
        let resumed = reml_parse_stream_resume(
            continuation,
            reml_string_t {
                data: second.as_ptr(),
                length: second.len() as i64,
            },
        );
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status(resumed)),
            "need_more"
        );
        let complete = reml_parse_stream_finish(continuation);
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status(complete)),
            "complete"
        );
        let result = reml_parse_stream_to_result(complete);
        assert!(!result.value.is_null());
        assert_eq!(string_from_value(result.value), Some("abc".into()));
        assert!(reml_parse_result_release(result));

        let stale = reml_parse_stream_finish(continuation);
        assert_eq!(string_from_ptr(&reml_parse_stream_status(stale)), "failed");
        assert!(reml_parse_stream_outcome_release(pending));
        assert!(reml_parse_stream_outcome_release(resumed));
        assert!(reml_parse_stream_outcome_release(complete));
        assert!(reml_parse_stream_outcome_release(stale));
        assert!(reml_parse_stream_continuation_release(continuation));
    }

    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    let pending = reml_parse_stream_run(parser, feeder, config);
    let continuation = reml_parse_stream_continuation(pending);
    let cancelled = reml_parse_stream_cancel(continuation);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(cancelled)),
        "cancelled"
    );
    let stale = reml_parse_stream_resume(
        continuation,
        reml_string_t {
            data: b"bc".as_ptr(),
            length: 2,
        },
    );
    assert_eq!(string_from_ptr(&reml_parse_stream_status(stale)), "failed");
    assert!(reml_parse_stream_outcome_release(pending));
    assert!(reml_parse_stream_outcome_release(cancelled));
    assert!(reml_parse_stream_outcome_release(stale));
    assert!(reml_parse_stream_continuation_release(continuation));
}

pub(super) fn p50_parse_test_only_020_validates_config_and_copies_feeder_input() {
    assert!(reml_parse_stream_config(0, 64, 64, 64, 8).is_null());
    assert!(reml_parse_stream_config(64, 65, 64, 64, 8).is_null());
    assert!(reml_parse_stream_config_v2(0, 64, 0, 1024, false).is_null());
    assert!(reml_parse_stream_config_v2(64, 65, 0, 1024, false).is_null());
    assert!(reml_parse_stream_config_v2(64 * 1024 * 1024 + 1, 64, 0, 1024, false).is_null());

    let mut text_chunk = b"a".to_vec();
    let text_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: text_chunk.as_ptr(),
            length: text_chunk.len() as i64,
        },
        true,
    );
    text_chunk[0] = b'z';
    let text_parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"a".as_ptr(),
        length: 1,
    });
    let text_config = reml_parse_stream_config(64, 64, 64, 64, 8);
    let text_outcome = reml_parse_stream_run(text_parser, text_feeder, text_config);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(text_outcome)),
        "complete"
    );

    let bytes_owner = unsafe { crate::net_box_bytes(b"Z") };
    let bytes_feeder = reml_parse_stream_feeder_bytes(bytes_owner, true);
    unsafe { dec_ref(bytes_owner) };
    let bytes_parser = super::super::reml_parse_bytes_byte(b'Z' as i64);
    let bytes_config = reml_parse_stream_config(64, 64, 64, 64, 8);
    let bytes_outcome = reml_parse_stream_run(bytes_parser, bytes_feeder, bytes_config);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(bytes_outcome)),
        "complete"
    );

    for outcome in [text_outcome, bytes_outcome] {
        assert!(reml_parse_stream_outcome_release(outcome));
    }
    for feeder in [text_feeder, bytes_feeder] {
        assert!(super::super::reml_parse_stream_feeder_release(feeder));
    }
    for config in [text_config, bytes_config] {
        assert!(super::super::reml_parse_stream_config_release(config));
    }
    for parser in [text_parser, bytes_parser] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn p50_parse_test_only_021_preserves_resume_modes_and_v2_queries() {
    let text_parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"ab".as_ptr(),
        length: 2,
    });
    let text_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    let text_config = reml_parse_stream_config(64, 64, 64, 64, 8);
    let text_pending = reml_parse_stream_run(text_parser, text_feeder, text_config);
    let text_continuation = reml_parse_stream_continuation(text_pending);
    let wrong_bytes = unsafe { crate::net_box_bytes(b"b") };
    let mode_failure = reml_parse_stream_resume_bytes(text_continuation, wrong_bytes);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(mode_failure)),
        "failed"
    );
    let text_resumed = reml_parse_stream_resume(
        text_continuation,
        reml_string_t {
            data: b"b".as_ptr(),
            length: 1,
        },
    );
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(text_resumed)),
        "need_more"
    );
    let text_complete = reml_parse_stream_finish(text_continuation);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status(text_complete)),
        "complete"
    );

    let v2_parser = reml_std_parse_string_v1(&reml_string_t {
        data: b"xy".as_ptr(),
        length: 2,
    });
    let v2_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"x".as_ptr(),
            length: 1,
        },
        false,
    );
    let v2_config = reml_parse_stream_config_v2(64, 64, 0, 1024, true);
    let v2_pending = reml_parse_stream_run_v2_session(v2_parser, v2_feeder, v2_config);
    assert_eq!(reml_parse_stream_received_bytes_v2(v2_pending), 1);
    assert_eq!(reml_parse_stream_reclaimed_bytes_v2(v2_pending), 0);
    let v2_continuation = reml_parse_stream_continuation_v2(v2_pending);
    let v2_wrong_bytes = unsafe { crate::net_box_bytes(b"y") };
    let v2_mode_failure = reml_parse_stream_resume_bytes_v2(v2_continuation, v2_wrong_bytes);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(v2_mode_failure)),
        "failed"
    );
    let v2_resumed = reml_parse_stream_resume_v2(
        v2_continuation,
        reml_string_t {
            data: b"y".as_ptr(),
            length: 1,
        },
    );
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(v2_resumed)),
        "need_more"
    );
    let v2_complete = reml_parse_stream_finish_v2(v2_continuation);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(v2_complete)),
        "complete"
    );
    assert_eq!(reml_parse_stream_received_bytes_v2(std::ptr::null()), -1);
    assert_eq!(reml_parse_stream_reclaimed_bytes_v2(text_complete), -1);
    assert!(reml_parse_stream_rest_v2(text_complete).is_null());

    unsafe {
        dec_ref(wrong_bytes);
        dec_ref(v2_wrong_bytes);
    }
    for outcome in [text_pending, mode_failure, text_resumed, text_complete] {
        assert!(reml_parse_stream_outcome_release(outcome));
    }
    for outcome in [v2_pending, v2_mode_failure, v2_resumed, v2_complete] {
        assert!(reml_parse_stream_outcome_release_v2(outcome));
    }
    assert!(reml_parse_stream_continuation_release(text_continuation));
    assert!(reml_parse_stream_continuation_release_v2(v2_continuation));
    assert!(super::super::reml_parse_stream_feeder_release(text_feeder));
    assert!(super::super::reml_parse_stream_feeder_release(v2_feeder));
    assert!(super::super::reml_parse_stream_config_release(text_config));
    assert!(reml_parse_stream_config_release_v2(v2_config));
    reml_parse_parser_release(text_parser);
    reml_parse_parser_release(v2_parser);
}

pub(super) fn stream_v2_returns_early_remainder_and_reclaims_discarded_state() {
    let literal = reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    };
    let parser = reml_std_parse_string_v1(&literal);
    let early_config = reml_parse_stream_config_v2(64, 64, 0, 1024, false);
    assert!(!early_config.is_null());
    let early_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"abcREST".as_ptr(),
            length: 7,
        },
        false,
    );
    let early = reml_parse_stream_run_v2_session(parser, early_feeder, early_config);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(early)),
        "complete"
    );
    let early_result = reml_parse_stream_to_result_v2(early);
    assert_eq!(string_from_value(early_result.value), Some("abc".into()));
    let span_identity = parse_result_identity(&early_result);
    assert!(!reml_parse_result_span(reml_parse_result_t {
        value: early_result.value,
        diagnostics: early_result.diagnostics,
    })
    .is_null());
    assert!(super::super::result_ownership::contains_span(span_identity));
    let rest = reml_parse_stream_rest_v2(early);
    assert!(reml_parse_stream_outcome_release_v2(early));
    assert_eq!(
        unsafe { crate::net_bytes_from_value(rest) }.unwrap(),
        b"REST"
    );
    assert!(reml_parse_result_release(early_result));
    unsafe { dec_ref(rest) };
    assert!(!super::super::result_ownership::contains_span(
        span_identity
    ));
    assert!(reml_parse_stream_config_release_v2(early_config));

    let record = reml_std_parse_string_v1(&reml_string_t {
        data: b"abcd".as_ptr(),
        length: 4,
    });
    let repeated = reml_std_parse_skip_many_v1(record);
    let repeat_config = reml_parse_stream_config_v2(64, 64, 0, 1024, true);
    let first_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"abcdab".as_ptr(),
            length: 6,
        },
        false,
    );
    let pending = reml_parse_stream_run_v2_session(repeated, first_feeder, repeat_config);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(pending)),
        "need_more"
    );
    let continuation = reml_parse_stream_continuation_v2(pending);
    assert!(!continuation.is_null());
    let resumed = reml_parse_stream_resume_v2(
        continuation,
        reml_string_t {
            data: b"cd".as_ptr(),
            length: 2,
        },
    );
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(resumed)),
        "need_more"
    );
    assert_eq!(reml_parse_stream_reclaimed_bytes_v2(resumed), 8);
    let complete = reml_parse_stream_finish_v2(continuation);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(complete)),
        "complete"
    );
    let repeated_result = reml_parse_stream_to_result_v2(complete);
    assert!(!repeated_result.value.is_null());
    assert!(reml_parse_result_release(repeated_result));

    assert!(reml_parse_stream_outcome_release_v2(pending));
    assert!(reml_parse_stream_outcome_release_v2(resumed));
    assert!(reml_parse_stream_outcome_release_v2(complete));
    assert!(reml_parse_stream_continuation_release_v2(continuation));
    assert!(reml_parse_stream_config_release_v2(repeat_config));
    reml_parse_parser_release(parser);
    reml_parse_parser_release(record);
    reml_parse_parser_release(repeated);
}

pub(super) fn stream_v2_preserves_bounded_recovery_and_diagnostic_excerpts() {
    let expected = reml_std_parse_string_v1(&reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    });
    let sync = reml_std_parse_string_v1(&reml_string_t {
        data: b";".as_ptr(),
        length: 1,
    });
    let fallback = box_string_from_str("fallback");
    let parser = reml_parse_recover_until(expected, sync, fallback.ptr());
    let config = reml_parse_stream_config_v2(2 * 1024 * 1024, 64, 64, 1024, false);
    assert!(!config.is_null());
    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"bad".as_ptr(),
            length: 3,
        },
        false,
    );
    let pending = reml_parse_stream_run_v2_session(parser, feeder, config);
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(pending)),
        "need_more"
    );
    let continuation = reml_parse_stream_continuation_v2(pending);
    let complete = reml_parse_stream_resume_v2(
        continuation,
        reml_string_t {
            data: b";rest".as_ptr(),
            length: 5,
        },
    );
    assert_eq!(
        string_from_ptr(&reml_parse_stream_status_v2(complete)),
        "complete"
    );
    let result = reml_parse_stream_to_result_v2(complete);
    assert_eq!(string_from_value(result.value), Some("fallback".into()));
    let error = parse_error_ref_from_ptr(result.diagnostics.cast())
        .expect("recovery must expose a public structured diagnostic");
    assert_eq!(error.code, Some("parse.recovered.skip"));
    let detail = error
        .extensions
        .get("parse.plan.diagnostic")
        .expect("full plan diagnostic projection");
    assert_eq!(detail["extensions"]["stream_excerpt"]["state"], "available");
    assert_eq!(detail["extensions"]["stream_excerpt"]["bytes"], "6261643b");

    assert!(reml_parse_result_release(result));
    assert!(reml_parse_stream_outcome_release_v2(pending));
    assert!(reml_parse_stream_outcome_release_v2(complete));
    assert!(reml_parse_stream_continuation_release_v2(continuation));
    assert!(reml_parse_stream_config_release_v2(config));
    for parser in [expected, sync, parser] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn stream_v2_exposes_snapshots_and_unavailable_excerpts() {
    let record = reml_std_parse_string_v1(&reml_string_t {
        data: b"abcd".as_ptr(),
        length: 4,
    });
    let repeated = reml_std_parse_skip_many_v1(record);
    let snapshot_config = reml_parse_stream_config_v2(64, 64, 64, 1024, true);
    let snapshot_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"abcd".as_ptr(),
            length: 4,
        },
        false,
    );
    let snapshot_pending =
        reml_parse_stream_run_v2_session(repeated, snapshot_feeder, snapshot_config);
    let snapshot_continuation = reml_parse_stream_continuation_v2(snapshot_pending);
    let snapshot_failed = reml_parse_stream_feeder_error_v2(snapshot_continuation);
    let snapshot_result = reml_parse_stream_to_result_v2(snapshot_failed);
    let snapshot_error = parse_error_ref_from_ptr(snapshot_result.diagnostics.cast()).unwrap();
    let snapshot_detail = &snapshot_error.extensions["parse.plan.diagnostic"];
    assert_eq!(
        snapshot_detail["extensions"]["stream_excerpt"]["state"],
        "snapshot"
    );
    assert_eq!(
        snapshot_detail["extensions"]["stream_excerpt"]["bytes"],
        "64"
    );

    let literal = reml_std_parse_string_v1(&reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    });
    let unavailable_config = reml_parse_stream_config_v2(64, 64, 0, 1024, false);
    let unavailable_feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    let unavailable_pending =
        reml_parse_stream_run_v2_session(literal, unavailable_feeder, unavailable_config);
    let unavailable_continuation = reml_parse_stream_continuation_v2(unavailable_pending);
    let unavailable_failed = reml_parse_stream_feeder_error_v2(unavailable_continuation);
    let unavailable_result = reml_parse_stream_to_result_v2(unavailable_failed);
    let unavailable_error =
        parse_error_ref_from_ptr(unavailable_result.diagnostics.cast()).unwrap();
    let unavailable_detail = &unavailable_error.extensions["parse.plan.diagnostic"];
    assert_eq!(
        unavailable_detail["extensions"]["stream_excerpt"],
        serde_json::json!({
            "state": "unavailable",
            "reason": "budget_exhausted"
        })
    );
    assert!(reml_parse_result_release(snapshot_result));
    assert!(reml_parse_result_release(unavailable_result));

    for outcome in [
        snapshot_pending,
        snapshot_failed,
        unavailable_pending,
        unavailable_failed,
    ] {
        assert!(reml_parse_stream_outcome_release_v2(outcome));
    }
    for continuation in [snapshot_continuation, unavailable_continuation] {
        assert!(reml_parse_stream_continuation_release_v2(continuation));
    }
    for config in [snapshot_config, unavailable_config] {
        assert!(reml_parse_stream_config_release_v2(config));
    }
    for parser in [record, repeated, literal] {
        reml_parse_parser_release(parser);
    }
}

pub(super) fn canonical_binary_handles_endian_tlv_truncation_and_all_stream_splits() {
    let be = reml_parse_bytes_u16_be();
    let be_input = unsafe { crate::net_box_bytes(&[0x12, 0x34]) };
    let be_result = reml_parse_run_bytes(be, be_input, std::ptr::null());
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(be_result.value) },
        0x1234
    );

    let le = reml_parse_bytes_u16_le();
    let le_input = unsafe { crate::net_box_bytes(&[0x34, 0x12]) };
    let le_result = reml_parse_run_bytes(le, le_input, std::ptr::null());
    assert_eq!(
        unsafe { super::super::reml_unbox_i64(le_result.value) },
        0x1234
    );

    let tlv = reml_parse_bytes_length_prefixed_u8(reml_parse_bytes_u16_be(), 16);
    let input = [2_u8, 0x12, 0x34];
    let batch_input = unsafe { crate::net_box_bytes(&input) };
    let batch = reml_parse_run_bytes(tlv, batch_input, std::ptr::null());
    assert_eq!(unsafe { super::super::reml_unbox_i64(batch.value) }, 0x1234);

    let truncated_input = unsafe { crate::net_box_bytes(&[2_u8, 0x12]) };
    let truncated = reml_parse_run_bytes(tlv, truncated_input, std::ptr::null());
    assert!(truncated.value.is_null());
    let error = parse_error_ref_from_ptr(truncated.diagnostics.cast()).unwrap();
    assert_eq!(error.code, Some("parse.binary.incomplete"));

    let config = reml_parse_stream_config(64, 64, 64, 64, 8);
    for split in 0..=input.len() {
        let first = unsafe { crate::net_box_bytes(&input[..split]) };
        let feeder = reml_parse_stream_feeder_bytes(first, false);
        let pending = reml_parse_stream_run(tlv, feeder, config);
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status(pending)),
            "need_more"
        );
        let continuation = reml_parse_stream_continuation(pending);
        let second = unsafe { crate::net_box_bytes(&input[split..]) };
        let resumed = reml_parse_stream_resume_bytes(continuation, second);
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status(resumed)),
            "need_more"
        );
        let complete = reml_parse_stream_finish(continuation);
        assert_eq!(
            string_from_ptr(&reml_parse_stream_status(complete)),
            "complete"
        );
        let streamed = reml_parse_stream_to_result(complete);
        assert_eq!(
            unsafe { super::super::reml_unbox_i64(streamed.value) },
            0x1234
        );
        assert!(reml_parse_stream_outcome_release(pending));
        assert!(reml_parse_stream_outcome_release(resumed));
        assert!(reml_parse_stream_outcome_release(complete));
        assert!(reml_parse_stream_continuation_release(continuation));
    }
}

pub(super) fn canonical_streaming_cancel_race_has_one_terminal_transition() {
    let literal = reml_string_t {
        data: b"abc".as_ptr(),
        length: 3,
    };
    let parser = reml_std_parse_string_v1(&literal);
    let config = reml_parse_stream_config(64, 64, 64, 64, 8);
    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    let pending = reml_parse_stream_run(parser, feeder, config);
    let continuation = reml_parse_stream_continuation(pending);
    let id = super::super::runtime_stream_id(continuation).unwrap();
    let mut statuses = (0..2)
        .map(|_| {
            std::thread::spawn(move || {
                let outcome = super::super::runtime_parse_stream_cancel_id(id);
                let status = string_from_ptr(&reml_parse_stream_status(outcome));
                assert!(reml_parse_stream_outcome_release(outcome));
                status
            })
        })
        .map(|thread| thread.join().unwrap())
        .collect::<Vec<_>>();
    statuses.sort();
    assert_eq!(statuses, ["cancelled", "failed"]);
    assert!(reml_parse_stream_outcome_release(pending));
    assert!(reml_parse_stream_continuation_release(continuation));
}

pub(super) fn stream_carriers_release_shared_feeders_and_unique_continuations_safely() {
    let config = reml_parse_stream_config(64, 64, 64, 64, 8);
    unsafe { super::super::reml_parse_stream_config_retain(config) };
    assert!(super::super::reml_parse_stream_config_release(config));
    assert!(super::super::reml_parse_stream_config_release(config));
    assert!(!super::super::reml_parse_stream_config_release(config));

    let feeder = reml_parse_stream_feeder(
        reml_string_t {
            data: b"a".as_ptr(),
            length: 1,
        },
        false,
    );
    unsafe { super::super::reml_parse_stream_feeder_retain(feeder) };
    assert!(super::super::reml_parse_stream_feeder_release(feeder));
    assert!(super::super::reml_parse_stream_feeder_release(feeder));
    assert!(!super::super::reml_parse_stream_feeder_release(feeder));

    let synthetic = reml_parse_stream_outcome(std::ptr::null_mut());
    unsafe { super::super::reml_parse_stream_outcome_retain(synthetic) };
    assert!(reml_parse_stream_outcome_release(synthetic));
    assert!(reml_parse_stream_outcome_release(synthetic));
    assert!(!reml_parse_stream_outcome_release(synthetic));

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
    let continuation = reml_parse_stream_continuation(pending);
    assert!(!continuation.is_null());
    assert!(reml_parse_stream_continuation(pending).is_null());
    assert!(reml_parse_stream_continuation_release(continuation));
    assert!(!reml_parse_stream_continuation_release(continuation));
    let stale = reml_parse_stream_cancel(continuation);
    assert_eq!(string_from_ptr(&reml_parse_stream_status(stale)), "failed");
    assert!(reml_parse_stream_outcome_release(stale));
    assert!(reml_parse_stream_outcome_release(pending));
    assert!(super::super::reml_parse_stream_feeder_release(feeder));
    assert!(super::super::reml_parse_stream_config_release(config));
    reml_parse_parser_release(parser);
}

pub(super) fn last_pending_outcome_drop_reclaims_unclaimed_sessions() {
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
    let handle = unsafe { super::super::stream_runtime::inspect_stream_outcome(pending) }.unwrap();
    let id = handle.pending_v1_id().expect("pending continuation id");
    assert!(super::super::stream_runtime::stream_v1_is_active(id));
    drop(handle);
    assert!(reml_parse_stream_outcome_release(pending));
    assert!(!super::super::stream_runtime::stream_v1_is_active(id));
    assert!(super::super::reml_parse_stream_feeder_release(feeder));
    assert!(super::super::reml_parse_stream_config_release(config));
    reml_parse_parser_release(parser);
}
