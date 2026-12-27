//! Checks CLI trait artifact generation, pair rejection, staging and rollback, and skipping unpublished artifacts.
use reml_contracts::trait_environment::{
    merge_trait_environments, trait_artifact_sha256, PackageIdentity, PackageResolutionLock,
    ResolvedDependencyEdge, ResolvedPackageNode, TraitCodeArtifact, TraitEnvironmentArtifact,
    PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

// `reml_runtime_core` calls the native fiber hook; link the runtime crate that provides it.
use reml_runtime as _;

fn prepare(root: &Path) {
    fs::write(root.join("main.reml"),"module exported\npub trait External<T> { fn run(value: T) -> i64; }\nfn dependency_answer() -> i64 { 42 }\nimpl<T> External<T> for T { fn run(value: T) -> i64 = dependency_answer() }").unwrap();
    let identity = PackageIdentity {
        name: "publication".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:publication".into(),
        checksum_sha256: "e".repeat(64),
    };
    fs::write(
        root.join("identity.json"),
        serde_json::to_vec(&identity).unwrap(),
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
            "--emit-trait-artifact",
            "environment.json",
            "--package-identity",
            "identity.json",
        ])
        .args(options)
        .arg("main.reml")
        .output()
        .expect("公開CLI")
}
fn failure(output: Output, marker: &str) {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(marker), "{text}");
}
fn no_temporaries(root: &Path) {
    for entry in fs::read_dir(root).unwrap() {
        assert!(!entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".reml-trait-artifact-"));
    }
}

#[test]
fn locked_reexport_preserves_returned_callable_contract() {
    let workspace = tempdir().unwrap();
    let root = workspace.path();
    prepare(root);
    fs::write(
        root.join("main.reml"),
        "module lib.api\npub use package.lib.factory.{make as create, typed}\n",
    )
    .unwrap();
    fs::write(
        root.join("factory.reml"),
        concat!(
            "module lib.factory\n",
            "fn log(value: int) -> int { let _ = println(\"callback\"); value }\n",
            "pub fn make<T>() -> fn(T) -> T !{} = value => value\n",
            "pub fn typed() -> fn(int) -> int !{} = log\n",
        ),
    )
    .unwrap();
    let output = run(
        root,
        &[
            "--source-module",
            "factory.reml",
            "--emit-trait-code-artifact",
            "code.json",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let mut environment =
        TraitEnvironmentArtifact::from_json(&fs::read(root.join("environment.json")).unwrap())
            .unwrap();
    let mut code =
        TraitCodeArtifact::from_json(&fs::read(root.join("code.json")).unwrap()).unwrap();
    let contracts = environment.returned_callables.as_ref().unwrap();
    assert_eq!(contracts.code_sha256, code.code_sha256);
    assert_eq!(contracts.functions.len(), 2);
    assert_eq!(contracts.functions[0].module_path, "lib.factory");
    assert!(contracts.functions[0].generalizable);
    assert!(contracts.functions[1].effects.contains("io"));

    let dependency = environment.package.clone();
    let mut lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "f".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Library".into(),
            package_id: dependency.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: dependency,
            artifact_sha256: trait_artifact_sha256(&environment).unwrap(),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let write_lock = |lock: &PackageResolutionLock| {
        fs::write(root.join("lock.json"), serde_json::to_vec(lock).unwrap()).unwrap();
    };
    write_lock(&lock);
    let consumer = |entry: &str| {
        fs::write(
            root.join("consumer.reml"),
            format!("module consumer\nuse package(Library).lib.api as Library\n{entry}"),
        )
        .unwrap();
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
                "--emit-mir",
                "consumer.mir.json",
                "consumer.reml",
            ])
            .output()
            .unwrap()
    };
    let inferred =
        "fn main() -> int !{} { let id = Library.create(); if id(true) then id(42) else 0 }";
    let with_io = "fn main() -> int !{io} { let callback = Library.typed(); callback(42) }";
    for entry in [
        inferred,
        with_io,
        "fn main() -> int !{} { let callback = Library.typed(); 42 }",
    ] {
        let output = consumer(entry);
        assert!(output.status.success(), "{output:?}");
        fs::remove_file(root.join("consumer.mir.json")).unwrap();
    }
    let output = consumer("fn main() -> int !{} { let callback = Library.typed(); callback(42) }");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("effects.contract.mismatch"),
        "{output:?}"
    );

    // 元の環境を名乗る、内容と自身のハッシュが一致する別のコードもリンクで拒否する。
    let module = serde_json::to_string(&code.module).unwrap();
    code.module = serde_json::from_str(&module.replace("\"callback\"", "\"changed\"")).unwrap();
    assert_ne!(code.compute_code_sha256().unwrap(), code.code_sha256);
    code.refresh_code_sha256().unwrap();
    fs::write(root.join("code.json"), code.to_canonical_json().unwrap()).unwrap();
    let output = consumer(inferred);
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("language.package.returned_callable_code_mismatch"),
        "{output:?}"
    );
    assert!(!root.join("consumer.mir.json").exists());

    // 旧形式には戻り値の契約がないので、利用側の効果上限や一般化の根拠には使えない。
    let published = merge_trait_environments(std::slice::from_ref(&environment)).unwrap();
    environment.returned_callables = None;
    let legacy = merge_trait_environments(std::slice::from_ref(&environment)).unwrap();
    assert_ne!(published.environment_sha256, legacy.environment_sha256);
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&environment).unwrap();
    write_lock(&lock);
    fs::write(
        root.join("environment.json"),
        environment.to_canonical_json().unwrap(),
    )
    .unwrap();
    code.trait_environment_sha256
        .clone_from(&lock.packages[0].artifact_sha256);
    fs::write(root.join("code.json"), code.to_canonical_json().unwrap()).unwrap();
    let output = consumer(with_io);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("effects.contract.unproven"),
        "{output:?}"
    );
    let output = consumer(inferred);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(!root.join("consumer.mir.json").exists());
}

#[test]
fn effect_bounds_use_the_completeness_of_package_functions_and_defaults() {
    let workspace = tempdir().unwrap();
    let root = workspace.path();
    prepare(root);
    fs::write(
        root.join("main.reml"),
        "module Provider\n\
         pub fn invoke(callback: fn() -> int) -> int = callback()\n\
         pub fn answer() -> int !{} = 42\n\
         pub fn choose(callback: fn() -> int, value: int = callback()) -> int = value\n\
         pub let ready = answer\n\
         pub let forwarded = invoke",
    )
    .unwrap();
    let output = run(root, &["--emit-trait-code-artifact", "code.json"]);
    assert!(output.status.success(), "{output:?}");
    let artifact =
        TraitEnvironmentArtifact::from_json(&fs::read(root.join("environment.json")).unwrap())
            .unwrap();
    let exported = |name: &str| {
        artifact
            .public_functions
            .iter()
            .find(|function| function.name == name)
            .unwrap()
    };
    assert_eq!(exported("invoke").effects_complete, Some(false));
    assert_eq!(exported("answer").effects_complete, Some(true));
    assert!(exported("answer").call_effects.as_ref().unwrap().complete);
    assert!(exported("answer")
        .call_effects
        .as_ref()
        .unwrap()
        .effects
        .is_empty());
    assert_eq!(exported("choose").effects_complete, Some(true));
    assert_eq!(
        exported("choose").default_effects_complete.get(&1),
        Some(&false)
    );
    let exported_value = |name: &str| {
        artifact
            .public_values
            .iter()
            .find(|value| value.name == name)
            .unwrap()
    };
    assert_eq!(exported_value("ready").effects_complete, Some(true));
    assert_eq!(exported_value("forwarded").effects_complete, Some(false));
    assert!(
        !exported_value("forwarded")
            .call_effects
            .as_ref()
            .unwrap()
            .complete
    );

    let validate_consumer = |entry: &str, environment: &str, require_code: bool| {
        let source = format!("module Consumer\nuse package(Provider).Provider.{{invoke, answer, choose, ready, forwarded}}\n{entry}");
        fs::write(root.join("consumer.reml"), source).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml_frontend"));
        command.current_dir(root).args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--trait-lock",
            "lock.json",
            "--trait-artifact",
            environment,
        ]);
        if require_code {
            command.args([
                "--trait-code-artifact",
                "code.json",
                "--emit-mir",
                "consumer.mir.json",
            ]);
        }
        command.arg("consumer.reml").output().unwrap()
    };
    let dependency = &artifact.package;
    let mut lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "f".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Provider".into(),
            package_id: dependency.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: dependency.clone(),
            artifact_sha256: trait_artifact_sha256(&artifact).unwrap(),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    for entry in [
        "fn main() -> int !{} = invoke(() => 42)",
        "fn main() -> int !{} = choose(() => 42)",
        "fn main() -> int !{} = forwarded(() => 42)",
    ] {
        let output = validate_consumer(entry, "environment.json", true);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("effects.contract.unproven"),
            "{output:?}"
        );
        assert!(!root.join("consumer.mir.json").exists());
    }
    let output = validate_consumer(
        "fn main() -> int !{} = choose(() => 0, value: ready() + answer() - 42)",
        "environment.json",
        true,
    );
    assert!(output.status.success(), "{output:?}");
    assert!(root.join("consumer.mir.json").is_file());

    let mut conflicting = artifact.clone();
    conflicting
        .public_functions
        .iter_mut()
        .find(|function| function.name == "answer")
        .unwrap()
        .call_effects
        .as_mut()
        .unwrap()
        .effects
        .push("io".into());
    fs::write(
        root.join("conflicting.json"),
        serde_json::to_vec(&conflicting).unwrap(),
    )
    .unwrap();
    let output = validate_consumer("fn main() -> int !{} = answer()", "conflicting.json", false);
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("typeclass.artifact.effect_row_mismatch"),
        "{output:?}"
    );

    let mut legacy = artifact;
    for function in &mut legacy.public_functions {
        function.call_effects = None;
    }
    for value in &mut legacy.public_values {
        value.call_effects = None;
    }
    let recoverable = legacy.to_canonical_json().unwrap();
    let decoded = TraitEnvironmentArtifact::from_json(&recoverable).unwrap();
    assert_eq!(decoded.to_canonical_json().unwrap(), recoverable);
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&decoded).unwrap();
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(root.join("recoverable.json"), recoverable).unwrap();
    let output = validate_consumer(
        "fn main() -> int !{} = ready() + answer() - 42",
        "recoverable.json",
        false,
    );
    assert!(output.status.success(), "{output:?}");

    for function in &mut legacy.public_functions {
        function.effects_complete = None;
        function.default_effects_complete.clear();
    }
    for value in &mut legacy.public_values {
        value.effects_complete = None;
    }
    let legacy_bytes = legacy.to_canonical_json().unwrap();
    let decoded = TraitEnvironmentArtifact::from_json(&legacy_bytes).unwrap();
    assert_eq!(decoded.to_canonical_json().unwrap(), legacy_bytes);
    assert_ne!(
        trait_artifact_sha256(&decoded).unwrap(),
        lock.packages[0].artifact_sha256
    );
    fs::write(root.join("legacy.json"), legacy_bytes).unwrap();
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&decoded).unwrap();
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    let output = validate_consumer("fn main() -> int = answer()", "legacy.json", false);
    assert!(output.status.success(), "{output:?}");
    let output = validate_consumer("fn main() -> int !{} = answer()", "legacy.json", false);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("effects.contract.unproven"),
        "{output:?}"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("effects.artifact.rebuild"),
        "{output:?}"
    );
}

#[test]
fn provider_reexports_keep_the_original_api_and_type() {
    use reml_api_ids::StdApiId;

    let workspace = tempdir().unwrap();
    let root = workspace.path();
    let identity = |name: &str| PackageIdentity {
        name: name.into(),
        resolved_version: "1.0.0".into(),
        source_identity: format!("fixture:{name}"),
        checksum_sha256: "d".repeat(64),
    };
    let publish = |package: &PackageIdentity, source: &str, args: &[&str]| {
        fs::write(root.join("main.reml"), source).unwrap();
        fs::write(
            root.join("identity.json"),
            serde_json::to_vec(package).unwrap(),
        )
        .unwrap();
        let output = run(root, args);
        assert!(
            output.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let path = root.join("environment.json");
        let artifact = TraitEnvironmentArtifact::from_json(&fs::read(&path).unwrap()).unwrap();
        fs::rename(path, root.join(format!("{}.environment", package.name))).unwrap();
        artifact
    };
    let provider = identity("reml-official-math");
    let provider_id = provider.canonical_id();
    let provider_artifact = publish(&provider, "module Official.Math\n", &[]);
    let bridge = identity("bridge");
    let mut lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: bridge.clone(),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Math".into(),
            package_id: provider_id.clone(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: provider,
            artifact_sha256: trait_artifact_sha256(&provider_artifact).unwrap(),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let write_lock = |lock: &PackageResolutionLock| {
        fs::write(root.join("lock.json"), serde_json::to_vec(lock).unwrap()).unwrap();
    };
    write_lock(&lock);
    let exported = publish(
        &bridge,
        concat!(
            "module Bridge.Api\n",
            "pub use package(Math).official.math.{mean as average, StatsOptions as Options}\n",
            "pub fn marker(value: string = \"category::name\") -> string = value\n",
        ),
        &[
            "--trait-lock",
            "lock.json",
            "--trait-artifact",
            "reml-official-math.environment",
        ],
    );
    let [function] = exported.public_function_aliases.as_slice() else {
        panic!(
            "unexpected function aliases: {:?}",
            exported.public_function_aliases
        );
    };
    let [ty] = exported.public_type_aliases.as_slice() else {
        panic!(
            "unexpected type aliases: {:?}",
            exported.public_type_aliases
        );
    };
    assert_eq!(
        function.definition_package_id.as_deref(),
        Some(provider_id.as_str())
    );
    assert_eq!(
        ty.definition_package_id.as_deref(),
        Some(provider_id.as_str())
    );
    assert_eq!(
        (
            &*function.definition_module_path,
            &*function.definition_name
        ),
        ("official.math", "mean")
    );
    assert_eq!(
        (&*ty.definition_module_path, &*ty.definition_name),
        ("official.math", "StatsOptions")
    );
    assert!(exported.public_functions[0]
        .signature
        .contains("\"category::name\""));

    lock.root = identity("consumer");
    lock.direct_dependencies = vec![ResolvedDependencyEdge {
        import_alias: "Bridge".into(),
        package_id: bridge.canonical_id(),
    }];
    lock.packages.push(ResolvedPackageNode {
        identity: bridge,
        artifact_sha256: trait_artifact_sha256(&exported).unwrap(),
        dependencies: vec![provider_id.clone()],
        reexported_packages: vec![provider_id],
    });
    write_lock(&lock);
    let consume = |source: &str| {
        fs::write(root.join("consumer.reml"), source).unwrap();
        Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
            .current_dir(root)
            .args([
                "--output",
                "json",
                "--trait-lock",
                "lock.json",
                "--trait-artifact",
                "reml-official-math.environment",
                "--trait-artifact",
                "bridge.environment",
                "--emit-mir",
                "consumer.mir",
                "consumer.reml",
            ])
            .output()
            .unwrap()
    };
    let output = consume(concat!(
        "module Consumer.Entry\n",
        "use package(Bridge).Bridge.Api as Stats\n",
        "fn call(values: Array<float>, opts: Stats.Options) = Stats.average(values, opts)\n"
    ));
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let mir: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("consumer.mir")).unwrap()).unwrap();
    let expected = StdApiId::from_canonical_path("official.math.mean");
    assert!(mir["functions"].as_array().unwrap().iter().any(|function| {
        function["exprs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|expr| expr["std_api_id"].as_u64() == Some(expected.0))
    }));
    fs::remove_file(root.join("consumer.mir")).unwrap();
    let hidden =
        consume("module Consumer.Entry\nuse package(Bridge).Bridge.Api.variance\nfn main() = 0\n");
    assert_eq!(hidden.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&hidden.stdout).contains("language.module.item_unresolved"));
    assert!(!root.join("consumer.mir").exists());
}

#[test]
fn published_builtin_aliases_resolve_without_dependency_code() {
    use reml_api_ids::StdApiId;
    use reml_contracts::trait_environment::BUILTIN_DEFINITION_PACKAGE;

    let workspace = tempdir().unwrap();
    let root = workspace.path();
    prepare(root);
    fs::write(
        root.join("main.reml"),
        concat!(
            "module Bridge.Api\n",
            "pub use std.io.{println as announce}\n",
            "pub use std.interop.resource.{OwnedHandle as Handle}\n",
        ),
    )
    .unwrap();
    let output = run(root, &[]);
    assert!(output.status.success(), "{output:?}");
    let bytes = fs::read(root.join("environment.json")).unwrap();
    let artifact = TraitEnvironmentArtifact::from_json(&bytes).unwrap();
    assert_eq!(artifact.to_canonical_json().unwrap(), bytes);
    assert!(artifact.dependency_package_identities.is_empty());
    assert!(artifact.public_functions.is_empty());
    let [function] = artifact.public_function_aliases.as_slice() else {
        panic!("{:?}", artifact.public_function_aliases);
    };
    let [ty] = artifact.public_type_aliases.as_slice() else {
        panic!("{:?}", artifact.public_type_aliases);
    };
    for (alias, origin) in [
        (function, "std.io.println"),
        (ty, "std.interop.resource.OwnedHandle"),
    ] {
        assert_eq!(
            alias.definition_package_id.as_deref(),
            Some(BUILTIN_DEFINITION_PACKAGE)
        );
        assert_eq!(alias.definition_path(), origin);
    }
    let mut invalid = artifact.clone();
    invalid.public_function_aliases[0].definition_module_path = "official.io".into();
    assert!(invalid.validate().is_err());
    invalid.public_function_aliases[0].definition_name = "OwnedHandle".into();
    invalid.public_function_aliases[0].definition_module_path = "std.interop.resource".into();
    assert!(invalid.validate().is_err());

    let mut lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Bridge".into(),
            package_id: artifact.package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            artifact_sha256: trait_artifact_sha256(&artifact).unwrap(),
            identity: artifact.package,
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(
        root.join("consumer.reml"),
        concat!(
            "module Consumer.Entry\n",
            "use package(Bridge).Bridge.Api.{announce as notify, Handle}\n",
            "use package(Bridge).Bridge.Api as Api\n",
            "fn same(value: Handle<int>) -> Api.Handle<int> = value\n",
            "fn main() -> int {\n",
            "  let _ = notify(\"ready\")\n",
            "  let _ = Api.announce(\"ready\")\n",
            "  42\n",
            "}\n",
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--trait-lock",
            "lock.json",
            "--trait-artifact",
            "environment.json",
            "--emit-mir",
            "consumer.mir",
            "consumer.reml",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let mir: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("consumer.mir")).unwrap()).unwrap();
    let functions = mir["functions"].as_array().unwrap();
    let main = functions
        .iter()
        .find(|item| item["name"] == "main")
        .unwrap();
    let same = functions
        .iter()
        .find(|item| item["name"] == "same")
        .unwrap();
    let expected = StdApiId::from_canonical_path("std.io.println").0;
    assert!(
        main["exprs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|expr| { expr["std_api_id"] == expected })
            .count()
            >= 2
    );
    assert_eq!(
        main["call_effects"],
        serde_json::json!({"effects": ["io"], "complete": true})
    );
    assert_eq!(
        same["params"][0]["ty"],
        "std.interop.resource.OwnedHandle<i64>"
    );

    invalid.public_function_aliases[0].definition_module_path = "std.io".into();
    invalid.public_function_aliases[0].definition_name = "unregistered".into();
    lock.packages[0].artifact_sha256 = trait_artifact_sha256(&invalid).unwrap();
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    fs::write(
        root.join("invalid.json"),
        invalid.to_canonical_json().unwrap(),
    )
    .unwrap();
    fs::write(
        root.join("unused.reml"),
        "module Consumer.Entry\nfn main() = 0\n",
    )
    .unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root)
        .args([
            "--no-runtime-phase",
            "--output",
            "json",
            "--trait-lock",
            "lock.json",
            "--trait-artifact",
            "invalid.json",
            "--emit-mir",
            "rejected.mir",
            "unused.reml",
        ])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("std.io.unregistered"),
        "{rejected:?}"
    );
    assert!(!root.join("rejected.mir").exists());
}

#[test]
fn environment_and_optional_code_are_canonical_and_bound_to_each_other() {
    for with_code in [false, true] {
        let root = tempdir().unwrap();
        prepare(root.path());
        let options = if with_code {
            vec!["--emit-trait-code-artifact", "code.json"]
        } else {
            vec![]
        };
        let output = run(root.path(), &options);
        assert!(
            output.status.success(),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = fs::read(root.path().join("environment.json")).unwrap();
        let environment = TraitEnvironmentArtifact::from_json(&bytes).unwrap();
        assert_eq!(environment.to_canonical_json().unwrap(), bytes);
        assert_eq!(environment.package.name, "publication");
        assert_eq!(environment.traits[0].identity.module_path, "exported");
        if with_code {
            let bytes = fs::read(root.path().join("code.json")).unwrap();
            let code = TraitCodeArtifact::from_json(&bytes).unwrap();
            assert_eq!(code.to_canonical_json().unwrap(), bytes);
            assert_eq!(
                code.trait_environment_sha256,
                reml_contracts::trait_environment::trait_artifact_sha256(&environment).unwrap()
            );
        } else {
            assert!(!root.path().join("code.json").exists());
        }
        no_temporaries(root.path());
    }
}
#[test]
fn existing_environment_or_code_is_preserved_and_equal_paths_are_rejected() {
    for (protected, options, marker) in [
        (
            "environment.json",
            vec!["--emit-trait-code-artifact", "code.json"],
            "trait artifact output already exists",
        ),
        (
            "code.json",
            vec!["--emit-trait-code-artifact", "code.json"],
            "trait code output already exists",
        ),
        (
            "",
            vec!["--emit-trait-code-artifact", "environment.json"],
            "output paths must differ",
        ),
    ] {
        let root = tempdir().unwrap();
        prepare(root.path());
        if !protected.is_empty() {
            fs::write(root.path().join(protected), b"protected").unwrap();
        }
        failure(run(root.path(), &options), marker);
        if !protected.is_empty() {
            assert_eq!(fs::read(root.path().join(protected)).unwrap(), b"protected");
        }
        if protected != "environment.json" {
            assert!(!root.path().join("environment.json").exists());
        }
        no_temporaries(root.path());
    }
}
#[test]
fn code_stage_failure_leaves_environment_unpublished_and_cleans_temp() {
    let root = tempdir().unwrap();
    prepare(root.path());
    failure(
        run(
            root.path(),
            &["--emit-trait-code-artifact", "absent-parent/code.json"],
        ),
        "NotFound",
    );
    assert!(!root.path().join("environment.json").exists());
    no_temporaries(root.path());
}
#[test]
fn code_publish_alias_collision_rolls_back_environment() {
    let root = tempdir().unwrap();
    prepare(root.path());
    fs::create_dir(root.path().join("nested")).unwrap();
    failure(
        run(
            root.path(),
            &["--emit-trait-code-artifact", "nested/../environment.json"],
        ),
        "transaction rolled back after code publish failure",
    );
    assert!(!root.path().join("environment.json").exists());
    no_temporaries(root.path());
}
#[test]
fn parse_only_skips_identity_read_and_publication() {
    let root = tempdir().unwrap();
    prepare(root.path());
    fs::write(root.path().join("identity.json"), b"not JSON").unwrap();
    let output = run(
        root.path(),
        &[
            "--emit-diagnostics",
            "--emit-trait-code-artifact",
            "code.json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(!root.path().join("environment.json").exists());
    assert!(!root.path().join("code.json").exists());
    no_temporaries(root.path());
}

#[test]
fn published_async_default_keeps_effects_separate() {
    let root = tempdir().unwrap();
    prepare(root.path());
    fs::write(
        root.path().join("main.reml"),
        r#"module exported
fn seed() -> int !{io} {
  let _ = println("default")
  42
}
pub async fn task(value: int = seed()) -> int = value
pub fn wait(value: Future<int>) -> int = await value
"#,
    )
    .unwrap();
    let output = run(root.path(), &["--emit-trait-code-artifact", "code.json"]);
    assert!(output.status.success(), "{output:?}");
    let environment = TraitEnvironmentArtifact::from_json(
        &fs::read(root.path().join("environment.json")).unwrap(),
    )
    .unwrap();
    let function = environment
        .public_functions
        .iter()
        .find(|function| function.name == "task")
        .unwrap();
    assert_eq!(function.signature, "async fn task(value: int) -> int");
    assert_eq!(function.effects, ["mem"]);
    let future = function
        .future_effects
        .as_ref()
        .expect("Future effect contract");
    assert_eq!(
        future.result,
        Some(reml_analysis_model::effect_row::FutureEffectRow::default())
    );
    assert_eq!(function.default_effects[&0], ["io"]);
    let wait = environment
        .public_functions
        .iter()
        .find(|function| function.name == "wait")
        .unwrap();
    assert_eq!(wait.effects, ["scheduler"]);
    assert_eq!(
        wait.future_effects
            .as_ref()
            .and_then(|future| future.invoked.as_ref())
            .map(|row| row.parameters.iter().copied().collect::<Vec<_>>()),
        Some(vec![0])
    );
    let code: serde_json::Value =
        serde_json::from_slice(&fs::read(root.path().join("code.json")).unwrap()).unwrap();
    let functions = code["module"]["functions"].as_array().unwrap();
    assert!(functions.iter().any(|function| {
        function["name"]
            .as_str()
            .is_some_and(|name| name.ends_with("__task$default$0"))
    }));
}

#[test]
fn published_source_set_keeps_module_identity_and_defaults() {
    let root = tempdir().unwrap();
    prepare(root.path());
    fs::write(
        root.path().join("main.reml"),
        concat!(
            "module lib.alpha\n",
            "pub use package.lib.beta.{answer as other, value as other_value}\n",
            "pub use package.lib.rules.Score as Rating\n",
            "let seed = 33\npub const value: int = seed\n",
            "pub fn answer() -> int = internal()\nfn internal() -> int = seed\n",
        ),
    )
    .unwrap();
    fs::write(
        root.path().join("rules.reml"),
        concat!(
            "module lib.rules\n",
            "fn offset_seed() -> int = 2\n",
            "pub trait Score<T> {\n",
            "  fn score(points value: T) -> int\n",
            "  fn offset(self, by value: int, extra: int = value + offset_seed()) -> int\n",
            "}\n",
        ),
    )
    .unwrap();
    fs::write(
        root.path().join("beta.reml"),
        concat!(
            "module lib.beta\nuse package.lib.rules as Rules\n",
            "impl Rules.Score<int> for int {\n",
            "  fn score(value: int) -> int = value + 42\n",
            "  fn offset(self, delta: int, extra: int) -> int = self + delta + extra\n",
            "}\n",
            "impl Rules.Score<string> for string {\n",
            "  fn score(value: string) -> int = 1\n",
            "  fn offset(self, delta: int, extra: int) -> int = delta + extra\n",
            "}\n",
            "let seed = 9\npub let value = seed\npub let pair = (seed, seed)\npub let nothing = None\n",
            "pub fn answer(value: int = 2) -> int = internal(value)\n",
            "pub fn point({x, y}: {x: int, y: int}, weight offset: int = 0, total: int = x + y + offset) -> int = total\n",
            "pub fn scored<T>(value: T, result: int = Rules.Score.score(points: value)) ",
            "-> int where T: Rules.Score = result\n",
            "fn internal(value: int) -> int = value + seed - 2\n",
        ),
    )
    .unwrap();
    let output = run(
        root.path(),
        &[
            "--source-module",
            "beta.reml",
            "--source-module",
            "rules.reml",
            "--emit-trait-code-artifact",
            "code.json",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let environment = TraitEnvironmentArtifact::from_json(
        &fs::read(root.path().join("environment.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        environment
            .public_functions
            .iter()
            .map(|function| (
                function.module_path.as_str(),
                function.name.as_str(),
                function.code_name(),
            ))
            .collect::<Vec<_>>(),
        [
            ("lib.alpha", "answer", "root.lib.alpha.answer"),
            ("lib.beta", "answer", "root.lib.beta.answer"),
            ("lib.beta", "point", "root.lib.beta.point"),
            ("lib.beta", "scored", "root.lib.beta.scored"),
        ]
    );
    assert!(environment.public_functions[1]
        .signature
        .contains("value: int = 2"));
    let point = &environment.public_functions[2];
    assert!(point.signature.contains("_: {x: int, y: int}"));
    assert!(point.signature.contains("weight offset: int = 0"));
    assert_eq!(point.default_inputs[&2], [0, 1]);
    let scored = &environment.public_functions[3];
    assert!(scored.signature.contains("where T: Rules.Score"));
    let score = &scored.trait_bindings["Rules::Score"];
    assert_eq!(score.module_path, "lib.rules");
    assert_eq!(environment.public_trait_aliases[0].definition_name, "Score");
    assert!(environment.traits.iter().any(|declaration| {
        declaration.identity.declaration_name == "Score"
            && declaration
                .items
                .iter()
                .any(|item| item.signature.contains("points value: $t0"))
    }));
    let offset = environment
        .traits
        .iter()
        .flat_map(|declaration| &declaration.items)
        .find(|item| item.name == "offset")
        .expect("公開トレイトのメソッド");
    assert_eq!(offset.parameter_defaults[&2].inputs, [1]);
    assert!(!offset.signature.contains("offset_seed"));
    assert_eq!(environment.impls.len(), 2);
    assert!(environment
        .impls
        .iter()
        .all(|implementation| &implementation.trait_identity == score));
    assert_eq!(
        environment
            .public_values
            .iter()
            .map(|value| (
                value.module_path.as_str(),
                value.name.as_str(),
                value.type_annotation.as_str(),
                value.code_name(),
            ))
            .collect::<Vec<_>>(),
        [
            ("lib.alpha", "value", "Int", "root.lib.alpha.value"),
            (
                "lib.beta",
                "nothing",
                "Option<__ValueType0>",
                "root.lib.beta.nothing"
            ),
            ("lib.beta", "pair", "(Int, Int)", "root.lib.beta.pair"),
            ("lib.beta", "value", "Int", "root.lib.beta.value"),
        ],
    );
    let [value_alias] = environment.public_value_aliases.as_slice() else {
        panic!("公開値の再公開名が一つ必要です");
    };
    assert_eq!(
        (&*value_alias.module_path, &*value_alias.name),
        ("lib.alpha", "other_value")
    );
    assert_eq!(
        (
            &*value_alias.definition_module_path,
            &*value_alias.definition_name
        ),
        ("lib.beta", "value")
    );
    let [alias] = environment.public_function_aliases.as_slice() else {
        panic!(
            "expected one re-export: {:?}",
            environment.public_function_aliases
        );
    };
    assert_eq!((&*alias.module_path, &*alias.name), ("lib.alpha", "other"));
    assert_eq!(
        (&*alias.definition_module_path, &*alias.definition_name),
        ("lib.beta", "answer")
    );
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Provider".into(),
            package_id: environment.package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: environment.package.clone(),
            artifact_sha256: trait_artifact_sha256(&environment).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    fs::write(
        root.path().join("lock.json"),
        serde_json::to_vec(&lock).unwrap(),
    )
    .unwrap();
    fs::write(
        root.path().join("consumer.reml"),
        concat!(
            "module consumer\n",
            "use package(Provider).lib.{alpha.{answer as first, other as second, value as imported, other_value, Rating as Evidence}, beta as Beta}\n",
            "let combined = imported + other_value\n",
            "fn tuple() -> (int, int) = Beta.pair\n",
            "fn int_option() -> Option<int> = Beta.nothing\n",
            "fn bool_option() -> Option<bool> = Beta.nothing\n",
            "fn shadow(imported: int) -> int = imported\n",
            "fn score<T>(input: T) -> int where T: Evidence = Beta.scored(input)\n",
            "fn score_direct(input: int) -> int = Evidence.score(points: input)\n",
            "fn offset(input: int) -> int = input.offset(by: 10)\n",
            "fn main() -> int = combined + first() + second(value: 2) + Beta.answer() - shadow(51) + score(0) - score_direct(0) + 42 - Beta.scored(\"text\") - 41 + Beta.point({x: 5, y: -5}, weight: 0) + offset(20) - 42\n",
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(root.path())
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
            "--emit-mir",
            "consumer.mir",
            "--emit-typed-ast",
            "consumer.typed.json",
            "consumer.reml",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let typed = fs::read_to_string(root.path().join("consumer.typed.json")).unwrap();
    assert_eq!(typed.matches("::lib.beta::answer").count(), 2);
    let bytes = fs::read(root.path().join("consumer.mir")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn locked_publication_keeps_reexports_and_dependency_initializers() {
    let root = tempdir().unwrap();
    let root = root.path();
    prepare(root);
    fs::write(
        root.join("main.reml"),
        concat!(
            "module base.api\n",
            "pub const seed: int = 40\n",
            "pub fn finish(offset: int = 2) -> int = seed + offset\n",
            "pub enum Signal = Ready(int) | Empty\n",
            "pub enum Generic<T> = Carry(T) | Absent\n",
            "type Hidden = new int\n",
            "pub fn generic_value() -> Generic<int> = Generic.Carry(0)\n",
        ),
    )
    .unwrap();
    let output = run(root, &["--emit-trait-code-artifact", "provider.code"]);
    assert!(output.status.success(), "{output:?}");
    fs::rename(
        root.join("environment.json"),
        root.join("provider.environment"),
    )
    .unwrap();
    let provider =
        TraitEnvironmentArtifact::from_json(&fs::read(root.join("provider.environment")).unwrap())
            .unwrap();
    let provider_id = provider.package.canonical_id();
    let provider_code =
        TraitCodeArtifact::from_json(&fs::read(root.join("provider.code")).unwrap()).unwrap();
    let generic = provider_code.module["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| {
            function["name"]
                .as_str()
                .is_some_and(|name| name.ends_with("__generic_value"))
        })
        .unwrap();
    let name = generic["return_type"]
        .as_str()
        .unwrap()
        .split('<')
        .next()
        .unwrap();
    let constructor = format!("{name}::Carry");
    assert!(generic["exprs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|expr| expr["kind"]["ident"]["name"].as_str() == Some(constructor.as_str())));
    let provider_node = ResolvedPackageNode {
        identity: provider.package.clone(),
        artifact_sha256: trait_artifact_sha256(&provider).unwrap(),
        dependencies: Vec::new(),
        reexported_packages: Vec::new(),
    };
    let bridge = PackageIdentity {
        name: "bridge".into(),
        source_identity: "path:bridge".into(),
        checksum_sha256: "b".repeat(64),
        ..provider.package.clone()
    };
    let mut lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: bridge.clone(),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Provider".into(),
            package_id: provider_id.clone(),
        }],
        packages: vec![provider_node],
    };
    fs::write(
        root.join("main.reml"),
        concat!(
            "module facade\n",
            "pub use package(Provider).base.api.{seed as start, finish as complete, Signal as Transferred, Generic, generic_value}\n",
            "use package(Provider).base.api.Signal as LocalSignal\n",
            "pub type Output = LocalSignal\n",
            "pub let total = start + 2\n",
            "pub fn transfer(value: LocalSignal) -> Output = value\n",
        ),
    )
    .unwrap();
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    let options = [
        "--trait-lock",
        "lock.json",
        "--trait-artifact",
        "provider.environment",
        "--emit-trait-code-artifact",
        "bridge.code",
    ];
    failure(
        run(root, &options),
        "language.package.publication_identity_mismatch",
    );
    assert!(!root.join("bridge.code").exists());
    assert!(!root.join("environment.json").exists());
    fs::write(
        root.join("identity.json"),
        serde_json::to_vec(&bridge).unwrap(),
    )
    .unwrap();
    let output = run(root, &options);
    assert!(output.status.success(), "{output:?}");
    let artifact =
        TraitEnvironmentArtifact::from_json(&fs::read(root.join("environment.json")).unwrap())
            .unwrap();
    assert_eq!(
        artifact.dependency_package_identities,
        [provider_id.clone()]
    );
    assert_eq!(
        artifact.public_function_aliases[0]
            .definition_package_id
            .as_deref(),
        Some(provider_id.as_str())
    );
    assert_eq!(
        artifact.public_value_aliases[0]
            .definition_package_id
            .as_deref(),
        Some(provider_id.as_str())
    );
    let code = TraitCodeArtifact::from_json(&fs::read(root.join("bridge.code")).unwrap()).unwrap();
    assert_eq!(
        artifact.public_type_aliases[0]
            .definition_package_id
            .as_deref(),
        Some(provider_id.as_str())
    );
    assert_eq!(
        code.required_package_code
            .values()
            .map(|reference| reference.package_id.as_str())
            .collect::<Vec<_>>(),
        [provider_id.as_str()]
    );
    lock.packages.push(ResolvedPackageNode {
        identity: bridge.clone(),
        artifact_sha256: trait_artifact_sha256(&artifact).unwrap(),
        dependencies: vec![provider_id.clone()],
        reexported_packages: vec![provider_id],
    });
    lock.root = PackageIdentity {
        name: "consumer".into(),
        source_identity: "path:consumer".into(),
        checksum_sha256: "c".repeat(64),
        ..bridge.clone()
    };
    lock.direct_dependencies = vec![ResolvedDependencyEdge {
        import_alias: "Bridge".into(),
        package_id: bridge.canonical_id(),
    }];
    fs::write(root.join("lock.json"), serde_json::to_vec(&lock).unwrap()).unwrap();
    let consumer = |source: &str, code: &[&str]| {
        fs::write(root.join("consumer.reml"), source).unwrap();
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
                "--trait-artifact",
                "provider.environment",
                "--trait-code-artifact",
                "bridge.code",
                "--emit-mir",
                "consumer.mir",
            ])
            .args(code)
            .arg("consumer.reml")
            .output()
            .unwrap()
    };
    failure(
        consumer(
            concat!(
                "module consumer\nuse package(Bridge).facade.total\n",
                "fn main() -> int = total\n"
            ),
            &[],
        ),
        "language.package.code_missing",
    );
    assert!(!root.join("consumer.mir").exists());
    let hidden = format!("{}.Hidden", name.strip_suffix(".Generic").unwrap());
    let hidden_source = format!(
        "module consumer\nfn leak(value: {hidden}) -> {hidden} = value\nfn main() -> int = 42\n"
    );
    let unexposed = consumer(&hidden_source, &["--trait-code-artifact", "provider.code"]);
    assert!(!unexposed.status.success(), "{unexposed:?}");
    assert!(String::from_utf8_lossy(&unexposed.stdout).contains("type.unresolved_ident"));
    assert!(!root.join("consumer.mir").exists());
    let output = consumer(concat!("module consumer\nuse package(Bridge).facade as BridgeApi\n",
        "fn main() -> int {\n",
        "  let x: BridgeApi.Output = BridgeApi.transfer(BridgeApi.Transferred.Ready(BridgeApi.start))\n",
        "  let seed = match x with | BridgeApi.Transferred.Ready(n) -> n | BridgeApi.Transferred.Empty -> 0\n",
        "  let offset = match BridgeApi.generic_value() with | BridgeApi.Generic.Carry(n) -> n | BridgeApi.Generic.Absent -> 1\n",
        "  if BridgeApi.total == BridgeApi.complete() { seed + 2 + offset } else { 0 }\n",
        "}\n"),
        &["--trait-code-artifact", "provider.code"]);
    assert!(output.status.success(), "{output:?}");
    let bytes = fs::read(root.join("consumer.mir")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}
