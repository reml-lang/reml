//! 試験の既定のスレッド数を1にする。
//!
//! 単体試験と一部の統合試験は、プロセス全体で共有するフック、登録表、記録を書き換えるため、
//! 同じプロセスで並列に実行できない。該当する統合試験もこのファイルを読み込む。libtest が環境変数を読む前に、読み込み時の初期化で設定する。
//! 外部で指定された値と `--test-threads` は、そのまま優先される。

extern "C" fn default_to_one_thread() {
    const VARIABLE: &str = "RUST_TEST_THREADS";
    if std::env::var_os(VARIABLE).is_none() {
        // `main` より前なので、環境変数を読むスレッドはほかにない。
        unsafe { std::env::set_var(VARIABLE, "1") };
    }
}

#[used]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(windows, link_section = ".CRT$XCU")]
#[cfg_attr(not(any(target_os = "macos", windows)), link_section = ".init_array")]
static DEFAULT_TO_ONE_THREAD: extern "C" fn() = default_to_one_thread;

#[test]
fn 試験の既定は直列になる() {
    assert!(std::env::var_os("RUST_TEST_THREADS").is_some());
}
