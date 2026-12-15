use serde::{Deserialize, Serialize};

use crate::stdlib::{AbiAdapterId, CallingConvention, Ownership};

use super::{AbiKey, InternalOperationKey, SurfaceKey};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbiOwnerKey {
    Surface { key: SurfaceKey },
    InternalOperation { key: InternalOperationKey },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AbiScalar {
    Void,
    Bool,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
    Usize,
    Isize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbiType {
    Scalar { scalar: AbiScalar },
    Pointer { mutable: bool, pointee: String },
    OpaqueHandle { handle: String },
    Struct { layout_id: String },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AbiParameter {
    pub name: String,
    pub ty: AbiType,
    pub ownership: Ownership,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FailureEnvelope {
    None,
    CheckedResult { layout_id: String },
    NullOrSentinel { contract: String },
    OutParameter { error_parameter: String },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbiShape {
    SignatureDerived {
        signature_id: String,
        adapter: Option<AbiAdapterId>,
    },
    Explicit {
        parameters: Vec<AbiParameter>,
        result: AbiType,
        result_ownership: Ownership,
        failure: FailureEnvelope,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    RustStaticlib,
    RustCdylib,
    NativeArchive,
    NativeObject,
    Executable,
    HostImport,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderRole {
    Canonical,
    CheckedCompanion,
    Internal,
    HostImport,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactProviderStrength {
    StrongRust,
    WeakC,
    StrongC,
    PlatformSpecific,
    Imported,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactProvider {
    pub artifact: ArtifactKind,
    pub target: String,
    pub feature_condition: Vec<String>,
    pub symbol: String,
    pub role: ProviderRole,
    pub strength: ArtifactProviderStrength,
    pub abi_variant: String,
    pub source_owner: String,
    pub implementation_hook: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactAbiContractV3 {
    pub abi_key: AbiKey,
    pub owner: AbiOwnerKey,
    pub logical_operation: String,
    pub calling_convention: CallingConvention,
    pub shape: AbiShape,
    pub providers: Vec<ArtifactProvider>,
    pub runtime_owner: String,
    pub native_owner: String,
}
