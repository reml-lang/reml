//! Artifact arguments and defaults.

use super::super::{fail, take_value};
use reml_execution::native_aot::{NativeAotOptions, NativeBackend, NativeLinker};
use std::path::PathBuf;

pub(in super::super) struct ArtifactArguments {
    pub(in super::super) keep_artifacts: Option<PathBuf>,
    pub(in super::super) cache_directory: Option<PathBuf>,
    pub(in super::super) dependencies: Vec<PathBuf>,
    pub(in super::super) trait_lock: Option<PathBuf>,
    pub(in super::super) trait_artifacts: Vec<PathBuf>,
    pub(in super::super) trait_code_artifacts: Vec<PathBuf>,
    pub(in super::super) optimization: String,
    pub(in super::super) optimization_explicit: bool,
    pub(in super::super) native_aot: NativeAotOptions,
    pub(in super::super) native_aot_explicit: bool,
    pub(in super::super) mlir: Option<bool>,
    pub(in super::super) mlir_optimize: Option<bool>,
}

impl Default for ArtifactArguments {
    fn default() -> Self {
        Self {
            keep_artifacts: None,
            cache_directory: None,
            dependencies: Vec::new(),
            trait_lock: None,
            trait_artifacts: Vec::new(),
            trait_code_artifacts: Vec::new(),
            optimization: "0".to_string(),
            optimization_explicit: false,
            native_aot: NativeAotOptions::default(),
            native_aot_explicit: false,
            mlir: None,
            mlir_optimize: None,
        }
    }
}

pub(super) fn parse(options: &mut ArtifactArguments, args: &[String], index: &mut usize) {
    match args[*index].as_str() {
        "--keep-artifacts" => {
            options.keep_artifacts = Some(PathBuf::from(
                take_value(args, index, "--keep-artifacts").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--cache-dir" => {
            options.cache_directory = Some(PathBuf::from(
                take_value(args, index, "--cache-dir").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--optimization" => {
            options.optimization =
                take_value(args, index, "--optimization").unwrap_or_else(|error| fail(error));
            options.optimization_explicit = true;
            if !matches!(
                options.optimization.as_str(),
                "0" | "1" | "2" | "3" | "s" | "z"
            ) {
                fail(format!("invalid --optimization: {}", options.optimization));
            }
        }
        "--llvm-route" => {
            let value = take_value(args, index, "--llvm-route").unwrap_or_else(|error| fail(error));
            options.mlir = Some(match value.as_str() {
                "direct" => false,
                "mlir" => true,
                _ => fail("--llvm-route には direct または mlir を指定してください".into()),
            });
            options.native_aot_explicit = true;
        }
        "--mlir-passes" => {
            let value =
                take_value(args, index, "--mlir-passes").unwrap_or_else(|error| fail(error));
            options.mlir_optimize = Some(match value.as_str() {
                "conversion" => false,
                "optimize" => true,
                _ => {
                    fail("--mlir-passes には conversion または optimize を指定してください".into())
                }
            });
            options.native_aot_explicit = true;
        }
        "--backend" => {
            let value = take_value(args, index, "--backend").unwrap_or_else(|error| fail(error));
            options.native_aot.backend = NativeBackend::parse(&value).unwrap_or_else(|| {
                fail(format!(
                    "未対応の --backend {value}。llvm、qbe、cranelift を指定してください"
                ))
            });
            options.native_aot_explicit = true;
        }
        "--linker" => {
            let value = take_value(args, index, "--linker").unwrap_or_else(|error| fail(error));
            options.native_aot.linker = NativeLinker::parse(&value).unwrap_or_else(|| {
                fail(format!(
                    "未対応の --linker {value}。default、lld、mold を指定してください"
                ))
            });
            options.native_aot_explicit = true;
        }
        "--dependency" => {
            options.dependencies.push(PathBuf::from(
                take_value(args, index, "--dependency").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--trait-lock" => {
            options.trait_lock = Some(PathBuf::from(
                take_value(args, index, "--trait-lock").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--trait-artifact" => {
            options.trait_artifacts.push(PathBuf::from(
                take_value(args, index, "--trait-artifact").unwrap_or_else(|error| fail(error)),
            ));
        }
        "--trait-code-artifact" => {
            options.trait_code_artifacts.push(PathBuf::from(
                take_value(args, index, "--trait-code-artifact")
                    .unwrap_or_else(|error| fail(error)),
            ));
        }
        _ => unreachable!("run/build option routing"),
    }
}
