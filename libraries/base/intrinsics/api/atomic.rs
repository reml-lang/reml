//! `Atomic<T>` and `MemoryOrder` of `base.intrinsics.atomic`.

use super::*;

const MODULE: &str = "base.intrinsics.atomic";
const LOWERING: &str = "compiler/backend/llvm/src/codegen/c_structs/atomic.rs";
const FIXTURE: &str = "tools/reml/tests/shared_atomics.rs";
const OPERATIONS: &[&str] = &[
    "compare_exchange",
    "exchange",
    "fetch_add",
    "fetch_sub",
    "load",
    "new",
    "store",
];

pub(super) fn contract() -> StdlibContractV3 {
    let path = |operation: &str| format!("{MODULE}.{operation}");
    let mut contract = StdlibContractV3 {
        surfaces: OPERATIONS
            .iter()
            .map(|operation| {
                surface(
                    &path(operation),
                    StdlibCategory::Value,
                    SurfaceDeclaration::ValueIdentity,
                )
            })
            .collect(),
        frontend: OPERATIONS
            .iter()
            .map(|operation| value_frontend(&path(operation), signature(operation)))
            .collect(),
        execution: OPERATIONS
            .iter()
            .map(|operation| execution(&path(operation), operation))
            .collect(),
        artifact_abis: Vec::new(),
    };
    let atomic = SurfaceCatalogEntry {
        namespace: MODULE.into(),
        subfamily: Some("atomic".into()),
        ..opaque_type("Atomic", LOWERING)
    };
    contract.frontend.push(type_frontend(&atomic));
    contract.surfaces.push(atomic);
    sum_type(
        &mut contract,
        MODULE,
        "MemoryOrder",
        &["Relaxed", "Acquire", "Release", "AcqRel", "SeqCst"],
    );
    contract
}

fn signature(operation: &str) -> Signature {
    let t = || TypeExpr::variable("T");
    let atomic = || TypeExpr::named("Atomic", vec![t()]);
    let order = || TypeExpr::named("MemoryOrder", Vec::new());
    let (parameters, result) = match operation {
        "compare_exchange" => (vec![atomic(), t(), t(), order(), order()], t()),
        "new" => (vec![t()], atomic()),
        "store" => (
            vec![atomic(), t(), order()],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        "exchange" | "fetch_add" | "fetch_sub" => (vec![atomic(), t(), order()], t()),
        "load" => (vec![atomic(), order()], t()),
        _ => unreachable!("atomic operation without a signature: {operation}"),
    };
    Signature {
        id: format!("shared-atomic-v1:{MODULE}.{operation}"),
        type_parameters: vec![TypeParameter {
            name: "T".into(),
            constraints: vec![if operation.starts_with("fetch_") {
                "AtomicInteger".into()
            } else {
                "AtomicValue".into()
            }],
        }],
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet {
            effects: vec!["mem".into()],
            open_row: None,
        },
    }
}

fn execution(path: &str, operation: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: vec![FIXTURE.into()],
        reopen_condition: "アトミック命令の出力を変える".into(),
    };
    let supported = || evidence(Availability::Supported, "アトミック命令として出力する");
    let engine = |engine, availability| EngineAvailability {
        engine,
        availability,
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(format!("atomic.{}", operation.replace('_', "-"))),
            abi_keys: Vec::new(),
        },
        availability: AvailabilityContract {
            engines: vec![
                engine(Engine::Frontend, supported()),
                engine(
                    Engine::PublicMir,
                    evidence(
                        Availability::Supported,
                        "一つのスレッドで値を直接読み書きする",
                    ),
                ),
                engine(Engine::LlvmAot, supported()),
                engine(
                    Engine::DirectRuntime,
                    evidence(Availability::Unsupported, "LLVM のコード生成を使う"),
                ),
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: supported(),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![FIXTURE.into()],
            required_engines: vec![Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: LOWERING.into(),
    }
}
