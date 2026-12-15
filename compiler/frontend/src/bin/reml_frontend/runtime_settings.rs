//! Selects and assembles runtime settings and applies them to existing providers. The caller applies I/O settings before time settings.
use reml_frontend::parser::RunConfig;
#[cfg(any(feature = "time", feature = "metrics"))]
use reml_runtime::time as runtime_time;
use serde_json::{Map, Value};

#[allow(unexpected_cfgs)]
#[cfg(any(feature = "time", feature = "metrics"))]
/// Applies the runtime time extension settings.
pub(super) fn apply_runtime_time_extension(run_config: &RunConfig) {
    let Some(map) = select_extension(
        run_config,
        "time",
        "[RUNTIME] RunConfig.extensions[\"time\"] はオブジェクトである必要があります",
    ) else {
        return;
    };
    let runtime_config = build_runtime_config("time", map);
    if let Err(err) = runtime_time::apply_time_extension_from_run_config(&runtime_config) {
        eprintln!("[RUNTIME] time extension の適用に失敗しました: {err}");
    }
}

#[allow(unexpected_cfgs)]
#[cfg(not(any(feature = "time", feature = "metrics")))]
/// Stub used when the time extension is disabled.
pub(super) fn apply_runtime_time_extension(_run_config: &RunConfig) {}

/// Applies the runtime I/O extension settings.
pub(super) fn apply_runtime_io_extension(run_config: &RunConfig) {
    let Some(map) = select_extension(
        run_config,
        "io",
        "[RUNTIME] RunConfig.extensions[\"io\"] はオブジェクトである必要があります",
    ) else {
        return;
    };
    let runtime_config = build_runtime_config("io", map);
    if let Err(err) =
        reml_runtime::runtime::io_handler::apply_io_extension_from_run_config(&runtime_config)
    {
        eprintln!("[RUNTIME] io extension の適用に失敗しました: {err}");
    }
}

fn select_extension<'a>(
    run_config: &'a RunConfig,
    extension_key: &str,
    wrong_shape_message: &str,
) -> Option<&'a Map<String, Value>> {
    let extension = run_config.extension(extension_key)?;
    let Some(map) = extension.as_object() else {
        eprintln!("{wrong_shape_message}");
        return None;
    };
    Some(map)
}

fn build_runtime_config(
    extension_key: &str,
    map: &Map<String, Value>,
) -> reml_runtime::run_config::RunConfig {
    let mut runtime_config = reml_runtime::run_config::RunConfig::default();
    runtime_config = runtime_config.with_extension(extension_key, |mut existing| {
        for (key, value) in map {
            existing.insert(key.clone(), value.clone());
        }
        existing
    });
    runtime_config
}
