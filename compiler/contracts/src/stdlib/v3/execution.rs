use serde::{Deserialize, Serialize};

use crate::stdlib::{
    AvailabilityContract, BuiltinLoweringId, EvidencePolicy, NativeFallbackPolicyV2,
};

use super::{AbiKey, InterpreterHookId, RuntimeOperationKey, SurfaceKey};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecutionRouteV3 {
    FrontendOnly,
    DirectNative {
        abi_key: AbiKey,
    },
    CustomLlvm {
        id: BuiltinLoweringId,
        /// Canonical artifact ABI referenced directly by lowering.
        #[serde(default)]
        abi_keys: Vec<AbiKey>,
    },
    RuntimeOperation {
        key: RuntimeOperationKey,
        abi_key: AbiKey,
    },
    InterpreterOnly {
        id: InterpreterHookId,
    },
    Unsupported {
        reason: String,
        owner: String,
        reopen_condition: String,
    },
    NotClassified {
        owner: String,
        deadline_gate: String,
        migration_unit: String,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionContractV3 {
    pub surface_key: SurfaceKey,
    pub route: ExecutionRouteV3,
    pub availability: AvailabilityContract,
    pub evidence_policy: EvidencePolicy,
    pub native_fallback: NativeFallbackPolicyV2,
    pub backend_owner: String,
}
