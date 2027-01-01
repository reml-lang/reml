//! Checks CLI package inference selection, lock and artifact load order, and parse-only behavior.
use reml_contracts::trait_environment::{
    PackageIdentity, PackageResolutionLock, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

fn run(root: &Path, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args(["--no-runtime-phase", "--output", "json"])
        .args(flags)
        .arg("main.reml")
        .output()
        .expect("公開CLI")
}
fn prepare(root: &Path) {
    fs::write(
        root.join("main.reml"),
        "module main\nfn main() -> i64 { 42 }",
    )
    .unwrap();
    fs::write(
        root.join("helper.reml"),
        "module helper\npub fn answer() -> i64 { 7 }",
    )
    .unwrap();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "e".repeat(64),
        },
        direct_dependencies: vec![],
        packages: vec![],
    };
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(root.join("invalid.json"), b"not JSON").unwrap();
}

#[test]
fn packaged_generic_functions_preserve_sync_ownership_requirements() {
    use reml_contracts::trait_environment::{
        trait_artifact_sha256, ResolvedDependencyEdge, ResolvedPackageNode,
        TraitEnvironmentArtifact,
    };
    let dir = tempdir().unwrap();
    let root = dir.path();
    prepare(root);
    let identity = PackageIdentity {
        name: "sync-provider".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:sync-provider".into(),
        checksum_sha256: "c".repeat(64),
    };
    fs::write(
        root.join("identity.json"),
        serde_json::to_vec(&identity).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("provider.reml"),
        "module provider\npub fn relay<T>(value: T) -> T { value }\n\
         pub fn duplicate<T>(value: T) -> (T, T) { (value, value) }\n\
         pub fn repeat<T>(value: T) -> T { let get = () => value\n let _ = get()\n get() }\n\
         pub fn pull<R: Reader>(reader: &write R) -> bool { let _ = reader.read_exact(1)\n true }\n\
         pub fn pull_reader(reader: &write Reader) -> bool !{io, write} { let _ = reader.read_exact(1)\n true }",
    )
    .unwrap();
    let exported = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--output",
            "json",
            "--package-identity",
            "identity.json",
            "--emit-trait-artifact",
            "environment.json",
            "--emit-trait-code-artifact",
            "code.json",
            "provider.reml",
        ])
        .output()
        .unwrap();
    assert!(
        exported.status.success(),
        "{}",
        String::from_utf8_lossy(&exported.stderr)
    );
    let artifact: TraitEnvironmentArtifact =
        serde_json::from_slice(&fs::read(root.join("environment.json")).unwrap()).unwrap();
    let mut lock =
        PackageResolutionLock::from_json(&fs::read(root.join("lock.json")).unwrap()).unwrap();
    lock.direct_dependencies.push(ResolvedDependencyEdge {
        import_alias: "Dep".into(),
        package_id: identity.canonical_id(),
    });
    lock.packages.push(ResolvedPackageNode {
        identity,
        artifact_sha256: trait_artifact_sha256(&artifact).unwrap(),
        dependencies: Vec::new(),
        reexported_packages: Vec::new(),
    });
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    let flags = [
        "--trait-lock",
        "lock.json",
        "--trait-artifact",
        "environment.json",
        "--trait-code-artifact",
        "code.json",
        "--emit-mir",
        "mir.json",
    ];
    let header = "module main\nuse package(Dep).provider as Provider\n";
    fs::write(
        root.join("main.reml"),
        format!(
            "{header}fn relay(value: Permit) -> Permit {{ Provider.relay(value) }}\n\
         fn relay_file(value: File) -> File {{ Provider.repeat(Provider.relay(value)) }}\n\
         fn pull_file(value: File) -> File {{ let _ = Provider.pull(value)\n let _ = Provider.pull(value)\n value }}\n\
         fn pull_scoped(path: Path) -> Result<bool, IoError> !{{io, io.blocking, write}} {{\n\
           std.io.with_reader(path, (reader) => Ok(Provider.pull_reader(reader) && Provider.pull_reader(reader)))\n\
         }}\n\
         fn main() -> i64 {{ let (answer, _) = Provider.duplicate(42)\n answer }}"
        ),
    )
    .unwrap();
    check_mir(root, run(root, &flags));
    fs::remove_file(root.join("mir.json")).unwrap();

    for (name, ty) in [
        ("duplicate", "Permit"),
        ("duplicate", "File"),
        ("repeat", "Permit"),
    ] {
        let result = if name == "duplicate" {
            format!("({ty}, {ty})")
        } else {
            ty.into()
        };
        fs::write(
            root.join("main.reml"),
            format!("{header}fn probe(value: {ty}) -> {result} {{ Provider.{name}(value) }}"),
        )
        .unwrap();
        let rejected = run(root, &flags);
        assert!(!rejected.status.success(), "{name}({ty})");
        let stdout = String::from_utf8_lossy(&rejected.stdout);
        assert!(
            stdout.contains("ownership.unique.copy_required"),
            "{name}({ty}): {stdout}"
        );
        assert!(!root.join("mir.json").exists());
    }
}
fn failure(output: Output, text: &str) -> String {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains(text), "{error}");
    error
}
fn check_mir(root: &Path, output: Output) {
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(root.join("mir.json")).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for function in value["functions"].as_array().unwrap() {
        let seal = reml_mir::mir_function_allocation_body_sha256(function).unwrap();
        assert_eq!(
            function["allocation_body_sha256"].as_str(),
            Some(seal.as_str())
        );
    }
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn locked_single_source_accepts_header_or_display_fallback() {
    let root = tempdir().unwrap();
    prepare(root.path());
    for header in [true, false] {
        if !header {
            fs::write(root.path().join("main.reml"), "fn main() -> i64 { 42 }").unwrap();
        }
        let output = run(
            root.path(),
            &[
                "--trait-lock",
                "lock.json",
                "--source-label",
                "表示😀.reml",
                "--emit-mir",
                "mir.json",
            ],
        );
        check_mir(root.path(), output);
    }
}

#[test]
fn locked_source_set_rejects_duplicate_module_headers() {
    let root = tempdir().unwrap();
    prepare(root.path());
    failure(
        run(
            root.path(),
            &[
                "--trait-lock",
                "lock.json",
                "--source-module",
                "helper.reml",
                "--source-module",
                "helper.reml",
                "--emit-mir",
                "mir.json",
            ],
        ),
        "language.module.duplicate: helper",
    );
    assert!(!root.path().join("mir.json").exists());
}

#[test]
fn authored_package_import_requires_a_lock_even_when_unused() {
    let root = tempdir().unwrap();
    prepare(root.path());
    fs::write(
        root.path().join("main.reml"),
        "module main\nuse package(Dep).api\nfn main() -> int = 42",
    )
    .unwrap();
    failure(
        run(root.path(), &["--emit-mir", "mir.json"]),
        "language.package.lock_required",
    );
    assert!(!root.path().join("mir.json").exists());
    assert!(run(root.path(), &["--emit-diagnostics"]).status.success());
}
#[test]
fn lock_read_and_parse_precede_any_artifact_read() {
    let root = tempdir().unwrap();
    prepare(root.path());
    for lock in ["absent-lock.json", "invalid.json"] {
        let text = failure(
            run(
                root.path(),
                &[
                    "--trait-lock",
                    lock,
                    "--trait-artifact",
                    "absent-artifact.json",
                ],
            ),
            if lock.starts_with("absent") {
                "NotFound"
            } else {
                "lock"
            },
        );
        assert!(!text.contains("absent-artifact.json"));
    }
}
#[test]
fn artifacts_are_read_in_input_order_after_valid_lock() {
    let root = tempdir().unwrap();
    prepare(root.path());
    let error = failure(
        run(
            root.path(),
            &[
                "--trait-lock",
                "lock.json",
                "--trait-artifact",
                "invalid.json",
                "--trait-artifact",
                "absent-artifact.json",
            ],
        ),
        "typeclass.artifact.schema_mismatch",
    );
    assert!(!error.contains("NotFound"));
    failure(
        run(
            root.path(),
            &[
                "--trait-lock",
                "lock.json",
                "--trait-artifact",
                "absent-artifact.json",
                "--trait-artifact",
                "invalid.json",
            ],
        ),
        "NotFound",
    );
}
#[test]
fn parse_only_skips_lock_and_artifacts_but_single_module_still_executes() {
    let root = tempdir().unwrap();
    prepare(root.path());
    let output = run(
        root.path(),
        &[
            "--emit-diagnostics",
            "--trait-lock",
            "invalid.json",
            "--trait-artifact",
            "absent-artifact.json",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!root.path().join("mir.json").exists());
    check_mir(root.path(), run(root.path(), &["--emit-mir", "mir.json"]));
}

#[test]
fn package_dependency_environment_and_code_reach_executable_cli_mir() {
    use reml_contracts::trait_environment::{
        trait_artifact_sha256, ResolvedDependencyEdge, ResolvedPackageNode,
    };
    use reml_frontend::{
        parser::ParserDriver,
        typeck::{
            export_trait_code, export_trait_environment, TraitArtifactFingerprints,
            TypecheckConfig, TypecheckDriver,
        },
    };
    use sha2::{Digest, Sha256};
    let root = tempdir().unwrap();
    prepare(root.path());
    let source = r#"
pub trait External<T> { fn run(value: T) -> i64; }
fn dependency_answer() -> i64 { 42 }
impl<T> External<T> for T { fn run(value: T) -> i64 = dependency_answer() }
enum Sealed = Measured(i64)
pub type alias Measure = Sealed
pub enum MeasureError = Negative
pub fn measure(value: i64) -> Result<Measure, MeasureError> =
  if value < 0 then Err(MeasureError.Negative) else Ok(Sealed.Measured(value))
pub fn read_measure(value: Measure) -> i64 =
  match value with | Sealed.Measured(raw) -> raw
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty());
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let environment = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "dependency".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:dependency".into(),
            checksum_sha256: "d".repeat(64),
        },
        "packages.dependency",
        TraitArtifactFingerprints {
            compiler: env!("CARGO_PKG_VERSION").into(),
            stdlib: "current".into(),
            source: format!("{:x}", Sha256::digest(source.as_bytes())),
        },
    )
    .unwrap();
    let code = export_trait_code(&environment, &report.mir).unwrap();
    fs::write(
        root.path().join("environment.json"),
        environment.to_canonical_json().unwrap(),
    )
    .unwrap();
    fs::write(
        root.path().join("code.json"),
        code.to_canonical_json().unwrap(),
    )
    .unwrap();
    let mut lock =
        PackageResolutionLock::from_json(&fs::read(root.path().join("lock.json")).unwrap())
            .unwrap();
    lock.direct_dependencies.push(ResolvedDependencyEdge {
        import_alias: "Dep".into(),
        package_id: environment.package.canonical_id(),
    });
    lock.packages.push(ResolvedPackageNode {
        identity: environment.package.clone(),
        artifact_sha256: trait_artifact_sha256(&environment).unwrap(),
        dependencies: vec![],
        reexported_packages: vec![],
    });
    fs::write(
        root.path().join("lock.json"),
        serde_json::to_vec(&lock).unwrap(),
    )
    .unwrap();
    fs::write(
        root.path().join("main.reml"),
        "module main\nuse package(Dep).packages.dependency.External\nfn main() -> i64 { External.run(0) }",
    )
    .unwrap();
    check_mir(
        root.path(),
        run(
            root.path(),
            &[
                "--trait-lock",
                "lock.json",
                "--trait-artifact",
                "environment.json",
                "--trait-code-artifact",
                "code.json",
                "--emit-mir",
                "mir.json",
            ],
        ),
    );
    let imported = "module main\nuse package(Dep).packages.dependency as Office\nuse package(Dep).packages.dependency.Measure\n";
    let flags = [
        "--trait-lock",
        "lock.json",
        "--trait-artifact",
        "environment.json",
        "--trait-code-artifact",
        "code.json",
        "--emit-mir",
        "mir.json",
    ];
    fs::write(
        root.path().join("main.reml"),
        format!(
            "{imported}fn main() -> i64 {{ match Office.measure(42) with | Ok(value) -> Office.read_measure(value) | Err(Office.MeasureError.Negative) -> 1 }}"
        ),
    )
    .unwrap();
    check_mir(root.path(), run(root.path(), &flags));
    // 依存パッケージを使う検査の結果も、保存先から読んで同じ MIR になる。
    let direct = fs::read(root.path().join("mir.json")).unwrap();
    let cached = [&flags[..], &["--incremental-cache-dir", "cache"]].concat();
    for _ in 0..2 {
        check_mir(root.path(), run(root.path(), &cached));
        assert!(direct == fs::read(root.path().join("mir.json")).unwrap());
    }
    fs::remove_file(root.path().join("mir.json")).unwrap();
    for (body, diagnostic) in [
        (
            "fn main() -> i64 { let _wrapped: Measure = Measure.Measured(-1); 42 }",
            "language.module.item_unresolved",
        ),
        (
            "fn main() -> i64 { match Office.measure(42) with | Ok(v) -> v.raw | Err(_) -> 1 }",
            "language.scope.unresolved_ident",
        ),
        (
            "extern \"C\" { @link_name(\"unchecked\") fn unchecked() -> Measure; }\nfn main() -> i64 { 42 }",
            "ffi.contract.private_representation",
        ),
    ] {
        fs::write(root.path().join("main.reml"), format!("{imported}{body}")).unwrap();
        let output = run(root.path(), &flags);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let codes: Vec<_> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|entry| entry["code"].as_str())
            .collect();
        assert!(
            !output.status.success() && codes.contains(&diagnostic),
            "expected {diagnostic}: {codes:?}"
        );
        assert!(!root.path().join("mir.json").exists());
    }
}

#[test]
fn packaged_c_structs_keep_one_declaration_and_its_layout_order() {
    use reml_contracts::trait_environment::{
        trait_artifact_sha256, ResolvedDependencyEdge, ResolvedPackageNode,
        TraitEnvironmentArtifact,
    };

    let directory = tempdir().unwrap();
    let root = directory.path();
    prepare(root);
    let identity = PackageIdentity {
        name: "c-struct-provider".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:c-struct-provider".into(),
        checksum_sha256: "c".repeat(64),
    };
    fs::write(
        root.join("identity.json"),
        serde_json::to_vec(&identity).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("provider.reml"),
        "module provider\npub struct Reading { z: u8, value: u32, a: u8 }\n\
         pub fn change(value: Reading) -> Reading = value.{ value: 42 }",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--output",
            "json",
            "--package-identity",
            "identity.json",
            "--emit-trait-artifact",
            "environment.json",
            "--emit-trait-code-artifact",
            "code.json",
            "provider.reml",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let artifact: TraitEnvironmentArtifact =
        serde_json::from_slice(&fs::read(root.join("environment.json")).unwrap()).unwrap();
    let mut lock =
        PackageResolutionLock::from_json(&fs::read(root.join("lock.json")).unwrap()).unwrap();
    lock.direct_dependencies.push(ResolvedDependencyEdge {
        import_alias: "Dep".into(),
        package_id: identity.canonical_id(),
    });
    lock.packages.push(ResolvedPackageNode {
        identity,
        artifact_sha256: trait_artifact_sha256(&artifact).unwrap(),
        dependencies: Vec::new(),
        reexported_packages: Vec::new(),
    });
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(
        root.join("main.reml"),
        r#"
module main
use package(Dep).provider as Provider
fn main() -> i64 {
  let current = Provider.Reading { value: 40, a: 2, z: 9 }
  Provider.change(current).value as i64
}
"#,
    )
    .unwrap();
    check_mir(
        root,
        run(
            root,
            &[
                "--trait-lock",
                "lock.json",
                "--trait-artifact",
                "environment.json",
                "--trait-code-artifact",
                "code.json",
                "--emit-mir",
                "mir.json",
            ],
        ),
    );
    let module: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("mir.json")).unwrap()).unwrap();
    let declarations = module["c_structs"].as_array().unwrap();
    assert_eq!(declarations.len(), 1, "{declarations:?}");
    assert!(declarations[0]["name"]
        .as_str()
        .unwrap()
        .ends_with("provider.Reading"));
    let fields = declarations[0]["fields"].as_array().unwrap();
    assert_eq!(
        fields
            .iter()
            .map(|field| field["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["z", "value", "a"]
    );
}
