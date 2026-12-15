use serde::{Deserialize, Serialize};

use crate::stdlib::{CustomSchemeId, FrontendBinding, Signature};

use super::{HookOutputKey, SurfaceAlias, SurfaceKey};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistrationPhase {
    BuiltinPreludeType,
    StdlibType,
    Constructor,
    BaseValue,
    DependentValue,
    InternalHelper,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RegistrationDependency {
    Surface { key: SurfaceKey },
    HookOutput { key: HookOutputKey },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FingerprintPolicy {
    Exact,
    SemanticEquivalent,
    CustomScheme,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendSemantics {
    pub surface_key: SurfaceKey,
    pub signature: Option<Signature>,
    pub binding: FrontendBinding,
    pub registration_phase: RegistrationPhase,
    pub depends_on: Vec<RegistrationDependency>,
    pub produces: Vec<HookOutputKey>,
    pub aliases: Vec<SurfaceAlias>,
    pub fingerprint_policy: FingerprintPolicy,
    pub source_owner: String,
}

impl FrontendSemantics {
    pub fn custom_scheme_id(&self) -> Option<&CustomSchemeId> {
        match &self.binding {
            FrontendBinding::Custom { id } => Some(id),
            _ => None,
        }
    }
}
