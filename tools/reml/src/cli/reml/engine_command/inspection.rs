//! Preserves discovery order and owns toolchain, current executable, frontend, and profile state.
mod availability;
mod descriptors;
use super::super::{executable_name, find_command, orc_preflight_problem};
use reml_contracts::execution::{
    ExecutionCompatibility, ExecutionEngineDescriptorsV2, ExecutionProfileId,
    EXECUTION_ENGINE_DESCRIPTORS_V2_SCHEMA,
};
use reml_execution::compile_run::CompileRunToolchain;
use reml_execution::core_wasm::CoreWasmToolchain;
use reml_execution::mir_run::MirToolchain;

pub(super) fn inspect() -> ExecutionEngineDescriptorsV2 {
    let profiles = vec![
        ExecutionProfileId::Normal,
        ExecutionProfileId::Deterministic,
        ExecutionProfileId::Debug,
        ExecutionProfileId::Const,
    ];
    let aot_toolchain = CompileRunToolchain::discover();
    let aot_problem = availability::aot(&aot_toolchain);
    let current_exe = std::env::current_exe().ok();
    let lldb_available = find_command("lldb-dap").is_some();
    let mir_dap_available = current_exe
        .as_ref()
        .map(|path| path.with_file_name(executable_name("reml_mir_dap")))
        .is_some_and(|path| path.is_file());
    let jit_problem = orc_preflight_problem(aot_toolchain.as_ref());
    let mir_frontend = MirToolchain::discover().frontend;
    let mir_problem = availability::mir(&mir_frontend);

    ExecutionEngineDescriptorsV2 {
        schema: EXECUTION_ENGINE_DESCRIPTORS_V2_SCHEMA.into(),
        compatibility: ExecutionCompatibility::current("0.0.0"),
        host_target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        engines: vec![
            descriptors::aot(profiles.clone(), aot_problem, lldb_available),
            descriptors::jit(profiles.clone(), jit_problem),
            descriptors::mir(profiles, mir_problem, mir_dap_available),
        ],
        wasm_targets: availability::wasm(&CoreWasmToolchain::discover()),
        std_parse_availability: Some(
            reml_contracts::std_parse_availability::projection()
                .expect("checked-in std.parse availability matrix must be valid"),
        ),
    }
}
