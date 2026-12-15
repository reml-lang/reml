//! Builds the reproduction command and identity for each source.
use super::{sha256_file_optional, Context, Settings};
pub(super) fn build(
    input: &str,
    settings: &Settings<'_>,
    context: &Context,
) -> (Vec<String>, serde_json::Value) {
    let Settings {
        engine,
        profile,
        capabilities,
        environment,
        update_snapshots,
        resolved_target,
    } = settings;
    let Context {
        test_binary,
        binary_sha256,
        ..
    } = context;
    let mut reproduction_command = vec![
        "reml".to_string(),
        "test".into(),
        input.to_owned(),
        "--engine".into(),
        (*engine).to_owned(),
        "--profile".into(),
        (*profile).to_owned(),
        "--report".into(),
        "json".into(),
    ];
    for capability in *capabilities {
        reproduction_command.extend(["--capability".into(), capability.clone()]);
    }
    for (key, value) in *environment {
        reproduction_command.extend(["--env".into(), format!("{key}={value}")]);
    }
    if *update_snapshots {
        reproduction_command.push("--update-snapshots".into());
    }
    let target_name = resolved_target
        .as_ref()
        .map(|target| target.canonical_target.as_str().to_string())
        .unwrap_or_else(|| "host".into());
    let target_profile = resolved_target
        .as_ref()
        .and_then(|target| target.profile.as_ref())
        .map(|profile| profile.id.clone());
    let reproduction = serde_json::json!({
        "command": reproduction_command.clone(),
        "binary": {
            "path": test_binary.to_string_lossy(),
            "sha256": binary_sha256
        },
        "source": {
            "path": input,
            "sha256": sha256_file_optional(std::path::Path::new(&input))
        },
        "target": {
            "triple": target_name,
            "profile": target_profile
        },
        "options": {
            "engine": engine,
            "execution_profile": profile,
            "capabilities": capabilities,
            "environment": environment,
            "update_snapshots": update_snapshots
        }
    });
    (reproduction_command, reproduction)
}
