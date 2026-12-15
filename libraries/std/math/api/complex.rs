//! `std.math.complex` の型付き呼び出しとネイティブ ABI。

use super::math_values_catalog::SCALAR_FIXTURE;
use super::*;
use crate::float_math::complex::{Operation, TYPE_NAME};
use crate::stdlib::*;

const PROVIDER: &str = "runtime/src/stdlib/math/complex.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/complex_numbers.reml";

pub(super) fn extend(contract: &mut StdlibContractV3) {
    use Operation::*;
    let complex = || TypeExpr::named(TYPE_NAME, vec![]);
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let scalar = || AbiType::Scalar {
        scalar: AbiScalar::F64,
    };

    for operation in Operation::ALL {
        let path = operation.path();
        let fixture = if matches!(operation, IsFinite) {
            SCALAR_FIXTURE
        } else {
            FIXTURE
        };
        let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
        let abi_key = AbiKey::new(format!("abi:value:{path}"));
        let inputs = match operation {
            New => vec![
                ("re", float(), scalar(), Ownership::Copy),
                ("im", float(), scalar(), Ownership::Copy),
            ],
            FromPolar => vec![
                ("radius", float(), scalar(), Ownership::Copy),
                ("angle", float(), scalar(), Ownership::Copy),
            ],
            Add | Sub | Mul | CheckedDiv => vec![
                ("left", complex(), pointer(), Ownership::Borrowed),
                ("right", complex(), pointer(), Ownership::Borrowed),
            ],
            _ => vec![("value", complex(), pointer(), Ownership::Borrowed)],
        };
        let (result, abi_result) = match operation {
            Abs | AbsSquared => (float(), scalar()),
            IsFinite => (
                TypeExpr::primitive(PrimitiveType::Bool),
                AbiType::Scalar {
                    scalar: AbiScalar::Bool,
                },
            ),
            CheckedDiv => (
                TypeExpr::named(
                    "Result",
                    vec![complex(), TypeExpr::named("ArithmeticError", vec![])],
                ),
                pointer(),
            ),
            ToString => (
                TypeExpr::primitive(PrimitiveType::String),
                AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
            ),
            _ => (complex(), pointer()),
        };
        let ownership = if matches!(operation, IsFinite) {
            Ownership::Copy
        } else {
            Ownership::Owned
        };
        contract.surfaces.push(SurfaceCatalogEntry {
            key: key.clone(),
            canonical_path: path.into(),
            category: StdlibCategory::Value,
            stability: Stability::Stable,
            namespace: "std.math.complex".into(),
            catalog_family: "math".into(),
            subfamily: Some("complex".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::ValueIdentity,
            specification_owner: "libraries/std/math/reference.md".into(),
        });
        contract.frontend.push(FrontendSemantics {
            surface_key: key.clone(),
            signature: Some(Signature {
                id: format!("{}-v1", path.replace('.', "-")),
                type_parameters: Vec::new(),
                parameters: inputs
                    .iter()
                    .map(|(name, ty, _, _)| Parameter {
                        name: (*name).into(),
                        ty: ty.clone(),
                    })
                    .collect(),
                result,
                effects: EffectSet::default(),
                ownership: OwnershipContract {
                    parameters: inputs
                        .iter()
                        .map(|(_, _, _, ownership)| *ownership)
                        .collect(),
                    result: ownership,
                },
            }),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
                .into(),
        });
        let supported = AvailabilityEvidence {
            status: Availability::Supported,
            reason: "公開 MIR とネイティブの共通演算".into(),
            owner: PROVIDER.into(),
            evidence: vec![fixture.into()],
            reopen_condition: "値の配置または除算の規則を変更するとき".into(),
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
                    .map(|engine| EngineAvailability {
                        engine: *engine,
                        availability: supported.clone(),
                    })
                    .collect(),
                targets: vec![TargetAvailability {
                    target: "native".into(),
                    availability: supported,
                }],
                required_features: Vec::new(),
            },
            evidence_policy: EvidencePolicy {
                fixtures: vec![fixture.into()],
                required_engines: engines,
                owner: PROVIDER.into(),
            },
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: "compiler/backend/llvm::direct_native".into(),
        });
        let member = path.rsplit('.').next().expect("複素数 API の名前");
        contract.artifact_abis.push(ArtifactAbiContractV3 {
            abi_key,
            owner: AbiOwnerKey::Surface { key },
            logical_operation: path.into(),
            calling_convention: CallingConvention::C,
            shape: AbiShape::Explicit {
                parameters: inputs
                    .into_iter()
                    .map(|(name, _, ty, ownership)| AbiParameter {
                        name: name.into(),
                        ty,
                        ownership,
                    })
                    .collect(),
                result: abi_result,
                result_ownership: ownership,
                failure: FailureEnvelope::None,
            },
            providers: vec![ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition: Vec::new(),
                symbol: format!("reml_std_math_complex_{member}_v1"),
                role: ProviderRole::Canonical,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: "complex-v1".into(),
                source_owner: PROVIDER.into(),
                implementation_hook: None,
            }],
            runtime_owner: PROVIDER.into(),
            native_owner: PROVIDER.into(),
        });
    }
}
