//! ネイティブ起動時の権限を実行単位で固定する。

use reml_contracts::execution::NATIVE_LAUNCH_CAPABILITIES_ENV;
use reml_mir::{is_canonical_capability_id, CapabilityStage};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{c_char, CStr};
use std::ptr;
use std::sync::RwLock;

type Grants = BTreeMap<String, CapabilityStage>;

struct LaunchGrant {
    capabilities: Grants,
    graphics_providers: u64,
}

struct Launches {
    last_id: u64,
    grants: BTreeMap<u64, LaunchGrant>,
}

static LAUNCHES: RwLock<Launches> = RwLock::new(Launches {
    last_id: 0,
    grants: BTreeMap::new(),
});

thread_local! {
    static HOST_INPUT: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// 同じプロセスで動くJITの起動ラッパーに、ホストの実行要求から付与を渡す。
pub fn with_native_launch_capabilities<R>(input: String, run: impl FnOnce() -> R) -> R {
    struct Restore(Option<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            HOST_INPUT.with(|input| input.replace(self.0.take()));
        }
    }
    let _restore = Restore(HOST_INPUT.with(|current| current.replace(Some(input))));
    run()
}

fn parse_launch_grants(input: &str) -> Option<Grants> {
    let mut grants = Grants::new();
    for item in input.split(',') {
        let (id, stage) = item.split_once('@')?;
        if !is_canonical_capability_id(id) {
            return None;
        }
        let stage = CapabilityStage::parse(stage)?;
        grants
            .entry(id.to_owned())
            .and_modify(|current| *current = (*current).max(stage))
            .or_insert(stage);
    }
    Some(grants)
}

/// 利用者コードに入る前に付与を取り込み、ワーカーとも共有できる実行IDを返す。
#[no_mangle]
pub extern "C" fn reml_capture_launch_capabilities_v1() -> u64 {
    reml_capture_graphics_launch_v1(0)
}

/// 検証済み成果物が選んだ仮想提供元を、起動時付与とともに固定する。
#[no_mangle]
pub extern "C" fn reml_capture_graphics_launch_v1(graphics_providers: u64) -> u64 {
    use reml_contracts::stdlib::v3::{
        GPU_CONFORMANCE_MASK, GUI_CONFORMANCE_MASK, MEDIA_CONFORMANCE_MASK,
    };
    let conformance = GPU_CONFORMANCE_MASK | GUI_CONFORMANCE_MASK | MEDIA_CONFORMANCE_MASK;
    reml_capture_graphics_launch_v2(graphics_providers & conformance)
}

/// Metal提供元を選んだ成果物が対応済みランタイムを要求する起動ABI。
#[no_mangle]
pub extern "C" fn reml_capture_graphics_launch_v2(graphics_providers: u64) -> u64 {
    use reml_contracts::stdlib::v3::MEDIA_SYSTEM_MASK;
    reml_capture_graphics_launch_v3(graphics_providers & !MEDIA_SYSTEM_MASK)
}

/// ImageIO提供元を選んだ成果物が対応済みランタイムを要求する起動ABI。
#[no_mangle]
pub extern "C" fn reml_capture_graphics_launch_v3(graphics_providers: u64) -> u64 {
    use reml_contracts::stdlib::v3::GUI_SYSTEM_MASK;
    reml_capture_graphics_launch_v4(graphics_providers & !GUI_SYSTEM_MASK)
}

/// AppKit提供元を選んだ成果物が対応済みランタイムを要求する起動ABI。
#[no_mangle]
pub extern "C" fn reml_capture_graphics_launch_v4(graphics_providers: u64) -> u64 {
    use reml_contracts::stdlib::v3::{AUDIO_CONFORMANCE_MASK, AUDIO_SYSTEM_MASK};
    reml_capture_graphics_launch_v5(graphics_providers & !(AUDIO_CONFORMANCE_MASK | AUDIO_SYSTEM_MASK))
}

/// 音声を含む提供元の選択を保持する。権限は別に記録する。
#[no_mangle]
pub extern "C" fn reml_capture_graphics_launch_v5(graphics_providers: u64) -> u64 {
    let input = HOST_INPUT
        .with(|input| input.borrow().clone())
        .or_else(|| std::env::var(NATIVE_LAUNCH_CAPABILITIES_ENV).ok());
    let grants = match input.as_deref() {
        None | Some("") => Some(Grants::new()),
        Some(input) => parse_launch_grants(input),
    };
    let Some(grants) = grants else {
        return 0;
    };
    let mut launches = LAUNCHES.write().expect("起動時の権限を記録できる");
    let Some(launch) = launches.last_id.checked_add(1) else {
        return 0;
    };
    launches.last_id = launch;
    launches.grants.insert(
        launch,
        LaunchGrant {
            capabilities: grants,
            graphics_providers,
        },
    );
    launch
}

/// `None` は実行の情報不足、`Some(None)` は実行に付与がないことを表す。
pub(crate) fn native_launch_grant(launch: u64, id: &str) -> Option<Option<CapabilityStage>> {
    native_graphics_launch(launch, id).map(|(_, grant)| grant)
}

pub(crate) fn native_graphics_launch(
    launch: u64,
    id: &str,
) -> Option<(u64, Option<CapabilityStage>)> {
    let launches = LAUNCHES.read().expect("起動時の権限を参照できる");
    let state = launches.grants.get(&launch)?;
    Some((
        state.graphics_providers,
        state.capabilities.get(id).copied(),
    ))
}

#[no_mangle]
pub extern "C" fn reml_release_launch_capabilities_v1(launch: u64) {
    if launch != 0 {
        LAUNCHES
            .write()
            .expect("起動時の権限を解放できる")
            .grants
            .remove(&launch);
    }
}

/// 実行時の付与を関数の要求と照合する。
///
/// # Safety
/// `id` と `required_stage` は、実行中有効なNUL終端リテラルを指す。
#[no_mangle]
pub unsafe extern "C" fn reml_check_launch_capability_v1(
    launch: u64,
    id: *const c_char,
    required_stage: *const c_char,
) -> bool {
    let name = unsafe { CStr::from_ptr(id) }.to_str();
    let required = unsafe { CStr::from_ptr(required_stage) }
        .to_str()
        .ok()
        .and_then(CapabilityStage::parse);
    let actual = name
        .ok()
        .and_then(|name| native_launch_grant(launch, name).flatten());
    if let (Ok(name), Some(required)) = (name, required) {
        let granted = actual.is_some_and(|stage| stage >= required);
        record_launch_check(name, required, actual, granted);
        if granted {
            return true;
        }
    }
    let actual_label = match actual {
        Some(CapabilityStage::Experimental) => c"experimental".as_ptr(),
        Some(CapabilityStage::Beta) => c"beta".as_ptr(),
        Some(CapabilityStage::Stable) => c"stable".as_ptr(),
        None => ptr::null(),
    };
    unsafe extern "C" {
        fn reml_panic_raise_attribute_capability_denied_v1(
            id: *const c_char,
            required_stage: *const c_char,
            actual_stage: *const c_char,
        );
    }
    unsafe { reml_panic_raise_attribute_capability_denied_v1(id, required_stage, actual_label) };
    false
}

fn record_launch_check(
    id: &str,
    required: CapabilityStage,
    actual: Option<CapabilityStage>,
    granted: bool,
) {
    let failure = (!granted).then_some(if actual.is_some() {
        "execution.capability.stage_insufficient"
    } else {
        "execution.capability.denied"
    });
    record_native_capability_check(
        id,
        required.as_str(),
        actual.map(CapabilityStage::as_str),
        "native-launch",
        failure,
    );
}

pub(super) fn record_native_capability_check(
    id: &str,
    required: &str,
    actual: Option<&str>,
    source: &str,
    failure: Option<&str>,
) {
    use crate::audit::{AuditEnvelope, AuditEvent, AuditEventKind};
    use ::time::format_description::well_known::Rfc3339;

    let mut envelope = AuditEnvelope::new();
    envelope.capability = Some(id.to_owned());
    envelope.insert_metadata(
        "event.kind",
        json!(AuditEventKind::CapabilityCheck.as_str()),
    );
    envelope.insert_metadata("event.domain", json!("runtime.capability"));
    envelope.insert_metadata("capability.source", json!(source));
    envelope.insert_metadata("capability.id", json!(id));
    envelope.insert_metadata("capability.ids", json!([id]));
    envelope.insert_metadata("effect.capability", json!(id));
    envelope.insert_metadata("effect.stage.required", json!(required));
    envelope.insert_metadata("effect.stage.actual", json!(actual));
    envelope.insert_metadata("effect.required_capabilities", json!([id]));
    let actual_capabilities = actual.map(|_| id).into_iter().collect::<Vec<_>>();
    envelope.insert_metadata("effect.actual_capabilities", json!(actual_capabilities));
    let outcome = if failure.is_none() {
        "success"
    } else {
        "error"
    };
    envelope.insert_metadata("capability.result", json!(outcome));
    if let Some(code) = failure {
        envelope.insert_metadata("capability.error.code", json!(code));
    }
    let timestamp = native_audit_clock()
        .and_then(|clock| clock.format(&Rfc3339).ok())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".into());
    crate::capability::CapabilityRegistry::registry()
        .record_capability_audit_event(AuditEvent::new(timestamp, envelope));
}

fn native_audit_clock() -> Option<::time::OffsetDateTime> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        // TSCを禁止されたスレッドの監査で、TSCを読むvDSOへ入らない。
        let mut clock = std::mem::MaybeUninit::<libc::timespec>::uninit();
        let result = unsafe {
            libc::syscall(
                libc::SYS_clock_gettime,
                libc::CLOCK_REALTIME,
                clock.as_mut_ptr(),
            )
        };
        if result == 0 {
            let clock = unsafe { clock.assume_init() };
            let nanos = i128::from(clock.tv_sec) * 1_000_000_000 + i128::from(clock.tv_nsec);
            ::time::OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()
        } else {
            None
        }
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        Some(::time::OffsetDateTime::now_utc())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_launch_grants_are_scoped_and_released() {
        with_native_launch_capabilities("test.one@beta,test.one@stable".into(), || {
            let first = reml_capture_launch_capabilities_v1();
            let second = with_native_launch_capabilities(
                "test.one@experimental,test.two@stable".into(),
                || reml_capture_launch_capabilities_v1(),
            );
            let third = reml_capture_launch_capabilities_v1();
            assert_ne!(first, second);
            let launches = LAUNCHES.read().unwrap();
            let grants = &launches.grants;
            assert_eq!(
                grants[&first].capabilities["test.one"],
                CapabilityStage::Stable
            );
            assert!(!grants[&first].capabilities.contains_key("test.two"));
            assert_eq!(
                grants[&second].capabilities["test.one"],
                CapabilityStage::Experimental
            );
            assert_eq!(grants[&first].capabilities, grants[&third].capabilities);
            drop(launches);
            for launch in [first, second, third] {
                reml_release_launch_capabilities_v1(launch);
                assert!(!LAUNCHES.read().unwrap().grants.contains_key(&launch));
            }
        });
    }

    #[test]
    fn malformed_launch_input_grants_nothing() {
        for input in [
            "test.one",
            "test.one@unknown",
            "Test.one@stable",
            "test.one@stable,test.two",
            "test.one@stable,",
        ] {
            assert_eq!(
                with_native_launch_capabilities(input.into(), || {
                    reml_capture_launch_capabilities_v1()
                }),
                0,
                "{input:?}"
            );
        }
    }

    #[test]
    fn empty_launch_is_distinguished_from_an_unknown_execution() {
        let launch = with_native_launch_capabilities(String::new(), || {
            reml_capture_launch_capabilities_v1()
        });
        assert_eq!(native_launch_grant(launch, "test.one"), Some(None));
        reml_release_launch_capabilities_v1(launch);
        assert_eq!(native_launch_grant(launch, "test.one"), None);
    }

    #[test]
    fn graphics_launch_versions_publish_only_their_provider_selections() {
        use reml_contracts::stdlib::v3::{
            GPU_SYSTEM_MASK, GUI_CONFORMANCE_MASK, GUI_SYSTEM_MASK, MEDIA_SYSTEM_MASK,
        };

        let before_gui = GPU_SYSTEM_MASK | GUI_CONFORMANCE_MASK | MEDIA_SYSTEM_MASK;
        let selected = GPU_SYSTEM_MASK | GUI_SYSTEM_MASK | MEDIA_SYSTEM_MASK;
        with_native_launch_capabilities("gpu@experimental,media@experimental".into(), || {
            for (capture, expected) in [
                (
                    reml_capture_graphics_launch_v1 as extern "C" fn(u64) -> u64,
                    GUI_CONFORMANCE_MASK,
                ),
                (
                    reml_capture_graphics_launch_v2,
                    GPU_SYSTEM_MASK | GUI_CONFORMANCE_MASK,
                ),
                (reml_capture_graphics_launch_v3, before_gui),
                (reml_capture_graphics_launch_v4, selected),
            ] {
                let launch = capture(selected | GUI_CONFORMANCE_MASK);
                let expected = expected | GUI_CONFORMANCE_MASK;
                assert_eq!(
                    native_graphics_launch(launch, "media"),
                    Some((expected, Some(CapabilityStage::Experimental))),
                );
                reml_release_launch_capabilities_v1(launch);
            }
        });
    }
}
