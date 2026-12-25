use std::process::Command;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn csv_distinguishes_clean_eof_recoverable_records_and_terminal_failures() {
    use std::fs;

    let workspace = tempfile::tempdir().expect("CSV検証用ディレクトリ");
    let files: [(&str, &[u8]); 7] = [
        ("normal.csv", b"\"multi\nline\",\"say\"\"hi\"\r\nlast,line"),
        ("empty.csv", b""),
        (
            "recover.csv",
            b"good,first\r\n\"has\"\"quote\xff\nsecond\",discard\r\nafter,ok",
        ),
        ("recover-final.csv", b"\xff,ok"),
        ("unclosed.csv", b"\"broken\nnext,row"),
        ("syntax.csv", b"\"ok\"x,y"),
        ("limits.csv", b"a,long"),
    ];
    for (name, contents) in files {
        fs::write(workspace.path().join(name), contents).unwrap();
    }
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/reliability/io/csv_record_recovery.reml"
    );
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(workspace.path())
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "filesystem",
            fixture,
        ])
        .output()
        .expect("公開CSVの実行");
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
