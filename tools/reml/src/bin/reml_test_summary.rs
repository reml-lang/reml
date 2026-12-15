//! CIで保存したテスト出力を、一つの集計結果に変換する。

use reml_contracts::testing::summary::read_test_run;
use std::io::{self, Read};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [path, exit_code @ ..] = args.as_slice() else {
        return Err("使い方: reml_test_summary REPORT_PATH [PROCESS_EXIT_CODE]".into());
    };
    let exit_code = match exit_code {
        [] => None,
        [code] => Some(code.parse::<i32>().map_err(|error| error.to_string())?),
        _ => return Err("使い方: reml_test_summary REPORT_PATH [PROCESS_EXIT_CODE]".into()),
    };
    let input = if path == "-" {
        let mut input = String::new();
        io::stdin().read_to_string(&mut input).map(|_| input)
    } else {
        std::fs::read_to_string(path)
    }
    .map_err(|error| format!("test.summary.input_unavailable: {path}: {error}"))?;
    let summary = read_test_run(&input, exit_code)?;
    serde_json::to_writer_pretty(io::stdout().lock(), &summary)
        .map_err(|error| error.to_string())?;
    println!();
    Ok(())
}
