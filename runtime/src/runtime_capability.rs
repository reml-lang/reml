//! Internal capability helpers for platform calls.
//!
//! Centralizes stage and capability checks for platform APIs
//! and converts failures to `PlatformError`.

use crate::platform::{PlatformError, PlatformErrorKind, PlatformResult};
use crate::runtime::api::{guard_capability, CapabilityGuard};
use crate::stage::{StageId, StageRequirement};

const PLATFORM_EFFECTS: &[&str] = &["native", "ffi", "syscall", "unsafe", "audit"];

/// Validates the capability used by a platform API.
pub(crate) fn guard_platform_capability(
    capability: &'static str,
    api: &'static str,
    platform: &'static str,
) -> PlatformResult<CapabilityGuard> {
    guard_capability(
        capability,
        StageRequirement::AtLeast(StageId::Experimental),
        PLATFORM_EFFECTS,
    )
    .map_err(|err| {
        PlatformError::new(
            platform,
            api,
            PlatformErrorKind::CapabilityDenied,
            format!(
                "platform capability の検証に失敗しました: {} (required_stage=experimental, callsite={})",
                err.detail(),
                api
            ),
        )
    })
}
