//! Pins CLI loading and linking of dependency trait code, hash and duplicate rejection, and artifact order.
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::{
    parser::ParserDriver,
    typeck::{
        export_trait_code, export_trait_environment, export_trait_environment_with_source,
        TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    },
};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;
fn prepare(root: &Path) {
    let parsed = ParserDriver::parse("pub trait External<T> { fn run(value: T) -> Int64; }\nfn dependency_answer() -> Int64 { 42 }\nimpl<T> External<T> for T { fn run(value: T) -> Int64 = dependency_answer() }");
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success());
    let identity = PackageIdentity {
        name: "dependency".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:dependency".into(),
        checksum_sha256: "a".repeat(64),
    };
    let environment = export_trait_environment(
        module,
        &report.typed_module,
        identity,
        "packages.external",
        TraitArtifactFingerprints {
            compiler: "fixture".into(),
            stdlib: "fixture".into(),
            source: "fixture".into(),
        },
    )
    .unwrap();
    let code = export_trait_code(&environment, &report.mir).unwrap();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "b".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Dependency".into(),
            package_id: environment.package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: environment.package.clone(),
            artifact_sha256: trait_artifact_sha256(&environment).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    lock.validate().unwrap();
    fs::write(
        root.join("environment.json"),
        environment.to_canonical_json().unwrap(),
    )
    .unwrap();
    fs::write(root.join("code.json"), code.to_canonical_json().unwrap()).unwrap();
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(
        root.join("main.reml"),
        "use package(Dependency).packages.external.External\n\
         fn main() -> Int64 { External.run(0) }",
    )
    .unwrap();
}
fn run(root: &Path, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--trait-lock",
            "lock.json",
            "--trait-artifact",
            "environment.json",
            "--trait-code-artifact",
            "code.json",
            "--emit-ast",
            "ast.json",
            "--emit-typed-ast",
            "typed.json",
            "--emit-mir",
            "mir.json",
            "--emit-typeck-debug",
            "debug.json",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .unwrap()
}
#[test]
fn packaged_io_borrow_tracks_which_tuple_field_leaves_the_scope() {
    let temporary = tempdir().unwrap();
    let root = temporary.path();
    let provider = PackageIdentity {
        name: "reader".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:reader".into(),
        checksum_sha256: "a".repeat(64),
    };
    fs::write(
        root.join("identity.json"),
        serde_json::to_vec(&provider).unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("provider.reml"),
        "module ReaderHelpers\npub fn pair(reader: Reader) -> (Reader, Int) = (reader, 42)\n",
    )
    .unwrap();
    let published = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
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
        published.status.success(),
        "{}",
        String::from_utf8_lossy(&published.stderr)
    );
    let artifact = reml_contracts::trait_environment::TraitEnvironmentArtifact::from_json(
        &fs::read(root.join("environment.json")).unwrap(),
    )
    .unwrap();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "b".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Dependency".into(),
            package_id: provider.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: provider,
            artifact_sha256: trait_artifact_sha256(&artifact).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    for (ty, selected) in [("Int", "count"), ("Reader", "borrowed")] {
        fs::write(
            root.join("main.reml"),
            format!(
                "use package(Dependency).ReaderHelpers.pair\n\
                 fn probe(path: Path) -> Result<{ty}, IoError> !{{io, io_blocking}} {{\n\
                   std.io.with_reader(path, |r| {{ let (borrowed, count) = pair(r); Ok({selected}) }})\n\
                 }}"
            ),
        )
        .unwrap();
        let output = run(root, &[]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.success(), ty == "Int", "{stdout}");
        assert_eq!(root.join("mir.json").exists(), ty == "Int");
        if ty == "Int" {
            fs::remove_file(root.join("mir.json")).unwrap();
        } else {
            assert!(
                stdout.contains("ownership.scoped_io.borrow_escape"),
                "{stdout}"
            );
        }
    }
}

#[test]
fn linked_dependency_functions_resolve_calls_and_have_final_allocation_seals() {
    let root = tempdir().unwrap();
    prepare(root.path());
    let output = run(root.path(), &[]);
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let code: Value =
        serde_json::from_slice(&fs::read(root.path().join("code.json")).unwrap()).unwrap();
    let mir: Value =
        serde_json::from_slice(&fs::read(root.path().join("mir.json")).unwrap()).unwrap();
    let functions = mir["functions"].as_array().unwrap();
    assert_eq!(functions.iter().filter(|f| f["name"] == "main").count(), 1);
    for dependency in code["module"]["functions"].as_array().unwrap() {
        assert!(functions.iter().any(|f| f["name"] == dependency["name"]));
    }
    for function in functions {
        let digest = reml_mir::mir_function_allocation_body_sha256(function).unwrap();
        assert_eq!(
            function["allocation_body_sha256"].as_str(),
            Some(digest.as_str())
        );
    }
    let calls = serde_json::to_string(&mir["qualified_calls"]).unwrap();
    assert!(calls.contains("pkg__"));
}

#[test]
fn locked_dependency_overlap_reports_both_implementations_before_publishing_mir() {
    let root = tempdir().unwrap();
    prepare(root.path());
    let local_impl = "use package(Dependency).packages.external.External\n\
        type Owned = new Int64\n\
        impl External<Owned> for Owned { fn run(value: Owned) -> Int64 = 7 }\n";
    for additional_source in [false, true] {
        let options = if additional_source {
            fs::write(
                root.path().join("providers.reml"),
                format!("module app.providers\n{local_impl}"),
            )
            .unwrap();
            fs::write(
                root.path().join("main.reml"),
                "module app.main\nfn main() -> Int64 = 42\n",
            )
            .unwrap();
            &["--source-module", "providers.reml"][..]
        } else {
            fs::write(
                root.path().join("main.reml"),
                format!("module app.main\n{local_impl}fn main() -> Int64 = 42\n"),
            )
            .unwrap();
            &[][..]
        };
        let output = run(root.path(), options);
        let report = String::from_utf8_lossy(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{report}");
        assert!(report.contains("typeclass.impl.overlap"), "{report}");
        assert!(
            report.contains("External<") && report.contains("Owned"),
            "{report}"
        );
        assert!(report.contains("packages.external::External"), "{report}");
        let local_module = if additional_source {
            "app.providers"
        } else {
            "app.main"
        };
        assert!(
            report.contains(&format!("{local_module}::External")),
            "{report}"
        );
        assert!(!root.path().join("mir.json").exists());
    }
}

#[test]
fn duplicate_and_environment_hash_fail_after_prior_ast_outputs() {
    for duplicate in [false, true] {
        let root = tempdir().unwrap();
        prepare(root.path());
        let options = if duplicate {
            vec!["--trait-code-artifact", "code.json"]
        } else {
            vec![]
        };
        if !duplicate {
            let mut code: Value =
                serde_json::from_slice(&fs::read(root.path().join("code.json")).unwrap()).unwrap();
            code["trait_environment_sha256"] = Value::String("f".repeat(64));
            fs::write(
                root.path().join("code.json"),
                serde_json::to_vec(&code).unwrap(),
            )
            .unwrap();
        }
        let output = run(root.path(), &options);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            error.contains(if duplicate {
                "duplicate trait code package"
            } else {
                "trait code environment hash mismatch"
            }),
            "{error}"
        );
        assert!(root.path().join("ast.json").exists());
        assert!(root.path().join("typed.json").exists());
        assert!(!root.path().join("mir.json").exists());
        assert!(!root.path().join("debug.json").exists());
    }
}
#[test]
fn parse_only_skips_code_reading_after_package_inference_is_skipped() {
    let root = tempdir().unwrap();
    prepare(root.path());
    fs::write(root.path().join("code.json"), b"not JSON").unwrap();
    let output = run(root.path(), &["--emit-diagnostics"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert!(!root.path().join("mir.json").exists());
}

#[test]
fn package_imports_link_same_named_public_functions_to_their_locked_definitions() {
    let root = tempdir().unwrap();
    let mut lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![],
        packages: vec![],
    };
    for (name, alias, checksum, value) in [("left", "Left", "a", 33), ("right", "Right", "b", 9)] {
        let mut source = format!(
            "module api\npub fn answer() -> Int = {value}\npub fn add(base: Int, extra: Int = 2) -> Int = base + extra\nfn hidden() -> Int = 100\npub fn with_private_default(value: Int = hidden()) -> Int = value\npub fn with_dependent_default(base: Int, extra: Int = base + 2) -> Int = extra\n"
        );
        if name == "left" {
            source.push_str(
                r#"
pub trait Score<T> { fn score(value: T) -> Int }
impl Score<Int> for Int { fn score(value: Int) -> Int = value + 2 }
impl Score<Str> for Str { fn score(value: Str) -> Int = 42 }
pub fn measure<T>(input: T, value: Int = Score.score(input)) -> Int where Score<T> = value
"#,
            );
        }
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let module = parsed.value.unwrap();
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert!(report.is_success(), "{:?}", report.violations);
        let identity = PackageIdentity {
            name: name.into(),
            resolved_version: "1.0.0".into(),
            source_identity: format!("path:{name}"),
            checksum_sha256: checksum.repeat(64),
        };
        let environment = export_trait_environment_with_source(
            &module,
            &report.typed_module,
            identity.clone(),
            "api",
            TraitArtifactFingerprints {
                compiler: "fixture".into(),
                stdlib: "fixture".into(),
                source: "fixture".into(),
            },
            &source,
        )
        .unwrap();
        let code = export_trait_code(&environment, &report.mir).unwrap();
        fs::write(
            root.path().join(format!("{name}.environment")),
            environment.to_canonical_json().unwrap(),
        )
        .unwrap();
        fs::write(
            root.path().join(format!("{name}.code")),
            code.to_canonical_json().unwrap(),
        )
        .unwrap();
        lock.direct_dependencies.push(ResolvedDependencyEdge {
            import_alias: alias.into(),
            package_id: identity.canonical_id(),
        });
        lock.packages.push(ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&environment).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        });
    }
    fs::write(
        root.path().join("lock.json"),
        serde_json::to_vec(&lock).unwrap(),
    )
    .unwrap();
    let run = |source: &str, output: &str, code: &[&str]| {
        fs::write(
            root.path().join("main.reml"),
            format!("module consumer\n{source}\n"),
        )
        .unwrap();
        Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
            .current_dir(root.path())
            .args([
                "--no-runtime-phase",
                "--output",
                "json",
                "--trait-lock",
                "lock.json",
                "--trait-artifact",
                "left.environment",
                "--trait-artifact",
                "right.environment",
                "--emit-mir",
                output,
            ])
            .args(code)
            .arg("main.reml")
            .output()
            .unwrap()
    };
    let consumer = concat!(
        "use package(Left).api.{answer as from_left, add}\n",
        "use package(Right).api as RightApi\n",
        "fn main() -> Int = add(base: from_left()) + RightApi.answer() - 2",
    );
    let code = [
        "--trait-code-artifact",
        "left.code",
        "--trait-code-artifact",
        "right.code",
    ];
    let output = run(consumer, "linked.mir", &code);
    assert!(output.status.success(), "{output:?}");
    let bytes = fs::read(root.path().join("linked.mir")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));

    fs::write(
        root.path().join("helper.reml"),
        concat!(
            "module local.helper\n",
            "use package(Right).api.answer as dependency_answer\n",
            "pub fn answer() -> Int = dependency_answer()\n",
        ),
    )
    .unwrap();
    let mut with_source = code.to_vec();
    with_source.extend(["--source-module", "helper.reml"]);
    let mixed = run(concat!(
        "use package.local.helper.answer as own\n",
        "use package(Left).api.answer as dependency\n",
        "use std.collections.list as List\n",
        "fn main() -> Int = if List.is_empty(List.singleton(1)) { 0 } else { own() + dependency() }",
    ), "mixed.mir", &with_source);
    assert!(mixed.status.success(), "{mixed:?}");
    let data = fs::read(root.path().join("mixed.mir")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&data).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));

    let output = run(
        "use package(Left).api.hidden\nfn main() -> Int = 0",
        "rejected.mir",
        &code,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stdout).contains("language.module.item_unresolved"));
    assert!(!root.path().join("rejected.mir").exists());

    let private_default = run(
        concat!(
            "use package(Left).api.{with_private_default, with_dependent_default}\n",
            "fn hidden() -> Int = 7\n",
            "fn main() -> Int = with_private_default() + with_private_default(value: 2) + with_dependent_default(40)",
        ),
        "private-default.mir",
        &code,
    );
    assert!(
        private_default.status.success(),
        "{}",
        String::from_utf8_lossy(&private_default.stderr)
    );
    let data = fs::read(root.path().join("private-default.mir")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&data).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("144"));

    let generic_default = run(
        concat!(
            "use package(Left).api.measure\n",
            "fn forward<T>(input: T) -> Int where Score<T> = measure(input)\n",
            "fn main() -> Int = forward(40) + measure(\"text\") - 42",
        ),
        "generic-default.mir",
        &code,
    );
    assert!(
        generic_default.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&generic_default.stdout),
        String::from_utf8_lossy(&generic_default.stderr),
    );
    let data = fs::read(root.path().join("generic-default.mir")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&data).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));

    let missing = run(consumer, "missing.mir", &code[..2]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("language.package.code_missing"));
    assert!(!root.path().join("missing.mir").exists());
}
