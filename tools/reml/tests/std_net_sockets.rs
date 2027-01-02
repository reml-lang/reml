//! `std.net.tcp` と `std.net.udp` を公開コマンドの LLVM AOT で動かす。
use std::io::Write;
use std::net::{TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const GRANTS: [&str; 6] = [
    "net",
    "net.tcp.connect",
    "net.tcp.listen",
    "net.udp.bind",
    "net.udp.receive",
    "net.udp.send",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn example(name: &str) -> PathBuf {
    repository().join(format!(
        "tests/examples/practical/std_net/{name}/canonical.reml"
    ))
}

fn fixture(name: &str) -> PathBuf {
    repository().join(format!(
        "tools/reml/tests/fixtures/reliability/io/{name}.reml"
    ))
}

fn run(source: &Path, grants: &[&str], arguments: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業ディレクトリ");
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
    command
        .current_dir(directory.path())
        .args(["run", "--timeout-ms", "30000"]);
    if !arguments.contains(&"--engine") {
        command.args(["--engine", "aot"]);
    }
    for grant in grants {
        command.args(["--capability", grant]);
    }
    command
        .args(arguments)
        .arg(source)
        .output()
        .expect("reml run")
}

fn assert_code(output: &Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn examples_exchange_a_message_and_record_their_operations() {
    for (name, events) in [
        ("tcp_echo", ["net.tcp.listen", "net.tcp.connect"]),
        ("udp_echo", ["net.udp.send", "net.udp.receive"]),
    ] {
        let output = run(&example(name), &GRANTS, &[]);
        assert_code(&output, 0);
        assert_eq!(output.stdout, b"ping\n", "{name}");
        let audit = String::from_utf8_lossy(&output.stderr);
        for event in events {
            assert!(audit.contains(&format!("[audit] {event} ")), "{audit}");
        }
    }
}

#[test]
fn each_operation_needs_its_own_capability() {
    for (name, denied) in [
        ("tcp_echo", "net.tcp.listen"),
        ("tcp_echo", "net.tcp.connect"),
        ("udp_echo", "net.udp.bind"),
        ("udp_echo", "net.udp.send"),
        ("udp_echo", "net.udp.receive"),
    ] {
        let grants: Vec<_> = GRANTS.into_iter().filter(|id| *id != denied).collect();
        let output = run(&example(name), &grants, &[]);
        assert_code(&output, 1);
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(
            message.contains("execution.capability.denied"),
            "{denied}: {message}"
        );
    }
}

#[test]
fn unsupported_engines_and_targets_name_the_operation() {
    for (arguments, code) in [
        (
            &["--engine", "mir"][..],
            "execution.mir.operation_unsupported",
        ),
        (
            &["--target", "wasm32-wasip2", "--entry", "command"],
            "target.wasm.runtime_symbol_unavailable",
        ),
    ] {
        let output = run(&example("udp_echo"), &GRANTS, arguments);
        assert_ne!(output.status.code(), Some(0));
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains(code), "{message}");
    }
}

#[test]
fn automatic_ports_work_on_both_address_families() {
    assert_code(&run(&fixture("socket_auto_port"), &GRANTS, &[]), 42);
}

#[test]
fn closing_one_handle_wakes_operations_that_wait_on_another() {
    // 空いているポートを調べてから閉じる。プログラムは同じ番号を開く。
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let (tcp_address, udp_address) = (tcp.local_addr().unwrap(), udp.local_addr().unwrap());
    drop((tcp, udp));
    let output = run(
        &fixture("socket_pending_close"),
        &[&GRANTS[..], &["io", "filesystem"]].concat(),
        &[
            "--env",
            &format!("REML_TCP_ADDRESS={tcp_address}"),
            "--env",
            &format!("REML_UDP_ADDRESS={udp_address}"),
        ],
    );
    assert_code(&output, 42);
}

#[test]
fn a_closed_stream_is_closed_for_every_copy() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let peer = server.local_addr().unwrap();
    // 1つ目の接続は読み取りを取り消すまで開いておき、2つ目はすぐに閉じる。
    std::thread::spawn(move || {
        let first = server.accept();
        if let Ok((mut second, _)) = server.accept() {
            let _ = second.flush();
        }
        drop(first);
    });
    let output = run(
        &fixture("tcp_shared_close"),
        &GRANTS,
        &["--env", &format!("REML_TCP_PEER={peer}")],
    );
    assert_code(&output, 42);
}

#[test]
fn a_closed_datagram_socket_releases_its_port() {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    drop(socket);
    let output = run(
        &fixture("udp_shared_close"),
        &GRANTS,
        &["--env", &format!("REML_UDP_ADDRESS={address}")],
    );
    assert_code(&output, 42);
}

#[test]
fn old_names_point_to_the_new_operations() {
    for (import, call, expected) in [
        ("use std.net.socket.tcp as Tcp", "Tcp.listen", "std.net.tcp"),
        (
            "use std.net.socket.udp as Udp",
            "Udp.recv_from",
            "std.net.udp",
        ),
        ("use std.net.tcp as Tcp", "Tcp.listen", "Tcp.bind"),
        (
            "use std.net.udp as Udp",
            "Udp.recv_from",
            "Udp.receive_from",
        ),
        (
            "use std.os.signal as Signal",
            "Signal.wait",
            "Signal.subscribe",
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let program = directory.path().join("old.reml");
        std::fs::write(
            &program,
            format!("{import}\nfn main() -> int = {{\n  let old = {call}\n  0\n}}\n"),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .arg("check")
            .arg(&program)
            .output()
            .expect("reml check");
        let message = String::from_utf8_lossy(&output.stdout);
        assert!(!output.status.success(), "{call}");
        assert!(message.contains(expected), "{call}: {message}");
    }
}
