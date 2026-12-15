//! Internal modules that compile, validate, and run each execution engine.

pub(crate) mod compile_run;
pub(crate) mod component_wasm;
pub(crate) mod core_wasm;
pub(crate) mod lli;
pub(crate) mod mir_run;
pub(crate) mod native_fixture_profiles;
pub(crate) mod orc;
pub(crate) mod pcre2_version;
pub(crate) mod wasi_component;

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn toolchain_audit(mut versions: BTreeMap<String, String>) -> Value {
    versions.insert("reml_cli".into(), env!("CARGO_PKG_VERSION").into());
    serde_json::json!({ "event": "execution.toolchain", "versions": versions })
}

fn frontend_capability_args<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    // 公開実行要求の各要素は単一の ID。補助 CLI の区切りや Stage 指定へ変換しない。
    capabilities
        .into_iter()
        .filter(|capability| reml_mir::is_canonical_capability_id(capability))
        .flat_map(|capability| ["--runtime-capabilities".into(), capability.clone()])
        .collect()
}

pub(super) fn jit_frontend_args(
    experimental_effects: bool,
    production_lints: bool,
    mir: &Path,
    source: &Path,
    source_modules: &[PathBuf],
    manifest: Option<&crate::project::FrontendManifest>,
    frontend_arguments: &[String],
    source_label: Option<&str>,
    capabilities: &[String],
) -> Vec<String> {
    let mut args = vec!["--output".into(), "json".into()];
    args.extend(frontend_capability_args(capabilities));
    args.extend_from_slice(frontend_arguments);
    if let Some(manifest) = manifest {
        manifest.append_args(&mut args);
    }
    if experimental_effects {
        args.push("--experimental-effects".into());
    }
    if production_lints {
        args.extend(["--build-profile".into(), "release".into()]);
    }
    if let Some(label) = source_label {
        args.extend(["--source-label".into(), label.into()]);
    }
    args.extend(["--emit-mir".into(), mir.to_string_lossy().into_owned()]);
    for module in source_modules {
        args.extend([
            "--source-module".into(),
            module.to_string_lossy().into_owned(),
        ]);
    }
    args.push(source.to_string_lossy().into_owned());
    args
}

#[cfg(test)]
mod tests {
    use super::{frontend_capability_args, jit_frontend_args, Path};

    #[test]
    fn jit_frontend_receives_all_project_sources() {
        assert_eq!(
            jit_frontend_args(
                false,
                false,
                Path::new("main.mir.json"),
                Path::new("src/main.reml"),
                &["src/factory.reml".into(), "src/facade.reml".into()],
                None,
                &[],
                None,
                &[],
            ),
            [
                "--output",
                "json",
                "--emit-mir",
                "main.mir.json",
                "--source-module",
                "src/factory.reml",
                "--source-module",
                "src/facade.reml",
                "src/main.reml",
            ]
        );
    }

    #[test]
    fn frontend_receives_only_the_exact_canonical_execution_grants() {
        let grants = [
            "net.connect".into(),
            "net.listen,io.fs.read".into(),
            "Net.Connect".into(),
            "net.listen@stable".into(),
            "io.fs.write".into(),
        ];
        assert_eq!(
            frontend_capability_args(&grants),
            [
                "--runtime-capabilities",
                "net.connect",
                "--runtime-capabilities",
                "io.fs.write"
            ]
        );
    }
}
