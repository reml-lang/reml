//! 性能比較の結果をCLIとCIのレポートに出す。

use super::super::{fail, take_value};
use std::fs::{self, OpenOptions};
use std::io::Write;

pub(super) fn run(args: &[String]) -> ! {
    let mut input = None;
    let mut summary_path = None;
    let mut gate = false;
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--help" | "-h" => {
                println!("使用法 reml release performance REQUEST.json [--fail-on-performance] [--ci-summary PATH]");
                std::process::exit(0);
            }
            "--fail-on-performance" => gate = true,
            "--ci-summary" => {
                summary_path = Some(
                    take_value(args, &mut index, "--ci-summary")
                        .unwrap_or_else(|error| fail(error)),
                );
            }
            option if option.starts_with('-') => {
                fail(format!("performance.option.unknown: {option}"))
            }
            path if input.is_none() => input = Some(path),
            path => fail(format!("performance.input.unexpected: {path}")),
        }
        index += 1;
    }
    let path = input.unwrap_or_else(|| fail("performance.input.required".into()));
    let bytes = fs::read(path)
        .unwrap_or_else(|error| fail(format!("performance.input.unavailable: {error}")));
    let request: crate::build_performance::Request = serde_json::from_slice(&bytes)
        .unwrap_or_else(|error| fail(format!("performance.input.invalid: {error}")));
    let report = request.evaluate().unwrap_or_else(|error| fail(error));
    let rendered = serde_json::to_string_pretty(&report).expect("性能比較のJSON");
    println!("{rendered}");
    if let Some(path) = summary_path {
        let mut summary = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap_or_else(|error| fail(format!("performance.summary.unavailable: {error}")));
        writeln!(summary, "## ビルド時間の比較\n\n````json\n{rendered}\n````")
            .unwrap_or_else(|error| fail(format!("performance.summary.write_failed: {error}")));
    }
    std::process::exit(i32::from(gate && report.regressed()))
}
