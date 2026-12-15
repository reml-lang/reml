//! Tests actor results, rejection behavior, and ownership.
use super::*;

pub(super) fn actor_channel_bridge_supports_compiled_smoke_first_lane() {
    let codec = crate::parse::ffi::reml_string_t {
        data: "identity".as_ptr(),
        length: "identity".len() as i64,
    };
    let channel = unsafe { Actor_u002Ecreate_channel(8, codec) };
    let channel = decode_ok_payload(channel);
    assert!(
        !channel.is_null(),
        "create_channel should return an Ok payload"
    );

    let send_result = unsafe { Actor_u002Esend(channel, 7) };
    assert_eq!(
        unsafe { reml_unbox_i64(send_result) },
        0,
        "send placeholder should report success"
    );

    let received = unsafe { Actor_u002Ereceive(channel) };
    assert_eq!(
        unsafe { reml_unbox_i64(received) },
        7,
        "receive should observe the queued payload"
    );

    let empty = unsafe { Actor_u002Ereceive(channel) };
    assert_eq!(
        unsafe { reml_unbox_i64(empty) },
        -2,
        "empty open channel must remain pending instead of returning zero"
    );
    let closed = unsafe { Actor_u002Eclose_channel(channel) };
    assert_eq!(unsafe { reml_unbox_i64(closed) }, 0);
    let closed_empty = unsafe { Actor_u002Ereceive(channel) };
    assert_eq!(
        unsafe { reml_unbox_i64(closed_empty) },
        -3,
        "closed empty channel must be distinct from pending"
    );
    assert!(super::super::reml_std_concurrency_channel_release(channel));
}

pub(super) fn actor_channel_bridge_enforces_capacity_and_codec() {
    let codec = crate::parse::ffi::reml_string_t {
        data: "identity".as_ptr(),
        length: "identity".len() as i64,
    };
    let channel = unsafe { Actor_u002Ecreate_channel(1, codec) };
    let channel = decode_ok_payload(channel);
    assert_eq!(unsafe { reml_unbox_i64(Actor_u002Esend(channel, 1)) }, 0);
    assert_eq!(
        unsafe { reml_unbox_i64(Actor_u002Esend(channel, 2)) },
        -2,
        "full channel must report pending/backpressure"
    );

    let unsupported = crate::parse::ffi::reml_string_t {
        data: "json".as_ptr(),
        length: "json".len() as i64,
    };
    let result = unsafe { Actor_u002Ecreate_channel(1, unsupported) };
    let _ = decode_err_payload(result);
    assert!(super::super::reml_std_concurrency_channel_release(channel));
}

pub(super) fn p50_actor_channel_shares_typed_endpoints_and_six_field_metrics() {
    use crate::{reml_adt_payload, reml_is_ctor_tag};
    use reml_contracts::channel_metrics::{MEASURED_TAG, NO_SAMPLES_TAG};

    unsafe {
        let codec = boxed_string_value("identity");
        let created = super::super::reml_std_concurrency_actor_create_channel(2, codec);
        dec_ref(codec);
        let endpoints = decode_ok_payload(created);
        let sender = reml_tuple_get(endpoints, 0);
        let receiver = reml_tuple_get(endpoints, 1);

        let sent = super::super::reml_std_concurrency_actor_send(sender, reml_box_i64(17));
        assert!(reml_is_ctor_Ok(sent));
        dec_ref(sent);

        let channel_id = boxed_string_value("actor.typed");
        let options = build_channel_metric_options_value();
        let metrics_result =
            super::super::reml_std_concurrency_actor_channel_metrics(receiver, channel_id, options);
        dec_ref(channel_id);
        dec_ref(options);
        let metrics = decode_ok_payload(metrics_result);
        super::super::inc_ref(metrics);
        dec_ref(metrics_result);

        let snapshot = super::super::reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
        let sample = decode_ok_payload(snapshot);
        assert_eq!(reml_unbox_i64(super::super::net_field_ptr(sample, 0)), 1);
        let dropped = super::super::net_field_ptr(sample, 1);
        assert!(reml_is_ctor_tag(dropped, MEASURED_TAG));
        assert_eq!(reml_unbox_i64(reml_adt_payload(dropped)), 0);
        for slot in [2, 3] {
            assert!(reml_is_ctor_tag(
                super::super::net_field_ptr(sample, slot),
                NO_SAMPLES_TAG
            ));
        }
        let throughput = super::super::net_field_ptr(sample, 4);
        if reml_is_ctor_tag(throughput, MEASURED_TAG) {
            assert_eq!(reml_unbox_float(reml_adt_payload(throughput)), 0.0);
        } else {
            assert!(reml_is_ctor_tag(throughput, NO_SAMPLES_TAG));
        }
        assert_eq!(
            super::super::reml_get_type_tag(super::super::net_field_ptr(sample, 5)),
            super::super::REML_TAG_RECORD
        );
        dec_ref(snapshot);

        let received = super::super::reml_std_concurrency_actor_receive(receiver);
        assert_eq!(reml_unbox_i64(decode_ok_payload(received)), 17);
        dec_ref(received);
        let closed = super::super::reml_std_concurrency_actor_close_channel(sender);
        assert!(reml_is_ctor_Ok(closed));
        dec_ref(closed);

        assert!(super::super::reml_std_concurrency_channel_metrics_release(
            metrics
        ));
        dec_ref(created);
    }
}

pub(super) fn actor_channel_metrics_bridge_supports_compiled_smoke_followup_lane() {
    let codec = crate::parse::ffi::reml_string_t {
        data: "identity".as_ptr(),
        length: "identity".len() as i64,
    };
    let channel = unsafe { Actor_u002Ecreate_channel(8, codec) };
    let channel = decode_ok_payload(channel);
    let send_result = unsafe { Actor_u002Esend(channel, 11) };
    assert_eq!(
        unsafe { reml_unbox_i64(send_result) },
        0,
        "send placeholder should report success before metrics snapshot"
    );

    let scope = super::super::reml_runtime_execution_scope(
        boxed_string_value("concurrency.actor"),
        boxed_string_value("metrics"),
        build_string_array(&["receiver"]),
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let opts = build_channel_metric_options_value();
    let metrics = unsafe {
        Actor_u002Echannel_metrics(
            scope,
            channel,
            crate::parse::ffi::reml_string_t {
                data: "actor.receiver".as_ptr(),
                length: "actor.receiver".len() as i64,
            },
            opts,
        )
    };
    let metrics = decode_ok_payload(metrics);
    assert!(
        !metrics.is_null(),
        "channel_metrics should return an opaque Ok handle"
    );

    let snapshot = unsafe { Actor_u002Esnapshot_channel_metrics(metrics) };
    let payload = decode_ok_payload(snapshot);
    assert_eq!(
        unsafe { reml_unbox_i64(super::super::net_field_ptr(payload, 0)) },
        1,
        "snapshot should observe the queued message count as queue depth"
    );
    assert_eq!(
        unsafe { reml_unbox_i64(super::super::net_field_ptr(payload, 1)) },
        0,
        "snapshot placeholder keeps dropped_messages at zero"
    );
    assert!(
        (unsafe { reml_unbox_float(super::super::net_field_ptr(payload, 2)) } - 0.0).abs()
            < f64::EPSILON,
        "snapshot placeholder keeps throughput_per_sec at zero"
    );
    let observed_at =
        unsafe { super::super::net_string_from_value(super::super::net_field_ptr(payload, 3)) }
            .expect("snapshot should include an observed_at timestamp");
    assert!(
        observed_at.contains('T'),
        "observed_at should be serialized as an RFC3339-like timestamp"
    );
    assert!(super::super::reml_std_concurrency_channel_metrics_release(
        metrics
    ));
    assert!(!super::super::reml_std_concurrency_channel_metrics_release(
        metrics
    ));
    let stale = unsafe { Actor_u002Esnapshot_channel_metrics(metrics) };
    let _ = decode_err_payload(stale);
    assert!(super::super::reml_std_concurrency_channel_release(channel));
}

pub(super) fn actor_channel_metrics_report_a_stale_handle_after_release() {
    let codec = crate::parse::ffi::reml_string_t {
        data: "identity".as_ptr(),
        length: "identity".len() as i64,
    };
    let channel = decode_ok_payload(unsafe { Actor_u002Ecreate_channel(1, codec) });
    let metrics = decode_ok_payload(unsafe {
        Actor_u002Echannel_metrics(
            std::ptr::null_mut(),
            channel,
            crate::parse::ffi::reml_string_t {
                data: "channel.stale".as_ptr(),
                length: "channel.stale".len() as i64,
            },
            build_channel_metric_options_value(),
        )
    });
    assert!(super::super::reml_std_concurrency_channel_release(channel));
    let snapshot = unsafe { Actor_u002Esnapshot_channel_metrics(metrics) };
    let _ = decode_err_payload(snapshot);
    assert!(super::super::reml_std_concurrency_channel_metrics_release(
        metrics
    ));
}
