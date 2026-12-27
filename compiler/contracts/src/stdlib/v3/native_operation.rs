//! 計算の本体を MIR とネイティブで共有する関数の、契約への登録。

use super::*;
use crate::stdlib::*;

/// 公開 MIR とネイティブで同じ計算を使う関数の宣言。
pub(super) struct NativeOperation {
    pub path: &'static str,
    pub family: &'static str,
    pub subfamily: Option<&'static str>,
    pub inputs: Vec<(&'static str, TypeExpr, AbiType, Ownership)>,
    pub result: TypeExpr,
    pub abi_result: AbiType,
    pub ownership: Ownership,
    pub effects: &'static [&'static str],
    pub fixture: &'static str,
    pub provider: &'static str,
    pub symbol: String,
    pub abi_variant: &'static str,
    pub reopen_condition: &'static str,
}

pub(super) fn push_native_operation(contract: &mut StdlibContractV3, operation: NativeOperation) {
    let NativeOperation {
        path,
        family,
        subfamily,
        inputs,
        result,
        abi_result,
        ownership,
        effects,
        fixture,
        provider,
        symbol,
        abi_variant,
        reopen_condition,
    } = operation;
    let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
    let abi_key = AbiKey::new(format!("abi:value:{path}"));
    contract.surfaces.push(SurfaceCatalogEntry {
        key: key.clone(),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("関数の名前空間").0.into(),
        catalog_family: family.into(),
        subfamily: subfamily.map(Into::into),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: format!("libraries/std/{family}/reference.md"),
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
            effects: EffectSet {
                effects: effects.iter().map(|effect| (*effect).into()).collect(),
                open_row: None,
            },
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
        owner: provider.into(),
        evidence: vec![fixture.into()],
        reopen_condition: reopen_condition.into(),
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
            owner: provider.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm::direct_native".into(),
    });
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
            symbol,
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: abi_variant.into(),
            source_owner: provider.into(),
            implementation_hook: None,
        }],
        runtime_owner: provider.into(),
        native_owner: provider.into(),
    });
}
