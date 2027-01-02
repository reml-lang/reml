//! `std.os.signal` を公開コマンドの LLVM AOT で動かす。
#![cfg(unix)]
use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業ディレクトリ");
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .args(["run", "--timeout-ms", "30000"])
        .args(arguments)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/signal_subscription.reml"
        ))
        .output()
        .expect("reml run")
}

#[test]
fn subscriptions_receive_signals_until_they_close() {
    let output = run(&["--engine", "aot"]);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "signal=15\nsignal=15\nclosed=false\nsignal=2\nclosed=true\n\
         error=subscription is closed\nsubscription is closed\n",
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn unsupported_engines_and_targets_name_the_operation() {
    for (arguments, code) in [
        (
            &["--engine", "mir"][..],
            "execution.mir.operation_unsupported",
        ),
        (
            &[
                "--engine",
                "aot",
                "--target",
                "wasm32-wasip2",
                "--entry",
                "command",
            ],
            "target.wasm.runtime_symbol_unavailable",
        ),
    ] {
        let output = run(arguments);
        assert_ne!(output.status.code(), Some(0));
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains(code), "{message}");
    }
}
