use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use reml_api_ids::StdApiId;

use super::{Signature, StdlibContractValidationError};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StdlibCategory {
    Value,
    Type,
    Constructor,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stability {
    Stable,
    Experimental,
    Deferred,
    Internal,
}

macro_rules! hook_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }
        }
    };
}

hook_id!(CustomSchemeId);
hook_id!(BuiltinLoweringId);
hook_id!(AbiAdapterId);
hook_id!(NativeFallbackId);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FrontendBinding {
    Generated,
    Custom { id: CustomSchemeId },
    None,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecutionRoute {
    FrontendOnly,
    DirectNative,
    CustomLlvm {
        id: BuiltinLoweringId,
    },
    RuntimeOperation {
        key: String,
    },
    InterpreterOnly,
    Unsupported {
        reason: String,
        owner: String,
        reopen_condition: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallingConvention {
    C,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbiDescriptor {
    Simple {
        symbol: String,
        calling_convention: CallingConvention,
        checked_symbol: Option<String>,
        checked_abi_id: Option<String>,
    },
    Custom {
        id: AbiAdapterId,
        symbol: String,
        calling_convention: CallingConvention,
    },
    None,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeFallbackPolicyV2 {
    None,
    ComputesCheckedResult { id: NativeFallbackId },
    FeatureUnavailable { id: NativeFallbackId },
    PlatformSpecific { id: NativeFallbackId },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Frontend,
    PublicMir,
    DirectRuntime,
    FixedPipeline,
    LlvmAot,
    Jit,
    Interpreter,
    Wasm,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Supported,
    Unsupported,
    Deferred,
    NotAudited,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityEvidence {
    pub status: Availability,
    pub reason: String,
    pub owner: String,
    pub evidence: Vec<String>,
    pub reopen_condition: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineAvailability {
    pub engine: Engine,
    pub availability: AvailabilityEvidence,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetAvailability {
    pub target: String,
    pub availability: AvailabilityEvidence,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityContract {
    pub engines: Vec<EngineAvailability>,
    pub targets: Vec<TargetAvailability>,
    pub required_features: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImplementationOwner {
    pub contract: String,
    pub frontend: String,
    pub backend: String,
    pub runtime: String,
    pub native: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidencePolicy {
    pub fixtures: Vec<String>,
    pub required_engines: Vec<Engine>,
    pub owner: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibEntryV2 {
    pub canonical_path: String,
    pub category: StdlibCategory,
    pub stability: Stability,
    pub signature: Option<Signature>,
    pub frontend_binding: FrontendBinding,
    pub execution_route: ExecutionRoute,
    pub abi: AbiDescriptor,
    pub native_fallback: NativeFallbackPolicyV2,
    pub availability: AvailabilityContract,
    pub implementation_owner: ImplementationOwner,
    pub evidence_policy: EvidencePolicy,
}

pub fn validate_entries(entries: &[StdlibEntryV2]) -> Result<(), StdlibContractValidationError> {
    let mut paths = BTreeSet::new();
    let mut ids = BTreeMap::new();
    let mut custom_schemes = BTreeSet::new();
    let mut builtin_lowerings = BTreeSet::new();
    let mut abi_adapters = BTreeSet::new();
    let mut native_fallbacks = BTreeSet::new();

    for entry in entries {
        validate_non_empty(entry)?;
        if !paths.insert(entry.canonical_path.as_str()) {
            return Err(StdlibContractValidationError::DuplicateCanonicalPath(
                entry.canonical_path.clone(),
            ));
        }
        if entry.category == StdlibCategory::Value {
            let id = StdApiId::from_canonical_path(&entry.canonical_path);
            if let Some(first) = ids.insert(id, entry.canonical_path.as_str()) {
                return Err(StdlibContractValidationError::StdApiIdCollision {
                    first: first.into(),
                    second: entry.canonical_path.clone(),
                });
            }
        }
        if matches!(
            entry.frontend_binding,
            FrontendBinding::Generated | FrontendBinding::Custom { .. }
        ) && entry.signature.is_none()
        {
            return Err(StdlibContractValidationError::MissingSignature(
                entry.canonical_path.clone(),
            ));
        }
        if let Some(signature) = &entry.signature {
            signature.validate().map_err(|reason| {
                StdlibContractValidationError::InvalidSignature {
                    canonical_path: entry.canonical_path.clone(),
                    reason,
                }
            })?;
        }
        validate_route_abi(entry)?;
        validate_availability(entry)?;

        if let FrontendBinding::Custom { id } = &entry.frontend_binding {
            insert_hook(&mut custom_schemes, "custom_scheme", &id.0)?;
        }
        if let ExecutionRoute::CustomLlvm { id } = &entry.execution_route {
            insert_hook(&mut builtin_lowerings, "builtin_lowering", &id.0)?;
        }
        if let AbiDescriptor::Custom { id, .. } = &entry.abi {
            insert_hook(&mut abi_adapters, "abi_adapter", &id.0)?;
        }
        match &entry.native_fallback {
            NativeFallbackPolicyV2::None => {}
            NativeFallbackPolicyV2::ComputesCheckedResult { id }
            | NativeFallbackPolicyV2::FeatureUnavailable { id }
            | NativeFallbackPolicyV2::PlatformSpecific { id } => {
                insert_hook(&mut native_fallbacks, "native_fallback", &id.0)?;
            }
        }
    }
    Ok(())
}

fn validate_non_empty(entry: &StdlibEntryV2) -> Result<(), StdlibContractValidationError> {
    let fields = [
        ("canonical_path", entry.canonical_path.as_str()),
        (
            "owner.contract",
            entry.implementation_owner.contract.as_str(),
        ),
        (
            "owner.frontend",
            entry.implementation_owner.frontend.as_str(),
        ),
        ("owner.backend", entry.implementation_owner.backend.as_str()),
        ("owner.runtime", entry.implementation_owner.runtime.as_str()),
        ("owner.native", entry.implementation_owner.native.as_str()),
        ("evidence.owner", entry.evidence_policy.owner.as_str()),
    ];
    for (field, value) in fields {
        if value.trim().is_empty() {
            return Err(StdlibContractValidationError::EmptyField {
                canonical_path: entry.canonical_path.clone(),
                field,
            });
        }
    }
    if entry.category == StdlibCategory::Value
        && !crate::stdlib_api::is_library_path(&entry.canonical_path)
    {
        return Err(StdlibContractValidationError::InvalidSignature {
            canonical_path: entry.canonical_path.clone(),
            reason: "value canonical pathは標準ライブラリの層にある必要があります".into(),
        });
    }
    Ok(())
}

fn validate_route_abi(entry: &StdlibEntryV2) -> Result<(), StdlibContractValidationError> {
    let valid = match (&entry.execution_route, &entry.abi) {
        (ExecutionRoute::DirectNative, AbiDescriptor::Simple { symbol, .. })
        | (ExecutionRoute::DirectNative, AbiDescriptor::Custom { symbol, .. })
        | (ExecutionRoute::RuntimeOperation { .. }, AbiDescriptor::Simple { symbol, .. })
        | (ExecutionRoute::RuntimeOperation { .. }, AbiDescriptor::Custom { symbol, .. }) => {
            !symbol.trim().is_empty()
        }
        (ExecutionRoute::CustomLlvm { .. }, _) => true,
        (
            ExecutionRoute::FrontendOnly
            | ExecutionRoute::InterpreterOnly
            | ExecutionRoute::Unsupported { .. },
            AbiDescriptor::None,
        ) => true,
        _ => false,
    };
    if !valid {
        return Err(StdlibContractValidationError::InvalidRouteAbi {
            canonical_path: entry.canonical_path.clone(),
            reason: format!(
                "route {:?}とABI {:?}の組み合わせは許可されません",
                entry.execution_route, entry.abi
            ),
        });
    }
    if let AbiDescriptor::Simple {
        checked_symbol,
        checked_abi_id,
        ..
    } = &entry.abi
    {
        if checked_symbol.as_deref().is_some_and(str::is_empty)
            || checked_abi_id.as_deref().is_some_and(str::is_empty)
        {
            return Err(StdlibContractValidationError::InvalidRouteAbi {
                canonical_path: entry.canonical_path.clone(),
                reason: "checked ABI fieldが空です".into(),
            });
        }
    }
    if let ExecutionRoute::RuntimeOperation { key } = &entry.execution_route {
        if key.trim().is_empty() {
            return Err(StdlibContractValidationError::InvalidRouteAbi {
                canonical_path: entry.canonical_path.clone(),
                reason: "runtime operation keyが空です".into(),
            });
        }
    }
    if let ExecutionRoute::Unsupported {
        reason,
        owner,
        reopen_condition,
    } = &entry.execution_route
    {
        if reason.trim().is_empty() || owner.trim().is_empty() || reopen_condition.trim().is_empty()
        {
            return Err(StdlibContractValidationError::InvalidRouteAbi {
                canonical_path: entry.canonical_path.clone(),
                reason: "unsupportedにはreason/owner/reopen conditionが必要です".into(),
            });
        }
    }
    Ok(())
}

fn validate_availability(entry: &StdlibEntryV2) -> Result<(), StdlibContractValidationError> {
    let mut engines = BTreeSet::new();
    for availability in &entry.availability.engines {
        if !engines.insert(availability.engine) {
            return invalid_availability(entry, "engine availabilityが重複しています");
        }
        validate_evidence(entry, &availability.availability)?;
    }
    let mut targets = BTreeSet::new();
    for availability in &entry.availability.targets {
        if availability.target.trim().is_empty() || !targets.insert(&availability.target) {
            return invalid_availability(entry, "target availabilityが空または重複しています");
        }
        validate_evidence(entry, &availability.availability)?;
    }
    let mut features = BTreeSet::new();
    if entry
        .availability
        .required_features
        .iter()
        .any(|feature| feature.trim().is_empty() || !features.insert(feature))
    {
        return invalid_availability(entry, "required featureが空または重複しています");
    }
    if matches!(entry.execution_route, ExecutionRoute::Unsupported { .. })
        && entry
            .availability
            .engines
            .iter()
            .any(|availability| availability.availability.status == Availability::Supported)
    {
        return invalid_availability(entry, "unsupported routeをengine supportedにできません");
    }
    Ok(())
}

fn validate_evidence(
    entry: &StdlibEntryV2,
    evidence: &AvailabilityEvidence,
) -> Result<(), StdlibContractValidationError> {
    if evidence.reason.trim().is_empty()
        || evidence.owner.trim().is_empty()
        || evidence.reopen_condition.trim().is_empty()
    {
        return invalid_availability(
            entry,
            "availabilityにはreason/owner/reopen conditionが必要です",
        );
    }
    if evidence.status == Availability::Supported && evidence.evidence.is_empty() {
        return invalid_availability(entry, "supported availabilityにはevidenceが必要です");
    }
    Ok(())
}

fn invalid_availability<T>(
    entry: &StdlibEntryV2,
    reason: &str,
) -> Result<T, StdlibContractValidationError> {
    Err(StdlibContractValidationError::InvalidAvailability {
        canonical_path: entry.canonical_path.clone(),
        reason: reason.into(),
    })
}

fn insert_hook<'a>(
    hooks: &mut BTreeSet<&'a str>,
    kind: &'static str,
    id: &'a str,
) -> Result<(), StdlibContractValidationError> {
    if id.trim().is_empty() || !hooks.insert(id) {
        return Err(StdlibContractValidationError::DuplicateHook {
            kind,
            id: id.into(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::{
        EffectSet, Ownership, OwnershipContract, Parameter, PrimitiveType, TypeExpr,
    };

    fn supported(owner: &str) -> AvailabilityEvidence {
        AvailabilityEvidence {
            status: Availability::Supported,
            reason: "representative test passed".into(),
            owner: owner.into(),
            evidence: vec!["tests/pilot.rs".into()],
            reopen_condition: "contract change".into(),
        }
    }

    fn direct_entry(path: &str) -> StdlibEntryV2 {
        StdlibEntryV2 {
            canonical_path: path.into(),
            category: StdlibCategory::Value,
            stability: Stability::Stable,
            signature: Some(Signature {
                id: "test-int-identity-v1".into(),
                type_parameters: Vec::new(),
                parameters: vec![Parameter {
                    name: "value".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                }],
                result: TypeExpr::primitive(PrimitiveType::Int),
                effects: EffectSet::default(),
                ownership: OwnershipContract {
                    parameters: vec![Ownership::Copy],
                    result: Ownership::Copy,
                },
            }),
            frontend_binding: FrontendBinding::Generated,
            execution_route: ExecutionRoute::DirectNative,
            abi: AbiDescriptor::Simple {
                symbol: "reml_std_test_identity".into(),
                calling_convention: CallingConvention::C,
                checked_symbol: None,
                checked_abi_id: None,
            },
            native_fallback: NativeFallbackPolicyV2::None,
            availability: AvailabilityContract {
                engines: vec![EngineAvailability {
                    engine: Engine::Frontend,
                    availability: supported("frontend"),
                }],
                targets: Vec::new(),
                required_features: Vec::new(),
            },
            implementation_owner: ImplementationOwner {
                contract: "compiler/contracts".into(),
                frontend: "compiler/frontend".into(),
                backend: "compiler/backend/llvm".into(),
                runtime: "runtime".into(),
                native: "runtime/native".into(),
            },
            evidence_policy: EvidencePolicy {
                fixtures: vec!["tests/pilot.rs".into()],
                required_engines: vec![Engine::Frontend],
                owner: "SIC".into(),
            },
        }
    }

    #[test]
    fn accepts_valid_direct_native_entry() {
        validate_entries(&[direct_entry("std.test.identity")]).expect("valid entry");
    }

    #[test]
    fn rejects_direct_native_entry_without_abi() {
        let mut entry = direct_entry("std.test.identity");
        entry.abi = AbiDescriptor::None;
        assert!(matches!(
            validate_entries(&[entry]),
            Err(StdlibContractValidationError::InvalidRouteAbi { .. })
        ));
    }

    #[test]
    fn rejects_runtime_abi_for_frontend_only_entry() {
        let mut entry = direct_entry("std.test.identity");
        entry.execution_route = ExecutionRoute::FrontendOnly;
        assert!(matches!(
            validate_entries(&[entry]),
            Err(StdlibContractValidationError::InvalidRouteAbi { .. })
        ));
    }

    #[test]
    fn rejects_missing_unsupported_metadata_and_conflicting_support() {
        let mut entry = direct_entry("std.test.identity");
        entry.execution_route = ExecutionRoute::Unsupported {
            reason: String::new(),
            owner: "SIC-G2".into(),
            reopen_condition: "evidence".into(),
        };
        entry.abi = AbiDescriptor::None;
        assert!(matches!(
            validate_entries(&[entry]),
            Err(StdlibContractValidationError::InvalidRouteAbi { .. })
        ));
    }

    #[test]
    fn rejects_duplicate_custom_hooks() {
        let mut first = direct_entry("std.test.first");
        first.frontend_binding = FrontendBinding::Custom {
            id: CustomSchemeId::new("test.custom"),
        };
        let mut second = direct_entry("std.test.second");
        second.frontend_binding = FrontendBinding::Custom {
            id: CustomSchemeId::new("test.custom"),
        };
        assert!(matches!(
            validate_entries(&[first, second]),
            Err(StdlibContractValidationError::DuplicateHook {
                kind: "custom_scheme",
                ..
            })
        ));
    }

    #[test]
    fn rejects_signature_and_ownership_arity_mismatch() {
        let mut entry = direct_entry("std.test.identity");
        entry
            .signature
            .as_mut()
            .expect("signature")
            .ownership
            .parameters
            .clear();
        assert!(matches!(
            validate_entries(&[entry]),
            Err(StdlibContractValidationError::InvalidSignature { .. })
        ));
    }
}
