use serde::Deserialize;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

#[derive(Debug, Deserialize)]
struct Metadata {
    packages: Vec<Package>,
}

#[derive(Debug, Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Package {
    manifest_path: PathBuf,
    targets: Vec<Target>,
    name: String,
    dependencies: Vec<Dependency>,
}

#[derive(Clone, Debug, Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
}

pub(crate) use library_layers::check_executables;

pub fn run() -> Result<(), Box<dyn Error>> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("dev/xtask must be two levels below the repository root")?;

    for required in [
        "tools/bindgen/Cargo.toml",
        "dev/xtask/Cargo.toml",
        "compiler/text-core/Cargo.toml",
        "runtime/core/Cargo.toml",
        "compiler/mir/src/lib.rs",
        "compiler/driver/src/lib.rs",
        "compiler/driver/routes/src/lib.rs",
        "compiler/backend/wasm/src/lib.rs",
        "tools/reml/Cargo.toml",
        "compiler/analysis/model/src/lib.rs",
        "compiler/contracts/ids/src/lib.rs",
        "tools/reml/src/cli/mod.rs",
        "compiler/execution/src/engines/mod.rs",
        "compiler/interpreter/src/prelink/mod.rs",
        "compiler/interpreter/src/value/frame.rs",
        "compiler/interpreter/src/eval/mod.rs",
        "compiler/interpreter/src/eval/named_operations/mod.rs",
        "compiler/interpreter/src/eval/resource.rs",
        "compiler/interpreter/src/operations/mod.rs",
        "compiler/interpreter/src/debug/mod.rs",
        "compiler/backend/llvm/src/codegen/ir.rs",
        "compiler/backend/llvm/src/codegen/builtin/mod.rs",
        "compiler/backend/llvm/src/codegen/value/mod.rs",
        "compiler/backend/llvm/src/codegen/inline_value.rs",
        "compiler/backend/llvm/src/integration.rs",
        "runtime/src/parse/ffi.rs",
        "runtime/src/parse/ffi/parser_handles.rs",
        "runtime/src/parse/ffi/runtime_plans.rs",
        "runtime/src/parse/ffi/callback_host.rs",
        "runtime/src/parse/ffi/stream_runtime.rs",
        "libraries/std/parse/plan/src/lib.rs",
        "libraries/std/parse/plan/src/model.rs",
        "libraries/std/parse/plan/src/verification.rs",
        "libraries/std/parse/plan/src/evaluator_dispatch.rs",
        "libraries/std/parse/plan/src/evaluator_control.rs",
        "libraries/std/parse/plan/src/callback.rs",
    ] {
        if !repository.join(required).is_file() {
            return Err(format!("required structure is missing: {required}").into());
        }
    }
    for removed in [
        concat!("compiler/", "ffi_bindgen"),
        concat!("compiler/", "xtask"),
    ] {
        if repository.join(removed).exists() {
            return Err(format!("retired tool path was recreated: {removed}").into());
        }
    }

    check_contract_owners(
        &fs::read_to_string(repository.join("compiler/contracts/src/lib.rs"))?,
        &fs::read_to_string(repository.join("compiler/contracts/ownership.md"))?,
    )?;
    research_inputs::check(repository)?;
    check_ffi_source_intake(repository)?;
    check_parse_ffi_source_intake(repository)?;
    check_named_operation_source_intake(repository)?;
    check_backend_source_intake(repository)?;
    check_parse_plan_source_intake(repository)?;
    check_cli_source_intake(repository)?;
    check_dependencies(repository)?;
    layers::check(repository)?;
    library_layers::check(repository)?;
    ci::check(repository)?;
    println!("structure-check: passed");
    Ok(())
}

mod ci;
mod layers;
mod library_layers;
mod research_inputs;

fn check_ffi_source_intake(repository: &Path) -> Result<(), Box<dyn Error>> {
    check_source_intake(
        repository,
        "runtime/ffi/src",
        "runtime/ffi/src",
        "runtime FFI",
    )
}

/// parse FFIの公開入口とprivate担当はruntime内のsourceだけを参照する。
fn check_parse_ffi_source_intake(repository: &Path) -> Result<(), Box<dyn Error>> {
    let root = repository.join("runtime/src");
    check_source_intake_file(
        repository,
        &root,
        &root.join("parse/ffi.rs"),
        "runtimeのparse FFI",
    )?;
    check_source_intake(
        repository,
        "runtime/src/parse/ffi",
        "runtime/src",
        "runtimeのparse FFI",
    )
}

/// 操作handlerはinterpreter内の担当だけを参照し、本体をincludeで取り込まない。
fn check_named_operation_source_intake(repository: &Path) -> Result<(), Box<dyn Error>> {
    check_source_intake(
        repository,
        "compiler/interpreter/src/eval/named_operations",
        "compiler/interpreter/src",
        "interpreterの操作handler",
    )
}

/// loweringとMIR検査の担当はbackend内のsourceだけを参照する。
fn check_backend_source_intake(repository: &Path) -> Result<(), Box<dyn Error>> {
    for directory in [
        "compiler/backend/llvm/src/codegen/builtin",
        "compiler/backend/llvm/src/codegen/value",
        "compiler/backend/llvm/src/codegen/inline_value",
        "compiler/backend/llvm/src/integration",
    ] {
        check_source_intake(
            repository,
            directory,
            "compiler/backend/llvm/src",
            "backendのlowering/MIR検査担当",
        )?;
    }
    Ok(())
}

/// planのmodelと評価担当はcrate内で接続し、engineの本体を取り込まない。
fn check_parse_plan_source_intake(repository: &Path) -> Result<(), Box<dyn Error>> {
    check_source_intake(
        repository,
        "libraries/std/parse/plan/src",
        "libraries/std/parse/plan/src",
        "parse-planのmodel/評価担当",
    )
}

/// CLIの公開入口とprivate担当はcrate内で接続し、本体を外部から取り込まない。
fn check_cli_source_intake(repository: &Path) -> Result<(), Box<dyn Error>> {
    for (owner, directory, crate_src, label) in [
        (
            "compiler/frontend/src/bin/reml_frontend.rs",
            "compiler/frontend/src/bin/reml_frontend",
            "compiler/frontend/src",
            "frontend CLI",
        ),
        (
            "tools/reml/src/cli/reml.rs",
            "tools/reml/src/cli/reml",
            "tools/reml/src",
            "execution CLI",
        ),
    ] {
        check_source_intake_file(
            repository,
            &repository.join(crate_src),
            &repository.join(owner),
            label,
        )?;
        check_source_intake(repository, directory, crate_src, label)?;
    }
    Ok(())
}

fn check_source_intake(
    repository: &Path,
    scan_directory: &str,
    crate_directory: &str,
    label: &str,
) -> Result<(), Box<dyn Error>> {
    let root = repository.join(crate_directory);
    let mut pending = vec![repository.join(scan_directory)];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().and_then(|value| value.to_str()) != Some("rs") {
                continue;
            }
            check_source_intake_file(repository, &root, &path, label)?;
        }
    }
    Ok(())
}

fn check_source_intake_file(
    repository: &Path,
    crate_src: &Path,
    path: &Path,
    label: &str,
) -> Result<(), Box<dyn Error>> {
    let source = fs::read_to_string(path)?;
    for module_path in rust_path_attributes(&source) {
        if external_module_path(crate_src, path, &module_path) {
            return Err(format!(
                "{label} imports source outside its crate: {} -> {module_path}",
                path.strip_prefix(repository).unwrap_or(path).display()
            )
            .into());
        }
    }
    if source.contains("include!(") {
        return Err(format!(
            "{label} source include is forbidden: {}",
            path.strip_prefix(repository).unwrap_or(path).display()
        )
        .into());
    }
    Ok(())
}

fn rust_path_attributes(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let rest = line.strip_prefix("#[path = \"")?;
            rest.strip_suffix("\"]").map(str::to_owned)
        })
        .collect()
}

fn external_module_path(crate_src: &Path, owner: &Path, module_path: &str) -> bool {
    let base = owner.parent().unwrap_or(crate_src);
    let mut normalized = PathBuf::new();
    for component in base.join(module_path).components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }
    !normalized.starts_with(crate_src)
}

fn check_contract_owners(source: &str, inventory: &str) -> Result<(), Box<dyn Error>> {
    for module in source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub mod ")?.strip_suffix(';'))
    {
        if !inventory.contains(&format!("`{module}`")) {
            return Err(
                format!("compiler/contracts/ownership.md に {module} の担当がありません").into(),
            );
        }
    }
    Ok(())
}

fn cargo_metadata(repository: &Path, manifest: &str) -> Result<Metadata, Box<dyn Error>> {
    Ok(serde_json::from_slice(&metadata_json(
        repository, manifest,
    )?)?)
}

fn metadata_json(repository: &Path, manifest: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let output = Command::new("cargo")
        .args([
            "metadata",
            "--offline",
            "--locked",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
            manifest,
        ])
        .current_dir(repository)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed for {manifest}: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output.stdout)
}

fn check_dependencies(repository: &Path) -> Result<(), Box<dyn Error>> {
    let standalone = [
        "reml_contracts",
        "reml_frontend",
        "reml_interpreter",
        "reml_execution",
        "reml-llvm-backend",
        "reml_runtime",
        "reml_runtime_ffi",
    ];
    let driver_forbidden = [
        "reml",
        "reml_execution",
        "reml_frontend",
        "reml_lsp",
        "reml_interpreter",
        "reml_runtime",
        "reml-llvm-backend",
    ];
    let rules = [
        (
            "compiler/driver/Cargo.toml",
            "reml_driver",
            driver_forbidden.as_slice(),
        ),
        (
            "compiler/driver/routes/Cargo.toml",
            "reml_execution_routes",
            driver_forbidden.as_slice(),
        ),
        (
            "compiler/backend/wasm/Cargo.toml",
            "reml_wasm_codegen",
            ["wasmtime", "reml_execution", "reml"].as_slice(),
        ),
        (
            "compiler/execution/Cargo.toml",
            "reml_execution",
            ["reml", "reml_frontend", "reml_lsp"].as_slice(),
        ),
        (
            "tools/reml/Cargo.toml",
            "reml",
            ["reml_frontend", "reml_lsp"].as_slice(),
        ),
        ("compiler/mir/Cargo.toml", "reml_mir", standalone.as_slice()),
        (
            "compiler/analysis/model/Cargo.toml",
            "reml_analysis_model",
            standalone.as_slice(),
        ),
        (
            "compiler/contracts/ids/Cargo.toml",
            "reml_api_ids",
            standalone.as_slice(),
        ),
        (
            "libraries/std/parse/plan/Cargo.toml",
            "reml_parse_plan",
            [
                "reml_runtime",
                "reml_runtime_ffi",
                "reml_frontend",
                "reml-llvm-backend",
                "reml_interpreter",
                "reml_execution",
            ]
            .as_slice(),
        ),
        (
            "runtime/Cargo.toml",
            "reml_runtime",
            [
                "reml_frontend",
                "reml-llvm-backend",
                "reml_interpreter",
                "reml_execution",
            ]
            .as_slice(),
        ),
        (
            "runtime/core/Cargo.toml",
            "reml_runtime_core",
            [
                "reml_runtime",
                "reml_runtime_ffi",
                "reml_frontend",
                "reml-llvm-backend",
            ]
            .as_slice(),
        ),
        (
            "compiler/text-core/Cargo.toml",
            "reml_text_core",
            [
                "reml_runtime",
                "reml_runtime_ffi",
                "reml_frontend",
                "reml-llvm-backend",
            ]
            .as_slice(),
        ),
        (
            "compiler/interpreter/Cargo.toml",
            "reml_interpreter",
            [
                "reml_runtime",
                "reml_runtime_ffi",
                "reml_frontend",
                "reml-llvm-backend",
            ]
            .as_slice(),
        ),
        (
            "compiler/backend/llvm/Cargo.toml",
            "reml-llvm-backend",
            ["reml_frontend"].as_slice(),
        ),
    ];
    for (manifest, package_name, forbidden) in rules {
        let metadata = cargo_metadata(repository, manifest)?;
        let package = metadata
            .packages
            .iter()
            .find(|package| package.name == package_name)
            .ok_or_else(|| format!("metadata package is missing: {package_name}"))?;
        let violations = dependency_violations(&package.dependencies, forbidden);
        if !violations.is_empty() {
            return Err(format!(
                "forbidden production dependency in {package_name}: {}",
                violations.into_iter().collect::<Vec<_>>().join(", ")
            )
            .into());
        }
    }
    Ok(())
}

fn dependency_violations(dependencies: &[Dependency], forbidden: &[&str]) -> BTreeSet<String> {
    dependencies
        .iter()
        .filter(|dependency| dependency.kind.as_deref() != Some("dev"))
        .filter(|dependency| forbidden.contains(&dependency.name.as_str()))
        .map(|dependency| dependency.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_contract_requires_its_own_inventory_entry() {
        let source = "pub mod execution;\npub mod execution_graph;";
        assert!(check_contract_owners(source, "`execution_graph`").is_err());
        assert!(check_contract_owners(source, "`execution`、`execution_graph`").is_ok());
    }

    #[test]
    fn external_path_is_rejected_but_internal_path_is_allowed() {
        let root = Path::new("repo/runtime/ffi/src");
        let owner = root.join("lib.rs");
        assert!(!external_module_path(root, &owner, "prelude/facade.rs"));
        assert!(external_module_path(root, &owner, "../../src/data.rs"));
    }

    #[test]
    fn 操作handlerの内部参照は許可し外部本体とincludeは拒否する() {
        // 実際のdirectory走査を通し、単なるpath helperの検査にしない。
        let repository = std::env::temp_dir().join(format!(
            "reml-structure-operation-intake-{}",
            std::process::id()
        ));
        let directory = repository.join("compiler/interpreter/src/eval/named_operations");
        fs::create_dir_all(&directory).unwrap();
        let owner = directory.join("mod.rs");
        fs::write(&owner, "#[path = \"../resource.rs\"]\nmod resource;\n").unwrap();
        check_named_operation_source_intake(&repository).unwrap();

        fs::write(
            &owner,
            "#[path = \"../../../../../runtime/src/lib.rs\"]\nmod runtime;\n",
        )
        .unwrap();
        let error = check_named_operation_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("imports source outside its crate"),
            "{error}"
        );
        assert!(error.contains("named_operations/mod.rs"), "{error}");

        fs::write(&owner, "include!(\"family.rs\");\n").unwrap();
        let error = check_named_operation_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(error.contains("source include is forbidden"), "{error}");
        fs::remove_dir_all(&repository).unwrap();
    }

    #[test]
    fn dependency_kind_distinguishes_dev_from_production() {
        let dependencies = vec![
            Dependency {
                name: "reml_frontend".into(),
                kind: Some("dev".into()),
            },
            Dependency {
                name: "reml_runtime".into(),
                kind: None,
            },
            Dependency {
                name: "reml_frontend".into(),
                kind: Some("build".into()),
            },
        ];
        assert_eq!(
            dependency_violations(&dependencies[..2], &["reml_frontend", "reml_runtime"]),
            BTreeSet::from(["reml_runtime".into()])
        );
        assert_eq!(
            dependency_violations(&dependencies, &["reml_frontend", "reml_runtime"]),
            BTreeSet::from(["reml_frontend".into(), "reml_runtime".into()])
        );
    }

    #[test]
    fn parse_ffiの公開入口と内部担当は外部本体とincludeを拒否する() {
        let repository = std::env::temp_dir().join(format!(
            "reml-structure-parse-ffi-intake-{}",
            std::process::id()
        ));
        let root = repository.join("runtime/src/parse");
        fs::create_dir_all(root.join("ffi/nested")).unwrap();
        let owner = root.join("ffi.rs");
        let internal = root.join("ffi/nested/host.rs");
        let allowed = "#[path = \"ffi/nested/host.rs\"]\nmod host;\nconst DATA: &str = include_str!(\"data.json\");\n";
        fs::write(&owner, allowed).unwrap();
        fs::write(&internal, "#[path = \"../../../lib.rs\"]\nmod runtime;\n").unwrap();
        check_parse_ffi_source_intake(&repository).unwrap();

        fs::write(
            &owner,
            "#[path = \"../../../frontend/src/lib.rs\"]\nmod frontend;\n",
        )
        .unwrap();
        let error = check_parse_ffi_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("imports source outside its crate"),
            "{error}"
        );
        assert!(error.contains("parse/ffi.rs"), "{error}");

        fs::write(&owner, allowed).unwrap();
        fs::write(
            &internal,
            "#[path = \"../../../../../frontend/src/lib.rs\"]\nmod frontend;\n",
        )
        .unwrap();
        let error = check_parse_ffi_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("imports source outside its crate"),
            "{error}"
        );
        assert!(error.contains("ffi/nested/host.rs"), "{error}");

        fs::write(&internal, "include!(\"body.rs\");\n").unwrap();
        let error = check_parse_ffi_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(error.contains("source include is forbidden"), "{error}");
        assert!(error.contains("ffi/nested/host.rs"), "{error}");
        fs::remove_dir_all(&repository).unwrap();
    }

    #[test]
    fn planの内部moduleとデータ参照を許可し外部本体とincludeを拒否する() {
        let repository =
            std::env::temp_dir().join(format!("reml-structure-plan-intake-{}", std::process::id()));
        let root = repository.join("libraries/std/parse/plan/src");
        fs::create_dir_all(root.join("internal")).unwrap();
        let owner = root.join("verification.rs");
        fs::write(
            &owner,
            "#[path = \"internal/types.rs\"]\nmod types;\nconst DATA: &str = include_str!(\"../data/contract.json\");\n",
        )
        .unwrap();
        fs::write(root.join("internal/types.rs"), "struct Value;\n").unwrap();
        check_parse_plan_source_intake(&repository).unwrap();

        fs::write(
            &owner,
            "#[path = \"../../syntax/src/parser/mod.rs\"]\nmod parser;\n",
        )
        .unwrap();
        let error = check_parse_plan_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("imports source outside its crate"),
            "{error}"
        );

        fs::write(&owner, "mod internal;\n").unwrap();
        fs::write(root.join("internal/types.rs"), "include!(\"body.rs\");\n").unwrap();
        let error = check_parse_plan_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(error.contains("source include is forbidden"), "{error}");
        fs::remove_dir_all(&repository).unwrap();
    }

    #[test]
    fn backendの内部担当参照は許可し外部本体とincludeは拒否する() {
        let repository = std::env::temp_dir().join(format!(
            "reml-structure-backend-intake-{}",
            std::process::id()
        ));
        let root = repository.join("compiler/backend/llvm/src");
        for directory in [
            "codegen/builtin",
            "codegen/value",
            "codegen/inline_value",
            "integration",
        ] {
            fs::create_dir_all(root.join(directory)).unwrap();
        }
        fs::write(root.join("codegen/ir.rs"), "struct Ir;\n").unwrap();
        let owner = root.join("codegen/builtin/mod.rs");
        fs::write(&owner, "#[path = \"../ir.rs\"]\nmod ir;\n").unwrap();
        check_backend_source_intake(&repository).unwrap();

        fs::write(
            &owner,
            "#[path = \"../../../../../syntax/src/parser/mod.rs\"]\nmod parser;\n",
        )
        .unwrap();
        let error = check_backend_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("imports source outside its crate"),
            "{error}"
        );
        assert!(error.contains("codegen/builtin/mod.rs"), "{error}");

        fs::write(&owner, "mod family;\n").unwrap();
        let nested = root.join("integration/preflight");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("contract.rs"), "include!(\"body.rs\");\n").unwrap();
        let error = check_backend_source_intake(&repository)
            .unwrap_err()
            .to_string();
        assert!(error.contains("source include is forbidden"), "{error}");
        assert!(
            error.contains("integration/preflight/contract.rs"),
            "{error}"
        );
        fs::remove_dir_all(&repository).unwrap();
    }
    #[test]
    fn cliの入口と内部担当はcrate外本体とincludeを拒否する() {
        let repository =
            std::env::temp_dir().join(format!("reml-structure-cli-intake-{}", std::process::id()));
        let mut owners = Vec::new();
        for (crate_name, directory, stem) in [
            ("compiler/frontend", "bin", "reml_frontend"),
            ("tools/reml", "cli", "reml"),
        ] {
            let src = repository.join(format!("{crate_name}/src"));
            let parent = src.join(directory);
            let private = parent.join(stem).join("nested");
            fs::create_dir_all(&private).unwrap();
            fs::write(src.join("shared.rs"), "pub struct Shared;\n").unwrap();
            fs::write(private.join("data.txt"), "data\n").unwrap();
            let owner = parent.join(format!("{stem}.rs"));
            let internal = private.join("owner.rs");
            let positive = format!("#[path = \"{stem}/nested/owner.rs\"]\nmod owner;\nuse reml_runtime::text::LocaleId;\nconst DATA: &str = include_str!(\"{stem}/nested/data.txt\");\n");
            let internal_positive = "#[path = \"../../../shared.rs\"]\nmod shared;\n";
            fs::write(&owner, &positive).unwrap();
            fs::write(&internal, internal_positive).unwrap();
            owners.push((owner, internal, positive, internal_positive));
        }
        check_cli_source_intake(&repository).unwrap();
        let outside = repository.join("runtime/src/lib.rs");
        fs::create_dir_all(outside.parent().unwrap()).unwrap();
        fs::write(&outside, "pub struct Runtime;\n").unwrap();
        for (owner, internal, positive, internal_positive) in &owners {
            for path in [owner, internal] {
                fs::write(
                    path,
                    format!("#[path = \"{}\"]\nmod runtime;\n", outside.display()),
                )
                .unwrap();
                let error = check_cli_source_intake(&repository)
                    .unwrap_err()
                    .to_string();
                assert!(
                    error.contains("imports source outside its crate"),
                    "{error}"
                );
                assert!(
                    error.contains(path.strip_prefix(&repository).unwrap().to_str().unwrap()),
                    "{error}"
                );
                fs::write(owner, positive).unwrap();
                fs::write(internal, internal_positive).unwrap();
                fs::write(path, "include!(\"body.rs\");\n").unwrap();
                let error = check_cli_source_intake(&repository)
                    .unwrap_err()
                    .to_string();
                assert!(error.contains("source include is forbidden"), "{error}");
                assert!(
                    error.contains(path.strip_prefix(&repository).unwrap().to_str().unwrap()),
                    "{error}"
                );
                fs::write(owner, positive).unwrap();
                fs::write(internal, internal_positive).unwrap();
            }
        }
        fs::remove_dir_all(repository).unwrap();
    }
}
