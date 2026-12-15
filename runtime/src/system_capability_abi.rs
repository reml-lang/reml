//! Public runtime, target, and platform capability ABI and fixed target snapshots.
use crate::capability::{CapabilityProvider, CapabilityRegistry};
use crate::runtime::api::{
    check_capability_for_launch, CapabilityCheckErrorKind, CapabilityCheckFailure,
};
use crate::stage::StageId;
use crate::{
    collections_set_into_ptr, dec_ref, reml_adt_new, reml_tuple_from, runtime_abi_string_from_abi,
    runtime_abi_string_from_abi_allow_empty, runtime_box_string, runtime_owned_record,
    runtime_string_to_abi, RuntimeAbiString,
};
use std::ffi::c_void;
#[export_name = "reml_std_system_runtime_capabilities"]
pub extern "C" fn reml_runtime_runtime_capabilities() -> *mut c_void {
    let values = crate::runtime::api::runtime_capabilities()
        .into_iter()
        .map(|capability| unsafe { runtime_box_string(&capability.id) })
        .collect();
    collections_set_into_ptr(values, false)
}

#[export_name = "reml_std_system_runtime_describe_v1"]
pub extern "C" fn reml_runtime_describe_capability(id: *mut c_void) -> *mut c_void {
    let null = std::ptr::null_mut();
    let Some(id) = crate::capability_abi_decode::capability_abi_string_from_ptr(id) else {
        return null;
    };
    let Ok(descriptor) = CapabilityRegistry::registry().describe(&id) else {
        return null;
    };
    let Ok(stage) = descriptor.stage().to_public_tag() else {
        return null;
    };
    let metadata = descriptor.metadata();
    unsafe {
        let effects = descriptor
            .effect_scope()
            .iter()
            .map(|effect| runtime_box_string(effect))
            .collect();
        let path = metadata
            .manifest_path
            .as_ref()
            .and_then(|path| path.to_str())
            .map_or(null, |path| runtime_box_string(path));
        let verified = metadata
            .last_verified_at
            .and_then(|time| crate::time::Timestamp::try_from_parts(time.seconds, time.nanos).ok())
            .map_or(null, crate::time::carrier::timestamp_into_record);
        runtime_owned_record(vec![
            runtime_box_string(&descriptor.id),
            reml_adt_new(stage as i32, null),
            collections_set_into_ptr(effects, false),
            box_capability_provider(&metadata.provider),
            path,
            verified,
        ])
    }
}

unsafe fn box_capability_provider(provider: &CapabilityProvider) -> *mut c_void {
    let null = std::ptr::null_mut();
    let (tag, payload) = match provider {
        CapabilityProvider::Core => (0, null),
        CapabilityProvider::Plugin { package, version } => (1, unsafe {
            box_capability_provider_identity(package, version.as_deref())
        }),
        CapabilityProvider::ExternalBridge { name, version } => (2, unsafe {
            box_capability_provider_identity(name, version.as_deref())
        }),
        CapabilityProvider::RuntimeComponent { name } => (3, unsafe { runtime_box_string(name) }),
    };
    unsafe {
        let value = reml_adt_new(tag, payload);
        dec_ref(payload);
        value
    }
}

unsafe fn box_capability_provider_identity(name: &str, version: Option<&str>) -> *mut c_void {
    unsafe {
        let mut fields = [
            runtime_box_string(name),
            version.map_or(std::ptr::null_mut(), |value| runtime_box_string(value)),
        ];
        let tuple = reml_tuple_from(fields.len() as i64, fields.as_mut_ptr());
        for field in fields {
            dec_ref(field);
        }
        tuple
    }
}

#[export_name = "reml_std_system_runtime_check_capability_v1"]
pub extern "C" fn reml_runtime_check_capability(
    id: *mut c_void,
    required_stage: *mut c_void,
    target: *mut c_void,
    launch: u64,
) -> *mut c_void {
    let id = crate::capability_abi_decode::capability_abi_string_from_ptr(id);
    let target = crate::capability_abi_decode::capability_abi_string_from_ptr(target);
    let required_stage = (0..=2)
        .find(|&tag| unsafe { crate::reml_is_ctor_tag(required_stage, tag) })
        .and_then(|tag| StageId::from_public_tag(i64::from(tag)).ok());
    let outcome = match (id.as_deref(), required_stage, target.as_deref()) {
        (Some(id), Some(stage), Some(target)) => {
            check_capability_for_launch(launch, id, stage, target)
        }
        _ => Err(CapabilityCheckFailure::new(
            CapabilityCheckErrorKind::Indeterminate,
        )),
    };
    if let Err(failure) = outcome {
        let [actual, id, kind, required, target] = capability_check_error_fields(
            id.as_deref().unwrap_or_default(),
            required_stage,
            target.as_deref().unwrap_or_default(),
            failure,
        );
        unsafe {
            // v1 ABIは既存の物理配置を保持する。
            crate::reml_result_err_payload(runtime_owned_record(vec![
                id, kind, required, actual, target,
            ]))
        }
    } else {
        crate::ok_result(std::ptr::null_mut())
    }
}

pub(super) fn box_capability_check_error(
    id: &str,
    required_stage: Option<StageId>,
    target: &str,
    failure: CapabilityCheckFailure,
) -> *mut c_void {
    // 和型のpayloadはRemlの構造的なフィールド順で渡す。
    unsafe {
        runtime_owned_record(
            capability_check_error_fields(id, required_stage, target, failure).into(),
        )
    }
}

fn capability_check_error_fields(
    id: &str,
    required_stage: Option<StageId>,
    target: &str,
    failure: CapabilityCheckFailure,
) -> [*mut c_void; 5] {
    let null = std::ptr::null_mut();
    let stage_value = |stage: Option<StageId>| {
        stage
            .and_then(|value| value.to_public_tag().ok())
            .map_or(null, |tag| unsafe { reml_adt_new(tag as i32, null) })
    };
    unsafe {
        [
            stage_value(failure.actual_stage),
            runtime_box_string(id),
            reml_adt_new(failure.kind as i32, null),
            stage_value(required_stage),
            runtime_box_string(target),
        ]
    }
}

/// Snapshot of open-vocabulary capability tokens guaranteed on the active native target.
fn runtime_target_capability_names() -> Vec<&'static str> {
    let mut values = vec![
        "unicode.nfc",
        "unicode.grapheme",
        "thread.local",
        "clock.monotonic",
        "clock.highres",
        "ffi.callconv.c",
    ];
    #[cfg(target_family = "unix")]
    {
        values.push("process.job_control");
        values.push("ffi.callconv.sysv");
    }
    #[cfg(target_family = "windows")]
    {
        values.push("ffi.callconv.win64");
    }
    values.sort_unstable();
    values.dedup();
    values
}

#[export_name = "reml_std_system_runtime_target_capabilities"]
pub extern "C" fn reml_runtime_target_capabilities() -> *mut c_void {
    let values = runtime_target_capability_names()
        .into_iter()
        .map(|capability| unsafe { runtime_box_string(capability) })
        .collect();
    collections_set_into_ptr(values, false)
}

#[export_name = "reml_std_system_runtime_has_target_capability"]
pub extern "C" fn reml_runtime_has_target_capability(value: RuntimeAbiString) -> bool {
    let Some(capability) = runtime_abi_string_from_abi(value) else {
        return false;
    };
    runtime_target_capability_names().contains(&capability.as_str())
}

#[export_name = "reml_std_system_runtime_platform_capabilities"]
pub extern "C" fn reml_runtime_platform_capabilities() -> *mut c_void {
    let values = crate::runtime::api::runtime_capabilities()
        .into_iter()
        .map(|capability| unsafe { runtime_box_string(&capability.id) })
        .collect();
    collections_set_into_ptr(values, false)
}

#[export_name = "reml_std_system_runtime_platform_features"]
pub extern "C" fn reml_runtime_platform_features() -> *mut c_void {
    let values = runtime_target_capability_names()
        .into_iter()
        .map(|feature| unsafe { runtime_box_string(feature) })
        .collect();
    collections_set_into_ptr(values, false)
}

#[export_name = "reml_std_system_runtime_platform_variant"]
pub extern "C" fn reml_runtime_platform_variant() -> *mut c_void {
    let variant = if cfg!(target_os = "macos") {
        Some("darwin")
    } else if cfg!(all(target_os = "windows", target_env = "msvc")) {
        Some("msvc")
    } else if cfg!(all(target_os = "windows", target_env = "gnu")) {
        Some("mingw")
    } else if cfg!(all(target_arch = "wasm32", target_os = "wasi")) {
        Some("wasi")
    } else {
        None
    };
    variant.map_or(std::ptr::null_mut(), |value| unsafe {
        runtime_box_string(value)
    })
}

/// The public `TargetCapability` is a `Str` alias. Reading its name preserves the value.
/// The frontend's `Str -> Str` ABI uses an unboxed `{data, length}` pair, so clone the borrowed
/// input into a runtime-owned buffer. Do not interpret it as a boxed Reml string.
#[export_name = "reml_std_system_runtime_capability_name"]
pub extern "C" fn reml_runtime_capability_name(capability: RuntimeAbiString) -> RuntimeAbiString {
    runtime_abi_string_from_abi_allow_empty(capability)
        .map(|name| {
            let owned = unsafe { runtime_string_to_abi(&name) };
            RuntimeAbiString {
                data: owned.data.cast(),
                length: owned.length,
            }
        })
        .unwrap_or(RuntimeAbiString {
            data: std::ptr::null(),
            length: 0,
        })
}

#[export_name = "reml_std_system_runtime_has_capability"]
pub extern "C" fn reml_runtime_has_capability(id: *mut c_void) -> bool {
    crate::capability_abi_decode::capability_abi_string_from_ptr(id)
        .is_some_and(|capability| crate::runtime::api::has_capability(&capability))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{
        CapabilityDescriptor, CapabilityHandle, CapabilityTimestamp, PluginCapability,
        PluginCapabilityMetadata,
    };
    use crate::stage::StageId;

    #[test]
    fn registration_snapshots_retain_their_contents_after_unregister() {
        let _guard = crate::test_support::lock();
        let registry = CapabilityRegistry::registry();
        let id = "example.snapshot";
        let provider = CapabilityProvider::Plugin {
            package: "example.provider".into(),
            version: Some("1.0.0".into()),
        };
        let descriptor = CapabilityDescriptor::new(id, StageId::Beta, ["net"], provider)
            .with_manifest_path("example/manifest.toml")
            .with_last_verified_at(CapabilityTimestamp::new(1_700_000_000, 42));
        registry
            .register(CapabilityHandle::Plugin(PluginCapability::new(
                descriptor,
                PluginCapabilityMetadata::new("example.provider", Some("1.0.0"), vec![id.into()]),
            )))
            .unwrap();

        let key = unsafe { runtime_box_string(id) };
        let registered = reml_runtime_runtime_capabilities();
        let described = reml_runtime_describe_capability(key);
        registry.unregister(id).unwrap();
        let removed = reml_runtime_runtime_capabilities();
        assert!(reml_runtime_describe_capability(key).is_null());
        assert!(!reml_runtime_has_capability(key));

        let field = |index| crate::p50_record_field(described, index, 6).unwrap();
        unsafe {
            assert_ne!(crate::reml_set_contains(registered, key), 0);
            assert_eq!(crate::reml_set_contains(removed, key), 0);
            assert_eq!(crate::net_string_from_value(field(0)).as_deref(), Some(id));
            assert!(crate::reml_is_ctor_tag(field(1), 1));
            let effect = runtime_box_string("net");
            assert_ne!(crate::reml_set_contains(field(2), effect), 0);
            assert!(crate::reml_is_ctor_tag(field(3), 1));
            let payload = crate::reml_adt_payload(field(3));
            assert_eq!(
                crate::net_string_from_value(crate::reml_tuple_get(payload, 0)).as_deref(),
                Some("example.provider")
            );
            assert_eq!(
                crate::net_string_from_value(crate::reml_tuple_get(payload, 1)).as_deref(),
                Some("1.0.0")
            );
            assert_eq!(
                crate::net_string_from_value(field(4)).as_deref(),
                Some("example/manifest.toml")
            );
            let time = crate::time::carrier::timestamp_from_record(field(5)).unwrap();
            assert_eq!((time.seconds(), time.nanos()), (1_700_000_000, 42));
            for value in [effect, removed, described, registered, key] {
                dec_ref(value);
            }
        }
    }
}
