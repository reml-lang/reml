//! Builds engine descriptors from their profiles, problems, and adapter conditions.
use reml_contracts::execution::{
    execution_feature_capabilities, ExecutionAvailabilityProblem, ExecutionDebugAdapterKind,
    ExecutionEngineDescriptorV2, ExecutionEngineId, ExecutionProfileId,
};

pub(super) fn aot(
    profiles: Vec<ExecutionProfileId>,
    problem: Option<ExecutionAvailabilityProblem>,
    lldb_available: bool,
) -> ExecutionEngineDescriptorV2 {
    ExecutionEngineDescriptorV2 {
        engine: ExecutionEngineId::Aot,
        profiles,
        required_capabilities: Vec::new(),
        feature_capabilities: execution_feature_capabilities(ExecutionEngineId::Aot),
        debug_supported: problem.is_none() && lldb_available,
        trace_supported: false,
        artifact_kinds: vec![
            "mir".into(),
            "llvm_ir".into(),
            "object".into(),
            "assembly".into(),
            "executable".into(),
            "disassembly".into(),
        ],
        debug_adapter: lldb_available.then_some(ExecutionDebugAdapterKind::LldbDap),
        availability_problems: problem.into_iter().collect(),
    }
}

pub(super) fn jit(
    profiles: Vec<ExecutionProfileId>,
    problem: Option<ExecutionAvailabilityProblem>,
) -> ExecutionEngineDescriptorV2 {
    ExecutionEngineDescriptorV2 {
        engine: ExecutionEngineId::LlvmJit,
        profiles,
        required_capabilities: vec!["jit".into()],
        feature_capabilities: execution_feature_capabilities(ExecutionEngineId::LlvmJit),
        debug_supported: false,
        trace_supported: false,
        artifact_kinds: vec!["mir".into(), "llvm_ir".into(), "audit".into()],
        debug_adapter: None,
        availability_problems: problem.into_iter().collect(),
    }
}

#[allow(dead_code)]
pub(super) fn cranelift_jit(
    profiles: Vec<ExecutionProfileId>,
    problem: Option<ExecutionAvailabilityProblem>,
) -> ExecutionEngineDescriptorV2 {
    ExecutionEngineDescriptorV2 {
        engine: ExecutionEngineId::CraneliftJit,
        profiles,
        required_capabilities: Vec::new(),
        feature_capabilities: execution_feature_capabilities(ExecutionEngineId::CraneliftJit),
        debug_supported: false,
        trace_supported: false,
        artifact_kinds: vec!["mir".into(), "audit".into()],
        debug_adapter: None,
        availability_problems: problem.into_iter().collect(),
    }
}

pub(super) fn mir(
    profiles: Vec<ExecutionProfileId>,
    problem: Option<ExecutionAvailabilityProblem>,
    mir_dap_available: bool,
) -> ExecutionEngineDescriptorV2 {
    ExecutionEngineDescriptorV2 {
        engine: ExecutionEngineId::Mir,
        profiles,
        required_capabilities: Vec::new(),
        feature_capabilities: execution_feature_capabilities(ExecutionEngineId::Mir),
        debug_supported: problem.is_none() && mir_dap_available,
        trace_supported: true,
        artifact_kinds: vec!["source".into(), "mir".into(), "trace".into()],
        debug_adapter: mir_dap_available.then_some(ExecutionDebugAdapterKind::RemlMirDap),
        availability_problems: problem.into_iter().collect(),
    }
}
