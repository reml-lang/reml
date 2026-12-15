//! Decodes recovery mode, synchronization tokens, and numeric limits from a read-only JSON map.
use super::{Map, RecoverConfig, RecoverMode, RunConfig, Value};

pub(super) fn decode(run_config: &RunConfig) -> RecoverConfig {
    let mut config = RecoverConfig::default();
    let recover = match run_config.extensions.get("recover") {
        Some(ext) => ext,
        None => return config,
    };
    config.mode = mode(recover);
    sync_tokens(&mut config.sync_tokens, recover);
    config.max_diagnostics = limit(recover, "max_diagnostics");
    config.max_resync_bytes = limit(recover, "max_resync_bytes");
    config.max_recoveries = limit(recover, "max_recoveries");
    config.notes = recover
        .get("notes")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    config
}

fn mode(recover: &Map<String, Value>) -> RecoverMode {
    recover
        .get("mode")
        .and_then(Value::as_str)
        .map(|raw| match raw.to_ascii_lowercase().as_str() {
            "collect" => RecoverMode::Collect,
            _ => RecoverMode::Off,
        })
        .unwrap_or_default()
}

fn sync_tokens(slot: &mut Vec<String>, recover: &Map<String, Value>) {
    if let Some(tokens) = recover.get("sync_tokens") {
        match tokens {
            Value::Array(values) => {
                *slot = values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|token| token.to_string())
                    .filter(|token| !token.is_empty())
                    .collect();
            }
            Value::String(token) if !token.is_empty() => {
                *slot = vec![token.clone()];
            }
            _ => {}
        }
    }
}

fn limit(recover: &Map<String, Value>, key: &str) -> Option<usize> {
    recover
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

#[cfg(test)]
mod tests;
