//! `std.net.http` の要求の組み立てと送信を、手元の相手と実際に通信して確かめる。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Output};

const SOURCE: &str = include_str!("fixtures/std_net_http.reml");

fn run(arguments: &[&str], source: &str) -> Output {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let path = directory.path().join("main.reml");
    std::fs::write(&path, source).expect("ソースを書く");
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("run")
        .args(arguments)
        .arg(&path)
        .output()
        .expect("reml を起動する")
}

/// 要求の行、ヘッダー、本文を読み、そのまま文字列で返す。
fn read_request(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 1024];
    loop {
        let size = stream.read(&mut buffer).expect("要求を読む");
        bytes.extend_from_slice(&buffer[..size]);
        let text = String::from_utf8(bytes.clone()).expect("要求は UTF-8");
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("Content-Length: "))
                .map_or(0, |value| value.parse().expect("本文の長さ"));
            if body.len() >= length {
                return text;
            }
        }
        assert!(size > 0, "要求が途中で切れた: {text}");
    }
}

/// `count` 件の要求に答え、受け取った要求を返す。
fn serve(listener: TcpListener, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| {
            let (mut stream, _) = listener.accept().expect("接続を受ける");
            let request = read_request(&mut stream);
            let (status, body) = match (index, request.contains(" /json ")) {
                (_, true) => ("200 OK", r#"{"a":[1]}"#),
                (1, _) => ("404 Not Found", "ok"),
                _ => ("200 OK", "ok"),
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .expect("応答を書く");
            request
        })
        .collect()
}

#[test]
fn requests_are_built_sent_and_limited() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("待ち受けを始める");
    let port = listener.local_addr().expect("待ち受けの番号").port();
    // 取消し済みの要求と、不正なヘッダーの要求は届かない。
    let server = std::thread::spawn(move || serve(listener, 8));
    let output = run(
        &["--engine", "aot", "--capability", "net"],
        &SOURCE.replace("@PORT@", &port.to_string()),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "send=200 ok\n\
         again=404 ok\n\
         limit=net.http.body_too_large 200\n\
         stopped=net.http.cancelled -\n\
         name=net.http.invalid_header -\n\
         value=net.http.invalid_header -\n\
         replaced=200 ok\n\
         get=200 ok\n\
         json={\"a\":[1]}\n\
         depth=net.http.json_depth_exceeded\n\
         not json=net.http.invalid_json\n\
         client=net.http.invalid_client_config\n",
        "{stderr}"
    );
    let requests = server.join().expect("相手の処理");
    let order = format!(
        "POST /order?first=1&name=a%20b&sign=%26%3D HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Connection: close\r\nContent-Length: 7\r\nX-Default: yes\r\nX-Id: 一\r\n\r\npayload"
    );
    assert_eq!(requests[..3], [order.clone(), order.clone(), order]);
    assert!(requests[3].contains("\r\nbad: ok\r\n"), "{}", requests[3]);
    assert!(requests[4].starts_with("GET /order?first=1 HTTP/1.1\r\n"));
}

/// 送信を続けても、残る確保が増えないことを確かめる。
///
/// 1回の送信で監査のイベントが4件残る。履歴が上限の256件に達した後の回数を2つ選び、
/// 終わるときに残った確保の数を比べる。1回に1個でも残れば、差は160個を超える。
#[cfg(target_os = "macos")]
#[test]
fn repeated_requests_do_not_accumulate_memory() {
    let few = remaining_allocations(80);
    let many = remaining_allocations(240);
    assert!(many < few + 80, "80回で {few} 個、240回で {many} 個");
}

#[cfg(target_os = "macos")]
fn remaining_allocations(count: usize) -> usize {
    let listener = TcpListener::bind("127.0.0.1:0").expect("待ち受けを始める");
    let port = listener.local_addr().expect("待ち受けの番号").port();
    let server = std::thread::spawn(move || serve(listener, count));
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    let source = directory.path().join("main.reml");
    let text = include_str!("fixtures/std_net_http_repeat.reml")
        .replace("@PORT@", &port.to_string())
        .replace("@COUNT@", &count.to_string());
    std::fs::write(&source, text).expect("ソースを書く");
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--capability", "net", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let output = Command::new("leaks")
        .args(["--atExit", "--"])
        .arg(artifacts.join("program"))
        .env("REML_LAUNCH_CAPABILITIES", "net@stable")
        .output()
        .expect("leaks を実行する");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        report.contains(" 0 leaks for 0 total leaked bytes"),
        "{report}"
    );
    assert_eq!(server.join().expect("相手の処理").len(), count);
    report
        .lines()
        .find_map(|line| line.split_once(" nodes malloced")?.0.rsplit(' ').next())
        .and_then(|count| count.parse().ok())
        .expect("残った確保の数")
}

#[test]
fn http_is_rejected_for_wasm() {
    let output = run(
        &[
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
        ],
        &SOURCE.replace("@PORT@", "1"),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("target.wasm.native_ffi_unsupported")
            || stderr.contains("execution.wasm.frontend_failed"),
        "{stderr}"
    );
}
