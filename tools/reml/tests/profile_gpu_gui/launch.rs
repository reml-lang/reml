use std::process::Command;

pub(super) fn assert_launch(program: &std::path::Path, profile: &str, cases: &[(&str, i32)]) {
    for &(grant, expected) in cases {
        // フォーカスを取得できない環境でも手動操作を待ち続けない。
        let mut child = Command::new(program)
            .env(
                reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV,
                grant,
            )
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .expect("試験アプリを起動");
        let start = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() >= std::time::Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("試験アプリが30秒以内に終了しませんでした。");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            child.wait().unwrap().code(),
            Some(expected),
            "{profile} {grant}"
        );
    }
}
