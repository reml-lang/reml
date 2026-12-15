//! Manages argument order and per-stage state for run and build.

mod artifact;
mod execution;
mod jit;
mod mir_debug;
mod mir_resource;
mod output;
mod source;
mod target;

use super::run_build_command::resources::ResourceArguments;
use super::{detailed_execution_usage, fail, take_value};
use std::path::PathBuf;

pub(super) use artifact::ArtifactArguments;
pub(super) use execution::ExecutionArguments;
pub(super) use jit::JitArguments;
pub(super) use mir_debug::MirDebugArguments;
pub(super) use mir_resource::MirResourceArguments;
pub(super) use output::OutputArguments;
pub(super) use source::SourceArguments;
pub(super) use target::TargetArguments;

#[derive(Default)]
pub(super) struct RunBuildArguments {
    pub(super) source: SourceArguments,
    pub(super) execution: ExecutionArguments,
    pub(super) jit: JitArguments,
    pub(super) artifact: ArtifactArguments,
    pub(super) target: TargetArguments,
    pub(super) output: OutputArguments,
    pub(super) resources: ResourceArguments,
    pub(super) mir_resource: MirResourceArguments,
    pub(super) mir_debug: MirDebugArguments,
}

impl RunBuildArguments {
    pub(super) fn parse(args: &[String], build_only: bool) -> Option<Self> {
        let mut parsed = Self::default();
        let Self {
            source,
            execution,
            jit,
            artifact,
            target,
            output,
            resources,
            mir_resource,
            mir_debug,
        } = &mut parsed;
        let mut index = 1;
        while index < args.len() {
            match args[index].as_str() {
                "--" => {
                    source.program_args.extend_from_slice(&args[index + 1..]);
                    break;
                }
                "--engine" => execution::parse(execution, args, &mut index, build_only),
                "-c" | "--code" => source::parse(source, args, &mut index, build_only),
                "--profile" => execution::parse(execution, args, &mut index, build_only),
                "--jit-driver" => jit::parse(jit, args, &mut index),
                "--jit-isolation" => jit::parse(jit, args, &mut index),
                "--jit-materialization" => jit::parse(jit, args, &mut index),
                "--timeout-ms" => execution::parse(execution, args, &mut index, build_only),
                "--stage-timeout-ms" => execution::parse(execution, args, &mut index, build_only),
                "--env" => execution::parse(execution, args, &mut index, build_only),
                "--inherit-env" => execution::parse(execution, args, &mut index, build_only),
                "--experimental-effects" => {
                    execution::parse(execution, args, &mut index, build_only)
                }
                "--keep-artifacts" => artifact::parse(artifact, args, &mut index),
                "--outcome" => output::parse(output, args, &mut index),
                "--outcome-contract-version" => output::parse(output, args, &mut index),
                "--emit-metadata" => output::parse(output, args, &mut index),
                "--event-stream" => output::parse(output, args, &mut index),
                "--cache-dir" => artifact::parse(artifact, args, &mut index),
                "--optimization" | "--backend" | "--linker" | "--llvm-route" | "--mlir-passes" => {
                    artifact::parse(artifact, args, &mut index)
                }
                "--target" => target::parse(target, args, &mut index),
                "--target-json" => target::parse(target, args, &mut index),
                "--entry" => target::parse(target, args, &mut index),
                "--host" => target::parse(target, args, &mut index),
                "--wasi-preopen" => target::parse(target, args, &mut index),
                "--wasi-stdin" => target::parse(target, args, &mut index),
                "--dependency" => artifact::parse(artifact, args, &mut index),
                "--trait-lock" => artifact::parse(artifact, args, &mut index),
                "--trait-artifact" => artifact::parse(artifact, args, &mut index),
                "--trait-code-artifact" => artifact::parse(artifact, args, &mut index),
                "--capability" => execution::parse(execution, args, &mut index, build_only),
                "--config-format" | "--config-compat" | "--config-override" | "--effect-stage" => {
                    source::parse(source, args, &mut index, build_only)
                }
                "--require-feature" => execution::parse(execution, args, &mut index, build_only),
                "--allow-jit-symbol" => jit::parse(jit, args, &mut index),
                "--memory-limit" | "--cpu-quota" => {
                    let option = args[index].as_str();
                    let value =
                        take_value(args, &mut index, option).unwrap_or_else(|error| fail(error));
                    match option {
                        "--memory-limit" => resources.memory = Some(value),
                        _ => resources.cpu = Some(value),
                    }
                }
                "--mir-max-steps" => mir_resource::parse(mir_resource, args, &mut index),
                "--mir-max-call-depth" => mir_resource::parse(mir_resource, args, &mut index),
                "--mir-max-allocation-bytes" => mir_resource::parse(mir_resource, args, &mut index),
                "--mir-trace" => mir_debug::parse(mir_debug, args, &mut index),
                "--mir-max-trace-events" => mir_debug::parse(mir_debug, args, &mut index),
                "--mir-break-expr" => mir_debug::parse(mir_debug, args, &mut index),
                "--mir-break-source" => mir_debug::parse(mir_debug, args, &mut index),
                "--mir-seed" => mir_debug::parse(mir_debug, args, &mut index),
                "--mir-step" => mir_debug::parse(mir_debug, args, &mut index),
                "--mir-step-reference-depth" => mir_debug::parse(mir_debug, args, &mut index),
                "--help" | "-h" => {
                    println!("{}", detailed_execution_usage());
                    return None;
                }
                value if value.starts_with('-') => fail(format!("unknown option: {value}")),
                value if source.source.is_none() && source.inline_source.is_none() => {
                    source.source = Some(PathBuf::from(value))
                }
                value if source.inline_source.is_some() => fail(format!(
                    "source and -c/--code are mutually exclusive: {value}"
                )),
                value => fail(format!("unexpected argument before --: {value}")),
            }
            index += 1;
        }
        Some(parsed)
    }
}
