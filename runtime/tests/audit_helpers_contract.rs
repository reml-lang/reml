use reml_runtime::audit::{
    insert_net_http_audit_metadata, insert_net_udp_audit_metadata, insert_process_audit_metadata,
    insert_signal_audit_metadata, map_diff_to_changes, record_change_set, AuditEnvelope,
    NetHttpAuditEvent, NetHttpAuditInfo, NetUdpAuditEvent, NetUdpAuditInfo, ProcessAuditEvent,
    ProcessAuditInfo, SignalAuditEvent, SignalAuditInfo,
};
use reml_runtime::collections::persistent::btree::PersistentMap;
use reml_runtime::io::{WatchEvent, WatcherEventRecorder};
use reml_runtime::path::PathBuf;
use reml_runtime::runtime::Signal;
use reml_runtime::system::process::{Command, ProcessId};
use serde_json::Value;

#[test]
fn system_audit_helpers_fill_required_metadata_keys() {
    let program = PathBuf::try_from("/bin/echo").expect("valid path");
    let command = Command::new(program);
    let mut envelope = AuditEnvelope::new();
    let process_info = ProcessAuditInfo {
        event: ProcessAuditEvent::Spawn,
        pid: Some(42 as ProcessId),
        command: Some(&command),
        exit_status: None,
        signal: None,
    };
    insert_process_audit_metadata(&mut envelope, &process_info);
    assert_eq!(
        envelope.metadata.get("event.kind"),
        Some(&Value::String("process.spawn".into()))
    );
    assert_eq!(
        envelope.metadata.get("event.domain"),
        Some(&Value::String("platform.system".into()))
    );
    assert!(envelope.metadata.contains_key("process.command"));
    assert!(envelope.metadata.contains_key("process.pid"));

    let signal_info = SignalAuditInfo {
        event: SignalAuditEvent::Raise,
        signal: 2 as Signal,
        target_pid: None,
        detail: None,
        raw_code_policy: None,
    };
    insert_signal_audit_metadata(&mut envelope, &signal_info);
    assert_eq!(
        envelope.metadata.get("event.kind"),
        Some(&Value::String("signal.raise".into()))
    );
    assert!(envelope.metadata.contains_key("signal.signal"));
    assert_eq!(envelope.metadata.get("signal.raw_code"), Some(&Value::Null));
}

#[test]
fn watcher_audit_snapshot_exposes_expected_json_keys() {
    let recorder = WatcherEventRecorder::new(vec![std::path::PathBuf::from("root")]);
    recorder.record_event(
        &WatchEvent::Created(std::path::PathBuf::from("root/file.txt")),
        3,
        10,
    );
    let metadata = recorder.snapshot().into_metadata();

    assert!(metadata.contains_key("io.watch.paths"));
    assert!(metadata.contains_key("io.watch.events_total"));
    let events = metadata
        .get("io.watch.events")
        .and_then(Value::as_array)
        .expect("events must be array");
    assert_eq!(events.len(), 1);
    let event = events[0].as_object().expect("event must be object");
    assert!(event.contains_key("kind"));
    assert!(event.contains_key("path"));
    assert!(event.contains_key("queue_size"));
    assert!(event.contains_key("delay_ns"));
    let timestamp = event
        .get("timestamp")
        .and_then(Value::as_object)
        .expect("timestamp must be object");
    assert!(timestamp.contains_key("seconds"));
    assert!(timestamp.contains_key("nanos"));
}

#[test]
fn collections_diff_can_be_recorded_into_audit_envelope() {
    let base = PersistentMap::new().insert("alpha", 1).insert("beta", 2);
    let updated = base.insert("beta", 3).insert("gamma", 4);
    let change_set = map_diff_to_changes(&base, &updated).expect("diff");
    let envelope = record_change_set(AuditEnvelope::new(), &change_set);
    let change_set_json = envelope
        .change_set
        .as_ref()
        .expect("change_set should be recorded");
    assert_eq!(change_set_json["summary"]["total"], Value::from(2));
    assert_eq!(
        envelope.metadata.get("event.kind"),
        Some(&Value::String("collections.diff".into()))
    );
}

#[test]
fn net_audit_helpers_fill_http_and_udp_metadata_keys() {
    let mut http = AuditEnvelope::new();
    insert_net_http_audit_metadata(
        &mut http,
        &NetHttpAuditInfo {
            event: NetHttpAuditEvent::Request,
            url: Some("https://example.com/health"),
            method: Some("GET"),
            status: None,
            request_bytes: Some(0),
            response_bytes: None,
            elapsed_ms: Some(12),
        },
    );
    assert_eq!(
        http.metadata.get("event.kind"),
        Some(&Value::String("net.http.request".into()))
    );
    assert_eq!(
        http.metadata.get("event.domain"),
        Some(&Value::String("std.net".into()))
    );
    assert_eq!(
        http.metadata.get("net.url"),
        Some(&Value::String("https://example.com/health".into()))
    );
    assert_eq!(
        http.metadata.get("net.method"),
        Some(&Value::String("GET".into()))
    );
    assert_eq!(http.metadata.get("net.status"), Some(&Value::Null));
    assert_eq!(
        http.metadata.get("net.request_bytes"),
        Some(&Value::from(0))
    );
    assert_eq!(http.metadata.get("net.elapsed_ms"), Some(&Value::from(12)));
    assert_eq!(http.metadata.get("net.response_bytes"), Some(&Value::Null));

    let mut response = AuditEnvelope::new();
    insert_net_http_audit_metadata(
        &mut response,
        &NetHttpAuditInfo {
            event: NetHttpAuditEvent::Response,
            url: Some("https://example.com/health"),
            method: None,
            status: Some(200),
            request_bytes: None,
            response_bytes: Some(128),
            elapsed_ms: Some(15),
        },
    );
    assert_eq!(response.metadata.get("net.method"), Some(&Value::Null));
    assert_eq!(
        response.metadata.get("net.request_bytes"),
        Some(&Value::Null)
    );
    assert_eq!(
        response.metadata.get("net.response_bytes"),
        Some(&Value::from(128))
    );

    let mut udp = AuditEnvelope::new();
    insert_net_udp_audit_metadata(
        &mut udp,
        &NetUdpAuditInfo {
            event: NetUdpAuditEvent::Send,
            peer: Some("127.0.0.1:9000"),
            request_bytes: Some(4),
            response_bytes: None,
            elapsed_ms: Some(3),
        },
    );
    assert_eq!(
        udp.metadata.get("event.kind"),
        Some(&Value::String("net.udp.send".into()))
    );
    assert_eq!(
        udp.metadata.get("net.peer"),
        Some(&Value::String("127.0.0.1:9000".into()))
    );
    assert_eq!(udp.metadata.get("net.request_bytes"), Some(&Value::from(4)));
    assert_eq!(udp.metadata.get("net.response_bytes"), Some(&Value::Null));
    assert_eq!(udp.metadata.get("net.elapsed_ms"), Some(&Value::from(3)));

    let mut udp_receive = AuditEnvelope::new();
    insert_net_udp_audit_metadata(
        &mut udp_receive,
        &NetUdpAuditInfo {
            event: NetUdpAuditEvent::Receive,
            peer: Some("127.0.0.1:9001"),
            request_bytes: None,
            response_bytes: Some(8),
            elapsed_ms: Some(5),
        },
    );
    assert_eq!(
        udp_receive.metadata.get("event.kind"),
        Some(&Value::String("net.udp.receive".into()))
    );
    assert_eq!(
        udp_receive.metadata.get("net.peer"),
        Some(&Value::String("127.0.0.1:9001".into()))
    );
    assert_eq!(
        udp_receive.metadata.get("net.request_bytes"),
        Some(&Value::Null)
    );
    assert_eq!(
        udp_receive.metadata.get("net.response_bytes"),
        Some(&Value::from(8))
    );
    assert_eq!(
        udp_receive.metadata.get("net.elapsed_ms"),
        Some(&Value::from(5))
    );
}
