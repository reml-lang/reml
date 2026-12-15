//! 権限の可用性と公開エラー値。

use crate::capability::{CapabilityProvider, CapabilityRegistry};
use serde::{Deserialize, Serialize};

pub type ProfileId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum DenialReason {
    MissingGrant,
    PolicyDenied,
    StageMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(i32)]
pub enum UnavailableReason {
    ProviderMissing,
    FeatureDisabled,
    TemporarilyUnavailable,
    Indeterminate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityInfo {
    pub id: String,
    pub profile: ProfileId,
    pub provider: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvailabilityError {
    pub code: String,
    pub capability: String,
    pub profile: Option<ProfileId>,
    pub message: String,
    pub denial_reason: Option<DenialReason>,
    pub unavailable_reason: Option<UnavailableReason>,
}

pub fn denied(capability: impl Into<String>, reason: DenialReason) -> AvailabilityError {
    let capability = capability.into();
    AvailabilityError {
        code: "availability.denied".into(),
        message: format!("capability '{capability}' was denied: {reason:?}"),
        capability,
        profile: None,
        denial_reason: Some(reason),
        unavailable_reason: None,
    }
}

pub fn unavailable(capability: impl Into<String>, reason: UnavailableReason) -> AvailabilityError {
    let capability = capability.into();
    AvailabilityError {
        code: "availability.unavailable".into(),
        message: format!("capability '{capability}' is unavailable: {reason:?}"),
        capability,
        profile: None,
        denial_reason: None,
        unavailable_reason: Some(reason),
    }
}

pub fn unsupported(
    capability: impl Into<String>,
    profile: impl Into<ProfileId>,
) -> AvailabilityError {
    let capability = capability.into();
    let profile = profile.into();
    AvailabilityError {
        code: "availability.unsupported".into(),
        message: format!("capability '{capability}' is unsupported by profile '{profile}'"),
        capability,
        profile: Some(profile),
        denial_reason: None,
        unavailable_reason: None,
    }
}

pub(crate) fn provider_label(provider: &CapabilityProvider) -> String {
    match provider {
        CapabilityProvider::Core => "core".into(),
        CapabilityProvider::Plugin { package, version } => version
            .as_ref()
            .map(|version| format!("plugin:{package}@{version}"))
            .unwrap_or_else(|| format!("plugin:{package}")),
        CapabilityProvider::ExternalBridge { name, version } => version
            .as_ref()
            .map(|version| format!("bridge:{name}@{version}"))
            .unwrap_or_else(|| format!("bridge:{name}")),
        CapabilityProvider::RuntimeComponent { name } => format!("runtime:{name}"),
    }
}

pub fn require(capability: impl Into<String>) -> Result<CapabilityInfo, AvailabilityError> {
    let capability = capability.into();
    match CapabilityRegistry::registry().describe(&capability) {
        Ok(descriptor) => {
            let provider = provider_label(&descriptor.metadata().provider);
            Ok(CapabilityInfo {
                id: descriptor.id,
                profile: "native".into(),
                provider,
            })
        }
        Err(_) => Err(unavailable(capability, UnavailableReason::ProviderMissing)),
    }
}
