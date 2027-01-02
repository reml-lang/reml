#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::{path::Path, process::Command};

#[test]
fn web_server_reads_query_headers_json_and_form_on_aot() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let example = root.join("docs/examples/networking/web_server");
    let output = Command::new("python3")
        .arg(example.join("verify.py"))
        .env("REML", env!("CARGO_BIN_EXE_reml"))
        .output()
        .expect("Web サーバーのループバック検証を実行する");
    assert!(
        output.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.stdout,
        std::fs::read(example.join("expected.stdout")).unwrap()
    );
}

#[test]
fn http_server_sends_every_final_response_status() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reliability/io");
    let work = tempfile::tempdir().expect("作業用ディレクトリ");
    let output = Command::new("python3")
        .arg(fixtures.join("verify_http_response_status.py"))
        .arg(env!("CARGO_BIN_EXE_reml"))
        .arg(fixtures.join("http_response_status.reml"))
        .arg(work.path().join("observed"))
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
        .expect("応答ステータスの検証を実行する");
    assert!(
        output.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
