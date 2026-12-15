//! Network audit metadata, event and warning ordering, and host recording dependencies.
use super::{runtime_abi_string_from_abi, RuntimeAbiString};
use ::time::{format_description::well_known::Rfc3339, OffsetDateTime};
pub(super) fn record_net_audit_event(
    mut envelope: crate::audit::AuditEnvelope,
    capability: &'static str,
) -> i32 {
    let timestamp = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into());
    let event = crate::audit::AuditEvent::new(timestamp, {
        envelope.capability = Some(capability.into());
        envelope
    });
    crate::capability::registry::CapabilityRegistry::registry().record_audit_event(event);
    1
}
#[no_mangle]
pub extern "C" fn reml_runtime_net_http_request_audit(
    url: RuntimeAbiString,
    method: RuntimeAbiString,
    request_bytes: i64,
    elapsed_ms: i64,
) -> i32 {
    let url = runtime_abi_string_from_abi(url);
    let method = runtime_abi_string_from_abi(method);
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_http_audit_metadata(
        &mut envelope,
        &crate::audit::NetHttpAuditInfo {
            event: crate::audit::NetHttpAuditEvent::Request,
            url: url.as_deref(),
            method: method.as_deref(),
            status: None,
            request_bytes: u64::try_from(request_bytes).ok(),
            response_bytes: None,
            elapsed_ms: u64::try_from(elapsed_ms).ok(),
        },
    );
    record_network_envelope(envelope, "std.net.http", "net.http.client")
}
#[no_mangle]
pub extern "C" fn reml_runtime_net_http_response_audit(
    url: RuntimeAbiString,
    status: i64,
    response_bytes: i64,
    elapsed_ms: i64,
) -> i32 {
    let url = runtime_abi_string_from_abi(url);
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_http_audit_metadata(
        &mut envelope,
        &crate::audit::NetHttpAuditInfo {
            event: crate::audit::NetHttpAuditEvent::Response,
            url: url.as_deref(),
            method: None,
            status: u16::try_from(status).ok(),
            request_bytes: None,
            response_bytes: u64::try_from(response_bytes).ok(),
            elapsed_ms: u64::try_from(elapsed_ms).ok(),
        },
    );
    record_network_envelope(envelope, "std.net.http", "net.http.client")
}
#[no_mangle]
pub extern "C" fn reml_runtime_net_udp_send_audit(
    peer: RuntimeAbiString,
    request_bytes: i64,
    elapsed_ms: i64,
) -> i32 {
    let peer = runtime_abi_string_from_abi(peer);
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_udp_audit_metadata(
        &mut envelope,
        &crate::audit::NetUdpAuditInfo {
            event: crate::audit::NetUdpAuditEvent::Send,
            peer: peer.as_deref(),
            request_bytes: u64::try_from(request_bytes).ok(),
            response_bytes: None,
            elapsed_ms: u64::try_from(elapsed_ms).ok(),
        },
    );
    record_network_envelope(envelope, "std.net.socket.udp", "net.udp.send")
}
#[no_mangle]
pub extern "C" fn reml_runtime_net_udp_receive_audit(
    peer: RuntimeAbiString,
    response_bytes: i64,
    elapsed_ms: i64,
) -> i32 {
    let peer = runtime_abi_string_from_abi(peer);
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_udp_audit_metadata(
        &mut envelope,
        &crate::audit::NetUdpAuditInfo {
            event: crate::audit::NetUdpAuditEvent::Receive,
            peer: peer.as_deref(),
            request_bytes: None,
            response_bytes: u64::try_from(response_bytes).ok(),
            elapsed_ms: u64::try_from(elapsed_ms).ok(),
        },
    );
    record_network_envelope(envelope, "std.net.socket.udp", "net.udp.receive")
}
#[no_mangle]
pub extern "C" fn reml_runtime_net_tcp_connect_audit(
    url: RuntimeAbiString,
    peer: RuntimeAbiString,
    elapsed_ms: i64,
) -> i32 {
    let url = runtime_abi_string_from_abi(url);
    let peer = runtime_abi_string_from_abi(peer);
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_tcp_connect_audit_metadata(
        &mut envelope,
        url.as_deref(),
        peer.as_deref(),
        u64::try_from(elapsed_ms).ok(),
    );
    record_network_envelope(envelope, "std.net.socket.tcp", "net.tcp.connect")
}

pub(super) fn record_profile_tcp_connect(
    capability: &'static str,
    peer: Option<std::net::SocketAddr>,
    elapsed: std::time::Duration,
    error_key: Option<&str>,
) {
    let peer = peer.map(|peer| peer.to_string());
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_tcp_connect_audit_metadata(
        &mut envelope,
        None,
        peer.as_deref(),
        u64::try_from(elapsed.as_millis()).ok(),
    );
    envelope.insert_metadata("capability.id", serde_json::json!(capability));
    let outcome = if error_key.is_some() {
        "error"
    } else {
        "success"
    };
    envelope.insert_metadata("net.outcome", serde_json::json!(outcome));
    if let Some(key) = error_key {
        envelope.insert_metadata("error.code", serde_json::json!(key));
    }
    record_network_envelope(envelope, "profile.net.tcp", capability);
}

#[no_mangle]
pub extern "C" fn reml_runtime_net_tcp_listen_audit(
    url: RuntimeAbiString,
    listen_port: i64,
) -> i32 {
    let url = runtime_abi_string_from_abi(url);
    let mut envelope = crate::audit::AuditEnvelope::new();
    crate::audit::insert_net_tcp_listen_audit_metadata(
        &mut envelope,
        &crate::audit::NetTcpListenAuditInfo {
            url: url.as_deref(),
            listen_port: u16::try_from(listen_port).ok(),
        },
    );
    record_network_envelope(envelope, "std.net.socket.tcp", "net.tcp.listen")
}

/// Records the regular event first and gets a new timestamp for the missing-metadata warning.
pub(super) fn record_network_envelope(
    envelope: crate::audit::AuditEnvelope,
    helper: &str,
    capability: &'static str,
) -> i32 {
    let warning = crate::audit::build_net_missing_metadata_warning(&envelope, helper);
    let recorded = record_net_audit_event(envelope, capability);
    if let Some(warning) = warning {
        let _ = record_net_audit_event(warning, capability);
    }
    recorded
}

#[cfg(all(test, not(feature = "metrics")))]
mod audit_runtime_tests {
    use super::*;
    use crate::net_socket_abi::socket_runtime_tests::{
        normalize_tcp_connect_event, normalize_tcp_listen_event,
    };
    use serde_json::Value;
    use std::{fs, path::PathBuf};
    #[test]
    fn http_finish_warning_distinguishes_absent_keys_from_null_and_zero() {
        use crate::audit::{
            insert_net_http_audit_metadata, AuditEnvelope, NetHttpAuditEvent, NetHttpAuditInfo,
        };
        use reml_contracts::net_http_audit::{ATTEMPT, FINISH, MISSING_METADATA};
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();
        let mut envelope = AuditEnvelope::new();
        envelope.audit_id = Some(uuid::Uuid::new_v4().to_string());
        insert_net_http_audit_metadata(
            &mut envelope,
            &NetHttpAuditInfo {
                event: NetHttpAuditEvent::Finish,
                request_bytes: Some(0),
                response_bytes: Some(0),
                ..NetHttpAuditInfo::default()
            },
        );
        envelope.insert_metadata(ATTEMPT, Value::Null);
        envelope.insert_metadata("net.outcome", Value::String("cancelled".into()));
        envelope.insert_metadata("error.code", Value::Null);
        record_network_envelope(envelope.clone(), "std.net.http", "net.http.client");
        envelope.metadata.remove("net.status");
        let id = envelope.audit_id.clone();
        record_network_envelope(envelope, "std.net.http", "net.http.client");
        let events = registry.capability_checks();
        let events = &events[baseline..];
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event_kind(), Some(FINISH));
        assert_eq!(events[0].envelope.metadata["net.request_bytes"], 0);
        assert!(events[0].envelope.metadata["net.status"].is_null());
        assert_eq!(events[1].event_kind(), Some(FINISH));
        assert_eq!(events[2].event_kind(), Some(MISSING_METADATA));
        assert_eq!(events[2].envelope.audit_id, id);
        assert_eq!(
            events[2].envelope.metadata["missing.keys"],
            serde_json::json!(["net.status"])
        );
    }

    #[test]
    fn net_audit_ffi_helpers_record_http_and_udp_events() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url = RuntimeAbiString {
            data: "https://example.com/health".as_ptr() as *const i8,
            length: "https://example.com/health".len() as i64,
        };
        let method = RuntimeAbiString {
            data: "GET".as_ptr() as *const i8,
            length: "GET".len() as i64,
        };
        let peer = RuntimeAbiString {
            data: "127.0.0.1:9000".as_ptr() as *const i8,
            length: "127.0.0.1:9000".len() as i64,
        };
        let recv_peer = RuntimeAbiString {
            data: "127.0.0.1:9001".as_ptr() as *const i8,
            length: "127.0.0.1:9001".len() as i64,
        };

        assert_eq!(reml_runtime_net_http_request_audit(url, method, 0, 12), 1);
        assert_eq!(reml_runtime_net_http_response_audit(url, 200, 128, 15), 1);
        assert_eq!(reml_runtime_net_udp_send_audit(peer, 4, 3), 1);
        assert_eq!(reml_runtime_net_udp_receive_audit(recv_peer, 8, 5), 1);

        let events = registry.capability_checks();
        let new_events = &events[baseline..];
        assert_eq!(new_events.len(), 4);
        assert_eq!(
            new_events[0].event_kind(),
            Some("net.http.request"),
            "first event should record HTTP request metadata"
        );
        assert_eq!(
            new_events[1].event_kind(),
            Some("net.http.response"),
            "second event should record HTTP response metadata"
        );
        assert_eq!(
            new_events[2].event_kind(),
            Some("net.udp.send"),
            "third event should record UDP send metadata"
        );
        assert_eq!(
            new_events[3].event_kind(),
            Some("net.udp.receive"),
            "fourth event should record UDP receive metadata"
        );
        assert_eq!(
            new_events[0].envelope.metadata.get("net.method"),
            Some(&serde_json::Value::String("GET".into()))
        );
        assert_eq!(
            new_events[1].envelope.metadata.get("net.status"),
            Some(&serde_json::Value::from(200))
        );
        assert_eq!(
            new_events[2].envelope.metadata.get("net.peer"),
            Some(&serde_json::Value::String("127.0.0.1:9000".into()))
        );
        assert_eq!(
            new_events[3].envelope.metadata.get("net.response_bytes"),
            Some(&serde_json::Value::from(8))
        );

        let normalized: Vec<Value> = new_events
            .iter()
            .map(|event| {
                serde_json::json!({
                    "event.kind": event.event_kind(),
                    "event.domain": event.envelope.metadata.get("event.domain"),
                    "capability": event.envelope.capability,
                    "net.url": event.envelope.metadata.get("net.url"),
                    "net.method": event.envelope.metadata.get("net.method"),
                    "net.status": event.envelope.metadata.get("net.status"),
                    "net.request_bytes": event.envelope.metadata.get("net.request_bytes"),
                    "net.response_bytes": event.envelope.metadata.get("net.response_bytes"),
                    "net.elapsed_ms": event.envelope.metadata.get("net.elapsed_ms"),
                    "net.peer": event.envelope.metadata.get("net.peer"),
                })
            })
            .collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/std-canonical-net-audit-smoke.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            Value::Array(normalized),
            expected,
            "net audit current oracle drifted"
        );
    }
    #[test]
    fn net_audit_ffi_helpers_record_tcp_connect_event() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url = RuntimeAbiString {
            data: "http://127.0.0.1:20001/".as_ptr() as *const i8,
            length: "http://127.0.0.1:20001/".len() as i64,
        };
        let peer = RuntimeAbiString {
            data: "127.0.0.1:20001".as_ptr() as *const i8,
            length: "127.0.0.1:20001".len() as i64,
        };

        assert_eq!(reml_runtime_net_tcp_connect_audit(url, peer, 0), 1);

        let events = registry.capability_checks();
        let new_events = &events[baseline..];
        assert_eq!(new_events.len(), 1);
        assert_eq!(new_events[0].event_kind(), Some("net.tcp.connect"));
        let normalized: Vec<Value> = new_events.iter().map(normalize_tcp_connect_event).collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/std-canonical-net-tcp-connect.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            Value::Array(normalized),
            expected,
            "tcp audit helper oracle drifted"
        );
    }
    #[test]
    fn net_audit_ffi_helpers_record_tcp_listen_event() {
        crate::capability::registry::reset_for_tests();
        let registry = crate::capability::registry::CapabilityRegistry::registry();
        let baseline = registry.capability_checks().len();

        let url = RuntimeAbiString {
            data: "http://127.0.0.1:20002/".as_ptr() as *const i8,
            length: "http://127.0.0.1:20002/".len() as i64,
        };

        assert_eq!(reml_runtime_net_tcp_listen_audit(url, 20002), 1);

        let events = registry.capability_checks();
        let new_events = &events[baseline..];
        assert_eq!(new_events.len(), 1);
        assert_eq!(new_events[0].event_kind(), Some("net.tcp.listen"));
        let normalized: Vec<Value> = new_events.iter().map(normalize_tcp_listen_event).collect();
        let expected_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../tests/expected/runtime_smoke/net/current/std-canonical-net-tcp-listen.audit.json",
        );
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|err| panic!("failed to read {expected_path:?}: {err}"));
        let expected: Value = serde_json::from_str(&expected)
            .unwrap_or_else(|err| panic!("failed to parse {expected_path:?}: {err}"));
        assert_eq!(
            Value::Array(normalized),
            expected,
            "tcp listen audit helper oracle drifted"
        );
    }
}

#[cfg(test)]
mod audit_boundary_tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn invalid_or_out_of_range_fields_stay_null_and_do_not_become_missing_warnings() {
        crate::capability::registry::reset_for_tests();
        let null = RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        };
        assert_eq!(reml_runtime_net_http_request_audit(null, null, -1, -1), 1);
        assert_eq!(reml_runtime_net_http_response_audit(null, 65536, -1, -1), 1);
        assert_eq!(reml_runtime_net_udp_send_audit(null, -1, -1), 1);
        assert_eq!(reml_runtime_net_udp_receive_audit(null, -1, -1), 1);
        assert_eq!(reml_runtime_net_tcp_connect_audit(null, null, -1), 1);
        assert_eq!(reml_runtime_net_tcp_listen_audit(null, 65536), 1);
        let events =
            crate::capability::registry::CapabilityRegistry::registry().capability_checks();
        assert_eq!(events.len(), 6);
        for (event, (kind, capability, keys)) in events.iter().zip([
            (
                "net.http.request",
                "net.http.client",
                &[
                    "net.url",
                    "net.method",
                    "net.request_bytes",
                    "net.elapsed_ms",
                ][..],
            ),
            (
                "net.http.response",
                "net.http.client",
                &[
                    "net.url",
                    "net.status",
                    "net.response_bytes",
                    "net.elapsed_ms",
                ][..],
            ),
            (
                "net.udp.send",
                "net.udp.send",
                &["net.peer", "net.request_bytes", "net.elapsed_ms"][..],
            ),
            (
                "net.udp.receive",
                "net.udp.receive",
                &["net.peer", "net.response_bytes", "net.elapsed_ms"][..],
            ),
            (
                "net.tcp.connect",
                "net.tcp.connect",
                &["net.url", "net.peer", "net.elapsed_ms"][..],
            ),
            (
                "net.tcp.listen",
                "net.tcp.listen",
                &["net.url", "net.listen_port"][..],
            ),
        ]) {
            assert_eq!(event.event_kind(), Some(kind));
            assert_eq!(event.envelope.capability.as_deref(), Some(capability));
            assert!(!event.timestamp.is_empty());
            for key in keys {
                assert_eq!(
                    event.envelope.metadata.get(*key),
                    Some(&Value::Null),
                    "{kind}: {key}"
                );
            }
        }
    }
    #[test]
    fn incomplete_metadata_is_recorded_before_warning_with_the_same_capability() {
        crate::capability::registry::reset_for_tests();
        let mut envelope = crate::audit::AuditEnvelope::new();
        crate::audit::insert_net_tcp_listen_audit_metadata(
            &mut envelope,
            &crate::audit::NetTcpListenAuditInfo {
                url: Some("http://localhost:80"),
                listen_port: Some(80),
            },
        );
        envelope.metadata.remove("net.url");
        envelope.metadata.remove("net.listen_port");
        envelope.capability = Some("previous.capability".into());
        assert_eq!(
            record_network_envelope(envelope, "std.net.socket.tcp", "net.tcp.listen"),
            1
        );
        let events =
            crate::capability::registry::CapabilityRegistry::registry().capability_checks();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_kind(), Some("net.tcp.listen"));
        assert_eq!(events[1].event_kind(), Some("net.audit.missing_metadata"));
        for event in &events {
            assert_eq!(event.envelope.capability.as_deref(), Some("net.tcp.listen"));
            assert!(!event.timestamp.is_empty());
        }
        assert_eq!(
            events[1].envelope.metadata.get("source.event_kind"),
            Some(&Value::String("net.tcp.listen".into()))
        );
        assert_eq!(
            events[1].envelope.metadata.get("helper"),
            Some(&Value::String("std.net.socket.tcp".into()))
        );
        assert_eq!(
            events[1].envelope.metadata.get("missing.keys"),
            Some(&serde_json::json!(["net.listen_port", "net.url"]))
        );
    }
}
