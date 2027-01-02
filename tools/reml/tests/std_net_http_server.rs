//! `std.net.http.server` で待ち受け、手元の相手と実際に通信して確かめる。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const SOURCE: &str = include_str!("fixtures/std_net_http_server.reml");
const GRANTS: &str = "net@stable,net.tcp.listen@stable";

/// `count` 件で終わるサーバーをビルドし、プログラムと待ち受ける番号を返す。
fn build(directory: &Path, count: usize) -> (PathBuf, u16) {
    let port = TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("空いている番号を選ぶ")
        .port();
    let source = directory.join("main.reml");
    let text = SOURCE
        .replace("@PORT@", &port.to_string())
        .replace("@COUNT@", &count.to_string());
    std::fs::write(&source, text).expect("ソースを書く");
    let artifacts = directory.join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    (artifacts.join("program"), port)
}

/// サーバーが待ち受けるまで接続を試し、要求を1つ送って応答全体を返す。
fn exchange(port: u16, request: &str) -> String {
    let limit = Instant::now() + Duration::from_secs(20);
    let mut stream = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => break stream,
            Err(error) => assert!(Instant::now() < limit, "接続できない: {error}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("読み取りの期限");
    stream.write_all(request.as_bytes()).expect("要求を送る");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("応答を読む");
    response
}

const REQUESTS: [&str; 4] = [
    "POST /echo?name=a%20b HTTP/1.1\r\nHost: localhost\r\nX-Tag: t\r\nContent-Length: 2\r\n\r\nok",
    "POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n",
    "GET /hello HTTP/1.1\r\nHost: localhost\r\n\r\n",
    "GET /none HTTP/1.1\r\nHost: localhost\r\n\r\n",
];

#[test]
fn requests_reach_their_handlers_until_the_limit() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let (program, port) = build(directory.path(), REQUESTS.len());
    let server = Command::new(program)
        .env("REML_LAUNCH_CAPABILITIES", GRANTS)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("サーバーを起動する");
    let responses = REQUESTS.map(|request| exchange(port, request));
    let output = server.wait_with_output().expect("サーバーの終了");

    let statuses = [
        "200 OK",
        "422 Unprocessable Content",
        "201 Created",
        "404 Not Found",
    ];
    for (response, status) in responses.iter().zip(statuses) {
        assert!(
            response.starts_with(&format!("HTTP/1.1 {status}\r\n")),
            "{response}"
        );
    }
    let body = responses[0].split_once("\r\n\r\n").expect("本文").1;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body).expect("JSON の応答"),
        serde_json::json!({ "name": "a b", "tag": "t", "path": "/echo" })
    );
    assert!(
        responses[2].ends_with("\r\n\r\nこんにちは!"),
        "{}",
        responses[2]
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ready\n\
         serve=4 3 1\n\
         address=net.http.server.invalid_address\n\
         requests=net.http.server.invalid_shutdown\n\
         status=net.http.server.invalid_status\n\
         redirect=net.http.server.invalid_redirect_status\n\
         duplicate=route[1]: route already exists: GET /\n"
    );
}

/// 権限がなければ、待ち受けを始める前に断る。
#[test]
fn listening_needs_its_own_launch_grant() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let (program, _) = build(directory.path(), 1);
    for grants in ["", "net@stable,net.tcp.connect@stable"] {
        let output = Command::new(&program)
            .env("REML_LAUNCH_CAPABILITIES", grants)
            .output()
            .expect("プログラムを起動する");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.starts_with(
                "serve=execution.capability.denied\n\
                 address=execution.capability.denied\n\
                 requests=execution.capability.denied\n"
            ),
            "{grants}: {stdout}"
        );
    }
}

/// 要求を続けても、残る確保が増えないことを確かめる。1件に1個でも残れば、差は160個になる。
#[cfg(target_os = "macos")]
#[test]
fn repeated_requests_do_not_accumulate_memory() {
    let few = remaining_allocations(40);
    let many = remaining_allocations(200);
    assert!(many < few + 80, "40件で {few} 個、200件で {many} 個");
}

#[cfg(target_os = "macos")]
fn remaining_allocations(count: usize) -> usize {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let (program, port) = build(directory.path(), count);
    let leaks = Command::new("leaks")
        .args(["--atExit", "--"])
        .arg(program)
        .env("REML_LAUNCH_CAPABILITIES", GRANTS)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("leaks を実行する");
    for index in 0..count {
        exchange(port, REQUESTS[index % REQUESTS.len()]);
    }
    let output = leaks.wait_with_output().expect("leaks の終了");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        report.contains(" 0 leaks for 0 total leaked bytes"),
        "{report}"
    );
    report
        .lines()
        .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
        .and_then(|count| count.parse().ok())
        .expect("残った確保の数")
}

#[test]
fn the_server_is_rejected_for_wasm() {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("main.reml");
    std::fs::write(
        &source,
        SOURCE.replace("@PORT@", "1").replace("@COUNT@", "1"),
    )
    .expect("ソースを書く");
    let output: Output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
        ])
        .arg(&source)
        .output()
        .expect("reml を起動する");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("target.wasm.native_ffi_unsupported")
            || stderr.contains("execution.wasm.frontend_failed"),
        "{stderr}"
    );
}
