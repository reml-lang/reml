//! Target arguments and defaults.

use super::super::{fail, take_value};
use reml_contracts::execution::ExecutionEntryModel;
use std::path::PathBuf;

#[derive(Default)]
pub(in super::super) struct TargetArguments {
    pub(in super::super) target_option: Option<String>,
    pub(in super::super) target_json_option: Option<String>,
    pub(in super::super) entry_model: Option<ExecutionEntryModel>,
    pub(in super::super) host_explicit: bool,
    pub(in super::super) wasi_preopen: Option<(PathBuf, String)>,
    pub(in super::super) wasi_stdin: Vec<u8>,
}

pub(super) fn parse(options: &mut TargetArguments, args: &[String], index: &mut usize) {
    match args[*index].as_str() {
        "--target" => {
            let value = take_value(args, index, "--target").unwrap_or_else(|error| fail(error));
            options.target_option = Some(value);
        }
        "--target-json" => {
            options.target_json_option =
                Some(take_value(args, index, "--target-json").unwrap_or_else(|error| fail(error)));
        }
        "--entry" => {
            let entry = take_value(args, index, "--entry").unwrap_or_else(|error| fail(error));
            options.entry_model = Some(
                ExecutionEntryModel::parse_wasm(&entry)
                    .unwrap_or_else(|code| fail(format!("{code}: {entry}"))),
            );
        }
        "--host" => {
            options.host_explicit = true;
            let host_profile =
                take_value(args, index, "--host").unwrap_or_else(|error| fail(error));
            if host_profile != "wasmtime" {
                fail(format!("execution.host.unsupported: {host_profile}"));
            }
        }
        "--wasi-preopen" => {
            let value =
                take_value(args, index, "--wasi-preopen").unwrap_or_else(|error| fail(error));
            let (host, guest) = value
                .split_once("::")
                .unwrap_or_else(|| fail("--wasi-preopen requires HOST::GUEST".into()));
            if host.is_empty() || guest.is_empty() {
                fail("--wasi-preopen requires non-empty HOST::GUEST".into());
            }
            options.wasi_preopen = Some((PathBuf::from(host), guest.into()));
        }
        "--wasi-stdin" => {
            options.wasi_stdin = take_value(args, index, "--wasi-stdin")
                .unwrap_or_else(|error| fail(error))
                .into_bytes();
        }
        _ => unreachable!("run/build option routing"),
    }
}
