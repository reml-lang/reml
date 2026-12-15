//! MIR debugging arguments and defaults.

use super::super::{fail, take_value};
use reml_interpreter::{DebugStepMode, SourceBreakpoint};
use std::collections::BTreeSet;

pub(in super::super) struct MirDebugArguments {
    pub(in super::super) mir_trace: bool,
    pub(in super::super) mir_max_trace_events: usize,
    pub(in super::super) mir_break_expr_ids: BTreeSet<usize>,
    pub(in super::super) mir_source_breakpoints: Vec<SourceBreakpoint>,
    pub(in super::super) mir_seed: u64,
    pub(in super::super) mir_step_mode: DebugStepMode,
    pub(in super::super) mir_step_reference_depth: usize,
}

impl Default for MirDebugArguments {
    fn default() -> Self {
        Self {
            mir_trace: false,
            mir_max_trace_events: 10_000_usize,
            mir_break_expr_ids: BTreeSet::new(),
            mir_source_breakpoints: Vec::new(),
            mir_seed: 0_u64,
            mir_step_mode: DebugStepMode::Continue,
            mir_step_reference_depth: 1_usize,
        }
    }
}

pub(super) fn parse(options: &mut MirDebugArguments, args: &[String], index: &mut usize) {
    match args[*index].as_str() {
        "--mir-trace" => options.mir_trace = true,
        "--mir-max-trace-events" => {
            options.mir_max_trace_events = take_value(args, index, "--mir-max-trace-events")
                .unwrap_or_else(|error| fail(error))
                .parse()
                .unwrap_or_else(|_| fail("invalid --mir-max-trace-events".into()));
        }
        "--mir-break-expr" => {
            options.mir_break_expr_ids.insert(
                take_value(args, index, "--mir-break-expr")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --mir-break-expr".into())),
            );
        }
        "--mir-break-source" => {
            let value =
                take_value(args, index, "--mir-break-source").unwrap_or_else(|error| fail(error));
            let (path, line) = value
                .rsplit_once(':')
                .unwrap_or_else(|| fail("--mir-break-source requires PATH:LINE".into()));
            options.mir_source_breakpoints.push(SourceBreakpoint {
                path: path.into(),
                line: line
                    .parse()
                    .unwrap_or_else(|_| fail("invalid source breakpoint line".into())),
                condition: None,
            });
        }
        "--mir-seed" => {
            options.mir_seed = take_value(args, index, "--mir-seed")
                .unwrap_or_else(|error| fail(error))
                .parse()
                .unwrap_or_else(|_| fail("invalid --mir-seed".into()));
        }
        "--mir-step" => {
            let value = take_value(args, index, "--mir-step").unwrap_or_else(|error| fail(error));
            options.mir_step_mode = match value.as_str() {
                "continue" => DebugStepMode::Continue,
                "into" => DebugStepMode::Into,
                "over" => DebugStepMode::Over,
                "out" => DebugStepMode::Out,
                _ => fail(format!("invalid --mir-step: {value}")),
            };
        }
        "--mir-step-reference-depth" => {
            options.mir_step_reference_depth =
                take_value(args, index, "--mir-step-reference-depth")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --mir-step-reference-depth".into()));
        }
        _ => unreachable!("run/build option routing"),
    }
}
