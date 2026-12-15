//! JIT arguments and defaults.

use super::super::{fail, take_value};
use reml_execution::orc::{OrcIsolation, OrcMaterialization};

pub(in super::super) struct JitArguments {
    pub(in super::super) jit_driver: String,
    pub(in super::super) jit_isolation: OrcIsolation,
    pub(in super::super) jit_materialization: OrcMaterialization,
    pub(in super::super) allowed_jit_symbols: Vec<String>,
}

impl Default for JitArguments {
    fn default() -> Self {
        Self {
            jit_driver: "orc".to_string(),
            jit_isolation: OrcIsolation::Executor,
            jit_materialization: OrcMaterialization::Eager,
            allowed_jit_symbols: Vec::new(),
        }
    }
}

pub(super) fn parse(options: &mut JitArguments, args: &[String], index: &mut usize) {
    match args[*index].as_str() {
        "--jit-driver" => {
            options.jit_driver =
                take_value(args, index, "--jit-driver").unwrap_or_else(|error| fail(error));
            if options.jit_driver != "orc" && options.jit_driver != "lli" {
                fail(format!("unknown JIT driver: {}", options.jit_driver));
            }
        }
        "--jit-isolation" => {
            let value =
                take_value(args, index, "--jit-isolation").unwrap_or_else(|error| fail(error));
            options.jit_isolation = match value.as_str() {
                "executor" => OrcIsolation::Executor,
                "in_process" => OrcIsolation::InProcess,
                _ => fail(format!("unknown JIT isolation: {value}")),
            };
        }
        "--jit-materialization" => {
            let value = take_value(args, index, "--jit-materialization")
                .unwrap_or_else(|error| fail(error));
            options.jit_materialization = match value.as_str() {
                "eager" => OrcMaterialization::Eager,
                "lazy" => OrcMaterialization::Lazy,
                _ => fail(format!("unknown JIT materialization: {value}")),
            };
        }
        "--allow-jit-symbol" => {
            options.allowed_jit_symbols.push(
                take_value(args, index, "--allow-jit-symbol").unwrap_or_else(|error| fail(error)),
            );
        }
        _ => unreachable!("run/build option routing"),
    }
}
