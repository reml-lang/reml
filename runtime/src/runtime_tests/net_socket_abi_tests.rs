use super::*;
use crate::launch_capability_abi::{
    reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
    with_native_launch_capabilities,
};
use crate::{
    p50_cancellation_owner, p50_deadline_owner, p50_record_field, reml_adt_new, reml_adt_payload,
    reml_box_bool, reml_unbox_i64, RESULT_TAG_ERR, RESULT_TAG_OK,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const ALL_GRANTS: &str = "net.tcp.connect@stable,net.tcp.listen@stable,net.udp.bind@stable,\
                          net.udp.receive@stable,net.udp.send@stable";

struct Launch(u64);

impl Launch {
    fn new(grants: &str) -> Self {
        Self(with_native_launch_capabilities(grants.into(), || {
            reml_capture_launch_capabilities_v1()
        }))
    }
}

impl Drop for Launch {
    fn drop(&mut self) {
        reml_release_launch_capabilities_v1(self.0);
    }
}

/// An owned value that is released at the end of the test.
struct Owned(Value);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

fn record(fields: Vec<Value>) -> Owned {
    let mut fields = fields;
    let value = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for field in fields {
        unsafe { dec_ref(field) };
    }
    Owned(value)
}

fn token(cancelled: bool) -> Owned {
    Owned(p50_cancellation_owner(Arc::new(AtomicBool::new(cancelled))))
}

fn flag(value: bool) -> Value {
    unsafe { reml_box_bool(u8::from(value)) }
}

fn listen_options(backlog: i64, reuse: bool) -> Owned {
    record(vec![unsafe { net_box_i64(backlog) }, flag(reuse)])
}

fn udp_options(reuse: bool, broadcast: bool) -> Owned {
    record(vec![flag(reuse), flag(broadcast)])
}

fn connect_options(deadline: Option<Duration>, cancelled: bool) -> Owned {
    let token = p50_cancellation_owner(Arc::new(AtomicBool::new(cancelled)));
    record(vec![deadline.map_or(null_mut(), p50_deadline_owner), token])
}

fn address(text: &str) -> Owned {
    Owned(address_owner(text.parse().unwrap()))
}

fn bytes(value: &[u8]) -> Owned {
    Owned(unsafe { net_box_bytes(value) })
}

/// Returns the payload of an `Ok`, retained apart from its result.
fn ok(result: Value) -> Owned {
    let result = Owned(result);
    if !unsafe { reml_is_ctor_tag(result.0, RESULT_TAG_OK) } {
        panic!("expected Ok, got {:?}", error_fields(result.0));
    }
    let payload = unsafe { reml_adt_payload(result.0) };
    unsafe { crate::inc_ref(payload) };
    Owned(payload)
}

fn error_fields(result: Value) -> (String, i64) {
    assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
    let error = unsafe { reml_adt_payload(result) };
    let key = p50_record_field(error, 0, 5)
        .and_then(|field| unsafe { crate::net_string_from_value(field) })
        .expect("diagnostic key");
    let kind = p50_record_field(error, 1, 5).expect("error kind");
    (key, unsafe { reml_unbox_i64(kind) })
}

fn expect_error(result: Value, key: &str, kind: NetErrorKindTag) {
    let result = Owned(result);
    assert_eq!(error_fields(result.0), (key.to_owned(), kind as i64));
}

fn listener(launch: &Launch) -> (Owned, SocketAddr) {
    let listener = ok(reml_std_net_tcp_bind_v1(
        address("127.0.0.1:0").0,
        listen_options(32, true).0,
        launch.0,
    ));
    let local = ok(reml_std_net_tcp_local_address_v1(listener.0));
    let local = portable_socket_address_from_value(local.0).unwrap();
    (listener, local)
}

fn udp(launch: &Launch) -> (Owned, SocketAddr) {
    let socket = ok(reml_std_net_udp_bind_v1(
        address("127.0.0.1:0").0,
        udp_options(false, false).0,
        launch.0,
    ));
    let local = ok(reml_std_net_udp_local_address_v1(socket.0));
    let local = portable_socket_address_from_value(local.0).unwrap();
    (socket, local)
}

fn connect(launch: &Launch, peer: SocketAddr) -> Value {
    reml_std_net_tcp_connect_v1(
        address(&peer.to_string()).0,
        connect_options(Some(Duration::from_secs(30)), false).0,
        launch.0,
    )
}

#[test]
fn tcp_connects_exchanges_data_and_closes() {
    let _guard = crate::test_support::lock();
    let launch = Launch::new(ALL_GRANTS);
    let live = token(false);
    let (listener, peer) = listener(&launch);
    assert_ne!(peer.port(), 0);
    let client = ok(connect(&launch, peer));
    let accepted = ok(reml_std_net_tcp_accept_v1(listener.0, live.0));
    let server = unsafe { crate::reml_tuple_get(accepted.0, 0) };
    let origin = unsafe { crate::reml_tuple_get(accepted.0, 1) };
    assert_ne!(
        portable_socket_address_from_value(origin).unwrap().port(),
        0
    );

    let written = ok(reml_std_net_tcp_write_v1(
        client.0,
        bytes(b"ping").0,
        live.0,
    ));
    assert_eq!(unsafe { reml_unbox_i64(written.0) }, 4);
    let received = ok(reml_std_net_tcp_read_v1(server, 2, live.0));
    assert_eq!(unsafe { net_bytes_from_value(received.0) }.unwrap(), b"pi");
    let received = ok(reml_std_net_tcp_read_v1(server, 1024, live.0));
    assert_eq!(unsafe { net_bytes_from_value(received.0) }.unwrap(), b"ng");

    let write = Owned(unsafe { reml_adt_new(1, null_mut()) });
    ok(reml_std_net_tcp_shutdown_v1(client.0, write.0));
    let end = ok(reml_std_net_tcp_read_v1(server, 1, live.0));
    assert!(unsafe { net_bytes_from_value(end.0) }.unwrap().is_empty());

    ok(reml_std_net_tcp_close_v1(client.0));
    ok(reml_std_net_tcp_close_v1(server));
    ok(reml_std_net_tcp_close_listener_v1(listener.0));
    let both = Owned(unsafe { reml_adt_new(2, null_mut()) });
    for result in [
        reml_std_net_tcp_close_v1(client.0),
        reml_std_net_tcp_read_v1(client.0, 1, live.0),
        reml_std_net_tcp_write_v1(client.0, bytes(b"x").0, live.0),
        reml_std_net_tcp_shutdown_v1(client.0, both.0),
        reml_std_net_tcp_close_listener_v1(listener.0),
        reml_std_net_tcp_accept_v1(listener.0, live.0),
        reml_std_net_tcp_local_address_v1(listener.0),
    ] {
        expect_error(
            result,
            "net.socket.closed",
            NetErrorKindTag::ConnectionReset,
        );
    }
    // 閉じたポートは、すぐに開き直せる。
    drop(TcpListener::bind(peer).unwrap());
}

#[test]
fn udp_sends_and_receives_whole_datagrams() {
    let _guard = crate::test_support::lock();
    let launch = Launch::new(ALL_GRANTS);
    let live = token(false);
    let (sender, origin) = udp(&launch);
    let (receiver, peer) = udp(&launch);
    let peer = address(&peer.to_string());
    let send = |payload: &[u8]| {
        ok(reml_std_net_udp_send_to_v1(
            sender.0,
            bytes(payload).0,
            peer.0,
            null_mut(),
            live.0,
            launch.0,
        ))
    };
    let receive =
        |limit| reml_std_net_udp_receive_from_v1(receiver.0, limit, null_mut(), live.0, launch.0);

    assert_eq!(unsafe { reml_unbox_i64(send(b"pong").0) }, 4);
    let datagram = ok(receive(4));
    let payload = p50_record_field(datagram.0, 0, 2).unwrap();
    assert_eq!(unsafe { net_bytes_from_value(payload) }.unwrap(), b"pong");
    let from = p50_record_field(datagram.0, 1, 2).unwrap();
    assert_eq!(portable_socket_address_from_value(from), Some(origin));

    send(b"larger");
    expect_error(
        receive(5),
        "net.udp.datagram_too_large",
        NetErrorKindTag::ProtocolViolation,
    );
    send(b"");
    let empty = ok(receive(1));
    let payload = p50_record_field(empty.0, 0, 2).unwrap();
    assert!(unsafe { net_bytes_from_value(payload) }.unwrap().is_empty());

    ok(reml_std_net_udp_close_v1(receiver.0));
    for result in [
        receive(1),
        reml_std_net_udp_close_v1(receiver.0),
        reml_std_net_udp_local_address_v1(receiver.0),
    ] {
        expect_error(
            result,
            "net.socket.closed",
            NetErrorKindTag::ConnectionReset,
        );
    }
}

#[test]
fn cancellation_and_deadlines_stop_every_waiting_operation() {
    let _guard = crate::test_support::lock();
    let launch = Launch::new(ALL_GRANTS);
    let live = token(false);
    let cancelled = token(true);
    let (listener, peer) = listener(&launch);
    let client = ok(connect(&launch, peer));
    let (socket, local) = udp(&launch);
    let local = address(&local.to_string());
    let expired = Owned(p50_deadline_owner(Duration::ZERO));
    for result in [
        reml_std_net_tcp_connect_v1(
            address(&peer.to_string()).0,
            connect_options(None, true).0,
            launch.0,
        ),
        reml_std_net_tcp_accept_v1(listener.0, cancelled.0),
        reml_std_net_tcp_read_v1(client.0, 1, cancelled.0),
        reml_std_net_tcp_write_v1(client.0, bytes(b"x").0, cancelled.0),
        reml_std_net_udp_receive_from_v1(socket.0, 1, null_mut(), cancelled.0, launch.0),
        reml_std_net_udp_send_to_v1(
            socket.0,
            bytes(b"x").0,
            local.0,
            null_mut(),
            cancelled.0,
            launch.0,
        ),
    ] {
        expect_error(result, "net.cancelled", NetErrorKindTag::Timeout);
    }
    for result in [
        reml_std_net_tcp_connect_v1(
            address(&peer.to_string()).0,
            connect_options(Some(Duration::ZERO), false).0,
            launch.0,
        ),
        reml_std_net_udp_receive_from_v1(socket.0, 1, expired.0, live.0, launch.0),
        reml_std_net_udp_send_to_v1(
            socket.0,
            bytes(b"x").0,
            local.0,
            expired.0,
            live.0,
            launch.0,
        ),
    ] {
        expect_error(result, "net.deadline_expired", NetErrorKindTag::Timeout);
    }

    // 待機中の取消しと終了でも起きる。
    for close in [false, true] {
        let flag = Arc::new(AtomicBool::new(false));
        let waiting = Owned(p50_cancellation_owner(Arc::clone(&flag)));
        let (stream, cancellation) = (client.0 as usize, waiting.0 as usize);
        let reader = std::thread::spawn(move || {
            reml_std_net_tcp_read_v1(stream as Value, 1, cancellation as Value) as usize
        });
        std::thread::sleep(Duration::from_millis(30));
        assert!(!reader.is_finished());
        if close {
            ok(reml_std_net_tcp_close_v1(client.0));
        } else {
            flag.store(true, Ordering::Release);
        }
        let (key, kind) = if close {
            ("net.socket.closed", NetErrorKindTag::ConnectionReset)
        } else {
            ("net.cancelled", NetErrorKindTag::Timeout)
        };
        expect_error(reader.join().unwrap() as Value, key, kind);
    }
}

#[test]
fn arguments_are_checked_before_the_system_call() {
    use NetErrorKindTag::*;
    let _guard = crate::test_support::lock();
    let launch = Launch::new(ALL_GRANTS);
    let live = token(false);
    let (socket, _) = udp(&launch);
    let any = address("127.0.0.1:0");
    let too_long = bytes(&vec![0; UDP_MAX_BYTES + 1]);
    let too_much = bytes(&vec![0; TCP_MAX_BYTES + 1]);
    let read = |limit| reml_std_net_tcp_read_v1(null_mut(), limit, live.0);
    let receive =
        |limit| reml_std_net_udp_receive_from_v1(socket.0, limit, null_mut(), live.0, launch.0);
    let bind = |backlog| reml_std_net_tcp_bind_v1(any.0, listen_options(backlog, true).0, launch.0);
    let send = |payload: &Owned| {
        reml_std_net_udp_send_to_v1(socket.0, payload.0, any.0, null_mut(), live.0, launch.0)
    };
    for (result, key, kind) in [
        (read(0), "net.tcp.invalid_read_limit", ProtocolViolation),
        (
            read(TCP_MAX_BYTES as u64 + 1),
            "net.tcp.invalid_read_limit",
            ProtocolViolation,
        ),
        (
            read(u64::MAX),
            "net.tcp.invalid_read_limit",
            ProtocolViolation,
        ),
        (read(1), "net.tcp.invalid_stream", InvalidAddress),
        (
            read(TCP_MAX_BYTES as u64),
            "net.tcp.invalid_stream",
            InvalidAddress,
        ),
        (
            reml_std_net_tcp_write_v1(null_mut(), too_much.0, live.0),
            "net.tcp.invalid_write_limit",
            ProtocolViolation,
        ),
        (receive(0), "net.udp.invalid_limit", ProtocolViolation),
        (
            receive(UDP_MAX_BYTES as u64 + 1),
            "net.udp.invalid_limit",
            ProtocolViolation,
        ),
        (bind(0), "net.tcp.invalid_backlog", ProtocolViolation),
        (bind(4097), "net.tcp.invalid_backlog", ProtocolViolation),
        (
            send(&too_long),
            "net.udp.invalid_payload_limit",
            ProtocolViolation,
        ),
        (
            send(&bytes(b"x")),
            "net.udp.invalid_destination_port",
            InvalidAddress,
        ),
        (
            connect(&launch, "127.0.0.1:0".parse().unwrap()),
            "net.tcp.invalid_destination_port",
            InvalidAddress,
        ),
        (
            reml_std_net_tcp_accept_v1(socket.0, live.0),
            "net.tcp.invalid_listener",
            InvalidAddress,
        ),
        (
            reml_std_net_udp_close_v1(live.0),
            "net.udp.invalid_socket",
            InvalidAddress,
        ),
        (
            reml_std_net_tcp_accept_v1(null_mut(), socket.0),
            "net.invalid_cancellation",
            ProtocolViolation,
        ),
        (
            reml_std_net_udp_bind_v1(null_mut(), udp_options(false, false).0, launch.0),
            "net.address.invalid",
            InvalidAddress,
        ),
        (
            reml_std_net_udp_bind_v1(any.0, null_mut(), launch.0),
            "net.invalid_options",
            ProtocolViolation,
        ),
    ] {
        expect_error(result, key, kind);
    }
}

#[test]
fn address_reuse_follows_the_option() {
    let _guard = crate::test_support::lock();
    let launch = Launch::new(ALL_GRANTS);
    for (reuse, both) in [(true, true), (false, false)] {
        let bind = |port: u16| {
            reml_std_net_udp_bind_v1(
                address(&format!("224.0.0.251:{port}")).0,
                udp_options(reuse, false).0,
                launch.0,
            )
        };
        let first = ok(bind(0));
        let local = ok(reml_std_net_udp_local_address_v1(first.0));
        let port = portable_socket_address_from_value(local.0).unwrap().port();
        let second = bind(port);
        if both {
            ok(second);
        } else {
            expect_error(
                second,
                "net.udp.bind_address_in_use",
                NetErrorKindTag::InvalidAddress,
            );
        }
    }
    // 待ち受け中のTCPポートは、どちらでも重ねて開けない。
    let (_listener, local) = listener(&launch);
    expect_error(
        reml_std_net_tcp_bind_v1(
            address(&local.to_string()).0,
            listen_options(1, true).0,
            launch.0,
        ),
        "net.tcp.bind_address_in_use",
        NetErrorKindTag::InvalidAddress,
    );
    let ipv6 = ok(reml_std_net_tcp_bind_v1(
        address("[::1]:0").0,
        listen_options(1, false).0,
        launch.0,
    ));
    let local = ok(reml_std_net_tcp_local_address_v1(ipv6.0));
    assert!(portable_socket_address_from_value(local.0)
        .unwrap()
        .is_ipv6());
}

#[test]
fn every_entry_point_needs_its_own_launch_grant() {
    let _guard = crate::test_support::lock();
    let granted = Launch::new(ALL_GRANTS);
    let live = token(false);
    let (socket, local) = udp(&granted);
    let local = address(&local.to_string());
    for (id, run) in [
        (
            TCP_CONNECT_CAPABILITY,
            &(|launch: &Launch| connect(launch, "127.0.0.1:0".parse().unwrap()))
                as &dyn Fn(&Launch) -> Value,
        ),
        (TCP_LISTEN_CAPABILITY, &|launch: &Launch| {
            reml_std_net_tcp_bind_v1(local.0, null_mut(), launch.0)
        }),
        (UDP_BIND_CAPABILITY, &|launch: &Launch| {
            reml_std_net_udp_bind_v1(local.0, null_mut(), launch.0)
        }),
        (UDP_SEND_CAPABILITY, &|launch: &Launch| {
            let payload = bytes(b"x");
            reml_std_net_udp_send_to_v1(socket.0, payload.0, local.0, null_mut(), live.0, launch.0)
        }),
        (UDP_RECEIVE_CAPABILITY, &|launch: &Launch| {
            reml_std_net_udp_receive_from_v1(socket.0, 0, null_mut(), live.0, launch.0)
        }),
    ] {
        let others = ALL_GRANTS
            .split(',')
            .map(str::trim)
            .filter(|grant| !grant.starts_with(&format!("{id}@")))
            .collect::<Vec<_>>();
        assert_eq!(others.len(), 4, "{id}");
        let denied = Launch::new(&others.join(","));
        expect_error(
            run(&denied),
            "execution.capability.denied",
            NetErrorKindTag::PermissionDenied,
        );
        let only = Launch::new(&format!("{id}@stable"));
        let result = Owned(run(&only));
        if unsafe { reml_is_ctor_tag(result.0, RESULT_TAG_ERR) } {
            assert_ne!(
                error_fields(result.0).0,
                "execution.capability.denied",
                "{id}"
            );
        }
    }
}

#[test]
fn operations_record_their_capability_and_outcome() {
    let _guard = crate::test_support::lock();
    let registry = crate::capability::CapabilityRegistry::registry();
    let launch = Launch::new(ALL_GRANTS);
    let live = token(false);
    let baseline = registry.recorded_capability_checks();

    let (listening, peer) = listener(&launch);
    ok(connect(&launch, peer));
    ok(reml_std_net_tcp_close_listener_v1(listening.0));
    drop(listening);
    expect_error(
        connect(&launch, peer),
        "net.tcp.connect_connection_refused",
        NetErrorKindTag::ConnectionRefused,
    );
    let (socket, local) = udp(&launch);
    let target = address(&local.to_string());
    ok(reml_std_net_udp_send_to_v1(
        socket.0,
        bytes(b"abc").0,
        target.0,
        null_mut(),
        live.0,
        launch.0,
    ));
    ok(reml_std_net_udp_receive_from_v1(
        socket.0,
        8,
        null_mut(),
        live.0,
        launch.0,
    ));

    let events = registry.capability_checks_since(baseline);
    let events = events
        .iter()
        .map(|event| {
            event.validate().unwrap();
            let metadata = &event.envelope.metadata;
            (
                event.event_kind().unwrap().to_owned(),
                event.envelope.capability.clone().unwrap(),
                ["net.listen_port", "net.peer", "net.outcome", "error.code"]
                    .into_iter()
                    .chain(["net.request_bytes", "net.response_bytes"])
                    .filter_map(|key| metadata.get(key).filter(|value| !value.is_null()))
                    .map(ToString::to_string)
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let text = |value: SocketAddr| format!("\"{value}\"");
    let check = |id: &str| ("capability_check".to_owned(), id.to_owned(), Vec::new());
    let event = |id: &str, values: Vec<String>| (id.to_owned(), id.to_owned(), values);
    assert_eq!(
        events,
        [
            check(TCP_LISTEN_CAPABILITY),
            event(TCP_LISTEN_CAPABILITY, vec![peer.port().to_string()]),
            check(TCP_CONNECT_CAPABILITY),
            event(
                TCP_CONNECT_CAPABILITY,
                vec![text(peer), "\"success\"".into()]
            ),
            check(TCP_CONNECT_CAPABILITY),
            event(
                TCP_CONNECT_CAPABILITY,
                vec![
                    text(peer),
                    "\"error\"".into(),
                    "\"net.tcp.connect_connection_refused\"".into()
                ]
            ),
            check(UDP_BIND_CAPABILITY),
            check(UDP_SEND_CAPABILITY),
            event(UDP_SEND_CAPABILITY, vec![text(local), "3".into()]),
            check(UDP_RECEIVE_CAPABILITY),
            event(UDP_RECEIVE_CAPABILITY, vec![text(local), "3".into()]),
        ]
    );
}

#[test]
fn io_failures_keep_their_public_kind() {
    use io::ErrorKind;
    use NetErrorKindTag::*;
    for (failure, kind, key) in [
        (
            ErrorKind::ConnectionRefused,
            ConnectionRefused,
            "connection_refused",
        ),
        (ErrorKind::TimedOut, Timeout, "timeout"),
        (
            ErrorKind::PermissionDenied,
            PermissionDenied,
            "permission_denied",
        ),
        (ErrorKind::AddrInUse, InvalidAddress, "address_in_use"),
        (
            ErrorKind::AddrNotAvailable,
            InvalidAddress,
            "invalid_address",
        ),
        (ErrorKind::BrokenPipe, ConnectionReset, "connection_reset"),
        (
            ErrorKind::HostUnreachable,
            NetworkUnreachable,
            "unreachable",
        ),
        (
            ErrorKind::NetworkUnreachable,
            NetworkUnreachable,
            "unreachable",
        ),
        (ErrorKind::Other, Unsupported, "failed"),
    ] {
        expect_error(
            io_error("tcp.read", failure.into()),
            &format!("net.tcp.read_{key}"),
            kind,
        );
    }
}
