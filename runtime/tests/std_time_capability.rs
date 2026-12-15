#![cfg(feature = "time")]

use std::sync::{Mutex, OnceLock};

use reml_runtime::{
    capability::registry::{reset_for_tests, CapabilityRegistry},
    prelude::ensure::IntoDiagnostic,
    time::{local, timezone, TimeErrorKind},
};
use serde_json::Value;

fn std_time_capability_lock() -> std::sync::MutexGuard<'static, ()> {
    static CORE_TIME_CAPABILITY_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    CORE_TIME_CAPABILITY_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .expect("std_time_capability lock should not be poisoned")
}

#[test]
fn timezone_requires_lookup_capability() {
    let _guard = std_time_capability_lock();
    reset_for_tests();

    let registry = CapabilityRegistry::registry();
    registry
        .unregister("time.timezone.lookup")
        .expect("lookup capability should exist by default");

    let err = timezone("UTC").expect_err("lookup capability missing should fail");
    assert_eq!(err.kind(), TimeErrorKind::SystemClockUnavailable);

    let diagnostic = err.into_diagnostic();
    assert_eq!(diagnostic.code, "time.system_clock_unavailable");
    let time = diagnostic
        .extensions
        .get("time")
        .and_then(Value::as_object)
        .expect("time metadata should exist");
    assert_eq!(
        time.get("capability").and_then(Value::as_str),
        Some("time.timezone.lookup")
    );
}

#[test]
fn local_requires_local_capability() {
    let _guard = std_time_capability_lock();
    reset_for_tests();

    let registry = CapabilityRegistry::registry();
    registry
        .unregister("time.timezone.local")
        .expect("local capability should exist by default");

    let err = local().expect_err("local capability missing should fail");
    assert_eq!(err.kind(), TimeErrorKind::SystemClockUnavailable);

    let diagnostic = err.into_diagnostic();
    assert_eq!(diagnostic.code, "time.system_clock_unavailable");
    let time = diagnostic
        .extensions
        .get("time")
        .and_then(Value::as_object)
        .expect("time metadata should exist");
    assert_eq!(
        time.get("capability").and_then(Value::as_str),
        Some("time.timezone.local")
    );
}
