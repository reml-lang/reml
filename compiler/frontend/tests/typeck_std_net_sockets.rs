//! `std.net.tcp` と `std.net.udp` の型検査。成果物の解決なしで使え、ハンドルを使い回せることを確かめる。
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn assert_rejected(source: &str, expected: &str) {
    let report = check(source);
    assert!(
        report.violations.iter().any(|v| v.code == expected),
        "{expected}: {:?}",
        report.violations
    );
}

const CONSUMER: &str = r#"use std.net.tcp as Tcp
use std.net.udp as Udp
fn bind(address: SocketAddress) -> Result<TcpListener, NetError> !{net} { Tcp.bind(address, { backlog: 8, reuse_address: true }) }
fn connect(address: SocketAddress, options: ConnectOptions) -> Result<TcpStream, NetError> !{net, io.async} { Tcp.connect(address, options) }
fn accept(listener: TcpListener, cancellation: Cancellation) -> Result<(TcpStream, SocketAddress), NetError> !{net, io.async} { Tcp.accept(listener, cancellation) }
fn stream(stream: TcpStream, data: bytes, cancellation: Cancellation) -> Result<bytes, NetError> !{net, io.async} {
  let _: uint = try Tcp.write(stream, data, cancellation)
  let received = try Tcp.read(stream, 1024 as uint, cancellation)
  let _ = try Tcp.shutdown(stream, ShutdownDirection.Write)
  let _ = try Tcp.close(stream)
  Ok(received)
}
fn listener(listener: TcpListener) -> Result<SocketAddress, NetError> !{net} {
  let address = try Tcp.local_address(listener)
  let _ = try Tcp.close_listener(listener)
  Ok(address)
}
fn udp_bind(address: SocketAddress) -> Result<UdpSocket, NetError> !{net} { Udp.bind(address, { reuse_address: false, broadcast: false }) }
fn udp(socket: UdpSocket, data: bytes, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<(bytes, uint), NetError> !{net, io.async} {
  let address = try Udp.local_address(socket)
  let _: uint = try Udp.send_to(socket, data, address, deadline, cancellation)
  let datagram = try Udp.receive_from(socket, 1024 as uint, deadline, cancellation)
  let _ = try Udp.close(socket)
  Ok((datagram.bytes, datagram.peer.port))
}
"#;

#[test]
fn every_operation_checks_without_a_resolved_artifact() {
    let report = check(CONSUMER);
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn only_operations_that_wait_need_the_async_effect() {
    for line in CONSUMER
        .lines()
        .filter(|line| line.contains("!{net, io.async} { Tcp."))
    {
        let import = "use std.net.tcp as Tcp\n";
        assert_rejected(
            &format!("{import}{}\n", line.replace("net, io.async", "net")),
            "effects.contract.mismatch",
        );
    }
}

#[test]
fn handles_and_options_are_checked() {
    let tcp = "use std.net.tcp as Tcp\n";
    let udp = "use std.net.udp as Udp\n";
    for (import, body) in [
        (tcp, "fn bad(value: int) -> Result<(), NetError> { Tcp.close(value) }"),
        (tcp, "fn bad(value: TcpListener) -> Result<(), NetError> { Tcp.close(value) }"),
        (tcp, "fn bad(value: TcpStream) -> Result<(), NetError> { Tcp.shutdown(value, 1) }"),
        (
            tcp,
            "fn bad(value: TcpStream, live: Cancellation) -> Result<bytes, NetError> { Tcp.read(value, \"1\", live) }",
        ),
        (udp, "fn bad(value: SocketAddress) -> Result<UdpSocket, NetError> { Udp.bind(value, 1) }"),
        (udp, "fn bad(value: TcpStream) -> Result<(), NetError> { Udp.close(value) }"),
    ] {
        assert_rejected(&format!("{import}{body}\n"), "type.mismatch");
    }
}

#[test]
fn a_program_can_reuse_the_type_names() {
    let report = check(
        "type ListenOptions = { name: string }\n\
         type ConnectOptions = { retries: int }\n\
         type UdpOptions = { lines: List<string> }\n\
         fn name(value: ListenOptions) -> string { value.name }\n\
         fn retries(value: ConnectOptions) -> int { value.retries }\n\
         fn count(value: UdpOptions) -> int { base.builtin.list.len(value.lines) }\n",
    );
    assert!(report.is_success(), "{:?}", report.violations);
}
