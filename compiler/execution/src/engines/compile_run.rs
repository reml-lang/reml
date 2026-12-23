//! Internal engine that builds an AOT executable from source and runs it immediately.

use super::pcre2_version::{self, Pcre2Version};
use crate::cache::{
    fingerprint_bytes, fingerprint_file, sync_directory, sync_file, CacheLookupStatus,
    CompileCache, CompileCacheFingerprint, WINDOWS_PCRE2_DLL,
};
use crate::native_aot::{
    tool_path, tool_path_from, LlvmRoute, NativeAotOptions, NativeAotTarget, NativeBackend,
    INTERNAL_CODEGEN,
};
use crate::{run_aot_lane_mode, run_cached_aot, AotCommand, AotLanePlan};
use reml_contracts::execution::{
    ExecutionCacheStatus, ExecutionCompatibility, ExecutionDiagnostic, ExecutionEngineId,
    ExecutionFeatureRequirement, ExecutionOutcome, ExecutionProfileId, ExecutionRequest,
    ExecutionTerminationKind,
};
use reml_llvm_backend::runtime_link::{
    find_runtime_library, find_rust_runtime_library, generate_link_command_with_pcre2, Platform,
};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Clone, Debug)]
pub struct CompileRunToolchain {
    pub frontend: PathBuf,
    pub backend: PathBuf,
    pub opt: PathBuf,
    pub llc: PathBuf,
    pub linker: PathBuf,
    pub runtime_native: PathBuf,
    pub runtime_rust: PathBuf,
}

impl CompileRunToolchain {
    pub fn discover() -> Result<Self, String> {
        let compiler_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("execution crate is under compiler");
        let bundled_bin = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(PathBuf::from));
        let frontend = std::env::var_os("REML_FRONTEND")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if let Some(path) = bundled_bin
                    .as_ref()
                    .map(|directory| {
                        directory.join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
                    })
                    .filter(|path| path.is_file())
                {
                    return path;
                }
                compiler_dir.join(format!(
                    "frontend/target/debug/reml_frontend{}",
                    std::env::consts::EXE_SUFFIX
                ))
            });
        let backend = std::env::var_os("REML_BACKEND")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if let Some(path) = bundled_bin
                    .as_ref()
                    .map(|directory| {
                        directory.join(format!("reml_backend{}", std::env::consts::EXE_SUFFIX))
                    })
                    .filter(|path| path.is_file())
                {
                    return path;
                }
                compiler_dir.join(format!(
                    "backend/llvm/target/debug/reml_backend{}",
                    std::env::consts::EXE_SUFFIX
                ))
            });
        let opt = resolve_bundled_tool("REML_LLVM_OPT", bundled_bin.as_deref(), "opt");
        let llc = resolve_bundled_tool("REML_LLC", bundled_bin.as_deref(), "llc");
        let (linker_env, linker_name) = if cfg!(windows) {
            ("REML_CLANG_CL", "clang-cl")
        } else {
            ("REML_CLANG", "clang")
        };
        let linker = resolve_bundled_tool(linker_env, bundled_bin.as_deref(), linker_name);
        let (native_name, rust_name, native_repository, rust_repository) = if cfg!(windows) {
            (
                "reml_runtime_native.lib",
                "reml_runtime_rust.lib",
                compiler_dir.join("../runtime/native/build/reml_runtime.lib"),
                compiler_dir.join("../runtime/target/debug/reml_runtime.lib"),
            )
        } else {
            (
                "libreml_runtime_native.a",
                "libreml_runtime_rust.a",
                compiler_dir.join("../runtime/native/build/libreml_runtime.a"),
                compiler_dir.join("../runtime/target/debug/libreml_runtime.a"),
            )
        };
        let mut native_candidates =
            distribution_library_candidates(bundled_bin.as_deref(), native_name);
        native_candidates.push(native_repository);
        let mut rust_candidates =
            distribution_library_candidates(bundled_bin.as_deref(), rust_name);
        rust_candidates.push(rust_repository);
        let runtime_native =
            resolve_runtime_path("REML_RUNTIME_PATH", native_candidates, find_runtime_library)?;
        let runtime_rust = resolve_runtime_path(
            "REML_RUST_RUNTIME_PATH",
            rust_candidates,
            find_rust_runtime_library,
        )?;
        Ok(Self {
            frontend,
            backend,
            opt,
            llc,
            linker,
            runtime_native,
            runtime_rust,
        })
    }
}

fn resolve_bundled_tool(environment_key: &str, bundled_bin: Option<&Path>, name: &str) -> PathBuf {
    std::env::var_os(environment_key)
        .map(PathBuf::from)
        .or_else(|| {
            bundled_bin
                .map(|directory| directory.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
                .filter(|path| path.is_file())
        })
        .unwrap_or_else(|| PathBuf::from(name))
}

fn distribution_library_candidates(bundled_bin: Option<&Path>, name: &str) -> Vec<PathBuf> {
    let Some(bin) = bundled_bin else {
        return Vec::new();
    };
    let mut candidates = vec![bin.join(name)];
    if let Some(root) = bin.parent() {
        candidates.push(root.join("lib").join(name));
    }
    candidates
}

fn resolve_runtime_path(
    environment_key: &str,
    candidates: Vec<PathBuf>,
    fallback: impl FnOnce() -> Result<PathBuf, reml_llvm_backend::runtime_link::RuntimeLinkError>,
) -> Result<PathBuf, String> {
    if let Some(value) = std::env::var_os(environment_key) {
        let path = PathBuf::from(value);
        return path
            .is_file()
            .then_some(path.clone())
            .ok_or_else(|| format!("{environment_key} is not a file: {}", path.display()));
    }
    if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
        return Ok(path);
    }
    fallback().map_err(|error| error.to_string())
}

#[derive(Clone, Debug)]
pub struct CompileRunOptions {
    pub source: PathBuf,
    pub source_modules: Vec<PathBuf>,
    pub manifest: Option<crate::project::FrontendManifest>,
    pub frontend_arguments: Vec<String>,
    pub source_label: Option<String>,
    pub source_workspace: Option<PathBuf>,
    pub compiler_version: String,
    pub profile: ExecutionProfileId,
    pub target: String,
    pub optimization: String,
    pub native_aot: NativeAotOptions,
    pub program_args: Vec<String>,
    pub environment: BTreeMap<String, String>,
    pub capabilities: Vec<String>,
    pub required_features: Vec<ExecutionFeatureRequirement>,
    pub inherit_environment: bool,
    pub timeout_ms: Option<u64>,
    pub stage_timeout_ms: Option<u64>,
    pub keep_artifacts: Option<PathBuf>,
    pub cache_directory: Option<PathBuf>,
    pub dependencies: Vec<PathBuf>,
    pub trait_lock: Option<PathBuf>,
    pub trait_artifacts: Vec<PathBuf>,
    pub trait_code_artifacts: Vec<PathBuf>,
    /// Generated trait inputs use logical paths so this directory can change between builds.
    pub temporary_trait_root: Option<PathBuf>,
    pub stdlib_revision: String,
    pub plugin_identities: Vec<String>,
    pub cpu_features: Vec<String>,
    pub sanitizer: Option<String>,
    pub experimental_effects: bool,
    pub production_lints: bool,
    pub test_harness: Option<String>,
    pub wasm_memory_bytes: Option<usize>,
}

fn setup_failure(options: &CompileRunOptions, code: &str, message: String) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::Aot,
        profile: options.profile,
        target: options.target.clone(),
        termination: ExecutionTerminationKind::Rejected,
        exit_status: None,
        signal: None,
        stdout: String::new(),
        stderr: String::new(),
        diagnostics: vec![ExecutionDiagnostic {
            code: code.into(),
            message,
            stage: None,
            details: Default::default(),
        }],
        audit: Vec::new(),
        timings: Vec::new(),
        artifact_directory: None,
        cache_key: None,
        cache_status: ExecutionCacheStatus::Disabled,
    }
}

struct MlirTools {
    optimize: bool,
    pipeline: String,
    tools: [(&'static str, PathBuf, String); 2],
}

impl MlirTools {
    fn discover(optimize: bool, debug_lines: bool) -> Result<Self, String> {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let resolve = |key: &str, name: &'static str| {
            let path = tool_path_from(resolve_bundled_tool(key, executable.parent(), name))
                .ok_or_else(|| format!("native.llvm.toolchain.missing tool={name} 設定={key}"))?;
            let version = super::core_wasm::tool_version(&path)
                .map_err(|e| format!("native.llvm.toolchain.missing tool={name} {e}"))?;
            if !version.contains("version 19.") {
                return Err(format!("native.llvm.toolchain.version_unsupported tool={name} required=19 実測={version}"));
            }
            Ok((name, path, version))
        };
        Ok(Self {
            optimize,
            pipeline: reml_llvm_backend::integration::mlir::pipeline(optimize, debug_lines),
            tools: [
                resolve("REML_MLIR_OPT", "mlir-opt")?,
                resolve("REML_MLIR_TRANSLATE", "mlir-translate")?,
            ],
        })
    }
}

#[derive(Default)]
struct SelectedTools {
    mlir: Option<MlirTools>,
    target: Option<NativeAotTarget>,
    codegen: Option<PathBuf>,
    qbe: Option<(PathBuf, PathBuf)>,
    link_driver: Option<PathBuf>,
    linker: Option<PathBuf>,
    pcre2: WindowsPcre2,
}

impl SelectedTools {
    fn discover(
        options: &CompileRunOptions,
        toolchain: &CompileRunToolchain,
    ) -> Result<Self, String> {
        let target = options.native_aot.selected_target(&options.target)?;
        let mlir = match options.native_aot.llvm_route {
            LlvmRoute::Direct => None,
            LlvmRoute::Mlir { optimize } => Some(MlirTools::discover(
                optimize,
                options.profile == ExecutionProfileId::Debug,
            )?),
        };
        let codegen = (options.native_aot.backend != NativeBackend::Llvm)
            .then(std::env::current_exe)
            .transpose()
            .map_err(|error| format!("reml の実行ファイルを特定できません: {error}"))?;
        let qbe = if options.native_aot.backend == NativeBackend::Qbe {
            Some((
                tool_path("REML_QBE", "qbe")?,
                tool_path("REML_LLVM_MC", "llvm-mc")?,
            ))
        } else {
            None
        };
        let linker = match target {
            Some(target) => options.native_aot.linker.executable(target)?,
            None => None,
        };
        let link_driver =
            if options.native_aot != NativeAotOptions::default() {
                Some(tool_path_from(toolchain.linker.clone()).ok_or_else(|| {
                    format!("Clang が見つかりません: {}", toolchain.linker.display())
                })?)
            } else {
                None
            };
        Ok(Self {
            mlir,
            target,
            codegen,
            qbe,
            link_driver,
            linker,
            pcre2: WindowsPcre2::discover(),
        })
    }
}

#[derive(Default)]
struct WindowsPcre2 {
    import: Option<PathBuf>,
    dll: Option<PathBuf>,
}

impl WindowsPcre2 {
    fn stage(&self, workspace: &Path) -> io::Result<Option<PathBuf>> {
        self.dll
            .as_ref()
            .map(|path| {
                let destination = workspace.join(WINDOWS_PCRE2_DLL);
                fs::copy(path, &destination)?;
                Ok(destination)
            })
            .transpose()
    }

    fn discover() -> Self {
        if !cfg!(windows) {
            return Self::default();
        }
        let vcpkg = std::env::var_os("VCPKG_ROOT")
            .filter(|root| !root.is_empty())
            .map(|root| PathBuf::from(root).join("installed/x64-windows"));
        let executable = std::env::current_exe().ok();
        Self::from_locations(
            vcpkg.as_deref(),
            executable.as_deref().and_then(Path::parent),
        )
    }

    fn from_locations(vcpkg_prefix: Option<&Path>, bundled_bin: Option<&Path>) -> Self {
        let existing = |directory: Option<&Path>, name: &str| {
            directory
                .map(|path| path.join(name))
                .filter(|path| path.is_file())
        };
        let vcpkg = Self {
            import: existing(vcpkg_prefix, "lib/pcre2-8.lib"),
            dll: existing(vcpkg_prefix, "bin/pcre2-8.dll"),
        };
        let bundled = Self {
            import: existing(bundled_bin, "pcre2-8.lib"),
            dll: existing(bundled_bin, WINDOWS_PCRE2_DLL),
        };
        if vcpkg.import.is_some() {
            vcpkg
        } else if bundled.import.is_some() {
            bundled
        } else {
            // Support existing distributions whose import library is present only in LIB.
            Self {
                import: None,
                dll: vcpkg.dll.or(bundled.dll),
            }
        }
    }
}

fn native_link_args(
    toolchain: &CompileRunToolchain,
    input: &Path,
    executable: &Path,
    pcre2: &WindowsPcre2,
) -> Result<Vec<String>, String> {
    let link = generate_link_command_with_pcre2(
        Platform::detect(),
        input,
        &toolchain.runtime_native,
        &toolchain.runtime_rust,
        executable,
        pcre2.import.as_deref(),
    )
    .map_err(|error| error.to_string())?;
    Ok(link
        .args()
        .iter()
        .map(|value| value.to_string_lossy().into_owned())
        .collect())
}

pub fn pcre2_version() -> Result<Pcre2Version, String> {
    let probe = native_version_probe(include_bytes!("pcre2_version.c"), "PCRE2")?;
    pcre2_version::read(&probe.1, &[], "AOTで使うPCRE2の照会")
}

pub fn official_locale_data_version() -> Result<String, String> {
    let probe = native_version_probe(
        include_bytes!("official_locale_version.c"),
        "official.locale",
    )?;
    let output = pcre2_version::run(&probe.1, &[], "AOTで使うofficial.localeの照会")?;
    let text = String::from_utf8(output)
        .map_err(|_| "official.localeの版情報がUTF-8ではありません".to_string())?;
    let version = text.trim();
    if version.is_empty() || version.lines().count() != 1 {
        return Err("official.localeのデータ識別値を取得できません".into());
    }
    Ok(version.into())
}

fn native_version_probe(
    source_bytes: &[u8],
    provider: &str,
) -> Result<(tempfile::TempDir, PathBuf), String> {
    let toolchain = CompileRunToolchain::discover()?;
    let directory = tempfile::Builder::new()
        .prefix("reml-provider-version-")
        .tempdir()
        .map_err(|error| format!("{provider}照会用の作業領域を作成できません。{error}"))?;
    let source = directory.path().join("version.c");
    let executable = directory
        .path()
        .join(format!("version{}", std::env::consts::EXE_SUFFIX));
    fs::write(&source, source_bytes)
        .map_err(|error| format!("{provider}照会用のソースを書き込めません。{error}"))?;

    let pcre2 = WindowsPcre2::discover();
    pcre2
        .stage(directory.path())
        .map_err(|error| format!("PCRE2のDLLを照会用の領域に配置できません。{error}"))?;
    let args = native_link_args(&toolchain, &source, &executable, &pcre2)?;
    pcre2_version::run(
        &toolchain.linker,
        &args,
        &format!("AOTで使う{provider}のリンク"),
    )?;
    Ok((directory, executable))
}

fn record_native_selection(
    outcome: &mut ExecutionOutcome,
    options: &CompileRunOptions,
    toolchain: &CompileRunToolchain,
    selected: &SelectedTools,
) {
    let mut selection = serde_json::json!({
        "event": "execution.native_aot_toolchain",
        "backend": options.native_aot.backend.as_str(),
        "linker": options.native_aot.linker.as_str(),
    });
    if options.native_aot.backend == NativeBackend::Llvm {
        selection["llvm_route"] = "direct".into();
        if let Some(mlir) = &selected.mlir {
            selection["llvm_route"] = "mlir".into();
            selection["mlir_pipeline"] = mlir.pipeline.clone().into();
            selection["poll_cancellation"] = true.into();
            for (name, path, version) in &mlir.tools {
                selection[*name] = serde_json::json!({"path":path,"version":version});
            }
        }
    }
    outcome.audit.push(selection);
    let used = |stage: &str| {
        outcome.cache_status == ExecutionCacheStatus::Hit
            || outcome.timings.iter().any(|timing| timing.stage == stage)
    };
    let mut versions = BTreeMap::new();
    let mut record = |name: &str, path: &Path| {
        if let Ok(version) = super::core_wasm::tool_version(path) {
            versions.insert(name.to_owned(), version);
        }
    };
    if used("llvm_object") {
        record("llc", &toolchain.llc);
    }
    if let Some((qbe, assembler)) = &selected.qbe {
        if used("qbe") {
            record("qbe", qbe);
        }
        if used("assemble") {
            record("llvm_mc", assembler);
        }
    }
    if used("link") {
        record(
            "link_driver",
            selected.link_driver.as_deref().unwrap_or(&toolchain.linker),
        );
        if let Some(linker) = &selected.linker {
            record("linker", linker);
        }
    }
    outcome.audit.push(super::toolchain_audit(versions));
}

fn build_plan(
    options: &CompileRunOptions,
    toolchain: &CompileRunToolchain,
    selected: &SelectedTools,
    workspace: &Path,
) -> Result<AotLanePlan, String> {
    let mir = workspace.join("module.mir.json");
    let llvm = workspace.join("module.ll");
    let c_abi_source = workspace.join("module_c_abi.c");
    let object = workspace.join(if cfg!(windows) {
        "module.obj"
    } else {
        "module.o"
    });
    let executable = workspace.join(if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    });
    let mut link_args = native_link_args(toolchain, &object, &executable, &selected.pcre2)?;
    if let Some(linker) = &selected.linker {
        // clang-cl selects lld-link with -fuse-ld=lld and searches -B paths first.
        let argument = if selected.target == Some(NativeAotTarget::WindowsX64) {
            let directory = linker
                .parent()
                .and_then(Path::to_str)
                .ok_or("リンカのディレクトリが UTF-8 ではありません")?;
            format!("/clang:-B{directory}/")
        } else {
            let linker = linker
                .to_str()
                .ok_or("リンカのパスが UTF-8 ではありません")?;
            format!("--ld-path={linker}")
        };
        link_args.insert(0, argument);
    }
    match selected.target {
        Some(target @ (NativeAotTarget::MacArm64 | NativeAotTarget::MacX64)) => {
            link_args.insert(0, format!("--target={}", target.triple()));
            if target == NativeAotTarget::MacX64 {
                link_args.push("-Wl,-adhoc_codesign".into());
            }
            // The Darwin Clang driver adds libSystem.
            link_args.retain(|value| value != "-lSystem");
        }
        Some(NativeAotTarget::LinuxX64 | NativeAotTarget::LinuxArm64) => {
            link_args.insert(0, "-pie".into());
        }
        Some(target @ NativeAotTarget::WindowsX64) => {
            link_args.insert(0, format!("--target={}", target.triple()));
            link_args.extend([
                "/DYNAMICBASE".into(),
                "/HIGHENTROPYVA".into(),
                "/NXCOMPAT".into(),
            ]);
        }
        None => {}
    }
    let (ffi_objects, ffi_libraries) = crate::project::ffi::link_inputs(options.manifest.as_ref())?;
    link_args.extend(
        ffi_objects
            .iter()
            .map(|path| path.to_string_lossy().into_owned()),
    );
    let windows = cfg!(windows) || selected.target == Some(NativeAotTarget::WindowsX64);
    link_args.extend(ffi_libraries.iter().map(|name| {
        if windows {
            if name.ends_with(".lib") {
                name.clone()
            } else {
                format!("{name}.lib")
            }
        } else {
            format!("-l{name}")
        }
    }));
    let stage = |name: &str, program: &Path, args| AotCommand {
        stage: name.into(),
        program: program.to_path_buf(),
        args,
        timeout_ms: options.stage_timeout_ms,
    };
    let path = |file: &Path| file.to_string_lossy().into_owned();
    let mut stages = vec![stage(
        "frontend",
        &toolchain.frontend,
        frontend_args(options, path(&mir)),
    )];
    if let Some(codegen) = &selected.codegen {
        let il = workspace.join("module.ssa");
        let backend_output = if selected.qbe.is_some() { &il } else { &object };
        stages.push(stage(
            "backend",
            codegen,
            vec![
                INTERNAL_CODEGEN.into(),
                options.native_aot.backend.as_str().into(),
                path(&mir),
                path(backend_output),
                options.optimization.clone(),
            ],
        ));
        if let Some((qbe, assembler)) = &selected.qbe {
            let target = selected.target.ok_or("QBE のネイティブ対象が未確定です")?;
            let assembly = workspace.join("module.s");
            stages.push(stage(
                "qbe",
                qbe,
                vec![
                    "-t".into(),
                    target.qbe_target().into(),
                    "-o".into(),
                    path(&assembly),
                    path(&il),
                ],
            ));
            stages.push(stage(
                "assemble",
                assembler,
                vec![
                    format!("-triple={}", target.triple()),
                    "-filetype=obj".into(),
                    "-o".into(),
                    path(&object),
                    path(&assembly),
                ],
            ));
        }
    } else {
        let mut object_args = vec!["-filetype=obj".into()];
        if cfg!(target_os = "linux") {
            // Clang on Linux links as PIE, so override the static relocation default.
            object_args.push("-relocation-model=pic".into());
        }
        if let Some(target) = selected
            .target
            .filter(|target| target.is_macos() && selected.linker.is_some())
        {
            object_args.push(format!("-mtriple={}", target.triple()));
        }
        // Optimized builds compile the IR the backend produced with its `opt` pipeline;
        // `--optimization 0` keeps compiling the IR as emitted.
        let optimized = workspace.join("module.opt.ll");
        let optimize = options.optimization != "0";
        object_args.extend([
            path(if optimize { &optimized } else { &llvm }),
            "-o".into(),
            path(&object),
        ]);
        let use_cgu_cache = selected.mlir.is_none()
            && options.keep_artifacts.is_none()
            && !options.source_modules.is_empty()
            && options.cache_directory.is_some();
        let mut backend_args = vec![
            "--mir".into(),
            path(&mir),
            "--emit-c-abi-source".into(),
            path(&c_abi_source),
            "--target".into(),
            "native".into(),
            "--opt-level".into(),
            options.optimization.clone(),
        ];
        if use_cgu_cache {
            let cgu_dir = workspace.join("cgu");
            let cgu_cache = options
                .cache_directory
                .as_deref()
                .expect("checked above")
                .join("incremental")
                .join("cgu");
            backend_args.extend([
                "--emit-cgu-dir".into(),
                path(&cgu_dir),
                "--cgu-cache-dir".into(),
                path(&cgu_cache),
            ]);
        } else {
            backend_args.extend(["--emit-llvm".into(), path(&llvm)]);
            if optimize {
                backend_args.extend(["--emit-optimized-llvm".into(), path(&optimized)]);
            }
        }
        if let Some(mlir) = &selected.mlir {
            backend_args.extend([
                "--experimental-mlir".into(),
                "--mlir-poll-cancellation".into(),
                "--emit-mlir".into(),
                path(&workspace.join("module.mlir")),
            ]);
            for (name, tool, _) in &mlir.tools {
                backend_args.extend([format!("--{name}"), path(tool)]);
            }
            if options.profile == ExecutionProfileId::Debug {
                backend_args.push("--mlir-debug-lines".into());
            }
            if mlir.optimize {
                backend_args.push("--mlir-optimize".into());
            }
        }
        stages.push(stage("backend", &toolchain.backend, backend_args));
        stages.push(stage("llvm_object", &toolchain.llc, object_args));
    }
    stages.push(stage(
        "link",
        selected.link_driver.as_deref().unwrap_or(&toolchain.linker),
        link_args,
    ));

    Ok(AotLanePlan {
        request: ExecutionRequest {
            compatibility: ExecutionCompatibility::current(&options.compiler_version),
            engine: ExecutionEngineId::Aot,
            profile: options.profile,
            target: options.target.clone(),
            target_contract: None,
            mir_path: path(&mir),
            args: options.program_args.clone(),
            environment: options.environment.clone(),
            capabilities: options.capabilities.clone(),
            required_features: options.required_features.clone(),
            inherit_environment: options.inherit_environment,
            timeout_ms: options.timeout_ms,
        },
        stages,
        executable,
    })
}

fn frontend_args(options: &CompileRunOptions, mir: String) -> Vec<String> {
    let mut args = vec!["--output".into(), "json".into()];
    args.extend(super::frontend_capability_args(&options.capabilities));
    if options.experimental_effects {
        args.push("--experimental-effects".into());
    }
    if options.production_lints {
        args.extend(["--build-profile".into(), "release".into()]);
    }
    if let Some(identifier) = options.test_harness.as_deref() {
        args.extend(["--test-harness".into(), identifier.into()]);
    }
    if let Some(label) = options.source_label.as_deref() {
        args.extend(["--source-label".into(), label.into()]);
    }
    if let Some(cache_dir) = options.cache_directory.as_deref() {
        args.extend([
            "--incremental-cache-dir".into(),
            cache_dir
                .join("incremental")
                .join("frontend")
                .to_string_lossy()
                .into_owned(),
        ]);
    }
    args.extend(["--emit-mir".into(), mir]);
    args.extend(frontend_artifact_args(options));
    args.push(options.source.to_string_lossy().into_owned());
    args
}

pub(super) fn frontend_artifact_args(options: &CompileRunOptions) -> Vec<String> {
    let mut args = options.frontend_arguments.clone();
    if let Some(manifest) = &options.manifest {
        manifest.append_args(&mut args);
    }
    if let Some(lock) = options.trait_lock.as_deref() {
        args.extend(["--trait-lock".into(), lock.to_string_lossy().into_owned()]);
    }
    for artifact in &options.trait_artifacts {
        args.extend([
            "--trait-artifact".into(),
            artifact.to_string_lossy().into_owned(),
        ]);
    }
    for artifact in &options.trait_code_artifacts {
        args.extend([
            "--trait-code-artifact".into(),
            artifact.to_string_lossy().into_owned(),
        ]);
    }
    for source_module in &options.source_modules {
        args.extend([
            "--source-module".into(),
            source_module.to_string_lossy().into_owned(),
        ]);
    }
    args
}

fn cache_fingerprint(
    options: &CompileRunOptions,
    toolchain: &CompileRunToolchain,
    selected: &SelectedTools,
) -> Result<CompileCacheFingerprint, String> {
    let mut inputs = vec![if let Some(label) = options.source_label.as_deref() {
        let bytes = fs::read(&options.source).map_err(|error| error.to_string())?;
        fingerprint_bytes("source", label, &bytes)
    } else {
        fingerprint_file("source", &options.source).map_err(|error| error.to_string())?
    }];
    if let Some(manifest) = &options.manifest {
        inputs.push(fingerprint_bytes(
            "manifest_policy",
            "project capability check",
            &[u8::from(manifest.check_effective_capabilities)],
        ));
        let input =
            fingerprint_file("manifest", &manifest.path).map_err(|error| error.to_string())?;
        if input.sha256 != manifest.sha256 {
            return Err(format!(
                "manifest.snapshot.changed: {} が変更されました",
                manifest.path.display()
            ));
        }
        inputs.push(input);
    }
    for dependency in &options.dependencies {
        inputs.push(fingerprint_file("dependency", dependency).map_err(|e| e.to_string())?);
    }
    let (ffi_objects, _) = crate::project::ffi::link_inputs(options.manifest.as_ref())?;
    for object in ffi_objects {
        inputs.push(fingerprint_file("ffi_object", &object).map_err(|error| error.to_string())?);
    }
    for source_module in &options.source_modules {
        inputs.push(
            fingerprint_file("source_module", source_module).map_err(|error| error.to_string())?,
        );
    }
    let trait_inputs = options
        .trait_lock
        .iter()
        .map(|path| ("trait_lock", path))
        .chain(
            options
                .trait_artifacts
                .iter()
                .map(|path| ("trait_artifact", path)),
        );
    for (role, path) in trait_inputs {
        let mut input = fingerprint_file(role, path).map_err(|error| error.to_string())?;
        if let Some(relative) = options
            .temporary_trait_root
            .as_deref()
            .and_then(|root| path.strip_prefix(root).ok())
        {
            input.path = format!("project-trait-input/{}", relative.display());
        }
        inputs.push(input);
    }
    for artifact in &options.trait_code_artifacts {
        inputs.push(fingerprint_file("trait_code_artifact", artifact).map_err(|e| e.to_string())?);
    }
    for name in ["reml.toml", "reml.lock"] {
        let project_start = options
            .source_workspace
            .as_deref()
            .unwrap_or(&options.source);
        if let Some(path) = find_project_file(project_start, name) {
            inputs.push(fingerprint_file("project", &path).map_err(|e| e.to_string())?);
        }
    }
    for (role, path) in [
        ("frontend", &toolchain.frontend),
        (
            "backend",
            selected.codegen.as_ref().unwrap_or(&toolchain.backend),
        ),
        ("runtime_native", &toolchain.runtime_native),
        ("runtime_rust", &toolchain.runtime_rust),
    ] {
        inputs.push(fingerprint_file(role, path).map_err(|e| e.to_string())?);
    }
    if let Some(dll) = &selected.pcre2.dll {
        inputs.push(fingerprint_file("runtime_pcre2", dll).map_err(|e| e.to_string())?);
    }
    if let Some(import) = &selected.pcre2.import {
        inputs.push(fingerprint_file("runtime_pcre2_import", import).map_err(|e| e.to_string())?);
    }
    if options.native_aot != NativeAotOptions::default() {
        if let Some(driver) = &selected.link_driver {
            inputs
                .push(fingerprint_file("link_driver", driver).map_err(|error| error.to_string())?);
        }
        if let Some(linker) = &selected.linker {
            inputs.push(fingerprint_file("linker", linker).map_err(|error| error.to_string())?);
        } else {
            // Invalidate cached artifacts when the linker selected by the driver changes.
            let driver = selected
                .link_driver
                .as_deref()
                .ok_or("Clang が見つかりません")?;
            let linker_query = if selected.target == Some(NativeAotTarget::WindowsX64) {
                "-print-prog-name=lld-link"
            } else {
                "-print-prog-name=ld"
            };
            let output =
                crate::command_output(driver, &[linker_query.into()], None, Some(5000), false)
                    .map_err(|error| format!("既定リンカの探索: {error}"))?;
            if output.timed_out || !output.status.success() {
                return Err("Clang から既定リンカを特定できません".into());
            }
            let path = std::str::from_utf8(&output.stdout).map_err(|error| error.to_string())?;
            let linker = tool_path_from(PathBuf::from(path.trim()))
                .ok_or("Clang が選択した既定リンカを見つけられません")?;
            inputs.push(
                fingerprint_file("default_linker", &linker).map_err(|error| error.to_string())?,
            );
        }
        if let Some((qbe, assembler)) = &selected.qbe {
            inputs.push(fingerprint_file("qbe", qbe).map_err(|error| error.to_string())?);
            inputs.push(fingerprint_file("llvm-mc", assembler).map_err(|error| error.to_string())?);
        }
        if options.native_aot.backend == NativeBackend::Llvm {
            for (key, path) in [("llc", &toolchain.llc), ("opt", &toolchain.opt)] {
                let located = tool_path_from(path.clone())
                    .ok_or_else(|| format!("{key} を見つけられません"))?;
                inputs.push(fingerprint_file(key, &located).map_err(|error| error.to_string())?);
            }
        }
    }
    if let Some(mlir) = &selected.mlir {
        for (name, path, _) in &mlir.tools {
            inputs.push(fingerprint_file(*name, path).map_err(|e| e.to_string())?);
        }
    }
    inputs.sort_by(|left, right| (&left.role, &left.path).cmp(&(&right.role, &right.path)));
    let mut compile_environment = options
        .environment
        .iter()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect::<Vec<_>>();
    let config_environment = reml_runtime_core::config::compat::CONFIG_COMPAT_ENV_FIELDS
        .iter()
        .map(|(name, _)| *name)
        .chain([
            "REML_CONFIG_FORMAT",
            "REML_CONFIG_COMPAT",
            "REML_TARGET_FEATURES",
            "REMLC_EFFECT_STAGE",
        ]);
    for name in config_environment {
        if let Some(value) = std::env::var_os(name) {
            let identity = crate::cache::sha256_bytes(value.as_encoded_bytes());
            compile_environment.push((format!("reml.config.env.{name}"), identity));
        }
    }
    let frontend_arguments =
        serde_json::to_vec(&options.frontend_arguments).map_err(|error| error.to_string())?;
    compile_environment.push((
        "reml.config.arguments".into(),
        crate::cache::sha256_bytes(&frontend_arguments),
    ));
    compile_environment.push((
        "reml.compile.experimental_effects".into(),
        options.experimental_effects.to_string(),
    ));
    if cfg!(target_os = "linux") {
        compile_environment.push(("reml.compile.relocation_model".into(), "pic".into()));
    }
    if cfg!(target_os = "macos") {
        if let Some(prefix) = std::env::var_os("PCRE2_PREFIX").filter(|value| !value.is_empty()) {
            compile_environment.push((
                "reml.compile.pcre2_prefix".into(),
                prefix.to_string_lossy().into_owned(),
            ));
        }
    }
    if let Some(target) = selected.target {
        compile_environment.extend([
            (
                "reml.compile.native_backend".into(),
                options.native_aot.backend.as_str().into(),
            ),
            (
                "reml.compile.native_linker".into(),
                options.native_aot.linker.as_str().into(),
            ),
            ("reml.compile.native_triple".into(), target.triple().into()),
        ]);
    }
    if options.native_aot.backend == NativeBackend::Llvm {
        let route = if let Some(mlir) = &selected.mlir {
            for (name, _, version) in &mlir.tools {
                compile_environment.push((format!("reml.compile.{name}.version"), version.clone()));
            }
            compile_environment.push(("reml.compile.mlir_pipeline".into(), mlir.pipeline.clone()));
            compile_environment.push(("reml.compile.mlir_poll_cancellation".into(), "true".into()));
            "mlir"
        } else {
            "direct"
        };
        compile_environment.push(("reml.compile.llvm_route".into(), route.into()));
    }
    compile_environment.sort();
    Ok(CompileCacheFingerprint {
        compiler_version: options.compiler_version.clone(),
        backend_version: env!("CARGO_PKG_VERSION").into(),
        runtime_version: env!("CARGO_PKG_VERSION").into(),
        mir_schema_version: reml_mir::MIR_SCHEMA_VERSION.into(),
        runtime_abi_version: reml_contracts::execution::EXECUTION_RUNTIME_ABI_VERSION,
        stdlib_revision: options.stdlib_revision.clone(),
        target: options.target.clone(),
        cpu_features: options.cpu_features.clone(),
        optimization: options.optimization.clone(),
        debug: options.profile == ExecutionProfileId::Debug,
        sanitizer: options.sanitizer.clone(),
        plugin_identities: options.plugin_identities.clone(),
        compile_environment,
        native_library_identities: options
            .capabilities
            .iter()
            .cloned()
            .chain(std::iter::once(
                toolchain.llc.to_string_lossy().into_owned(),
            ))
            .collect(),
        inputs,
    })
}

fn find_project_file(source_or_workspace: &Path, name: &str) -> Option<PathBuf> {
    let mut directory = if source_or_workspace.is_dir() {
        source_or_workspace
    } else {
        source_or_workspace.parent()?
    };
    loop {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        directory = directory.parent()?;
    }
}

fn cache_request(options: &CompileRunOptions) -> ExecutionRequest {
    ExecutionRequest {
        compatibility: ExecutionCompatibility::current(&options.compiler_version),
        engine: ExecutionEngineId::Aot,
        profile: options.profile,
        target: options.target.clone(),
        target_contract: None,
        mir_path: String::new(),
        args: options.program_args.clone(),
        environment: options.environment.clone(),
        capabilities: options.capabilities.clone(),
        required_features: options.required_features.clone(),
        inherit_environment: options.inherit_environment,
        timeout_ms: options.timeout_ms,
    }
}

pub fn compile_and_run(
    options: &CompileRunOptions,
    toolchain: &CompileRunToolchain,
) -> ExecutionOutcome {
    compile_and_run_with_file_provider(options, toolchain, false)
}

pub fn compile_and_run_with_file_provider(
    options: &CompileRunOptions,
    toolchain: &CompileRunToolchain,
    test_io_fixture: bool,
) -> ExecutionOutcome {
    if !options.source.is_file() {
        return setup_failure(
            options,
            "execution.aot.source_unavailable",
            format!("source does not exist: {}", options.source.display()),
        );
    }
    if options.keep_artifacts.is_some() && options.profile != ExecutionProfileId::Debug {
        return setup_failure(
            options,
            "execution.aot.keep_artifacts_denied",
            "--keep-artifacts is available only with --profile debug".into(),
        );
    }

    let selected = match SelectedTools::discover(options, toolchain) {
        Ok(value) => value,
        Err(error) => return setup_failure(options, "execution.aot.toolchain_unavailable", error),
    };
    let cache = if test_io_fixture {
        None
    } else {
        options.cache_directory.as_ref().map(CompileCache::new)
    };
    let cache_key = if cache.is_some() {
        match cache_fingerprint(options, toolchain, &selected) {
            Ok(value) => Some(value.key()),
            Err(error) => {
                return setup_failure(options, "execution.cache.fingerprint_failed", error)
            }
        }
    } else {
        None
    };
    if let (Some(cache), Some(key)) = (&cache, &cache_key) {
        match cache.lookup_executable_status(key) {
            Ok(CacheLookupStatus::Hit(executable)) => {
                let mut outcome = run_cached_aot(
                    &cache_request(options),
                    &ExecutionCompatibility::current(&options.compiler_version),
                    &executable,
                    key,
                );
                record_native_selection(&mut outcome, options, toolchain, &selected);
                if let Some(metadata) = cache.metadata(key) {
                    if let Some(config) = metadata.config {
                        outcome.audit.push(config.audit);
                        outcome.diagnostics.extend(config.warnings);
                    }
                    outcome
                        .audit
                        .extend(super::native_fixture_profiles::audit_event(
                            &metadata.runtime_profiles,
                        ));
                }
                return outcome;
            }
            Ok(CacheLookupStatus::Miss) => {}
            Ok(CacheLookupStatus::Corrupt(reason)) => {
                return setup_failure(options, reason.diagnostic_code(), format!("{reason:?}"))
            }
            Err(error) => {
                return setup_failure(options, "execution.cache.read_failed", error.to_string())
            }
        }
    }

    let retained = options.keep_artifacts.as_ref();
    let temporary;
    let workspace = if let Some(path) = retained {
        if let Err(error) = fs::create_dir(path) {
            return setup_failure(
                options,
                "execution.aot.artifact_directory_invalid",
                format!("artifact directory must be new: {error}"),
            );
        }
        path.as_path()
    } else {
        temporary = match tempfile::Builder::new().prefix("reml-run-").tempdir() {
            Ok(value) => value,
            Err(error) => {
                return setup_failure(
                    options,
                    "execution.aot.artifact_directory_invalid",
                    error.to_string(),
                )
            }
        };
        temporary.path()
    };

    let plan = match build_plan(options, toolchain, &selected, workspace) {
        Ok(value) => value,
        Err(error) => return setup_failure(options, "execution.aot.link_plan_failed", error),
    };
    let pcre2 = match selected.pcre2.stage(workspace) {
        Ok(path) => path,
        Err(error) => {
            return setup_failure(
                options,
                "execution.aot.runtime_stage_failed",
                error.to_string(),
            )
        }
    };
    let expected = ExecutionCompatibility::current(&options.compiler_version);
    let mut outcome = run_aot_lane_mode(
        &plan,
        &expected,
        true,
        options.native_aot.backend,
        test_io_fixture,
    );
    record_native_selection(&mut outcome, options, toolchain, &selected);
    if let Ok(mir) = fs::read(&plan.request.mir_path) {
        if let Some(event) = crate::trait_witness_audit_event(&mir) {
            outcome.audit.push(event);
        }
    }
    if let (Some(cache), Some(key)) = (&cache, &cache_key) {
        outcome.cache_key = Some(key.clone());
        outcome.cache_status = ExecutionCacheStatus::Miss;
        let link_completed = outcome.audit.iter().any(|entry| {
            entry.get("event").and_then(serde_json::Value::as_str)
                == Some("execution.stage_completed")
                && entry.get("stage").and_then(serde_json::Value::as_str) == Some("link")
        });
        if link_completed && plan.executable.is_file() {
            let config = outcome
                .audit
                .iter()
                .find(|event| event["event"] == "execution.config_compatibility")
                .map(|audit| crate::cache::CachedConfigResult {
                    audit: audit.clone(),
                    warnings: outcome
                        .diagnostics
                        .iter()
                        .filter(|diagnostic| {
                            diagnostic.code
                                == reml_runtime_core::config::compat::CONFIG_FEATURE_MISMATCH_CODE
                        })
                        .cloned()
                        .collect(),
                });
            let runtime_profiles = super::native_fixture_profiles::read_audit(&outcome.audit);
            match cache.publish_with_pcre2(
                key,
                &plan.executable,
                pcre2.as_deref(),
                config,
                runtime_profiles,
            ) {
                Ok(_) => outcome.audit.push(serde_json::json!({
                    "event": "execution.cache_published",
                    "cache_key": &key[..key.len().min(12)],
                })),
                Err(error) => outcome.diagnostics.push(ExecutionDiagnostic {
                    code: "execution.cache.publish_failed".into(),
                    message: error.to_string(),
                    stage: Some("cache".into()),
                    details: Default::default(),
                }),
            }
        }
    }
    if retained.is_some() {
        outcome.artifact_directory = Some(workspace.to_string_lossy().into_owned());
    }
    outcome
}

pub fn compile_native_artifact(
    options: &CompileRunOptions,
    toolchain: &CompileRunToolchain,
) -> ExecutionOutcome {
    if !options.source.is_file() {
        return setup_failure(
            options,
            "build.source_unavailable",
            format!("source does not exist: {}", options.source.display()),
        );
    }
    let selected = match SelectedTools::discover(options, toolchain) {
        Ok(value) => value,
        Err(error) => return setup_failure(options, "execution.aot.toolchain_unavailable", error),
    };
    let Some(destination) = options.keep_artifacts.as_deref() else {
        return setup_failure(
            options,
            "build.artifact_directory_missing",
            "native build requires an artifact directory".into(),
        );
    };
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    if let Err(error) = fs::create_dir_all(parent) {
        return setup_failure(
            options,
            "build.artifact_directory_invalid",
            format!("artifact parent could not be created: {error}"),
        );
    }
    let name = destination
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("artifact");
    let _lock = match ArtifactPublishLock::acquire(parent, name, Duration::from_secs(300)) {
        Ok(value) => value,
        Err(error) => {
            return setup_failure(
                options,
                "build.artifact_transaction_conflict",
                error.to_string(),
            )
        }
    };
    let backup = parent.join(format!(".{name}.previous"));
    if let Err(error) = recover_artifact_transaction(destination, &backup) {
        return setup_failure(options, "build.artifact_recovery_failed", error.to_string());
    }
    let temporary = match tempfile::Builder::new()
        .prefix(&format!(".{name}.next-"))
        .tempdir_in(parent)
    {
        Ok(value) => value,
        Err(error) => {
            return setup_failure(
                options,
                "build.artifact_directory_invalid",
                format!("exclusive artifact workspace could not be created: {error}"),
            )
        }
    };
    let workspace = temporary.path();
    let plan = match build_plan(options, toolchain, &selected, workspace) {
        Ok(value) => value,
        Err(error) => return setup_failure(options, "execution.aot.link_plan_failed", error),
    };
    if let Err(error) = selected.pcre2.stage(workspace) {
        return setup_failure(
            options,
            "execution.aot.runtime_stage_failed",
            error.to_string(),
        );
    }
    let expected = ExecutionCompatibility::current(&options.compiler_version);
    let mut outcome = run_aot_lane_mode(&plan, &expected, false, options.native_aot.backend, false);
    record_native_selection(&mut outcome, options, toolchain, &selected);
    if outcome.termination != ExecutionTerminationKind::Exited || outcome.exit_status != Some(0) {
        return outcome;
    }
    let (name, sha256) = match prepare_artifact_workspace(workspace).and_then(|artifact| {
        commit_artifact_transaction(destination, workspace, &backup, ArtifactFaultPoint::None)?;
        Ok(artifact)
    }) {
        Ok(artifact) => artifact,
        Err(error) => {
            return setup_failure(options, "build.artifact_commit_failed", error.to_string())
        }
    };
    outcome.audit.push(serde_json::json!({
        "event": "build.artifact_identity",
        "name": name,
        "sha256": sha256,
    }));
    outcome.artifact_directory = Some(destination.to_string_lossy().into_owned());
    outcome
}

const ARTIFACT_COMPLETE_MARKER: &str = ".reml-artifact-complete.json";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ArtifactFaultPoint {
    None,
    AfterWorkspaceSync,
    AfterBackup,
    AfterPublish,
    BeforeBackupCleanup,
}

fn prepare_artifact_workspace(workspace: &Path) -> io::Result<(&'static str, String)> {
    let name = reml_contracts::build::BuildArtifactKind::NativeExecutable
        .file_names()
        .iter()
        .copied()
        .find(|name| workspace.join(name).is_file())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "build.artifact.missing"))?;
    let digest = crate::cache::sha256_file(&workspace.join(name))?;
    let marker = serde_json::json!({
        "schema": "reml.native-artifact/1",
        "state": "complete",
        "file": name,
        "sha256": digest,
    });
    let marker_path = workspace.join(ARTIFACT_COMPLETE_MARKER);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(marker_path)?;
    file.write_all(&serde_json::to_vec_pretty(&marker)?)?;
    file.sync_all()?;
    sync_tree(workspace)?;
    Ok((name, digest))
}

fn sync_tree(path: &Path) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "artifact workspace contains a symlink",
            ));
        }
        if file_type.is_dir() {
            sync_tree(&entry.path())?;
        } else if file_type.is_file() {
            sync_file(&entry.path())?;
        }
    }
    sync_directory(path)
}

fn sync_parent(path: &Path) -> io::Result<()> {
    sync_directory(path.parent().unwrap_or_else(|| Path::new(".")))
}

fn injected_fault(point: ArtifactFaultPoint, expected: ArtifactFaultPoint) -> io::Result<()> {
    if point == expected {
        Err(io::Error::other(format!(
            "injected artifact fault: {point:?}"
        )))
    } else {
        Ok(())
    }
}

fn commit_artifact_transaction(
    destination: &Path,
    workspace: &Path,
    backup: &Path,
    fault: ArtifactFaultPoint,
) -> io::Result<()> {
    injected_fault(fault, ArtifactFaultPoint::AfterWorkspaceSync)?;
    let destination_existed = destination.exists();
    if destination_existed {
        fs::rename(destination, backup)?;
        sync_parent(destination)?;
    }
    injected_fault(fault, ArtifactFaultPoint::AfterBackup)?;
    fs::rename(workspace, destination)?;
    sync_parent(destination)?;
    injected_fault(fault, ArtifactFaultPoint::AfterPublish)?;
    injected_fault(fault, ArtifactFaultPoint::BeforeBackupCleanup)?;
    if destination_existed {
        fs::remove_dir_all(backup)?;
        sync_parent(destination)?;
    }
    Ok(())
}

fn recover_artifact_transaction(destination: &Path, backup: &Path) -> io::Result<()> {
    if !backup.exists() {
        return Ok(());
    }
    if destination.join(ARTIFACT_COMPLETE_MARKER).is_file() {
        fs::remove_dir_all(backup)?;
    } else {
        if destination.exists() {
            fs::remove_dir_all(destination)?;
        }
        fs::rename(backup, destination)?;
    }
    sync_parent(destination)
}

#[derive(Debug)]
struct ArtifactPublishLock {
    path: PathBuf,
    _file: fs::File,
}

impl ArtifactPublishLock {
    fn acquire(parent: &Path, name: &str, stale_after: Duration) -> io::Result<Self> {
        let path = parent.join(format!(".{name}.publish.lock"));
        for attempt in 0..2 {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let created = SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    let metadata = serde_json::json!({
                        "schema": "reml.artifact-lock/1",
                        "pid": std::process::id(),
                        "created_unix_seconds": created
                    });
                    file.write_all(&serde_json::to_vec(&metadata)?)?;
                    file.sync_all()?;
                    return Ok(Self { path, _file: file });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempt == 0 => {
                    let stale = fs::metadata(&path)
                        .and_then(|metadata| metadata.modified())
                        .ok()
                        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
                        .is_some_and(|age| age > stale_after);
                    if stale {
                        fs::remove_file(&path)?;
                        continue;
                    }
                    return Err(error);
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "artifact publish lock is held",
        ))
    }
}

impl Drop for ArtifactPublishLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_pcre2_uses_the_dll_next_to_the_selected_import_library() {
        let root = tempfile::tempdir().unwrap();
        let vcpkg = root.path().join("vcpkg");
        let bundled = root.path().join("tools");
        fs::create_dir_all(vcpkg.join("bin")).unwrap();
        fs::create_dir_all(vcpkg.join("lib")).unwrap();
        fs::create_dir(&bundled).unwrap();
        let vcpkg_import = vcpkg.join("lib/pcre2-8.lib");
        let vcpkg_dll = vcpkg.join("bin").join(WINDOWS_PCRE2_DLL);
        let bundled_import = bundled.join("pcre2-8.lib");
        let bundled_dll = bundled.join(WINDOWS_PCRE2_DLL);
        for path in [&vcpkg_dll, &bundled_import, &bundled_dll] {
            fs::write(path, b"fixture").unwrap();
        }

        let discover = || WindowsPcre2::from_locations(Some(&vcpkg), Some(&bundled));
        let selected = discover();
        assert_eq!(selected.import.as_deref(), Some(bundled_import.as_path()));
        assert_eq!(selected.dll.as_deref(), Some(bundled_dll.as_path()));

        fs::write(&vcpkg_import, b"fixture").unwrap();
        let selected = discover();
        assert_eq!(selected.import.as_deref(), Some(vcpkg_import.as_path()));
        assert_eq!(selected.dll.as_deref(), Some(vcpkg_dll.as_path()));

        fs::remove_file(&vcpkg_dll).unwrap();
        let selected = discover();
        assert_eq!(selected.import.as_deref(), Some(vcpkg_import.as_path()));
        assert_eq!(selected.dll, None);
    }

    #[test]
    fn distribution_runtime_prefers_lib_to_the_bin_directory() {
        let candidates = distribution_library_candidates(
            Some(Path::new("/distribution/bin")),
            "libreml_runtime_native.a",
        );
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/distribution/bin/libreml_runtime_native.a"),
                PathBuf::from("/distribution/lib/libreml_runtime_native.a"),
            ]
        );
    }

    fn options(source: PathBuf, cache_directory: PathBuf) -> CompileRunOptions {
        CompileRunOptions {
            source,
            source_modules: Vec::new(),
            manifest: None,
            frontend_arguments: Vec::new(),
            source_label: None,
            source_workspace: None,
            compiler_version: "0.0.0".into(),
            profile: ExecutionProfileId::Deterministic,
            target: format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
            optimization: "0".into(),
            native_aot: NativeAotOptions::default(),
            program_args: Vec::new(),
            environment: BTreeMap::new(),
            capabilities: Vec::new(),
            required_features: Vec::new(),
            inherit_environment: false,
            timeout_ms: Some(100),
            stage_timeout_ms: Some(100),
            keep_artifacts: None,
            cache_directory: Some(cache_directory),
            dependencies: Vec::new(),
            trait_lock: None,
            trait_artifacts: Vec::new(),
            temporary_trait_root: None,
            trait_code_artifacts: Vec::new(),
            stdlib_revision: "test".into(),
            plugin_identities: Vec::new(),
            cpu_features: Vec::new(),
            sanitizer: None,
            experimental_effects: false,
            production_lints: false,
            test_harness: None,
            wasm_memory_bytes: None,
        }
    }

    #[test]
    fn compile_failure_does_not_publish_to_the_cache() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("main.reml");
        fs::write(&source, b"fn main() -> int { 0 }").unwrap();
        let cache_root = root.path().join("cache");
        let native = root.path().join("native.a");
        let rust = root.path().join("rust.a");
        let backend = root.path().join("backend");
        let frontend = root.path().join("frontend-not-executable");
        fs::write(&native, b"native").unwrap();
        fs::write(&rust, b"rust").unwrap();
        fs::write(&backend, b"backend").unwrap();
        fs::write(&frontend, b"frontend").unwrap();
        let toolchain = CompileRunToolchain {
            frontend,
            backend,
            opt: PathBuf::from("missing-opt"),
            llc: PathBuf::from("missing-llc"),
            linker: PathBuf::from("missing-linker"),
            runtime_native: native,
            runtime_rust: rust,
        };
        let outcome = compile_and_run(&options(source, cache_root.clone()), &toolchain);
        assert_eq!(outcome.diagnostics[0].code, "execution.aot.frontend_failed");
        assert!(CompileCache::new(cache_root).inspect().unwrap().is_empty());
    }

    #[test]
    fn inline_source_cache_key_uses_logical_name_and_workspace() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        fs::write(
            workspace.join("reml.toml"),
            b"[package]\nname = \"inline\"\n",
        )
        .unwrap();

        let first_directory = tempfile::tempdir().unwrap();
        let second_directory = tempfile::tempdir().unwrap();
        let first_source = first_directory.path().join("command-line.reml");
        let second_source = second_directory.path().join("command-line.reml");
        fs::write(&first_source, b"fn main() -> int { 0 }").unwrap();
        fs::write(&second_source, b"fn main() -> int { 0 }").unwrap();

        let tool_directory = root.path().join("tools");
        fs::create_dir(&tool_directory).unwrap();
        for name in ["frontend", "backend", "native", "rust"] {
            fs::write(tool_directory.join(name), name.as_bytes()).unwrap();
        }
        let toolchain = CompileRunToolchain {
            frontend: tool_directory.join("frontend"),
            backend: tool_directory.join("backend"),
            opt: PathBuf::from("opt"),
            llc: PathBuf::from("llc"),
            linker: PathBuf::from("linker"),
            runtime_native: tool_directory.join("native"),
            runtime_rust: tool_directory.join("rust"),
        };

        let mut first = options(first_source, root.path().join("cache"));
        first.source_label = Some("<command-line>".into());
        first.source_workspace = Some(workspace.clone());
        let mut second = options(second_source.clone(), root.path().join("cache"));
        second.source_label = Some("<command-line>".into());
        second.source_workspace = Some(workspace.clone());

        let first_key = cache_fingerprint(&first, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();
        let second_key = cache_fingerprint(&second, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();
        assert_eq!(first_key, second_key);

        fs::write(&second_source, b"fn main() -> int { 1 }").unwrap();
        let changed_source_key = cache_fingerprint(&second, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();
        assert_ne!(first_key, changed_source_key);

        fs::write(
            workspace.join("reml.toml"),
            b"[package]\nname = \"changed\"\n",
        )
        .unwrap();
        let changed_project_key = cache_fingerprint(&first, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();
        assert_ne!(first_key, changed_project_key);
    }

    #[test]
    fn source_module_body_changes_and_renames_invalidate_the_cache_key() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("main.reml");
        let helper = root.path().join("helper.reml");
        fs::write(&source, b"module main\nfn main() -> int { 0 }").unwrap();
        fs::write(&helper, b"module helper\npub fn answer() -> int { 41 }").unwrap();
        let tool_directory = root.path().join("tools");
        fs::create_dir(&tool_directory).unwrap();
        for name in ["frontend", "backend", "native", "rust"] {
            fs::write(tool_directory.join(name), name.as_bytes()).unwrap();
        }
        let toolchain = CompileRunToolchain {
            frontend: tool_directory.join("frontend"),
            backend: tool_directory.join("backend"),
            opt: PathBuf::from("opt"),
            llc: PathBuf::from("llc"),
            linker: PathBuf::from("linker"),
            runtime_native: tool_directory.join("native"),
            runtime_rust: tool_directory.join("rust"),
        };
        let mut options = options(source, root.path().join("cache"));
        options.source_modules = vec![helper.clone()];
        let initial = cache_fingerprint(&options, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();

        fs::write(&helper, b"module helper\npub fn answer() -> int { 42 }").unwrap();
        let body_changed = cache_fingerprint(&options, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();
        assert_ne!(initial, body_changed);

        let renamed = root.path().join("renamed.reml");
        fs::rename(&helper, &renamed).unwrap();
        options.source_modules = vec![renamed];
        let renamed_key = cache_fingerprint(&options, &toolchain, &SelectedTools::default())
            .unwrap()
            .key();
        assert_ne!(body_changed, renamed_key);
    }

    #[test]
    fn keep_artifacts_requires_the_debug_profile() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("main.reml");
        fs::write(&source, b"fn main() -> int { 0 }").unwrap();
        let mut options = options(source, root.path().join("cache"));
        options.keep_artifacts = Some(root.path().join("artifacts"));
        let missing = root.path().join("missing");
        let toolchain = CompileRunToolchain {
            frontend: missing.clone(),
            backend: missing.clone(),
            opt: missing.clone(),
            llc: missing.clone(),
            linker: missing.clone(),
            runtime_native: missing.clone(),
            runtime_rust: missing,
        };
        let outcome = compile_and_run(&options, &toolchain);
        assert_eq!(
            outcome.diagnostics[0].code,
            "execution.aot.keep_artifacts_denied"
        );
        assert!(!root.path().join("artifacts").exists());
    }

    #[test]
    fn artifact_transaction_faults_recover_either_the_old_or_the_new_version() {
        for (fault, expected) in [
            (ArtifactFaultPoint::AfterWorkspaceSync, b"old".as_slice()),
            (ArtifactFaultPoint::AfterBackup, b"old".as_slice()),
            (ArtifactFaultPoint::AfterPublish, b"new".as_slice()),
            (ArtifactFaultPoint::BeforeBackupCleanup, b"new".as_slice()),
        ] {
            let root = tempfile::tempdir().unwrap();
            let destination = root.path().join("artifact");
            let backup = root.path().join(".artifact.previous");
            fs::create_dir(&destination).unwrap();
            fs::write(destination.join("program"), b"old").unwrap();
            let workspace = tempfile::Builder::new()
                .prefix(".artifact.next-")
                .tempdir_in(root.path())
                .unwrap();
            fs::write(workspace.path().join("program"), b"new").unwrap();
            prepare_artifact_workspace(workspace.path()).unwrap();

            assert!(
                commit_artifact_transaction(&destination, workspace.path(), &backup, fault,)
                    .is_err()
            );
            recover_artifact_transaction(&destination, &backup).unwrap();
            assert_eq!(fs::read(destination.join("program")).unwrap(), expected);
            assert!(!backup.exists());
        }
    }

    #[test]
    fn artifact_publish_lock_excludes_other_publishers_for_the_same_destination() {
        let root = tempfile::tempdir().unwrap();
        let first =
            ArtifactPublishLock::acquire(root.path(), "artifact", Duration::from_secs(60)).unwrap();
        let error = ArtifactPublishLock::acquire(root.path(), "artifact", Duration::from_secs(60))
            .expect_err("second publisher must be rejected");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        drop(first);
        assert!(
            ArtifactPublishLock::acquire(root.path(), "artifact", Duration::from_secs(60)).is_ok()
        );
    }

    #[test]
    fn build_plan_enables_incremental_caches_for_multi_module_builds() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("main.reml");
        let helper = root.path().join("helper.reml");
        fs::write(&source, b"fn main() -> int { 0 }").unwrap();
        fs::write(&helper, b"pub fn one() -> int { 1 }").unwrap();
        let cache_root = root.path().join("cache");
        let workspace = root.path().join("work");
        fs::create_dir(&workspace).unwrap();
        let toolchain = CompileRunToolchain {
            frontend: root.path().join("reml_frontend"),
            backend: root.path().join("reml_backend"),
            opt: root.path().join("opt"),
            llc: root.path().join("llc"),
            linker: root.path().join("clang"),
            runtime_native: root.path().join("native.a"),
            runtime_rust: root.path().join("rust.a"),
        };

        // Single-file build keeps the monolithic LLVM path.
        let single_opts = options(source.clone(), cache_root.clone());
        let single_plan =
            build_plan(&single_opts, &toolchain, &SelectedTools::default(), &workspace).unwrap();
        let single_fe = &single_plan.stages[0].args;
        assert!(single_fe.contains(&"--incremental-cache-dir".to_string()));
        let single_be = &single_plan.stages[1].args;
        assert!(single_be.contains(&"--emit-llvm".to_string()));
        assert!(!single_be.contains(&"--emit-cgu-dir".to_string()));

        // Multi-module build switches backend to CGU cache mode.
        let mut multi_opts = options(source, cache_root.clone());
        multi_opts.source_modules = vec![helper];
        let multi_plan =
            build_plan(&multi_opts, &toolchain, &SelectedTools::default(), &workspace).unwrap();
        let multi_fe = &multi_plan.stages[0].args;
        assert!(multi_fe.contains(
            &cache_root
                .join("incremental")
                .join("frontend")
                .to_string_lossy()
                .into_owned()
        ));
        let multi_be = &multi_plan.stages[1].args;
        assert!(!multi_be.contains(&"--emit-llvm".to_string()));
        assert!(!multi_be.contains(&"--emit-optimized-llvm".to_string()));
        assert!(multi_be.contains(&"--emit-cgu-dir".to_string()));
        assert!(multi_be.contains(
            &cache_root
                .join("incremental")
                .join("cgu")
                .to_string_lossy()
                .into_owned()
        ));
    }
}
