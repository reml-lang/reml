use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};

const DATA_VERSION: &str =
    "reml-official-locale/0.1;icu4x/2.1.1;compiled-data/locale-collator-decimal-plurals-v1";

#[test]
fn official_locale_data_version_reaches_native_aot_and_wasm_fails_closed() {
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

    let temp = tempfile::tempdir().expect("official locale package workspace");
    let package_source = temp.path().join("reml-official-locale.reml");
    let identity_path = temp.path().join("reml-official-locale.identity.json");
    let artifact_path = temp.path().join("reml-official-locale.traits.json");
    std::fs::write(&package_source, "module Official.Locale\n").expect("write package source");
    let identity = PackageIdentity {
        name: "reml-official-locale".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-locale".into(),
        checksum_sha256: "a".repeat(64),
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
        .expect("export official locale artifact");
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
            import_alias: "OfficialLocale".into(),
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
use package(OfficialLocale).official.locale as Locale
use std.collections.map as Map

fn options() -> CollationOptions {
  { sensitivity: "tertiary", numeric: false, case_level: false, alternate_shifted: false, backward_second_level: false }
}

fn swedish_collator() -> Result<Collator, LocaleError> {
  match Locale.parse("sv") with
  | Err(error) -> Err(error)
  | Ok(locale) -> Locale.collator(locale, options())
}

fn plural_code(category: PluralCategory) -> int {
  match category with
  | PluralCategory.Zero -> 10
  | PluralCategory.One -> 10
  | PluralCategory.Two -> 0
  | PluralCategory.Few -> 10
  | PluralCategory.Many -> 10
  | PluralCategory.Other -> 10
}

fn visible_scale(locale: LocaleId) -> bool {
  let integer: Decimal = { coefficient: 1, scale: 0 }
  let decimal: Decimal = { coefficient: 10, scale: 1 }
  let integer_ok = match Locale.plural_category(locale, integer, PluralKind.Cardinal) with
    | Ok(PluralCategory.One) -> true
    | _ -> false
  let decimal_ok = match Locale.plural_category(locale, decimal, PluralKind.Cardinal) with
    | Ok(PluralCategory.Other) -> true
    | _ -> false
  integer_ok && decimal_ok
}

fn unsupported_locale() -> bool {
  match Locale.parse("qaa") with
  | Err(_) -> false
  | Ok(locale) -> {
    let collation = match Locale.collator(locale, options()) with
      | Ok(_) -> false
      | Err(error) -> match error.kind with
        | LocaleErrorKind.UnsupportedLocale -> error.code == "official.locale.unsupported_locale"
        | _ -> false
    let value: Decimal = { coefficient: 1, scale: 0 }
    let plural = match Locale.plural_category(locale, value, PluralKind.Cardinal) with
      | Ok(_) -> false
      | Err(error) -> match error.kind with
        | LocaleErrorKind.UnsupportedLocale -> error.code == "official.locale.unsupported_locale"
        | _ -> false
    collation && plural
  }
}

fn selected(catalog: MessageCatalog, requested: LocaleId, key: string, tag: string, text: string) -> bool {
  let arguments: Map<string, MessageValue> = Map.empty_map()
  match Locale.format_message_with_resolution(catalog, requested, key, arguments) with
  | Err(_) -> false
  | Ok(message) -> message.requested_locale == "fr-CA" && message.resolved_locale == tag && message.text == text
}

fn check_resolution(fallback: LocaleId, requested: LocaleId) -> bool {
  let exact = Map.insert(Map.empty_map(), "title", "Exact")
  let language = Map.insert(Map.insert(Map.empty_map(), "title", "Language title"), "label", "Language label")
  let default_messages = Map.insert(Map.insert(Map.empty_map(), "label", "Default label"), "other", "Default")
  let messages = Map.insert(Map.insert(Map.insert(Map.empty_map(), "fr-CA", exact), "fr", language), "en", default_messages)
  let catalog: MessageCatalog = { default_locale: fallback, messages: messages }
  let arguments: Map<string, MessageValue> = Map.empty_map()
  let missing = match Locale.format_message_with_resolution(catalog, requested, "missing", arguments) with
    | Ok(_) -> false
    | Err(error) -> match error.kind with
      | LocaleErrorKind.MissingMessage -> error.code == "official.locale.missing_message"
      | _ -> false
  let exact_ok = selected(catalog, requested, "title", "fr-CA", "Exact")
  let language_ok = selected(catalog, requested, "label", "fr", "Language label")
  let fallback_ok = selected(catalog, requested, "other", "en", "Default")
  missing && exact_ok && language_ok && fallback_ok
}

fn message_code() -> int {
  match Locale.parse("ja-JP") with
  | Err(_) -> 11
  | Ok(locale) -> {
    let localized = Map.insert(Map.empty_map(), "items", "ロケール")
    let messages = Map.insert(Map.empty_map(), "ja", localized)
    let catalog: MessageCatalog = { default_locale: locale, messages: messages }
    let arguments: Map<string, MessageValue> = Map.empty_map()
    match Locale.format_message(catalog, locale, "items", arguments) with
    | Err(_) -> 12
    | Ok(message) -> if message == "ロケール" then 0 else 13
  }
}

fn main() -> int {
  let invalid_ok = match Locale.parse(" bad") with
    | Ok(_) -> false
    | Err(_) -> true
  match swedish_collator() with
  | Err(_) -> 2
  | Ok(collator) -> {
    let compare_ok = match Locale.compare(collator, "z", "ä") with | Ordering.Less -> true | _ -> false
    match Locale.parse("en") with
    | Err(_) -> 3
    | Ok(locale) -> {
      let decimal: Decimal = { coefficient: 2, scale: 0 }
      let plural_code = match Locale.plural_category(locale, decimal, PluralKind.Ordinal) with
        | Err(_) -> 9
        | Ok(category) -> plural_code(category)
      let _ = println(Locale.data_version())
      let resolution_ok = match Locale.parse("fr-CA") with
        | Err(_) -> false
        | Ok(requested) -> check_resolution(locale, requested)
      if !invalid_ok then 6
      else if !compare_ok then 7
      else if !visible_scale(locale) then 14
      else if !resolution_ok then 15
      else if !unsupported_locale() then 16
      else if plural_code != 0 then plural_code
      else message_code()
    }
  }
}
"#,
    )
    .expect("write consumer");

    for system_locale in ["LC_ALL=en_US.UTF-8", "LC_ALL=ja_JP.UTF-8"] {
        let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args([
                "run",
                "--engine",
                "aot",
                "--env",
                system_locale,
                "--trait-lock",
                lock_path.to_str().unwrap(),
                "--trait-artifact",
                artifact_path.to_str().unwrap(),
                consumer.to_str().unwrap(),
            ])
            .output()
            .expect("run official locale consumer");
        assert_eq!(
            aot.status.code(),
            Some(0),
            "{system_locale}: stdout={} stderr={}",
            String::from_utf8_lossy(&aot.stdout),
            String::from_utf8_lossy(&aot.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&aot.stdout).trim(), DATA_VERSION);
    }

    check_project_locale(temp.path(), &artifact_path, &lock, &consumer);

    let system_consumer = temp.path().join("system_locale.reml");
    std::fs::write(
        &system_consumer,
        r#"use package(OfficialLocale).official.locale as Locale
use std.collections.map as Map

fn main() -> int {
  match Locale.system() with
  | Err(_) -> 2
  | Ok(requested) -> match Locale.parse("en") with
    | Err(_) -> 3
    | Ok(default_locale) -> {
      let strings = Map.insert(Map.empty_map(), "title", "Default")
      let catalog: MessageCatalog = { default_locale: default_locale, messages: Map.insert(Map.empty_map(), "en", strings) }
      let arguments: Map<string, MessageValue> = Map.empty_map()
      match Locale.format_message_with_resolution(catalog, requested, "title", arguments) with
      | Err(_) -> 4
      | Ok(message) -> {
        let _ = println(message.requested_locale)
        0
      }
    }
}
"#,
    )
    .expect("write system locale consumer");
    for (locale, expected) in [("en_US.UTF-8", "en-US"), ("ja_JP.UTF-8", "ja-JP")] {
        let aot = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args([
                "run",
                "--engine",
                "aot",
                "--env",
                "LANG=fr_FR.UTF-8",
                "--env",
                "LC_MESSAGES=de_DE.UTF-8",
                "--env",
                &format!("LC_ALL={locale}"),
                "--trait-lock",
                lock_path.to_str().unwrap(),
                "--trait-artifact",
                artifact_path.to_str().unwrap(),
                system_consumer.to_str().unwrap(),
            ])
            .output()
            .expect("run explicit system locale consumer");
        assert_eq!(
            aot.status.code(),
            Some(0),
            "{locale}: stdout={} stderr={}",
            String::from_utf8_lossy(&aot.stdout),
            String::from_utf8_lossy(&aot.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&aot.stdout).trim(), expected);
    }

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
        .expect("reject official locale Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("target.wasm.native_ffi_unsupported")
            || diagnostic.contains("execution.wasm.frontend_failed"),
        "{diagnostic}"
    );
}

fn check_project_locale(
    directory: &Path,
    artifact_path: &Path,
    trait_lock: &PackageResolutionLock,
    consumer: &Path,
) {
    let project = directory.join("locale-project");
    let root = project.to_str().unwrap();
    let index = directory.join("index.json");
    let bytes = fs::read(artifact_path).unwrap();
    let sha256 = format!("sha256:{:x}", Sha256::digest(&bytes));
    let relative_artifact = artifact_path.strip_prefix(directory).unwrap();
    fs::write(
        &index,
        serde_json::json!({"packages": {"reml-official-locale": [{
            "version": "0.1.0", "checksum": sha256, "artifact": relative_artifact
        }]}})
        .to_string(),
    )
    .unwrap();

    assert!(reml(&["new", root]).status.success());
    let added = reml(&[
        "add",
        "reml-official-locale@^0.1",
        "--offline-index",
        index.to_str().unwrap(),
        "--project",
        root,
    ]);
    assert!(
        added.status.success(),
        "{}",
        String::from_utf8_lossy(&added.stderr)
    );
    fs::copy(consumer, project.join("src/main.reml")).unwrap();

    let aot = reml(&["run", "--engine", "aot", root]);
    assert!(
        aot.status.success(),
        "{}",
        String::from_utf8_lossy(&aot.stderr)
    );
    let execution_version = String::from_utf8(aot.stdout).unwrap();
    assert_eq!(execution_version.trim(), DATA_VERSION);

    let version = reml(&[
        "version",
        "--unicode",
        "--engine",
        "aot",
        "--project",
        root,
        "--output",
        "json",
    ]);
    assert!(
        version.status.success(),
        "{}",
        String::from_utf8_lossy(&version.stderr)
    );
    let components: serde_json::Value = serde_json::from_slice(&version.stdout).unwrap();
    let locale = components["unicode"]["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|value| value["name"] == "official_locale")
        .unwrap();
    assert_eq!(
        locale["package"],
        serde_json::json!({"name":"reml-official-locale", "version":"0.1.0"})
    );
    assert_eq!(locale["data_version"], execution_version.trim());
    assert_eq!(locale["availability"], "bundled");

    let mut mismatched_lock = trait_lock.clone();
    mismatched_lock.packages[0].artifact_sha256 = "b".repeat(64);
    let mismatch = directory.join("mismatched-trait-lock.json");
    fs::write(&mismatch, serde_json::to_vec(&mismatched_lock).unwrap()).unwrap();
    let rejected = reml(&[
        "run",
        "--engine",
        "aot",
        "--trait-lock",
        mismatch.to_str().unwrap(),
        root,
    ]);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr)
        .contains("manifest.lock.locale_trait_lock_mismatch"));

    let lock: serde_json::Value =
        serde_json::from_slice(&fs::read(project.join("reml.lock")).unwrap()).unwrap();
    let locked_artifact = project.join(lock["packages"][0]["artifact"].as_str().unwrap());
    let mut changed = bytes;
    changed.push(b'\n');
    fs::write(locked_artifact, changed).unwrap();
    for args in [
        vec!["run", "--engine", "aot", root],
        vec!["version", "--unicode", "--engine", "aot", "--project", root],
    ] {
        let rejected = reml(&args);
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr)
            .contains("resolver.artifact.checksum_mismatch"));
    }
}

fn reml(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(arguments)
        .output()
        .expect("run Reml CLI")
}
