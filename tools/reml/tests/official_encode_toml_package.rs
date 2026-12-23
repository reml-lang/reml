use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::process::Command;

#[test]
fn official_toml_reaches_native_aot_and_wasm_fails_closed() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = std::env::var_os("REML_FRONTEND")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            repository
                .join("compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        });
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("official TOML package workspace");
    let package_source = temp.path().join("reml-official-encode.reml");
    let identity_path = temp.path().join("reml-official-encode.identity.json");
    let artifact_path = temp.path().join("reml-official-encode.traits.json");
    std::fs::write(&package_source, "module Official.Encode\n").expect("write package source");
    let identity = PackageIdentity {
        name: "reml-official-encode".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-encode".into(),
        checksum_sha256: "e".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export official encode artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read package artifact"),
    )
    .expect("validate package artifact");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialEncode".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");

    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &consumer,
        r#"module Packages.Consumer
use package(OfficialEncode).official.encode.toml as Toml

fn decode_json(text: string, options: TomlOptions) -> Result<Json, DecodeError> { Toml.decode(text, options) }
fn encode_json(value: Json) -> Result<string, EncodeError> { Toml.encode(value) }

fn main() -> int {
  let options = { max_input_bytes: 4096, max_output_bytes: 4096, max_depth: 32, reject_duplicate_keys: true }
  let tiny = { max_input_bytes: 4, max_output_bytes: 4096, max_depth: 32, reject_duplicate_keys: true }
  match decode_json("count = 2\nname = \"reml\"\n", options) with
  | Err(_) -> 2
  | Ok(value) -> match encode_json(value) with
    | Err(_) -> 3
    | Ok(encoded) -> {
      let _ = println(encoded)
      match decode_json("x = 1\nx = 2\n", options) with
      | Ok(_) -> 4
      | Err(_) -> match decode_json("count = 2", tiny) with
        | Ok(_) -> 5
        | Err(_) -> 0
    }
}
"#,
    )
    .expect("write consumer");

    let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run official TOML consumer");
    assert_eq!(
        aot.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot.stdout),
        String::from_utf8_lossy(&aot.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&aot.stdout).trim(),
        "count = 2\nname = \"reml\""
    );

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("reject official TOML Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}
