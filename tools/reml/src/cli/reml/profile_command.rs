//! MIR実行を観測し、採取したスタックかDSL区間の計測値を保存する。

use super::{fail, run_build_command, take_value};
use reml_contracts::execution::{ExecutionOutcome, ExecutionTerminationKind};
use reml_interpreter::{ProfileMode, ProfileRecorder, ProfileReport};
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(super) struct ProfileRequest {
    destination: PathBuf,
    interval_ms: Option<u64>,
}

#[derive(Serialize)]
struct Report {
    schema: &'static str,
    interval_ms: Option<u64>,
    termination: ExecutionTerminationKind,
    exit_status: Option<i32>,
    #[serde(flatten)]
    measures: ProfileReport,
}

pub(super) fn run(args: &[String]) {
    if args.is_empty() || matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        println!("使用法 reml profile [実行オプション] ソース [--sample-ms 1..10 | --instrument] [--profile-output PATH]");
        return;
    }
    let mut forwarded = vec!["run".into(), "--engine".into(), "mir".into()];
    let mut interval = None;
    let mut instrumented = false;
    let mut destination = PathBuf::from("profile.json");
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--sample-ms" => {
                let value =
                    take_value(args, &mut index, "--sample-ms").unwrap_or_else(|error| fail(error));
                interval = Some(
                    value
                        .parse::<u64>()
                        .ok()
                        .filter(|value| (1..=10).contains(value))
                        .unwrap_or_else(|| {
                            fail("サンプリング間隔は1～10ミリ秒で指定してください".into())
                        }),
                );
            }
            "--instrument" => instrumented = true,
            "--profile-output" => {
                destination = take_value(args, &mut index, "--profile-output")
                    .unwrap_or_else(|error| fail(error))
                    .into();
            }
            "--" => {
                forwarded.extend_from_slice(&args[index..]);
                break;
            }
            _ => forwarded.push(argument.clone()),
        }
        index += 1;
    }
    if instrumented && interval.is_some() {
        fail("詳細計測の指定とサンプリング間隔の指定は同時に使えません".into());
    }
    let request = ProfileRequest {
        destination,
        interval_ms: if instrumented {
            None
        } else {
            Some(interval.unwrap_or(5))
        },
    };
    run_build_command::run_with_profile(&forwarded, Some(request));
}

impl ProfileRequest {
    pub(super) fn observer(&self) -> (ProfileRecorder, Option<Duration>) {
        let mode = if self.interval_ms.is_some() {
            ProfileMode::Sampling
        } else {
            ProfileMode::Instrumented
        };
        (
            ProfileRecorder::new(mode),
            self.interval_ms.map(Duration::from_millis),
        )
    }

    pub(super) fn write(
        &self,
        observer: &ProfileRecorder,
        outcome: &ExecutionOutcome,
    ) -> Result<(), String> {
        let report = Report {
            schema: "reml.profile/1",
            interval_ms: self.interval_ms,
            termination: outcome.termination,
            exit_status: outcome.exit_status,
            measures: observer.report(),
        };
        let persist = || -> Result<(), Box<dyn std::error::Error>> {
            let parent = self
                .destination
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let mut output = tempfile::NamedTempFile::new_in(parent)?;
            serde_json::to_writer_pretty(&mut output, &report)?;
            output.write_all(b"\n")?;
            output.persist(&self.destination)?;
            Ok(())
        };
        persist().map_err(|error| {
            format!(
                "プロファイルの保存に失敗しました {} {error}",
                self.destination.display()
            )
        })?;
        eprintln!("計測結果 {}", self.destination.display());
        if let Some(top) = report.measures.samples.first() {
            eprintln!(
                "最多サンプル {}回 {}",
                top.observations,
                top.frames.join(" > ")
            );
        }
        eprintln!(
            "CPU時間 {}、I/O待ち時間 {}",
            report
                .measures
                .cpu_ns
                .map_or_else(|| "未計測".into(), |value| format!("{value} ns")),
            report
                .measures
                .io_wait_ns
                .map_or_else(|| "未計測".into(), |value| format!("{value} ns"))
        );
        Ok(())
    }
}
