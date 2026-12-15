//! Output destination arguments and defaults.

use super::super::{fail, take_value};
use std::path::PathBuf;

pub(in super::super) struct OutputArguments {
    pub(in super::super) outcome_path: Option<PathBuf>,
    pub(in super::super) outcome_contract_version: u8,
    pub(in super::super) metadata_path: Option<PathBuf>,
    pub(in super::super) event_stream_path: Option<PathBuf>,
}

impl Default for OutputArguments {
    fn default() -> Self {
        Self {
            outcome_path: None,
            outcome_contract_version: 1_u8,
            metadata_path: None,
            event_stream_path: None,
        }
    }
}

pub(super) fn parse(options: &mut OutputArguments, args: &[String], index: &mut usize) {
    match args[*index].as_str() {
        "--outcome" => {
            options.outcome_path = Some(PathBuf::from(
                take_value(args, index, "--outcome").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--outcome-contract-version" => {
            let value = take_value(args, index, "--outcome-contract-version")
                .unwrap_or_else(|error| fail(error));
            options.outcome_contract_version = match value.as_str() {
                "1" => 1,
                "2" => 2,
                _ => fail(format!("unsupported outcome contract version: {value}")),
            };
        }
        "--emit-metadata" => {
            options.metadata_path = Some(PathBuf::from(
                take_value(args, index, "--emit-metadata").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--event-stream" => {
            options.event_stream_path = Some(PathBuf::from(
                take_value(args, index, "--event-stream").unwrap_or_else(|error| fail(error)),
            ));
        }
        _ => unreachable!("run/build option routing"),
    }
}
