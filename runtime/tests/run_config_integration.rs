use reml_runtime::config::{
    manifest::Manifest, CompatibilityLayer, ConfigCompatibility, ConfigCompatibilitySource,
    ConfigFormat, TrailingCommaMode,
};
use reml_runtime::run_config::{
    apply_manifest_overrides, resolve_compat_with_run_config, with_compat,
    ApplyManifestOverridesArgs, RunConfig, RunConfigManifestOverrides,
};
use reml_runtime::stage::StageId;

fn sample_manifest() -> Manifest {
    let raw = r#"
[project]
name = "demo"
version = "0.1.0"

[language]
profile = "reml.canonical"
version = 1
edition = "profile-1"
mode = "strict"

[config.compatibility.toml]
profile = "toml-relaxed"
trailing_comma = "arrays"
"#;
    Manifest::parse_toml(raw)
        .expect("manifest")
        .with_manifest_path("/tmp/reml/reml.toml")
}

#[test]
fn manifest_overrides_include_path_and_stage() {
    let manifest = sample_manifest();
    let overrides = run_overrides(&manifest, ConfigFormat::Toml, StageId::Stable);
    let manifest_extension = overrides.manifest_extension;
    assert_eq!(
        manifest_extension.get("source").and_then(|v| v.as_str()),
        Some("manifest")
    );
    assert_eq!(
        manifest_extension
            .get("runtime_stage")
            .and_then(|v| v.as_str()),
        Some("stable")
    );
    let project = manifest_extension
        .get("project")
        .and_then(|value| value.as_object())
        .expect("project payload");
    assert!(project.contains_key("name"));
    assert!(project.contains_key("version"));
    assert!(
        manifest_extension.contains_key("compatibility"),
        "compatibility field missing: {manifest_extension:?}"
    );
    let canonical_language = overrides
        .canonical_language
        .expect("canonical language override");
    assert_eq!(canonical_language["profileId"], "reml.canonical");
    assert_eq!(canonical_language["profileVersion"], 1);
    assert_eq!(canonical_language["edition"], "profile-1");
    assert_eq!(canonical_language["profile"], "strict");
}

fn run_overrides(
    manifest: &reml_runtime::config::Manifest,
    format: ConfigFormat,
    stage: StageId,
) -> RunConfigManifestOverrides {
    apply_manifest_overrides(ApplyManifestOverridesArgs {
        manifest,
        format,
        stage,
    })
}

#[test]
fn with_compat_writes_config_extension() {
    let run_config = RunConfig::default();
    let compat = ConfigCompatibility::relaxed_json();
    let updated = with_compat(&run_config, compat);
    let extension = updated.extension("config").expect("config extension");
    let compatibility = extension
        .get("compatibility")
        .and_then(|value| value.as_object())
        .expect("compatibility object");
    assert_eq!(
        compatibility
            .get("trailing_comma")
            .and_then(|value| value.as_str()),
        Some("arrays_and_objects")
    );
}

#[test]
fn resolve_compat_with_run_config_prefers_config_extension_layer() {
    let run_config = with_compat(&RunConfig::default(), ConfigCompatibility::relaxed_json());
    let resolved = resolve_compat_with_run_config(
        &run_config,
        ConfigFormat::Json,
        StageId::Stable,
        None,
        None,
    );
    assert_eq!(resolved.source, ConfigCompatibilitySource::Cli);
    assert_eq!(
        resolved.compatibility.trailing_comma,
        TrailingCommaMode::ArraysAndObjects
    );
}

#[test]
fn resolve_compat_with_run_config_prefers_env_over_manifest() {
    let env_layer = CompatibilityLayer::new(
        ConfigCompatibility::relaxed_json(),
        Some("env-relaxed".to_string()),
    );
    let manifest_layer = CompatibilityLayer::new(
        ConfigCompatibility::strict_json(),
        Some("manifest-strict".into()),
    );
    let resolved = resolve_compat_with_run_config(
        &RunConfig::default(),
        ConfigFormat::Json,
        StageId::Stable,
        Some(env_layer),
        Some(manifest_layer),
    );
    assert_eq!(resolved.source, ConfigCompatibilitySource::Env);
    assert_eq!(resolved.profile_label.as_deref(), Some("env-relaxed"));
}

#[test]
fn resolve_compat_with_run_config_prefers_manifest_when_only_manifest_exists() {
    let manifest_layer = CompatibilityLayer::new(
        ConfigCompatibility::strict_json(),
        Some("manifest-strict".into()),
    );
    let resolved = resolve_compat_with_run_config(
        &RunConfig::default(),
        ConfigFormat::Json,
        StageId::Stable,
        None,
        Some(manifest_layer),
    );
    assert_eq!(resolved.source, ConfigCompatibilitySource::Manifest);
    assert_eq!(resolved.profile_label.as_deref(), Some("manifest-strict"));
}

#[test]
fn resolve_compat_with_run_config_falls_back_to_default_profile() {
    let resolved = resolve_compat_with_run_config(
        &RunConfig::default(),
        ConfigFormat::Toml,
        StageId::Stable,
        None,
        None,
    );
    assert_eq!(resolved.source, ConfigCompatibilitySource::Default);
    assert_eq!(resolved.profile_label.as_deref(), Some("toml-relaxed"));
}
