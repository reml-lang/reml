//! タプルを返す関数の結果を分解して受けた値が、AOT の最適化段階によらず同じことを公開 CLI で確かめる。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::Command;

const SOURCE: &str = include_str!("fixtures/tuple_result/pairs.reml");

#[test]
fn destructured_results_agree_at_every_optimization_level() {
    for optimization in ["0", "1", "2"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "aot", "--optimization", optimization])
            .args(["-c", SOURCE])
            .output()
            .expect("Reml のプログラムを実行する");
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "u64,bool=2,true\n\
             u64,u64=18446744073709551615,3\n\
             i64,bool=-4,true\n\
             i64,u64=-5,6\n\
             u8,u32=255,4294967295\n\
             [u64; 4],bool=7,10,true\n\
             [i64; 4],bool=-8,-5,true\n",
            "O{optimization}"
        );
    }
}
