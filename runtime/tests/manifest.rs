use std::fs;
use std::path::PathBuf;

use reml_runtime::config::{
    declared_effects, ensure_schema_version_compatibility, iter_dsl, load_manifest,
    prepare_manifest, update_dsl_signature, validate_manifest, validate_manifest_sources,
    CapabilityId, DslEntry, DslExportRef, DslExportSignature, DslSignatureStageBounds, Manifest,
    PackageName, PluginMetadataSection, ProjectSection, ProjectStage, SemanticVersion,
};
use reml_runtime::data::{Schema, SchemaVersion};
use serde_json::{Map, Value};
use tempfile::tempdir;

fn sample_project(stage: ProjectStage) -> ProjectSection {
    ProjectSection {
        name: PackageName("demo-app".into()),
        version: SemanticVersion("0.1.0".into()),
        stage,
        ..ProjectSection::default()
    }
}

fn manifest_with_project(stage: ProjectStage) -> Manifest {
    Manifest::builder()
        .project(sample_project(stage))
        .finish()
        .expect("valid manifest fixture")
}

#[test]
fn missing_dsl_source_is_reported_after_structural_validation() {
    let dir = tempdir().expect("tempdir");
    let manifest_path = dir.path().join("reml.toml");
    fs::write(
        &manifest_path,
        r#"
[project]
name = "demo"
version = "0.1.0"

[dsl.demo]
entry = "dsl/demo.reml"
exports = ["Demo"]
"#,
    )
    .expect("write manifest");

    let manifest = load_manifest(&manifest_path).expect("decode without the entry file");
    let validated = prepare_manifest(manifest).expect("valid manifest declarations");
    let err = validate_manifest_sources(&validated).expect_err("missing entry");
    assert_eq!(err.code, "manifest.entry.missing");
}

#[test]
fn load_manifest_succeeds_when_entry_exists() {
    let dir = tempdir().expect("tempdir");
    let manifest_path = dir.path().join("reml.toml");
    let dsl_dir = dir.path().join("dsl");
    fs::create_dir_all(&dsl_dir).expect("dsl dir");
    fs::write(dsl_dir.join("demo.reml"), "dsl Demo").expect("dsl file");
    fs::write(
        &manifest_path,
        r#"
[project]
name = "demo"
version = "0.1.0"

[dsl.demo]
entry = "dsl/demo.reml"
exports = ["Demo"]
"#,
    )
    .expect("write manifest");

    let manifest = load_manifest(&manifest_path).expect("load manifest");
    assert_eq!(
        manifest
            .manifest_path()
            .map(|path| path.ends_with("reml.toml")),
        Some(true)
    );
}

#[test]
fn validate_manifest_reports_invalid_stage() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    manifest.project.stage = ProjectStage::Unknown("future".into());
    let err = validate_manifest(&manifest).expect_err("stage check");
    assert_eq!(err.code, "config.invalid_stage");
}

#[test]
fn update_dsl_signature_applies_capabilities() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    let entry = DslEntry {
        entry: PathBuf::from("dsl/demo.reml"),
        exports: vec![DslExportRef {
            name: "Demo".into(),
            signature: None,
        }],
        ..DslEntry::default()
    };
    manifest.dsl.insert("demo".into(), entry);
    manifest = manifest.with_manifest_path("/tmp/reml/reml.toml");

    let signature = DslExportSignature {
        name: "Demo".into(),
        category: Some("language".into()),
        allows_effects: vec!["io.fs".into()],
        requires_capabilities: vec![CapabilityId("demo".into()), CapabilityId("demo".into())],
        stage_bounds: None,
        extra: Map::<String, Value>::new(),
    };

    let updated = update_dsl_signature(manifest, "demo", signature).expect("update");
    let entry = updated.dsl.get("demo").expect("dsl entry");
    assert_eq!(entry.capabilities.len(), 1);
    assert_eq!(entry.capabilities[0].0, "demo");
    let export = entry
        .exports
        .iter()
        .find(|export| export.name == "Demo")
        .expect("export");
    assert!(export.signature.is_some());
}

#[test]
fn update_dsl_signature_records_stage_bounds() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    let entry = DslEntry {
        entry: PathBuf::from("dsl/system_config.reml"),
        exports: vec![DslExportRef {
            name: "SystemConfigExport".into(),
            signature: None,
        }],
        ..DslEntry::default()
    };
    manifest.dsl.insert("system_config".into(), entry);

    let stage_bounds = DslSignatureStageBounds {
        minimum: Some(ProjectStage::Beta),
        maximum: Some(ProjectStage::Stable),
        current: Some(ProjectStage::Beta),
    };
    let signature = DslExportSignature {
        name: "SystemConfigExport".into(),
        category: Some("runtime_bridge".into()),
        allows_effects: vec!["audit.emit".into()],
        requires_capabilities: vec![CapabilityId("audit".into())],
        stage_bounds: Some(stage_bounds),
        extra: Map::<String, Value>::new(),
    };

    let updated =
        update_dsl_signature(manifest, "system_config", signature).expect("signature update");
    let entry = updated
        .dsl
        .get("system_config")
        .expect("system_config entry present");
    assert_eq!(
        entry.expect_effects_stage,
        Some(ProjectStage::Beta),
        "stage projection should follow signature bounds"
    );
    let export = entry
        .exports
        .iter()
        .find(|export| export.name == "SystemConfigExport")
        .expect("system_config export present");
    let signature_json = export.signature.as_ref().expect("signature stored");
    assert_eq!(
        signature_json
            .get("schema_version")
            .and_then(|value| value.as_str()),
        Some("reml.dsl-export/1")
    );
    let stage_bounds = signature_json
        .get("stage_bounds")
        .and_then(|value| value.as_object())
        .expect("stage bounds serialized");
    assert_eq!(
        stage_bounds.get("current").and_then(|value| value.as_str()),
        Some("beta")
    );
    assert_eq!(
        stage_bounds.get("maximum").and_then(|value| value.as_str()),
        Some("stable")
    );
}

#[test]
fn iter_dsl_returns_declared_entries() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    let alpha = DslEntry {
        entry: PathBuf::from("dsl/alpha.reml"),
        exports: vec![DslExportRef {
            name: "Alpha".into(),
            signature: None,
        }],
        ..DslEntry::default()
    };
    manifest.dsl.insert("alpha".into(), alpha);

    let beta = DslEntry {
        entry: PathBuf::from("dsl/beta.reml"),
        exports: vec![DslExportRef {
            name: "Beta".into(),
            signature: None,
        }],
        ..DslEntry::default()
    };
    manifest.dsl.insert("beta".into(), beta);

    let names: Vec<_> = iter_dsl(&manifest)
        .map(|(name, _)| name.to_string())
        .collect();
    assert_eq!(names, vec!["alpha".to_string(), "beta".to_string()]);
}

#[test]
fn declared_effects_returns_dsl_effect_set() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    let entry = DslEntry {
        entry: PathBuf::from("dsl/demo.reml"),
        expect_effects: Some(
            ["io.fs", "audit.emit"]
                .into_iter()
                .map(ToString::to_string)
                .collect(),
        ),
        ..DslEntry::default()
    };
    manifest.dsl.insert("demo".into(), entry);

    let effects = declared_effects(&manifest, "demo").expect("declared effects");
    assert!(effects.contains("io.fs"));
    assert!(effects.contains("audit.emit"));
}

#[test]
fn declared_effects_reports_missing_dsl() {
    let manifest = manifest_with_project(ProjectStage::Stable);
    let err = declared_effects(&manifest, "missing").expect_err("missing dsl");
    assert_eq!(err.code, "config.dsl.not_found");
}

fn schema_with_version(name: &str, version: (u32, u32, u32)) -> Schema {
    Schema::builder(name)
        .version(SchemaVersion::new(version.0, version.1, version.2))
        .finish()
}

#[test]
fn schema_version_check_passes_when_manifest_is_newer() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    manifest.project.version = SemanticVersion("1.2.3".into());
    let schema = schema_with_version("config", (1, 1, 0));
    ensure_schema_version_compatibility(&manifest, &schema).expect("compatible versions");
}

#[test]
fn schema_version_check_fails_on_major_mismatch() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    manifest.project.version = SemanticVersion("1.0.0".into());
    let schema = schema_with_version("config", (2, 0, 0));
    let err =
        ensure_schema_version_compatibility(&manifest, &schema).expect_err("should fail on major");
    assert_eq!(err.code, "config.schema.version_incompatible");
}

#[test]
fn schema_version_check_fails_when_schema_is_newer() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    manifest.project.version = SemanticVersion("1.1.0".into());
    let schema = schema_with_version("config", (1, 2, 0));
    let err =
        ensure_schema_version_compatibility(&manifest, &schema).expect_err("schema minor is ahead");
    assert_eq!(err.code, "config.schema.version_incompatible");
}

#[test]
fn schema_version_check_skips_when_schema_version_absent() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    manifest.project.version = SemanticVersion("1.0.0".into());
    let schema = Schema::builder("config").finish();
    ensure_schema_version_compatibility(&manifest, &schema).expect("no schema version");
}

#[test]
fn schema_version_check_errors_on_invalid_manifest_version() {
    let mut manifest = manifest_with_project(ProjectStage::Stable);
    manifest.project.version = SemanticVersion("next".into());
    let schema = schema_with_version("config", (1, 0, 0));
    let err = ensure_schema_version_compatibility(&manifest, &schema)
        .expect_err("manifest version parse error");
    assert_eq!(err.code, "config.project.version_invalid");
}

#[test]
fn manifest_plugin_metadata_accepts_runtime_artifacts() {
    let manifest = Manifest::parse_toml(
        r#"
[project]
name = "demo-plugin"
version = "0.1.0"
kind = "plugin"

[plugin]
plugin_id = "plugin.demo"
plugin_version = "0.1.0"
stage = "at_least:beta"
capabilities = ["plugin.demo.audit"]

[[plugin.runtime_artifacts]]
kind = "wasm"
target = "wasm32-wasip2"
path_or_uri = "plugins/demo/plugin.wasm"
digest = "sha256:deadbeef"
signature = "sig-demo"
capability_profile = "safe"
stage_requirement = { Exact = "stable" }
"#,
    )
    .expect("manifest parse");

    assert_eq!(manifest.plugin.runtime_artifacts.len(), 1);
    let artifact = &manifest.plugin.runtime_artifacts[0];
    assert_eq!(artifact.kind, "wasm");
    assert_eq!(artifact.target, "wasm32-wasip2");
    assert_eq!(artifact.path_or_uri, "plugins/demo/plugin.wasm");
    assert_eq!(artifact.digest.as_deref(), Some("sha256:deadbeef"));
    assert_eq!(artifact.signature.as_deref(), Some("sig-demo"));
    assert_eq!(artifact.capability_profile.as_deref(), Some("safe"));
}

#[test]
fn manifest_plugin_metadata_rejects_legacy_module_path() {
    let error = Manifest::parse_toml(
        r#"
[project]
name = "demo-plugin"
version = "0.1.0"
kind = "plugin"

[plugin]
plugin_id = "plugin.demo"
module_path = "plugins/demo/plugin.wasm"
"#,
    )
    .expect_err("legacy module_path should be rejected");

    assert_eq!(
        PluginMetadataSection::MODULE_PATH_COMPAT_NOTE,
        "`plugin.module_path` は PoC 互換入力です。正式項目は `plugin.runtime_artifacts[]` です。"
    );
    assert!(error.to_string().contains("runtime_artifacts"));
}

#[test]
fn manifest_rejects_retired_plugin_metadata_section_name() {
    let error = Manifest::parse_toml(
        r#"
[project]
name = "demo-plugin"
version = "0.1.0"
kind = "plugin"

[plugin_metadata]
plugin_id = "plugin.demo"
"#,
    )
    .expect_err("retired plugin_metadata section must be rejected");
    assert!(error.to_string().contains("plugin_metadata"));
}
