//! MIR resource arguments and defaults.

use super::super::{fail, take_value};

pub(in super::super) struct MirResourceArguments {
    pub(in super::super) mir_max_steps: u64,
    pub(in super::super) mir_max_call_depth: usize,
    pub(in super::super) mir_max_allocation_bytes: u64,
    pub(in super::super) explicit_allocation_budget: bool,
}

impl Default for MirResourceArguments {
    fn default() -> Self {
        Self {
            mir_max_steps: 1_000_000_u64,
            mir_max_call_depth: 256_usize,
            mir_max_allocation_bytes: 256 * 1024 * 1024_u64,
            explicit_allocation_budget: false,
        }
    }
}

pub(super) fn parse(options: &mut MirResourceArguments, args: &[String], index: &mut usize) {
    match args[*index].as_str() {
        "--mir-max-steps" => {
            options.mir_max_steps = take_value(args, index, "--mir-max-steps")
                .unwrap_or_else(|error| fail(error))
                .parse()
                .unwrap_or_else(|_| fail("invalid --mir-max-steps".into()));
        }
        "--mir-max-call-depth" => {
            options.mir_max_call_depth = take_value(args, index, "--mir-max-call-depth")
                .unwrap_or_else(|error| fail(error))
                .parse()
                .unwrap_or_else(|_| fail("invalid --mir-max-call-depth".into()));
        }
        "--mir-max-allocation-bytes" => {
            options.explicit_allocation_budget = true;
            options.mir_max_allocation_bytes =
                take_value(args, index, "--mir-max-allocation-bytes")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --mir-max-allocation-bytes".into()));
        }
        _ => unreachable!("run/build option routing"),
    }
}
