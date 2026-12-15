//! Reports issues from borrowed AOT toolchain and MIR frontend state.
use super::super::super::{aot_preflight_problem, command_path_available, engine_problem};
use reml_contracts::{
    cli::CanonicalTarget::{Wasm32UnknownUnknown, Wasm32Wasip2},
    execution::{
        ExecutionArtifactKind::{Component, CoreModule},
        ExecutionAvailabilityPhase, ExecutionAvailabilityProblem,
        ExecutionEntryModel::{Command, Reactor},
        ExecutionHostProfile, ExecutionWasmTargetAvailability,
    },
};
use reml_execution::compile_run::CompileRunToolchain;
use reml_execution::core_wasm::{validate_wasm_toolchain_versions, CoreWasmToolchain};
use std::path::Path;

pub(super) fn aot(
    aot_toolchain: &Result<CompileRunToolchain, String>,
) -> Option<ExecutionAvailabilityProblem> {
    aot_preflight_problem(aot_toolchain.as_ref(), true)
}

pub(super) fn mir(mir_frontend: &Path) -> Option<ExecutionAvailabilityProblem> {
    (!command_path_available(mir_frontend)).then(|| {
        engine_problem(
            ExecutionAvailabilityPhase::ToolchainDiscovery,
            "execution.mir.frontend_unavailable",
            "reml_frontend",
            format!("frontend is unavailable: {}", mir_frontend.display()),
        )
    })
}

pub(super) fn wasm(toolchain: &CoreWasmToolchain) -> Vec<ExecutionWasmTargetAvailability> {
    let problems = validate_wasm_toolchain_versions(toolchain)
        .err()
        .map(|(code, message)| {
            engine_problem(
                ExecutionAvailabilityPhase::ToolchainDiscovery,
                code,
                "wasm-toolchain",
                message,
            )
        })
        .into_iter()
        .collect::<Vec<_>>();
    [
        (Wasm32UnknownUnknown, CoreModule, Reactor),
        (Wasm32Wasip2, Component, Reactor),
        (Wasm32Wasip2, Component, Command),
    ]
    .into_iter()
    .map(
        |(target, artifact, entry)| ExecutionWasmTargetAvailability {
            target,
            artifact,
            entry,
            run_host: ExecutionHostProfile::Wasmtime,
            availability_problems: problems.clone(),
        },
    )
    .collect()
}
