//! Compares install-cache contents and ordering as well as rejected paths and inputs.
use super::plugin_models::{PluginCommandInput, PluginInputRoute};
use super::*;
use reml_runtime::runtime::plugin_contract::{PluginStage, PluginVerificationPolicyContract};

#[test]
fn plugin_install_cache_fixture_covers_entries_paths_and_failures() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = env::var_os("CMR_PLUGIN_INSTALL_CACHE_FIXTURE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| temp.path().to_path_buf());
    fs::create_dir_all(&root).expect("fixture root");
    for (name, version) in [("one", "1.0.0"), ("two", "2.0.0")] {
        let dir = root.join(name);
        fs::create_dir_all(&dir).expect("plugin dir");
        fs::write(
            dir.join("reml.toml"),
            format!(
                r#"
[project]
name = "plugin.{name}"
version = "{version}"
kind = "plugin"
[run.target]
capabilities = [{{ id = "plugin.{name}.audit", stage = "beta", declared_effects = ["audit"] }}]
"#
            ),
        )
        .expect("manifest");
        fs::write(dir.join("plugin.wasm"), b"fixture-wasm").expect("module");
    }
    let bundle = root.join("bundle.json");
    fs::write(
        &bundle,
        serde_json::to_vec(
            &json!({"bundle_id":"bundle.fixture", "bundle_version":"3.0.0", "plugins":[
                {"manifest_path":"one/reml.toml", "runtime_artifacts":[{"kind":"wasm", "target":"wasm32-wasip2", "path_or_uri":"one/plugin.wasm"}]},
                {"manifest_path":"two/reml.toml", "runtime_artifacts":[{"kind":"wasm", "target":"wasm32-wasip2", "path_or_uri":"two/plugin.wasm"}]}
            ]}),
        )
        .expect("bundle JSON"),
    )
    .expect("bundle");
    println!("[CMR_PLUGIN_CACHE_BEGIN]");
    for case in 0..12 {
        let input = PluginCommandInput {
            plugin_ref: "reml:pkg/日本😀@1".into(),
            bundle_path: Some(bundle.to_string_lossy().into_owned()),
            registry_metadata: None,
            registry_remote_metadata: None,
            registry_fetch_evidence: None,
            route: PluginInputRoute::Bundle,
            policy: None,
            stage: None,
            approval_token: None,
            trust_store_path: None,
            artifact_kind: None,
            dev_mode: true,
            offline_mode: false,
            locked_sha256: None,
            legacy_module_path: false,
            output: OutputFormat::Json,
        };
        let mut request = build_plugin_action_request(PluginActionKind::Install, &input);
        let mut response: PluginInstallResponse = serde_json::from_value(json!({"decision":"allow", "audit_event_id":"fixture",
            "resolved_artifacts":[bundle], "bundle_id":"response.fixture", "bundle_version":"4.0.0",
            "integrity_status":"integrity-fixture", "signature_status":"signature-fixture",
            "installed_plugins":[{"plugin_id":"plugin.two", "capabilities":[]},{"plugin_id":"plugin.one", "capabilities":[]}],
            "resolved_runtime_artifacts":[
                {"kind":"wasm", "target":"fixture", "path_or_uri":"one/plugin.wasm", "digest":"hash-fixture", "signature":"sig-fixture", "capability_profile":"cap-fixture"},
                {"kind":"native", "target":"fixture", "path_or_uri":root.join("two/plugin.wasm")},
                {"kind":"remote", "target":"fixture", "path_or_uri":"https://fixture.invalid/a"}
            ]})).expect("response");
        match case {
            0 => {}
            1 => {
                request.bundle_ref = None;
                request.extensions.clear();
                request.stage = PluginStage::Prod;
                request.policy_profile = PluginVerificationPolicyContract::Balanced;
            }
            2 => {
                request
                    .extensions
                    .insert("install.route".into(), json!("override"));
                request
                    .extensions
                    .insert("install.locator".into(), json!(" 日本😀 "));
            }
            3 => {
                request.extensions.insert("install.route".into(), json!(1));
                request
                    .extensions
                    .insert("install.locator".into(), json!(null));
                response.bundle_id = None;
                response.bundle_version = None;
                response.signature_status = None;
                response.integrity_status = None;
            }
            4 => {
                response.installed_plugins[0].plugin_id = "unknown.fallback".into();
            }
            5 => {
                response.installed_plugins.clear();
            }
            6 => {
                response.resolved_runtime_artifacts[0].path_or_uri = "missing.wasm".into();
            }
            7 => {
                response.installed_plugins.clear();
                response.resolved_runtime_artifacts[0].path_or_uri = "missing.wasm".into();
            }
            8 => {
                request.bundle_ref = Some(root.join("missing.json").to_string_lossy().into_owned());
            }
            9 => {
                request.bundle_ref = None;
                response.resolved_artifacts.clear();
            }
            10 => {
                response.resolved_runtime_artifacts.clear();
            }
            11 => {
                response.resolved_runtime_artifacts[0].path_or_uri =
                    root.join("missing.wasm").to_string_lossy().into_owned();
            }
            _ => unreachable!(),
        }
        let result = build_plugin_install_cache_entries(&request, &response);
        if matches!(case, 6 | 7 | 8 | 9 | 11) {
            assert!(result.is_err(), "case {case}");
        } else {
            assert!(result.is_ok(), "case {case}: {result:?}");
        }
        match result {
            Ok(entries) => {
                if case == 0 {
                    assert_eq!(entries.len(), 2);
                    assert_eq!(entries[0].plugin_id, "plugin.two");
                    assert_eq!(entries[1].plugin_id, "plugin.one");
                    assert!(Path::new(
                        entries[0].runtime_artifacts[0]["path_or_uri"]
                            .as_str()
                            .expect("path")
                    )
                    .is_absolute());
                }
                if case == 1 {
                    assert_eq!(entries[0].install_route, "registry");
                    assert_eq!(entries[0].policy_stage, "prod");
                    assert_eq!(entries[0].policy_mode, "balanced");
                }
                println!(
                    "{}",
                    serde_json::to_string(&json!({"case":case,"entries":entries}))
                        .expect("entries JSON")
                );
            }
            Err(error) => println!(
                "{}",
                serde_json::to_string(&json!({"case":case,"error":error.to_string()}))
                    .expect("error JSON")
            ),
        }
    }
    println!("[CMR_PLUGIN_CACHE_END]");
}
