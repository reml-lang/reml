use ed25519_dalek::{Signer, SigningKey};
use reml_frontend::output::cli::{
    PLUGIN_INPUT_FLAG_RESERVED_CODE, PLUGIN_INPUT_MISSING_BUNDLE_CODE,
    PLUGIN_INPUT_UNKNOWN_OPTION_CODE, RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX,
};
use reml_runtime::runtime::plugin::{plugin_signature_payload_v1, PluginLoader};
use reml_runtime_core::config::plugin_registry::{RegistryMetadataProof, RegistryResolveDocument};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tempfile::tempdir;

fn run_frontend(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(args)
        .output()
        .expect("reml_frontend の起動に失敗しました")
}

fn run_frontend_in_dir(args: &[&str], cwd: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("reml_frontend の起動に失敗しました")
}

fn write_plugin_manifest_with_effects(dir: &Path, effects: &[&str]) {
    let plugin_dir = dir.join("plugin");
    fs::create_dir_all(&plugin_dir).expect("plugin dir");
    let effects_list = effects
        .iter()
        .map(|effect| format!("\"{effect}\""))
        .collect::<Vec<_>>()
        .join(", ");
    fs::write(
        plugin_dir.join("reml.toml"),
        format!(
            r#"
[project]
name = "plugin.demo"
version = "0.1.0"
kind = "plugin"

[run.target]
capabilities = [
  {{ id = "plugin.demo.audit", stage = "beta", declared_effects = [{effects_list}] }}
]
"#
        ),
    )
    .expect("manifest");
}

fn write_plugin_manifest(dir: &Path) {
    write_plugin_manifest_with_effects(dir, &["audit"]);
}

fn write_module(dir: &Path) {
    fs::write(dir.join("plugin").join("plugin.wasm"), b"wasm-demo").expect("module");
}

fn write_bundle(dir: &Path) -> PathBuf {
    let bundle_path = dir.join("bundle.json");
    fs::write(
        &bundle_path,
        r#"
{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    { "manifest_path": "plugin/reml.toml", "runtime_artifacts": [{"kind":"wasm","target":"native","path_or_uri":"plugin/plugin.wasm"}] }
  ]
}
"#,
    )
    .expect("bundle");
    bundle_path
}

fn write_signed_bundle(dir: &Path) -> PathBuf {
    let bundle_path = write_bundle(dir);
    let loader = PluginLoader::new();
    let bundle = loader
        .load_bundle_manifest(&bundle_path)
        .expect("unsigned bundle should be loadable");
    let bundle_hash = bundle
        .bundle_hash
        .expect("bundle hash should be computed for strict signature");
    fs::write(
        &bundle_path,
        format!(
            r#"
{{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {{ "manifest_path": "plugin/reml.toml", "runtime_artifacts": [{{"kind":"wasm","target":"native","path_or_uri":"plugin/plugin.wasm"}}] }}
  ],
  "signature": {{
    "algorithm": "digest-only-v1",
    "bundle_hash": "{bundle_hash}"
  }}
}}
"#
        ),
    )
    .expect("write signed bundle");
    bundle_path
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn write_ed25519_bundle_and_trust_store(dir: &Path) -> (PathBuf, PathBuf) {
    let bundle_path = write_bundle(dir);
    let unsigned = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .expect("unsigned bundle should be loadable");
    let bundle_hash = unsigned.bundle_hash.expect("canonical bundle hash");
    let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
    let signature = signing_key.sign(&plugin_signature_payload_v1(
        "bundle.demo",
        "0.1.0",
        &bundle_hash,
    ));
    fs::write(
        &bundle_path,
        serde_json::to_vec_pretty(&json!({
            "bundle_id": "bundle.demo",
            "bundle_version": "0.1.0",
            "plugins": [{
                "manifest_path": "plugin/reml.toml",
                "runtime_artifacts": [{"kind":"wasm","target":"native","path_or_uri":"plugin/plugin.wasm"}]
            }],
            "signature": {
                "version": "reml.plugin.signature/1",
                "algorithm": "ed25519",
                "key_id": "release-2026",
                "bundle_hash": bundle_hash,
                "signature": bytes_to_hex(&signature.to_bytes())
            }
        }))
        .expect("signed bundle json"),
    )
    .expect("write Ed25519 bundle");

    let trust_store_path = dir.join("plugin-trust-store.json");
    fs::write(
        &trust_store_path,
        serde_json::to_vec_pretty(&json!({
            "schema_version": "reml.plugin.trust-store/1",
            "keys": [{
                "key_id": "release-2026",
                "public_key": bytes_to_hex(signing_key.verifying_key().as_bytes()),
                "plugin_ids": ["plugin.demo"]
            }]
        }))
        .expect("trust store json"),
    )
    .expect("write trust store");
    (bundle_path, trust_store_path)
}

fn write_registry_fixture(dir: &Path, registry_ref: &str, bundle_path: &Path) -> PathBuf {
    let bundle = PluginLoader::new()
        .load_bundle_manifest(bundle_path)
        .expect("bundle should be loadable for registry fixture");
    let module_info = bundle
        .module_info_for("plugin.demo")
        .expect("plugin module info");
    let module_path = module_info.module_path.to_string_lossy().to_string();
    let module_hash = module_info.module_hash.clone();
    let fixture_path = dir.join("registry-fixture.json");
    let fixture = json!({
        "plugins": [{
            "ref": registry_ref,
            "bundle_path": bundle_path
                .strip_prefix(dir)
                .unwrap_or(bundle_path)
                .to_string_lossy(),
            "metadata": {
                "plugin": {
                    "plugin_id": "plugin.demo",
                    "plugin_version": "0.1.0",
                    "capabilities": ["plugin.demo.audit"],
                    "stage": "at_least:beta",
                    "signature": {"scheme": "ed25519", "value": "sig-metadata"},
                    "runtime_artifacts": [{
                        "kind": "wasm",
                        "target": "native",
                        "path_or_uri": module_path,
                        "digest": module_hash,
                        "signature": "sig-artifact",
                        "capability_profile": "safe",
                        "stage_requirement": {"Exact": "stable"}
                    }]
                }
            }
        }]
    });
    fs::write(
        &fixture_path,
        serde_json::to_string_pretty(&fixture).expect("fixture json"),
    )
    .expect("write registry fixture");
    fixture_path
}

#[derive(Clone)]
struct TestHttpResponse {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    etag: Option<&'static str>,
}

fn test_json_response(value: Value) -> TestHttpResponse {
    TestHttpResponse {
        status: 200,
        content_type: "application/json",
        body: serde_json::to_vec(&value).expect("json body"),
        etag: None,
    }
}

fn test_bytes_response(bytes: impl Into<Vec<u8>>) -> TestHttpResponse {
    TestHttpResponse {
        status: 200,
        content_type: "application/octet-stream",
        body: bytes.into(),
        etag: None,
    }
}

fn test_status_response(status: u16, body: &str) -> TestHttpResponse {
    TestHttpResponse {
        status,
        content_type: "text/plain",
        body: body.as_bytes().to_vec(),
        etag: None,
    }
}

fn spawn_test_http_server(routes: Vec<(&'static str, TestHttpResponse)>) -> String {
    spawn_recording_http_server(routes).0
}

fn spawn_recording_http_server(
    routes: Vec<(&'static str, TestHttpResponse)>,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("test http listener");
    let address = listener.local_addr().expect("listener address");
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    let mut routes = routes
        .into_iter()
        .map(|(path, response)| (path.to_string(), response))
        .collect::<Vec<_>>();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                break;
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = String::new();
            let mut reader = BufReader::new((&mut stream).take(8192));
            while let Ok(size) = reader.read_line(&mut request) {
                if size == 0 || request.ends_with("\r\n\r\n") {
                    break;
                }
            }
            recorded.lock().unwrap().push(request.clone());
            let target = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let route_index = routes.iter().position(|(path, _)| {
                if let Some(prefix) = path.strip_suffix('*') {
                    target.starts_with(prefix)
                } else {
                    target == path
                }
            });
            let response = route_index
                .map(|index| routes.remove(index).1)
                .unwrap_or_else(|| test_status_response(404, "not found"));
            let reason = match response.status {
                200 => "OK",
                304 => "Not Modified",
                404 => "Not Found",
                500 => "Internal Server Error",
                _ => "Status",
            };
            let etag = response
                .etag
                .map_or(String::new(), |etag| format!("ETag: {etag}\r\n"));
            let header = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{etag}Connection: close\r\n\r\n",
                response.status,
                reason,
                response.content_type,
                response.body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&response.body);
            if routes.is_empty() {
                break;
            }
        }
    });
    (format!("http://{address}"), requests)
}

fn write_project_manifest_with_registry(dir: &Path, upstream: &str, mirrors: &[String]) {
    let key = hex_bytes(SigningKey::from_bytes(&[31; 32]).verifying_key().as_bytes());
    let mirrors_toml = if mirrors.is_empty() {
        String::new()
    } else {
        format!(
            "mirrors = [{}]\n",
            mirrors
                .iter()
                .map(|mirror| format!("\"{mirror}\""))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    fs::write(
        dir.join("reml.toml"),
        format!(
            r#"
[project]
name = "app.remote-registry-test"
version = "0.1.0"
kind = "app"

[registry]
upstream = "{upstream}"
metadata_identity = "fixture-registry"
{mirrors_toml}
[registry.metadata_keys]
fixture = "{key}"
"#
        ),
    )
    .expect("project manifest");
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn signed_registry_document(
    registry_ref: &str,
    bundle_url: &str,
    metadata: Value,
    version: u64,
    expires_at_unix: u64,
) -> Value {
    let mut document = RegistryResolveDocument {
        plugin_ref: registry_ref.into(),
        bundle_url: bundle_url.into(),
        metadata,
        metadata_proof: None,
    };
    let mut proof = RegistryMetadataProof {
        schema: "reml.plugin-registry-metadata/1".into(),
        registry: "fixture-registry".into(),
        version,
        expires_at_unix,
        key_id: "fixture".into(),
        signature: String::new(),
    };
    let key = SigningKey::from_bytes(&[31; 32]);
    proof.signature = hex_bytes(
        &key.sign(&document.signature_payload(&proof).unwrap())
            .to_bytes(),
    );
    document.metadata_proof = Some(proof);
    serde_json::to_value(document).unwrap()
}

fn remote_registry_metadata(registry_ref: &str, bundle_path: &Path) -> Value {
    let bundle = PluginLoader::new()
        .load_bundle_manifest(bundle_path)
        .expect("bundle should be loadable for remote registry metadata");
    let module_info = bundle
        .module_info_for("plugin.demo")
        .expect("plugin module info");
    json!({
        "plugin": {
            "plugin_id": "plugin.demo",
            "plugin_version": "0.1.0",
            "registry_ref": registry_ref,
            "capabilities": ["plugin.demo.audit"],
            "stage": "at_least:beta",
            "signature": {"scheme": "ed25519", "value": "sig-metadata"},
            "runtime_artifacts": [{
                "kind": "wasm",
                "target": "native",
                "path_or_uri": "plugin/plugin.wasm",
                "digest": module_info.module_hash,
                "signature": "sig-artifact",
                "capability_profile": "safe",
                "stage_requirement": {"Exact": "stable"}
            }]
        }
    })
}

fn spawn_remote_registry_server(
    registry_ref: &str,
    bundle_body: Vec<u8>,
    manifest_body: Vec<u8>,
    module_body: Vec<u8>,
    metadata: Value,
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("test remote registry listener");
    let address = listener.local_addr().expect("listener address");
    let base_url = format!("http://{address}");
    let response = signed_registry_document(
        registry_ref,
        "/bundles/demo/bundle.json",
        metadata,
        1,
        4_102_444_800,
    );
    let mut routes = vec![
        (
            "/plugins/resolve?ref=*".to_string(),
            test_json_response(response),
        ),
        (
            "/bundles/demo/bundle.json".to_string(),
            test_bytes_response(bundle_body),
        ),
        (
            "/bundles/demo/plugin/reml.toml".to_string(),
            test_bytes_response(manifest_body),
        ),
        (
            "/bundles/demo/plugin/plugin.wasm".to_string(),
            test_bytes_response(module_body),
        ),
    ];
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                break;
            };
            let mut buffer = [0_u8; 4096];
            let Ok(size) = stream.read(&mut buffer) else {
                continue;
            };
            let request = String::from_utf8_lossy(&buffer[..size]);
            let target = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let route_index = routes.iter().position(|(path, _)| {
                if let Some(prefix) = path.strip_suffix('*') {
                    target.starts_with(prefix)
                } else {
                    target == path
                }
            });
            let response = route_index
                .map(|index| routes.remove(index).1)
                .unwrap_or_else(|| test_status_response(404, "not found"));
            let reason = match response.status {
                200 => "OK",
                404 => "Not Found",
                500 => "Internal Server Error",
                _ => "Status",
            };
            let header = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                response.status,
                reason,
                response.content_type,
                response.body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&response.body);
            if routes.is_empty() {
                break;
            }
        }
    });
    base_url
}

#[test]
fn plugin_verify_ed25519_with_local_trust_store_reports_verified_signature() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trust_store_path) = write_ed25519_bundle_and_trust_store(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();
    let trust_store = trust_store_path.to_string_lossy().to_string();

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            "--bundle",
            bundle.as_str(),
            "--trust-store",
            trust_store.as_str(),
            "--dev",
            "--policy",
            "strict",
            "--output",
            "json",
        ],
        dir.path(),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "Ed25519 verify は成功する想定 stdout={stdout} stderr={stderr}"
    );
    let parsed: Value = serde_json::from_str(&stdout).expect("json output");
    assert_eq!(
        parsed.get("signature_result").and_then(Value::as_str),
        Some("pass")
    );
    assert_eq!(
        parsed.get("signature_status").and_then(Value::as_str),
        Some("signature_verified")
    );
    assert!(
        parsed
            .get("audit_events")
            .and_then(Value::as_array)
            .is_some_and(|events| events
                .iter()
                .any(|event| event == "plugin.verify_signature")),
        "署名検証監査イベントが必要です: {stdout}"
    );
}

#[test]
fn plugin_verify_reports_only_the_legacy_flag_as_reserved() {
    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        "tests/fixtures/does-not-exist.bundle.json",
        "--dev",
        "--offline",
        "--legacy-module-path",
    ]);

    assert!(
        !output.status.success(),
        "bundle が存在しないため verify は失敗する想定"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(PLUGIN_INPUT_FLAG_RESERVED_CODE),
        "予約フラグ通知コードが出力されていません: {stderr}"
    );
    assert!(
        !stderr.contains("--dev は予約フラグ"),
        "--dev は bundle route 許可に使われるため予約警告を出さない想定です: {stderr}"
    );
    assert!(
        !stderr.contains("--offline は予約フラグ"),
        "--offline は有効なため予約警告を出さない想定です: {stderr}"
    );
    assert!(
        stderr.contains("--legacy-module-path"),
        "--legacy-module-path の通知が見つかりません: {stderr}"
    );
}

#[test]
fn plugin_verify_rejects_unknown_flag() {
    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        "tests/fixtures/does-not-exist.bundle.json",
        "--unknown-flag",
    ]);

    assert!(!output.status.success(), "未知フラグは必ず拒否されるべき");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("未知のオプション"),
        "未知フラグ拒否メッセージが見つかりません: {stderr}"
    );
    assert!(
        stderr.contains(PLUGIN_INPUT_UNKNOWN_OPTION_CODE),
        "入力系コードが付与されていません: {stderr}"
    );
    assert!(
        !stderr.contains(RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX),
        "入力系エラーに runtime 系コードが混在しています: {stderr}"
    );
}

#[test]
fn plugin_add_guides_user_to_reml_add() {
    let output = run_frontend(&["plugin", "add", "reml:pkg/demo.plugin@1.2.3"]);
    assert!(
        !output.status.success(),
        "plugin add は未サポートとして失敗するべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("reml add"),
        "reml add への誘導が必要です: {stderr}"
    );
}

#[test]
fn plugin_install_bare_package_ref_guides_user_to_reml_add() {
    let output = run_frontend(&["plugin", "install", "demo.plugin"]);
    assert!(
        !output.status.success(),
        "bare package ref は plugin install で受理されるべきではない"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("reml add demo.plugin"),
        "依存追加導線を明示する必要があります: {stderr}"
    );
    assert!(
        stderr.contains("plugin install"),
        "plugin install 側の責務も明示する必要があります: {stderr}"
    );
}

#[test]
fn plugin_verify_rejects_missing_bundle_with_input_code() {
    let output = run_frontend(&["plugin", "verify", "--policy", "strict"]);
    assert!(
        !output.status.success(),
        "--bundle / registry 参照の省略は入力系で拒否されるべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(PLUGIN_INPUT_MISSING_BUNDLE_CODE),
        "bundle 必須不足コードが見つかりません: {stderr}"
    );
    assert!(
        !stderr.contains(RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX),
        "入力系エラーに runtime 系コードが混在しています: {stderr}"
    );
}

#[test]
fn plugin_verify_accepts_registry_reference_input() {
    let output = run_frontend(&["plugin", "verify", "reml:pkg/demo.plugin@1.2.3"]);
    assert!(
        !output.status.success(),
        "remote registry 設定なしの registry 参照は fail closed する想定"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("[registry].upstream"),
        "remote registry 設定不足を明示する必要があります: {stderr}"
    );
    assert!(
        !stderr.contains(PLUGIN_INPUT_MISSING_BUNDLE_CODE),
        "registry 参照受理時に missing bundle コードを出してはいけません: {stderr}"
    );
}

#[test]
fn plugin_install_accepts_registry_reference_input() {
    let output = run_frontend(&["plugin", "install", "reml:pkg/demo.plugin@1.2.3"]);
    assert!(
        !output.status.success(),
        "remote registry 設定なしの registry 参照は fail closed する想定"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("[registry].upstream"),
        "remote registry 設定不足を明示する必要があります: {stderr}"
    );
    assert!(
        !stderr.contains(PLUGIN_INPUT_MISSING_BUNDLE_CODE),
        "registry 参照受理時に missing bundle コードを出してはいけません: {stderr}"
    );
}

#[test]
fn plugin_verify_rejects_bundle_and_registry_input_combination() {
    let output = run_frontend(&[
        "plugin",
        "verify",
        "reml:pkg/demo.plugin@1.2.3",
        "--bundle",
        "tests/fixtures/does-not-exist.bundle.json",
    ]);
    assert!(
        !output.status.success(),
        "bundle と registry の同時指定は拒否されるべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("排他的"),
        "排他違反メッセージが必要です: {stderr}"
    );
    assert!(
        stderr.contains(PLUGIN_INPUT_UNKNOWN_OPTION_CODE),
        "入力系コードが必要です: {stderr}"
    );
    assert!(
        !stderr.contains(RUNTIME_PLUGIN_DIAGNOSTIC_PREFIX),
        "入力系エラーに runtime 系コードが混在しています: {stderr}"
    );
}

#[test]
fn plugin_verify_registry_fixture_succeeds_and_reports_registry_source() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let fixture_path = write_registry_fixture(dir.path(), registry_ref, &bundle_path);
    let fixture = fixture_path.to_string_lossy().to_string();

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            registry_ref,
            "--registry-fixture",
            fixture.as_str(),
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
            "--output",
            "json",
        ],
        dir.path(),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "registry fixture verify は成功する想定 stdout={stdout} stderr={stderr}"
    );
    let parsed: Value = serde_json::from_str(&stdout).expect("json output");
    assert_eq!(
        parsed.get("source").and_then(Value::as_str),
        Some("registry"),
        "registry fixture 導線では source=registry が必要です: {stdout}"
    );
    assert!(
        !dir.path().join(".reml/plugins/installed.json").exists(),
        "verify は install cache を書いてはいけません"
    );
}

#[test]
fn plugin_install_registry_fixture_writes_cache_with_registry_route() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let fixture_path = write_registry_fixture(dir.path(), registry_ref, &bundle_path);
    let fixture = fixture_path.to_string_lossy().to_string();

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "install",
            registry_ref,
            "--registry-fixture",
            fixture.as_str(),
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
            "--output",
            "json",
        ],
        dir.path(),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "registry fixture install は成功する想定 stdout={stdout} stderr={stderr}"
    );
    let cache_path = dir.path().join(".reml/plugins/installed.json");
    assert!(
        cache_path.is_file(),
        "install は cache を書く必要があります"
    );
    let cache: Value = serde_json::from_str(
        fs::read_to_string(&cache_path)
            .expect("cache readable")
            .as_str(),
    )
    .expect("cache json");
    let first = cache
        .get("plugins")
        .and_then(Value::as_array)
        .and_then(|plugins| plugins.first())
        .expect("cache plugin entry");
    assert_eq!(
        first.get("install_route").and_then(Value::as_str),
        Some("registry")
    );
    assert_eq!(
        first.get("locator").and_then(Value::as_str),
        Some(registry_ref)
    );
}

#[test]
fn plugin_dry_run_registry_fixture_does_not_write_cache() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let fixture_path = write_registry_fixture(dir.path(), registry_ref, &bundle_path);
    let fixture = fixture_path.to_string_lossy().to_string();

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "dry-run",
            registry_ref,
            "--registry-fixture",
            fixture.as_str(),
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    assert!(
        output.status.success(),
        "registry fixture dry-run は成功する想定"
    );
    assert!(
        !dir.path().join(".reml/plugins/installed.json").exists(),
        "dry-run は install cache を書いてはいけません"
    );
}

#[test]
fn plugin_verify_remote_registry_uses_manifest_upstream_and_reports_registry_source() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let metadata = remote_registry_metadata(registry_ref, &bundle_path);
    let server = spawn_remote_registry_server(
        registry_ref,
        fs::read(&bundle_path).expect("bundle body"),
        fs::read(dir.path().join("plugin/reml.toml")).expect("manifest body"),
        fs::read(dir.path().join("plugin/plugin.wasm")).expect("module body"),
        metadata,
    );
    write_project_manifest_with_registry(dir.path(), &server, &[]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            registry_ref,
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
            "--output",
            "json",
        ],
        dir.path(),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "remote registry verify は成功する想定 stdout={stdout} stderr={stderr}"
    );
    let parsed: Value = serde_json::from_str(&stdout).expect("json output");
    assert_eq!(
        parsed.get("source").and_then(Value::as_str),
        Some("registry")
    );
    assert!(
        dir.path().join(".reml/plugins/remote").is_dir(),
        "remote bundle は project-local cache に materialize される必要があります"
    );
    assert!(
        !dir.path().join(".reml/plugins/installed.json").exists(),
        "verify は install cache を書いてはいけません"
    );
}

#[test]
fn plugin_install_remote_registry_writes_cache_with_registry_route() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let metadata = remote_registry_metadata(registry_ref, &bundle_path);
    let server = spawn_remote_registry_server(
        registry_ref,
        fs::read(&bundle_path).expect("bundle body"),
        fs::read(dir.path().join("plugin/reml.toml")).expect("manifest body"),
        fs::read(dir.path().join("plugin/plugin.wasm")).expect("module body"),
        metadata,
    );
    write_project_manifest_with_registry(dir.path(), &server, &[]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "install",
            registry_ref,
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "remote registry install は成功する想定 stdout={stdout} stderr={stderr}"
    );
    let cache_path = dir.path().join(".reml/plugins/installed.json");
    assert!(
        cache_path.is_file(),
        "install は cache を書く必要があります"
    );
    let cache: Value = serde_json::from_str(
        fs::read_to_string(cache_path)
            .expect("cache readable")
            .as_str(),
    )
    .expect("cache json");
    let first = cache
        .get("plugins")
        .and_then(Value::as_array)
        .and_then(|plugins| plugins.first())
        .expect("cache plugin entry");
    assert_eq!(
        first.get("install_route").and_then(Value::as_str),
        Some("registry")
    );
    assert_eq!(
        first.get("locator").and_then(Value::as_str),
        Some(registry_ref)
    );
}

#[test]
fn plugin_offline_registry_reuses_reference_and_requires_current_evidence() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write_plugin_manifest(root);
    write_module(root);
    let (bundle, trust) = write_ed25519_bundle_and_trust_store(root);
    let reference = "reml:pkg/demo.plugin@0.1.0";
    let upstream = spawn_remote_registry_server(
        reference,
        fs::read(&bundle).unwrap(),
        fs::read(root.join("plugin/reml.toml")).unwrap(),
        fs::read(root.join("plugin/plugin.wasm")).unwrap(),
        remote_registry_metadata(reference, &bundle),
    );
    write_project_manifest_with_registry(root, &upstream, &[]);
    let run = |action: &str, extra: &[&str], trust_store: &Path| {
        let mut args = vec![
            "plugin",
            action,
            reference,
            "--trust-store",
            trust_store.to_str().unwrap(),
            "--stage",
            "prod",
            "--json",
        ];
        args.extend_from_slice(extra);
        run_frontend_in_dir(&args, root)
    };
    let install_cache = root.join(".reml/plugins/installed.json");
    let cold = run("verify", &["--offline"], &trust);
    assert!(!cold.status.success());
    assert!(String::from_utf8_lossy(&cold.stderr).contains("runtime.plugin.offline_metadata"));
    let online = run("install", &[], &trust);
    assert!(online.status.success(), "{online:?}");
    let online: Value = serde_json::from_slice(&online.stdout).unwrap();
    let installed = fs::read(&install_cache).unwrap();

    // サーバーは一度ずつしか応答しない。ここからは保存済みのデータで照合する。
    let offline = run("verify", &["--offline"], &trust);
    assert!(offline.status.success(), "{offline:?}");
    let offline: Value = serde_json::from_slice(&offline.stdout).unwrap();
    assert_eq!(offline["source"], online["source"]);
    assert_eq!(
        offline["resolved_runtime_artifacts"],
        online["resolved_runtime_artifacts"]
    );
    assert_eq!(offline["signature_status"], online["signature_status"]);
    assert_eq!(offline["extensions"]["acquisition"], "registry_cache");
    assert_eq!(offline["extensions"]["activated"], false);
    assert_eq!(fs::read(&install_cache).unwrap(), installed);

    let cache = fs::read_dir(root.join(".reml/plugins/remote"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("snapshots")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    for (path, diagnostic) in [
        ("registry-response.json", "offline_metadata"),
        (
            "registry-plugin-metadata.normalized.json",
            "offline_metadata",
        ),
        ("plugin/plugin.wasm", "offline_artifact"),
    ] {
        let path = cache.join(path);
        let bytes = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let denied = run("install", &["--offline"], &trust);
        assert!(!denied.status.success());
        let stderr = String::from_utf8_lossy(&denied.stderr);
        assert!(
            stderr.contains(diagnostic) && stderr.contains("reml plugin verify"),
            "{stderr}"
        );
        assert_eq!(fs::read(&install_cache).unwrap(), installed);
        fs::write(&path, bytes).unwrap();
    }
    let bundle_path = cache.join("bundle.json");
    let signed = fs::read(&bundle_path).unwrap();
    let mut unsigned: Value = serde_json::from_slice(&signed).unwrap();
    unsigned["signature"]
        .as_object_mut()
        .unwrap()
        .remove("signature");
    fs::write(&bundle_path, serde_json::to_vec(&unsigned).unwrap()).unwrap();
    let denied = run("install", &["--offline"], &trust);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("runtime.plugin.offline_signature"));
    fs::write(&bundle_path, signed).unwrap();
    let empty_trust = root.join("empty-trust.json");
    let mut empty: Value = serde_json::from_slice(&fs::read(&trust).unwrap()).unwrap();
    empty["keys"] = json!([]);
    fs::write(&empty_trust, serde_json::to_vec(&empty).unwrap()).unwrap();
    let denied = run("dry-run", &["--offline"], &empty_trust);
    assert!(!denied.status.success());
    let decision: Value = serde_json::from_slice(&denied.stdout).unwrap();
    assert_eq!(decision["decision"], "deny");
    assert_eq!(decision["would_install"], false);
    assert!(decision["blocking_reasons"][0]
        .as_str()
        .unwrap()
        .contains("plugin.signature.key_unknown"));
    assert_eq!(fs::read(&install_cache).unwrap(), installed);

    let reinstall = run("install", &["--offline"], &trust);
    assert!(reinstall.status.success(), "{reinstall:?}");
    let reinstall: Value = serde_json::from_slice(&reinstall.stdout).unwrap();
    assert_eq!(reinstall["source"], "registry");
    assert_eq!(reinstall["extensions"]["registered"], true);
    let before: Value = serde_json::from_slice(&installed).unwrap();
    let after: Value = serde_json::from_slice(&fs::read(install_cache).unwrap()).unwrap();
    assert_eq!(before["plugins"], after["plugins"]);
}

#[test]
fn plugin_artifact_selection_reports_distribution_and_compatibility_per_artifact() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write_plugin_manifest(root);
    let manifest = root.join("plugin/reml.toml");
    let content = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        format!("{content}\n[plugin]\nentrypoints = [\"plugin.echo\"]\nabi_version = \"reml.bytes.v1\"\n"),
    ).unwrap();
    fs::write(
        root.join("plugin/plugin.wasm"),
        include_bytes!(
            "../../../tests/examples/spec-gap-closure/plugin/extension-runtime-smoke/plugin/plugin.wasm"
        ),
    )
    .unwrap();
    let native = root.join("plugin/candidate.native");
    fs::write(&native, b"fixture native candidate").unwrap();
    let (bundle_path, trust) = write_ed25519_bundle_and_trust_store(root);
    let mut bundle: Value = serde_json::from_slice(&fs::read(&bundle_path).unwrap()).unwrap();
    let mut wasm = bundle["plugins"][0]["runtime_artifacts"][0].clone();
    wasm["capability_profile"] = json!("safe");
    wasm["stage_requirement"] = json!("exact:stable");
    let mut other = wasm.clone();
    other["target"] = json!("aarch64-unknown-linux-gnu");
    other["path_or_uri"] = json!("plugin/other.wasm");
    fs::copy(
        root.join("plugin/plugin.wasm"),
        root.join("plugin/other.wasm"),
    )
    .unwrap();
    bundle["plugins"][0]["runtime_artifacts"] = json!([
        {
            "kind": "native",
            "target": "incompatible-unknown-other",
            "path_or_uri": "plugin/candidate.native",
            "abi_version": "wrong",
            "capability_profile": "safe",
            "stage_requirement": "exact:stable"
        },
        other, wasm
    ]);
    fs::write(&bundle_path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    let loader = PluginLoader::new();
    let loaded = loader.load_bundle_manifest(&bundle_path).unwrap();
    let hash = loaded.bundle_hash.as_deref().unwrap();
    let key = SigningKey::from_bytes(&[7_u8; 32]);
    let signed = key.sign(&plugin_signature_payload_v1(
        &loaded.bundle_id,
        &loaded.bundle_version,
        hash,
    ));
    bundle["signature"]["bundle_hash"] = json!(hash);
    bundle["signature"]["signature"] = json!(bytes_to_hex(&signed.to_bytes()));
    fs::write(&bundle_path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    assert!(loaded
        .module_info_for("plugin.demo")
        .unwrap()
        .module_path
        .ends_with("plugin.wasm"));

    let reference = "reml:pkg/demo.plugin@0.1.0";
    let registry = write_registry_fixture(root, reference, &bundle_path);
    let mut fixture: Value = serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap();
    let artifacts = bundle["plugins"][0]["runtime_artifacts"]
        .as_array()
        .unwrap();
    let metadata = artifacts
        .iter()
        .map(|artifact| {
            use sha2::{Digest, Sha256};
            let mut artifact = artifact.clone();
            let file = root.join(artifact["path_or_uri"].as_str().unwrap());
            artifact["digest"] = json!(format!(
                "sha256:{:x}",
                Sha256::digest(fs::read(file).unwrap())
            ));
            artifact["signature"] = json!("fixture metadata");
            artifact["stage_requirement"] = json!({"Exact":"stable"});
            artifact
        })
        .collect::<Vec<_>>();
    fixture["plugins"][0]["metadata"]["plugin"]["runtime_artifacts"] = json!(metadata);
    fs::write(&registry, serde_json::to_vec(&fixture).unwrap()).unwrap();
    let run = |action, extra: &[&str]| {
        let mut args = vec![
            "plugin",
            action,
            reference,
            "--registry-fixture",
            registry.to_str().unwrap(),
            "--stage",
            "prod",
            "--trust-store",
            trust.to_str().unwrap(),
            "--json",
        ];
        args.extend_from_slice(extra);
        run_frontend_in_dir(&args, root)
    };
    let default = run("verify", &[]);
    assert!(default.status.success(), "{default:?}");
    let report: Value = serde_json::from_slice(&default.stdout).unwrap();
    assert_eq!(
        report["resolved_runtime_artifacts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        report["resolved_runtime_artifacts"][0]["path_or_uri"],
        "plugin/plugin.wasm"
    );
    assert_eq!(report["extensions"]["deployment_stage"], "prod");
    let artifacts = report["extensions"]["artifact_assessments"]
        .as_array()
        .unwrap();
    assert_eq!(artifacts[0]["publisher_signature"], "signature_verified");
    assert_eq!(artifacts[0]["executable"], false);
    assert_eq!(artifacts[0]["distribution_eligible"], false);
    assert_eq!(artifacts[1]["executable"], false);
    assert_eq!(artifacts[2]["executable"], true);
    assert_eq!(artifacts[2]["distribution_eligible"], true);
    assert_eq!(
        artifacts[2]["artifact"]["stage_requirement"],
        json!({"Exact":"stable"})
    );
    for action in ["install", "verify", "dry-run"] {
        let denied = run(action, &["--artifact", "native"]);
        assert!(!denied.status.success(), "{denied:?}");
        let report: Value = serde_json::from_slice(&denied.stdout).unwrap();
        assert_eq!(report["decision"], "deny");
        assert_eq!(report["failure_class"], "compatibility_failure");
        assert_eq!(report["extensions"]["activated"], false);
        let reasons = report["extensions"]["artifact_assessments"][0]["blocking_reasons"]
            .as_array()
            .unwrap();
        for reason in [
            "native_arch_mismatch",
            "native_os_mismatch",
            "native_abi_mismatch",
            "native_approval_required",
            "native_profile_required",
        ] {
            assert!(reasons.contains(&json!(format!("plugin.artifact.{reason}"))));
        }
    }
    assert!(!root.join(".reml/plugins/installed.json").exists());
    fs::write(native, b"changed unselected artifact").unwrap();
    let changed = run("verify", &[]);
    assert!(!changed.status.success());
    assert!(String::from_utf8_lossy(&changed.stderr).contains("digest mismatch"));
}

#[test]
fn plugin_development_activation_preserves_normal_install_and_stays_in_project() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    write_plugin_manifest(root);
    write_module(root);
    let (bundle, trust) = write_ed25519_bundle_and_trust_store(root);
    let reference = "reml:pkg/demo.plugin@0.1.0";
    let registry = spawn_remote_registry_server(
        reference,
        fs::read(&bundle).unwrap(),
        fs::read(root.join("plugin/reml.toml")).unwrap(),
        fs::read(root.join("plugin/plugin.wasm")).unwrap(),
        remote_registry_metadata(reference, &bundle),
    );
    write_project_manifest_with_registry(root, &registry, &[]);
    let normal = run_frontend_in_dir(
        &[
            "plugin",
            "install",
            reference,
            "--stage",
            "prod",
            "--trust-store",
            trust.to_str().unwrap(),
        ],
        root,
    );
    assert!(normal.status.success(), "{normal:?}");
    let installed = root.join(".reml/plugins/installed.json");
    let normal_state = fs::read(&installed).unwrap();
    let local = root.join("local");
    write_plugin_manifest(&local);
    write_module(&local);
    write_signed_bundle(&local);
    let bundle = "local/bundle.json";
    let run = |action, format| {
        run_frontend_in_dir(
            &["plugin", action, "--dev", "--bundle", bundle, format],
            root,
        )
    };
    let verify = run("verify", "--human");
    assert!(verify.status.success(), "{verify:?}");
    assert!(String::from_utf8_lossy(&verify.stdout)
        .contains("ローカル開発用・ハッシュ一致・署名なし・未有効化"));
    let verify = run("verify", "--json");
    let verify: Value = serde_json::from_slice(&verify.stdout).unwrap();
    assert_eq!(verify["extensions"]["acquisition"], "local_development");
    assert_eq!(verify["extensions"]["activated"], false);
    let dry = run("dry-run", "--json");
    assert!(dry.status.success(), "{dry:?}");
    let dry: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(dry["would_install"], true);
    assert_eq!(
        dry["extensions"]["planned_capabilities"]["plugin.demo"],
        json!(["plugin.demo.audit"])
    );
    assert_eq!(dry["extensions"]["registered"], false);
    let dry = run("dry-run", "--human");
    assert!(String::from_utf8_lossy(&dry.stdout)
        .contains("適用予定の権限 (plugin.demo): plugin.demo.audit"));
    let development = root.join(".reml/plugins/development.json");
    assert!(!development.exists());
    assert_eq!(fs::read(&installed).unwrap(), normal_state);
    let offline_only = run_frontend_in_dir(
        &["plugin", "install", "--offline", "--bundle", bundle],
        root,
    );
    assert!(!offline_only.status.success(), "{offline_only:?}");
    let install = run("install", "--json");
    assert!(install.status.success(), "{install:?}");
    let install: Value = serde_json::from_slice(&install.stdout).unwrap();
    assert_eq!(install["extensions"]["acquisition"], "local_development");
    assert_eq!(install["extensions"]["activated"], true);
    assert_eq!(fs::read(&installed).unwrap(), normal_state);
    let dev_state = fs::read(&development).unwrap();
    for action in ["verify", "dry-run"] {
        let response = run(action, "--json");
        assert!(response.status.success(), "{response:?}");
    }
    assert_eq!(fs::read(&development).unwrap(), dev_state);
    assert_eq!(fs::read(&installed).unwrap(), normal_state);

    let source = root.join("main.reml");
    fs::write(&source, "fn main() -> i64 { 42 }").unwrap();
    let mir = root.join("main.mir.json");
    for (stage, expected) in [("dev", "local/plugin/reml.toml"), ("prod", "remote")] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
            .current_dir(root.parent().unwrap())
            .env("REML_PLUGIN_STAGE", stage)
            .args(["--no-runtime-phase", "--emit-mir"])
            .arg(&mir)
            .arg(&source)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let mir: Value = serde_json::from_slice(&fs::read(&mir).unwrap()).unwrap();
        let bootstrap = mir["plugin_bootstrap"].as_array().unwrap();
        assert_eq!(bootstrap.len(), 1);
        assert!(bootstrap[0]["manifest_path"]
            .as_str()
            .unwrap()
            .contains(expected));
    }
}

#[test]
fn plugin_dry_run_remote_registry_does_not_write_install_cache() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let metadata = remote_registry_metadata(registry_ref, &bundle_path);
    let server = spawn_remote_registry_server(
        registry_ref,
        fs::read(&bundle_path).expect("bundle body"),
        fs::read(dir.path().join("plugin/reml.toml")).expect("manifest body"),
        fs::read(dir.path().join("plugin/plugin.wasm")).expect("module body"),
        metadata,
    );
    write_project_manifest_with_registry(dir.path(), &server, &[]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "dry-run",
            registry_ref,
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "remote registry dry-run は成功する想定 stdout={stdout} stderr={stderr}"
    );
    assert!(
        !dir.path().join(".reml/plugins/installed.json").exists(),
        "dry-run は install cache を書いてはいけません"
    );
}

#[test]
fn plugin_remote_registry_uses_mirror_on_5xx() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let (bundle_path, trusted_key) = write_ed25519_bundle_and_trust_store(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let upstream = spawn_test_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_status_response(500, "temporary failure"),
    )]);
    let mirror = spawn_remote_registry_server(
        registry_ref,
        fs::read(&bundle_path).expect("bundle body"),
        fs::read(dir.path().join("plugin/reml.toml")).expect("manifest body"),
        fs::read(dir.path().join("plugin/plugin.wasm")).expect("module body"),
        remote_registry_metadata(registry_ref, &bundle_path),
    );
    write_project_manifest_with_registry(dir.path(), &upstream, &[mirror]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            registry_ref,
            "--dev",
            "--trust-store",
            trusted_key.to_str().unwrap(),
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "upstream 5xx では mirror fallback により成功する想定 stderr={stderr}"
    );
}

fn plugin_fixture_responses(dir: &Path, bundle: &Path) -> Vec<(&'static str, TestHttpResponse)> {
    vec![
        (
            "/bundles/demo/bundle.json",
            test_bytes_response(fs::read(bundle).unwrap()),
        ),
        (
            "/bundles/demo/plugin/reml.toml",
            test_bytes_response(fs::read(dir.join("plugin/reml.toml")).unwrap()),
        ),
        (
            "/bundles/demo/plugin/plugin.wasm",
            test_bytes_response(fs::read(dir.join("plugin/plugin.wasm")).unwrap()),
        ),
    ]
}

#[test]
fn plugin_registry_rejects_an_older_mirror_and_scopes_tokens_to_each_destination() {
    let fixture = tempdir().unwrap();
    let root = fixture.path();
    write_plugin_manifest(root);
    write_module(root);
    let (bundle, trust) = write_ed25519_bundle_and_trust_store(root);
    let reference = "reml:pkg/demo.plugin@0.1.0";
    let metadata = remote_registry_metadata(reference, &bundle);
    let document = |version| {
        signed_registry_document(
            reference,
            "/bundles/demo/bundle.json",
            metadata.clone(),
            version,
            4_102_444_800,
        )
    };
    let mut first = test_json_response(document(12));
    first.etag = Some("\"v12\"");
    let mut primary_routes = vec![("/plugins/resolve?ref=*", first)];
    primary_routes.extend(plugin_fixture_responses(root, &bundle));
    primary_routes.push(("/plugins/resolve?ref=*", test_status_response(304, "")));
    primary_routes.extend((0..3).map(|_| {
        (
            "/plugins/resolve?ref=*",
            test_status_response(503, "fixture unavailable"),
        )
    }));
    primary_routes.push((
        "/plugins/resolve?ref=*",
        test_status_response(401, "fixture denied"),
    ));
    let (upstream, primary_requests) = spawn_recording_http_server(primary_routes);
    let (older, old_requests) = spawn_recording_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_json_response(document(11)),
    )]);
    let mut mirror_routes = vec![("/plugins/resolve?ref=*", test_json_response(document(13)))];
    mirror_routes.extend(plugin_fixture_responses(root, &bundle));
    let (mirror, mirror_requests) = spawn_recording_http_server(mirror_routes);
    write_project_manifest_with_registry(root, &upstream, &[older.clone(), mirror.clone()]);
    let mut manifest = fs::OpenOptions::new()
        .append(true)
        .open(root.join("reml.toml"))
        .unwrap();
    writeln!(manifest, "[registry.auth]\ntoken = 'primary-secret'\n[registry.auth.tokens_by_url]\n'{mirror}' = 'mirror-secret'").unwrap();
    let install = |extra: &[&str]| {
        let mut args = vec![
            "plugin",
            "verify",
            reference,
            "--trust-store",
            trust.to_str().unwrap(),
            "--stage",
            "prod",
            "--json",
        ];
        args.extend_from_slice(extra);
        run_frontend_in_dir(&args, root)
    };
    let accept = |output: std::process::Output| -> Value {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for secret in ["primary-secret", "mirror-secret"] {
            assert!(!String::from_utf8_lossy(&output.stderr).contains(secret));
            assert!(!String::from_utf8_lossy(&output.stdout).contains(secret));
        }
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let first = accept(install(&[]));
    assert_eq!(first["extensions"]["registry.fetch"]["version"], 12);
    let cached = accept(install(&[]));
    assert_eq!(cached["extensions"]["registry.fetch"]["version"], 12);
    assert_eq!(
        cached["extensions"]["registry.fetch"]["latest_checked"],
        true
    );
    assert_eq!(cached["extensions"]["registry.fetch"]["cached"], true);
    assert!(primary_requests
        .lock()
        .unwrap()
        .iter()
        .any(|request| request
            .to_ascii_lowercase()
            .contains("if-none-match: \"v12\"")));

    let selected = install(&[]);
    let audit = String::from_utf8_lossy(&selected.stderr).into_owned();
    let selected = accept(selected);
    let evidence = &selected["extensions"]["registry.fetch"];
    assert_eq!(evidence["source_url"], mirror);
    assert_eq!(evidence["version"], 13);
    assert_eq!(evidence["latest_checked"], false);
    assert_eq!(evidence["signature_verified"], true);
    assert_eq!(evidence["artifact_hash_verified"], true);
    assert_eq!(evidence["switches"][1]["version"], 11);
    assert!(evidence["switches"][1]["reason"]
        .as_str()
        .unwrap()
        .contains("registry.metadata.rollback"));
    assert!(
        audit.contains("plugin.registry.fetch") && audit.contains("registry.metadata.rollback")
    );
    let old_requests = old_requests.lock().unwrap();
    assert_eq!(old_requests.len(), 1);
    assert!(!old_requests[0]
        .to_ascii_lowercase()
        .contains("authorization:"));
    let mirror_requests = mirror_requests.lock().unwrap();
    assert_eq!(mirror_requests.len(), 4);
    assert!(mirror_requests
        .iter()
        .all(|request| request.contains("Bearer mirror-secret")
            && !request.contains("primary-secret")));
    let denied = install(&[]);
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("status=401"));
    let offline = accept(install(&["--offline"]));
    assert_eq!(
        offline["extensions"]["registry.fetch"]["latest_checked"],
        false
    );
    assert_eq!(offline["extensions"]["registry.fetch"]["version"], 13);
}

#[test]
fn plugin_registry_not_modified_cannot_extend_expiry_and_a_locked_hash_can_use_the_saved_bundle() {
    let fixture = tempdir().unwrap();
    let root = fixture.path();
    write_plugin_manifest(root);
    write_module(root);
    let (bundle, trust) = write_ed25519_bundle_and_trust_store(root);
    let reference = "reml:pkg/demo.plugin@0.1.0";
    let metadata = remote_registry_metadata(reference, &bundle);
    let expected = metadata["plugin"]["runtime_artifacts"][0]["digest"]
        .as_str()
        .unwrap();
    let expected = expected
        .strip_prefix("sha256:")
        .unwrap_or(expected)
        .to_owned();
    let expiry = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 6;
    let mut first = test_json_response(signed_registry_document(
        reference,
        "/bundles/demo/bundle.json",
        metadata,
        12,
        expiry,
    ));
    first.etag = Some("\"expiring\"");
    let mut routes = vec![("/plugins/resolve?ref=*", first)];
    routes.extend(plugin_fixture_responses(root, &bundle));
    routes.push(("/plugins/resolve?ref=*", test_status_response(304, "")));
    let (server, requests) = spawn_recording_http_server(routes);
    write_project_manifest_with_registry(root, &server, &[]);
    let verify = |extra: &[&str]| {
        let mut args = vec![
            "plugin",
            "verify",
            reference,
            "--trust-store",
            trust.to_str().unwrap(),
            "--stage",
            "prod",
            "--json",
        ];
        args.extend_from_slice(extra);
        run_frontend_in_dir(&args, root)
    };
    let first = verify(&[]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    thread::sleep(Duration::from_secs(expiry).saturating_sub(now) + Duration::from_millis(50));
    let stale = verify(&[]);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("registry.metadata.expired"));
    assert!(requests.lock().unwrap().iter().any(|request| request
        .to_ascii_lowercase()
        .contains("if-none-match: \"expiring\"")));
    let locked = verify(&["--offline", "--locked-sha256", &expected]);
    assert!(
        locked.status.success(),
        "{}",
        String::from_utf8_lossy(&locked.stderr)
    );
    let result: Value = serde_json::from_slice(&locked.stdout).unwrap();
    assert_eq!(
        result["extensions"]["registry.fetch"]["latest_checked"],
        false
    );
    assert_eq!(
        result["extensions"]["registry.fetch"]["expires_at_unix"],
        expiry
    );
    let wrong = "0".repeat(64);
    let wrong = verify(&["--offline", "--locked-sha256", &wrong]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("registry.artifact.lock_mismatch"));

    // 署名付き配布情報を導入する前のディレクトリ構成を再現する。
    let plugins = root.join(".reml/plugins");
    let cache = fs::read_dir(plugins.join("remote"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let watermark = plugins
        .join("registry-watermarks")
        .join(cache.file_name().unwrap())
        .with_extension("json");
    let record: Value = serde_json::from_slice(&fs::read(&watermark).unwrap()).unwrap();
    let snapshot = cache
        .join("snapshots")
        .join(record["directory"].as_str().unwrap());
    let legacy = root.join("legacy");
    fs::rename(snapshot, &legacy).unwrap();
    fs::rename(&cache, root.join("old-cache")).unwrap();
    fs::rename(&legacy, &cache).unwrap();
    fs::remove_file(watermark).unwrap();
    let response = cache.join("registry-response.json");
    let mut document: Value = serde_json::from_slice(&fs::read(&response).unwrap()).unwrap();
    document.as_object_mut().unwrap().remove("metadata_proof");
    fs::write(response, serde_json::to_vec(&document).unwrap()).unwrap();

    assert!(!verify(&["--offline"]).status.success());
    let locked_legacy = verify(&["--offline", "--locked-sha256", &expected]);
    assert!(locked_legacy.status.success(), "{locked_legacy:?}");
    let result: Value = serde_json::from_slice(&locked_legacy.stdout).unwrap();
    let evidence = &result["extensions"]["registry.fetch"];
    assert_eq!(evidence["latest_checked"], false);
    assert_eq!(evidence["signature_verified"], false);
    assert_eq!(evidence["publisher_signature_verified"], true);
    assert_eq!(evidence["artifact_hash_verified"], true);
    assert!(evidence.get("version").is_none());

    fs::write(cache.join("plugin/plugin.wasm"), b"changed").unwrap();
    let changed = verify(&["--offline", "--locked-sha256", &expected]);
    assert!(!changed.status.success());
    assert!(String::from_utf8_lossy(&changed.stderr).contains("ハッシュが一致しません"));
}

#[test]
fn plugin_registry_does_not_switch_mirrors_after_invalid_signature() {
    let fixture = tempdir().unwrap();
    let root = fixture.path();
    let reference = "reml:pkg/demo.plugin@0.1.0";
    let mut document = signed_registry_document(
        reference,
        "/bundles/demo/bundle.json",
        json!({"plugin":{}}),
        12,
        4_102_444_800,
    );
    document["metadata_proof"]["signature"] = json!("ab".repeat(64));
    let upstream = spawn_test_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_json_response(document),
    )]);
    let (mirror, requests) = spawn_recording_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_status_response(500, "未使用"),
    )]);
    write_project_manifest_with_registry(root, &upstream, &[mirror]);
    let failed = run_frontend_in_dir(
        &["plugin", "verify", reference, "--stage", "prod", "--json"],
        root,
    );
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("registry.metadata.signature_invalid"));
    assert!(requests.lock().unwrap().is_empty());
}

#[test]
fn plugin_remote_registry_does_not_fallback_on_404() {
    let dir = tempdir().expect("tempdir");
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let upstream = spawn_test_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_status_response(404, "missing"),
    )]);
    let mirror = spawn_test_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_status_response(200, "mirror should not be used"),
    )]);
    write_project_manifest_with_registry(dir.path(), &upstream, &[mirror]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            registry_ref,
            "--dev",
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "upstream 404 は mirror fallback せず失敗する想定"
    );
    assert!(
        stderr.contains("status=404"),
        "404 を診断に含める必要があります: {stderr}"
    );
}

#[test]
fn plugin_remote_registry_rejects_ref_mismatch() {
    let dir = tempdir().expect("tempdir");
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let server = spawn_test_http_server(vec![(
        "/plugins/resolve?ref=*",
        test_json_response(json!({
            "ref": "reml:pkg/other.plugin@0.1.0",
            "bundle_url": "http://127.0.0.1:9/bundles/demo/bundle.json",
            "metadata": {"plugin": {"runtime_artifacts": []}}
        })),
    )]);
    write_project_manifest_with_registry(dir.path(), &server, &[]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            registry_ref,
            "--dev",
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "registry ref mismatch は拒否する必要があります"
    );
    assert!(
        stderr.contains("ref mismatch"),
        "ref mismatch を明示する必要があります: {stderr}"
    );
}

#[test]
fn plugin_remote_registry_rejects_digest_missing() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let mut metadata = remote_registry_metadata(registry_ref, &bundle_path);
    metadata["plugin"]["runtime_artifacts"][0]
        .as_object_mut()
        .expect("artifact object")
        .remove("digest");
    let server = spawn_remote_registry_server(
        registry_ref,
        fs::read(&bundle_path).expect("bundle body"),
        fs::read(dir.path().join("plugin/reml.toml")).expect("manifest body"),
        fs::read(dir.path().join("plugin/plugin.wasm")).expect("module body"),
        metadata,
    );
    write_project_manifest_with_registry(dir.path(), &server, &[]);

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "verify",
            registry_ref,
            "--dev",
            "--policy",
            "strict",
        ],
        dir.path(),
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "registry route の digest missing は拒否する必要があります"
    );
    assert!(
        stderr.contains("digest missing")
            || stderr.contains("missing field `digest`")
            || stderr.contains("必須フィールド `digest`"),
        "digest missing を診断に含める必要があります: {stderr}"
    );
}

#[test]
fn plugin_registry_fixture_rejects_bundle_combination() {
    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        "tests/fixtures/does-not-exist.bundle.json",
        "--registry-fixture",
        "tests/fixtures/registry.json",
    ]);

    assert!(
        !output.status.success(),
        "--registry-fixture は registry ref とだけ併用できるべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--registry-fixture"),
        "registry fixture の入力エラーが必要です: {stderr}"
    );
    assert!(
        stderr.contains(PLUGIN_INPUT_UNKNOWN_OPTION_CODE),
        "入力系コードが必要です: {stderr}"
    );
}

#[test]
fn plugin_verify_runtime_failure_uses_runtime_plugin_code_namespace() {
    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        "tests/fixtures/does-not-exist.bundle.json",
        "--dev",
        "--policy",
        "strict",
    ]);
    assert!(
        !output.status.success(),
        "存在しない bundle は runtime 側で失敗する想定"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("runtime.plugin.load_failed"),
        "runtime 判定系コードが見つかりません: {stderr}"
    );
    assert!(
        !stderr.contains(PLUGIN_INPUT_UNKNOWN_OPTION_CODE),
        "runtime エラーに入力系コードが混在しています: {stderr}"
    );
}

#[test]
fn plugin_verify_without_policy_respects_env_policy_precedence() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .env("REML_PLUGIN_POLICY", "permissive")
        .env("REML_PLUGIN_STAGE", "dev")
        .args(["plugin", "verify", "--bundle", bundle.as_str(), "--dev"])
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "safe class + env permissive では policy violation で失敗するべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("runtime.plugin.policy_violation"),
        "policy violation コードが必要です: {stderr}"
    );
    assert!(
        stderr.contains("profile `permissive`"),
        "env 由来 permissive が反映されるべき: {stderr}"
    );
}

#[test]
fn plugin_dry_run_json_includes_required_fields() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = run_frontend_in_dir(
        &[
            "plugin",
            "dry-run",
            "--bundle",
            bundle.as_str(),
            "--dev",
            "--policy",
            "strict",
            "--output",
            "json",
        ],
        dir.path(),
    );

    assert!(output.status.success(), "dry-run は成功する想定");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: Value = serde_json::from_str(&stdout).expect("json output");
    assert_eq!(
        parsed.get("would_install").and_then(Value::as_bool),
        Some(true),
        "would_install が true である必要があります: {stdout}"
    );
    let blocking_reasons_is_valid = match parsed.get("blocking_reasons") {
        Some(value) => value.is_array(),
        None => true,
    };
    assert!(
        blocking_reasons_is_valid,
        "blocking_reasons は未設定または配列である必要があります: {stdout}"
    );
    assert!(
        parsed
            .get("warnings")
            .is_none_or(|warnings| warnings.is_array()),
        "warnings は省略されるか配列である必要があります: {stdout}"
    );
    assert_eq!(
        parsed.get("source").and_then(Value::as_str),
        Some("bundle"),
        "source=bundle が出力される必要があります: {stdout}"
    );
    assert_eq!(
        parsed
            .get("extensions")
            .and_then(Value::as_object)
            .and_then(|extensions| extensions.get("legacy_format"))
            .and_then(Value::as_bool),
        None,
        "正準入力に legacy_format が含まれています: {stdout}"
    );
}

#[test]
fn plugin_verify_human_displays_bundle_source() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        bundle.as_str(),
        "--policy",
        "strict",
        "--dev",
        "--output",
        "human",
    ]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "verify は成功する想定 stdout={stdout} stderr={stderr}"
    );
    assert!(
        stdout.contains("source: bundle"),
        "導線情報 source=bundle が human 出力に必要です: {stdout}"
    );
    assert!(
        !stdout.contains("legacy_format: true"),
        "正準入力に旧形式の警告が含まれています: {stdout}"
    );
}

#[test]
fn plugin_bundle_reads_text_stage_and_rejects_retired_authoring_fields() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let mut bundle: Value = serde_json::from_slice(&fs::read(&bundle_path).unwrap()).unwrap();
    let bundle_arg = bundle_path.to_str().unwrap();
    let verify = || {
        run_frontend(&[
            "plugin", "verify", "--bundle", bundle_arg, "--policy", "strict", "--dev", "--output",
            "json",
        ])
    };

    bundle["plugins"][0]["runtime_artifacts"][0]["stage_requirement"] = json!("at_least:beta");
    fs::write(&bundle_path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    let hash = PluginLoader::new()
        .load_bundle_manifest(&bundle_path)
        .unwrap()
        .bundle_hash
        .unwrap();
    bundle["signature"] = json!({"algorithm":"digest-only-v1", "bundle_hash":hash});
    fs::write(&bundle_path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    let accepted = verify();
    assert!(
        accepted.status.success(),
        "{}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let result: Value = serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(
        result["resolved_runtime_artifacts"][0]["stage_requirement"],
        json!({"AtLeast":"beta"})
    );

    bundle["plugins"][0]["runtime_artifacts"][0]["stage_requirement"] = json!({"AtLeast":"beta"});
    fs::write(&bundle_path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    assert!(!verify().status.success());

    bundle["plugins"][0] =
        json!({"manifest_path":"plugin/reml.toml", "module_path":"plugin/plugin.wasm"});
    fs::write(&bundle_path, serde_json::to_vec(&bundle).unwrap()).unwrap();
    let retired = verify();
    assert!(!retired.status.success());
    assert!(String::from_utf8_lossy(&retired.stderr).contains("bundle module_path is retired"));
}

#[test]
fn plugin_verify_bundle_route_succeeds_in_dev_mode() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        bundle.as_str(),
        "--policy",
        "strict",
        "--dev",
        "--output",
        "json",
    ]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "dev bundle route は成功するべき stdout={stdout} stderr={stderr}"
    );
    let parsed: Value = serde_json::from_str(&stdout).expect("json output");
    assert_eq!(
        parsed.get("source").and_then(Value::as_str),
        Some("bundle"),
        "dev bundle route の source=bundle が必要です: {stdout}"
    );
    assert!(
        !dir.path().join(".reml/plugins/installed.json").exists(),
        "verify は install cache を書いてはいけません"
    );
}

#[test]
fn plugin_dry_run_has_no_install_side_effect_and_install_still_succeeds() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let first_dry_run = run_frontend_in_dir(
        &[
            "plugin",
            "dry-run",
            "--bundle",
            bundle.as_str(),
            "--dev",
            "--policy",
            "strict",
        ],
        dir.path(),
    );
    assert!(
        first_dry_run.status.success(),
        "最初の dry-run は成功する想定"
    );

    let second_dry_run = run_frontend_in_dir(
        &[
            "plugin",
            "dry-run",
            "--bundle",
            bundle.as_str(),
            "--dev",
            "--policy",
            "strict",
        ],
        dir.path(),
    );
    assert!(
        second_dry_run.status.success(),
        "2回目の dry-run も成功する想定"
    );
    assert!(
        !dir.path().join(".reml/plugins/installed.json").exists(),
        "dry-run は install cache を書いてはいけません"
    );

    let install = run_frontend_in_dir(
        &[
            "plugin",
            "install",
            "--bundle",
            bundle.as_str(),
            "--dev",
            "--policy",
            "strict",
        ],
        dir.path(),
    );
    assert!(
        install.status.success(),
        "dry-run が副作用を持たないなら install は成功するはずです"
    );
    assert!(
        dir.path().join(".reml/plugins/development.json").is_file(),
        "install は project-local cache を書く必要があります"
    );
}

#[test]
fn plugin_dry_run_unsafe_requires_approval_token() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest_with_effects(dir.path(), &["unsafe"]);
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let denied = run_frontend(&[
        "plugin",
        "dry-run",
        "--bundle",
        bundle.as_str(),
        "--dev",
        "--policy",
        "strict",
    ]);
    assert!(
        !denied.status.success(),
        "approval token なしの unsafe は拒否されるべき"
    );
    let denied_stderr = String::from_utf8_lossy(&denied.stderr);
    assert!(
        denied_stderr.contains("unsafe_approval_token_required"),
        "approval token 欠落理由コードが必要です: {denied_stderr}"
    );

    let allowed = run_frontend(&[
        "plugin",
        "dry-run",
        "--bundle",
        bundle.as_str(),
        "--dev",
        "--policy",
        "strict",
        "--approval-token",
        "token-123",
    ]);
    assert!(
        allowed.status.success(),
        "approval token 指定時は unsafe dry-run が成功するべき"
    );
}

#[test]
fn plugin_verify_rejects_prod_permissive_with_fail_closed() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        bundle.as_str(),
        "--stage",
        "prod",
        "--policy",
        "permissive",
    ]);

    assert!(
        !output.status.success(),
        "prod + permissive は fail-closed で拒否されるべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("runtime.plugin.policy_violation"),
        "policy violation のコードが必要です: {stderr}"
    );
    assert!(
        stderr.contains("prod + permissive"),
        "fail-closed 理由を含むべきです: {stderr}"
    );
    assert!(stderr.contains("policy_violation"));
    assert!(!stderr.contains("integrity_failure"));
}

#[test]
fn plugin_verify_rejects_prod_bundle_route_with_fail_closed() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_signed_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = run_frontend(&[
        "plugin",
        "verify",
        "--bundle",
        bundle.as_str(),
        "--stage",
        "prod",
        "--policy",
        "strict",
    ]);
    assert!(
        !output.status.success(),
        "prod の bundle 直導線は fail-closed で拒否されるべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("runtime.plugin.policy_violation"),
        "policy violation コードが必要です: {stderr}"
    );
    assert!(
        stderr.contains("bundle 直導線は prod で fail-closed"),
        "bundle 直導線拒否理由を含むべきです: {stderr}"
    );
}

#[test]
fn plugin_verify_rejects_env_permissive_when_audit_fields_missing() {
    let dir = tempdir().expect("tempdir");
    write_plugin_manifest(dir.path());
    write_module(dir.path());
    let bundle_path = write_bundle(dir.path());
    let bundle = bundle_path.to_string_lossy().to_string();

    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .env("REML_PLUGIN_POLICY", "permissive")
        .env("REML_PLUGIN_STAGE", "dev")
        .args([
            "plugin",
            "verify",
            "--bundle",
            bundle.as_str(),
            "--stage",
            "staging",
        ])
        .output()
        .unwrap();

    assert!(
        !output.status.success(),
        "監査8項目が付かない permissive 解決は拒否されるべき"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("runtime.plugin.policy_violation"),
        "policy violation コードが必要です: {stderr}"
    );
    assert!(
        stderr.contains("permissive 監査必須項目が不足"),
        "監査項目欠落理由を含むべきです: {stderr}"
    );
}

#[test]
fn publishing_signatures_are_required_outside_local_development() {
    let directory = tempdir().unwrap();
    let root = directory.path();
    write_plugin_manifest(root);
    write_module(root);
    let digest = root.join("digest-only.json");
    fs::rename(write_signed_bundle(root), &digest).unwrap();
    let registry_ref = "reml:pkg/demo.plugin@0.1.0";
    let digest_fixture = root.join("digest-registry.json");
    fs::rename(
        write_registry_fixture(root, registry_ref, &digest),
        &digest_fixture,
    )
    .unwrap();
    let (signed, trust) = write_ed25519_bundle_and_trust_store(root);
    let signed_fixture = write_registry_fixture(root, registry_ref, &signed);
    let trust_path = trust.to_str().unwrap();
    let run = |action: &str, arguments: &[&str]| {
        let mut args = vec!["plugin", action];
        args.extend_from_slice(arguments);
        args.extend(["--policy", "strict", "--output", "json"]);
        run_frontend_in_dir(&args, root)
    };
    for action in ["verify", "dry-run", "install"] {
        let local = run(action, &["--bundle", digest.to_str().unwrap(), "--dev"]);
        assert!(local.status.success(), "{local:?}");
        assert!(String::from_utf8_lossy(&local.stdout).contains("unsigned_development"));
        for stage in ["dev", "staging", "prod"] {
            let declined = run(
                action,
                &[
                    registry_ref,
                    "--registry-fixture",
                    digest_fixture.to_str().unwrap(),
                    "--stage",
                    stage,
                ],
            );
            assert!(!declined.status.success(), "{declined:?}");
            let diagnostics = String::from_utf8_lossy(&declined.stderr);
            assert!(
                diagnostics.contains("plugin.signature.required"),
                "{diagnostics}"
            );
            assert!(diagnostics.contains(r#""plugin.integrity.status":"integrity_checked""#));
            let verified = run(
                action,
                &[
                    registry_ref,
                    "--registry-fixture",
                    signed_fixture.to_str().unwrap(),
                    "--stage",
                    stage,
                    "--trust-store",
                    trust_path,
                ],
            );
            assert!(verified.status.success(), "{verified:?}");
            assert!(String::from_utf8_lossy(&verified.stderr).contains("signature_verified"));
        }
    }

    let original: Value = serde_json::from_slice(&fs::read(&trust).unwrap()).unwrap();
    for (field, value, reason) in [
        ("key_id", json!("unknown"), "plugin.signature.key_unknown"),
        (
            "plugin_ids",
            json!(["plugin.other"]),
            "plugin.signature.publisher_mismatch",
        ),
        (
            "expires_at",
            json!("2000-01-01T00:00:00Z"),
            "plugin.signature.key_expired",
        ),
        (
            "revoked_at",
            json!("2000-01-01T00:00:00Z"),
            "plugin.signature.key_revoked",
        ),
    ] {
        let mut invalid = original.clone();
        invalid["keys"][0][field] = value;
        fs::write(&trust, serde_json::to_vec(&invalid).unwrap()).unwrap();
        for action in ["verify", "dry-run", "install"] {
            let denied = run(
                action,
                &[
                    "--bundle",
                    signed.to_str().unwrap(),
                    "--dev",
                    "--trust-store",
                    trust_path,
                ],
            );
            assert!(!denied.status.success(), "{denied:?}");
            assert!(
                String::from_utf8_lossy(&denied.stderr).contains(reason),
                "{denied:?}"
            );
        }
    }
    fs::write(&trust, serde_json::to_vec(&original).unwrap()).unwrap();
    let original_bundle: Value = serde_json::from_slice(&fs::read(&signed).unwrap()).unwrap();
    let mut invalid = original_bundle.clone();
    invalid["signature"]["signature"] = json!("00".repeat(64));
    fs::write(&signed, serde_json::to_vec(&invalid).unwrap()).unwrap();
    for action in ["verify", "dry-run", "install"] {
        let denied = run(
            action,
            &[
                "--bundle",
                signed.to_str().unwrap(),
                "--dev",
                "--trust-store",
                trust_path,
            ],
        );
        assert!(!denied.status.success(), "{denied:?}");
        assert!(String::from_utf8_lossy(&denied.stderr).contains("plugin.signature.mismatch"));
    }
    fs::write(&signed, serde_json::to_vec(&original_bundle).unwrap()).unwrap();
    fs::write(root.join("plugin/plugin.wasm"), b"changed module").unwrap();
    for action in ["verify", "dry-run", "install"] {
        let denied = run(
            action,
            &[
                "--bundle",
                signed.to_str().unwrap(),
                "--dev",
                "--trust-store",
                trust_path,
            ],
        );
        assert!(!denied.status.success(), "{denied:?}");
        assert!(String::from_utf8_lossy(&denied.stderr).contains("plugin.integrity.failure"));
    }
}
