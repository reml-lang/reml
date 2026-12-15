//! 固定長配列の長さを保持する標準操作。

use super::*;
use crate::stdlib::*;

pub const ARRAY_MAP: &str = "std.collections.array.map";
const FRONTEND: &str = "compiler/analysis/src/typeck/driver/expression/call/array_map.rs";
const PROVIDER: &str = "runtime/src/array_abi.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/fixed_array_map.reml";

pub(super) fn extend(contract: &mut StdlibContractV3) {
    let key = SurfaceKey::from_category_path(StdlibCategory::Value, ARRAY_MAP);
    let abi_key = AbiKey::new(format!("abi:value:{ARRAY_MAP}"));
    contract.surfaces.push(SurfaceCatalogEntry {
        key: key.clone(),
        canonical_path: ARRAY_MAP.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.collections.array".into(),
        catalog_family: "collections".into(),
        subfamily: Some("array".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/collections/reference.md".into(),
    });
    contract.frontend.push(FrontendSemantics {
        surface_key: key.clone(),
        signature: Some(Signature {
            id: "std-collections-array-map-v1".into(),
            type_parameters: ["Input", "T", "U", "Output"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            // Input と Output の寸法と要素型の関係は呼び出し位置で検査する。
            parameters: vec![
                Parameter {
                    name: "array".into(),
                    ty: TypeExpr::variable("Input"),
                },
                Parameter {
                    name: "f".into(),
                    ty: TypeExpr::Function {
                        parameters: vec![TypeExpr::variable("T")],
                        result: Box::new(TypeExpr::variable("U")),
                        effects: EffectSet::default(),
                    },
                },
            ],
            result: TypeExpr::variable("Output"),
            effects: EffectSet {
                effects: vec!["mem".into(), "panic".into()],
                open_row: None,
            },
            ownership: OwnershipContract {
                parameters: vec![Ownership::Owned, Ownership::Borrowed],
                result: Ownership::Owned,
            },
        }),
        binding: FrontendBinding::Custom {
            id: CustomSchemeId::new("std-collections-array-map-v1"),
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: FRONTEND.into(),
    });
    let evidence = AvailabilityEvidence {
        status: Availability::Supported,
        reason: "固定長配列の要素を順に変換する".into(),
        owner: FRONTEND.into(),
        evidence: vec![FIXTURE.into()],
        reopen_condition: "配列の型または実行方式が変わる場合".into(),
    };
    let engines = vec![Engine::Frontend, Engine::PublicMir, Engine::LlvmAot];
    contract.execution.push(ExecutionContractV3 {
        surface_key: key.clone(),
        route: ExecutionRouteV3::DirectNative {
            abi_key: abi_key.clone(),
        },
        availability: AvailabilityContract {
            engines: engines
                .iter()
                .map(|&engine| EngineAvailability {
                    engine,
                    availability: evidence.clone(),
                })
                .collect(),
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence,
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![FIXTURE.into()],
            required_engines: engines,
            owner: FRONTEND.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: PROVIDER.into(),
    });
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    contract.artifact_abis.push(ArtifactAbiContractV3 {
        abi_key,
        owner: AbiOwnerKey::Surface { key },
        logical_operation: ARRAY_MAP.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: ["array", "f"]
                .into_iter()
                .map(|name| AbiParameter {
                    name: name.into(),
                    ty: pointer(),
                    ownership: Ownership::Borrowed,
                })
                .collect(),
            result: pointer(),
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: "reml_std_collections_array_map_v1".into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "fixed-array-map-v1".into(),
            source_owner: PROVIDER.into(),
            implementation_hook: None,
        }],
        runtime_owner: PROVIDER.into(),
        native_owner: PROVIDER.into(),
    });
}
