//! 明示的に選択されたGPU・GUI・media提供元の起動時検査。

use reml_mir::CapabilityStage;
use std::{collections::BTreeMap, ffi::c_void};

use crate::launch_capability_abi::{native_graphics_launch, record_native_capability_check};

pub(crate) unsafe fn error_record(
    kind: i32,
    code: &str,
    message: &str,
    context: BTreeMap<String, String>,
) -> *mut c_void {
    const SCHEMA: &[u8] = b"kind\x1fcode\x1fmessage\x1fcontext";
    unsafe {
        let mut fields = crate::Map_u002Eempty_map();
        for (key, value) in context {
            fields = crate::collections_map_abi::runtime_map_insert_owned_local(
                fields,
                crate::runtime_box_string(&key),
                crate::runtime_box_string(&value),
            );
        }
        named_record(
            vec![
                crate::reml_adt_new(kind, std::ptr::null_mut()),
                crate::runtime_box_string(code),
                crate::runtime_box_string(message),
                fields,
            ],
            SCHEMA,
        )
    }
}

pub(crate) unsafe fn named_record(fields: Vec<*mut c_void>, schema: &[u8]) -> *mut c_void {
    unsafe {
        let record = crate::runtime_owned_record(fields);
        if !record.is_null() {
            crate::reml_source_metadata_register_record(
                record,
                schema.as_ptr(),
                schema.len() as i64,
            );
        }
        record
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AvailabilityFailure {
    ProviderMissing,
    Unsupported,
    Unavailable,
    Denied,
}

impl AvailabilityFailure {
    const fn diagnostic_code(self) -> &'static str {
        match self {
            Self::ProviderMissing => "profile.provider_missing",
            Self::Unsupported => "profile.target.unsupported",
            Self::Unavailable => "profile.unavailable",
            Self::Denied => "execution.capability.denied",
        }
    }

    pub(crate) const fn message(self) -> &'static str {
        match self {
            Self::ProviderMissing => "選択した提供元の実装がありません。",
            Self::Unsupported => "このOSとCPUの組み合わせは提供元の対象外です。",
            Self::Unavailable => "起動時の提供元と権限を確認できません。",
            Self::Denied => "操作に必要なCapabilityが付与されていません。",
        }
    }
}

pub(crate) fn selected_provider(
    launch: u64,
    profile: &'static str,
    capability: &'static str,
) -> Result<u64, AvailabilityFailure> {
    use reml_contracts::stdlib::v3::{
        graphics_conformance_mask, graphics_desktop_target, graphics_provider_mask,
        graphics_target_supported, GraphicsProfileProvider, GUI_SYSTEM_MASK,
    };
    let profile_mask = graphics_conformance_mask(profile)
        | graphics_provider_mask(profile, GraphicsProfileProvider::System);
    let launch = native_graphics_launch(launch, capability);
    let actual = launch.and_then(|(_, grant)| grant);
    let desktop = graphics_desktop_target(profile, cfg!(reml_gui_desktop))
        && launch.is_some_and(|(mask, _)| mask & profile_mask == GUI_SYSTEM_MASK);
    let supported =
        desktop || graphics_target_supported(profile, std::env::consts::OS, std::env::consts::ARCH);
    let outcome = provider_availability(supported, launch, profile_mask)
        .map(|()| launch.map_or(0, |(mask, _)| mask & profile_mask));
    record_native_capability_check(
        capability,
        CapabilityStage::Experimental.as_str(),
        actual.map(CapabilityStage::as_str),
        "graphics-profile",
        outcome.err().map(AvailabilityFailure::diagnostic_code),
    );
    outcome
}

fn provider_availability(
    supported_target: bool,
    launch: Option<(u64, Option<CapabilityStage>)>,
    profile_mask: u64,
) -> Result<(), AvailabilityFailure> {
    if !supported_target {
        return Err(AvailabilityFailure::Unsupported);
    }
    match launch {
        None => Err(AvailabilityFailure::Unavailable),
        Some((mask, _)) if mask & profile_mask == 0 => Err(AvailabilityFailure::ProviderMissing),
        Some((_, None)) => Err(AvailabilityFailure::Denied),
        Some((_, Some(_))) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reml_contracts::stdlib::v3::{GPU_CONFORMANCE_MASK, GUI_CONFORMANCE_MASK};

    #[test]
    fn target_provider_and_grant_have_distinct_results() {
        let selected_gpu = Some((GPU_CONFORMANCE_MASK, Some(CapabilityStage::Stable)));
        assert_eq!(
            provider_availability(false, selected_gpu, GPU_CONFORMANCE_MASK),
            Err(AvailabilityFailure::Unsupported)
        );
        assert_eq!(
            provider_availability(true, None, GPU_CONFORMANCE_MASK),
            Err(AvailabilityFailure::Unavailable)
        );
        assert_eq!(
            provider_availability(true, selected_gpu, GUI_CONFORMANCE_MASK),
            Err(AvailabilityFailure::ProviderMissing)
        );
        assert_eq!(
            provider_availability(
                true,
                Some((GPU_CONFORMANCE_MASK, None)),
                GPU_CONFORMANCE_MASK
            ),
            Err(AvailabilityFailure::Denied)
        );
        assert_eq!(
            provider_availability(true, selected_gpu, GPU_CONFORMANCE_MASK),
            Ok(())
        );
    }
}
