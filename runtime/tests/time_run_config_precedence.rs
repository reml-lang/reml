#![cfg(feature = "time")]

use once_cell::sync::Lazy;
use reml_runtime::run_config::RunConfig;
use reml_runtime::time::{
    apply_time_extension_from_run_config, clock_mode, clock_profile, ClockMode,
};
use serde_json::{json, Map};
use std::env;
use std::sync::Mutex;

static ENV_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

fn with_time_env<F: FnOnce()>(f: F) {
    let _guard = ENV_LOCK.lock().expect("env lock poisoned");
    env::set_var("REML_E2E_TIME_MODE", "manual");
    env::set_var("REML_E2E_TIME_PROFILE", "env_profile");
    env::set_var("REML_E2E_TIME_AUTO_ADVANCE", "1");
    env::set_var("REML_E2E_TIME_TICK_MS", "10");
    f();
    env::remove_var("REML_E2E_TIME_MODE");
    env::remove_var("REML_E2E_TIME_PROFILE");
    env::remove_var("REML_E2E_TIME_AUTO_ADVANCE");
    env::remove_var("REML_E2E_TIME_TICK_MS");
}

#[test]
fn run_config_time_extension_overrides_env() {
    with_time_env(|| {
        let mut extension = Map::new();
        extension.insert("mode".into(), json!("virtual"));
        extension.insert("profile".into(), json!("run_config"));
        let run_config = RunConfig::default().with_extension("time", |_| extension.clone());

        apply_time_extension_from_run_config(&run_config)
            .expect("apply time extension from run config");

        let mode = clock_mode().expect("clock mode");
        let profile = clock_profile().expect("clock profile");

        assert_eq!(mode, ClockMode::Virtual);
        assert_eq!(profile, Some("run_config".to_string()));
    });
}
