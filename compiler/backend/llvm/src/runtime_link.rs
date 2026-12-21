//! Links LLVM backend output with the Reml runtime.
//!
//! Provides internal APIs that compile LLVM IR into an object and link it with
//! the static Reml runtime for `std.system.runtime` and `std.platform.*`.
//! On macOS, `clang -fuse-ld=lld` may need an explicit SDK sysroot.

use std::env;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output};
use std::time::{SystemTime, UNIX_EPOCH};

/// Target platform for runtime linking.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::runtime_link::Platform;
/// assert_eq!(Platform::from_os_name("linux"), Platform::Linux);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Platform {
    /// Linux platform.
    Linux,
    /// macOS.
    MacOS,
    /// Windows.
    Windows,
    /// Unrecognized platform.
    Unknown,
}

impl Platform {
    /// Determines the platform from the environment's `os` name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::runtime_link::Platform;
    /// assert_eq!(Platform::from_os_name("darwin"), Platform::MacOS);
    /// ```
    pub fn from_os_name(os_name: &str) -> Self {
        match os_name.to_ascii_lowercase().as_str() {
            "linux" => Platform::Linux,
            "macos" | "darwin" => Platform::MacOS,
            "windows" => Platform::Windows,
            _ => Platform::Unknown,
        }
    }

    /// Returns the platform on which this binary is running.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::runtime_link::Platform;
    /// let _platform = Platform::detect();
    /// ```
    pub fn detect() -> Self {
        Platform::from_os_name(env::consts::OS)
    }

    /// Returns a human-readable label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::runtime_link::Platform;
    /// assert_eq!(Platform::Linux.label(), "linux");
    /// ```
    pub fn label(&self) -> &'static str {
        match self {
            Platform::Linux => "linux",
            Platform::MacOS => "macos",
            Platform::Windows => "windows",
            Platform::Unknown => "unknown",
        }
    }
}

/// Describes a linker invocation.
///
/// # Examples
///
/// ```no_run
/// use reml_llvm_backend::runtime_link::{generate_link_command, Platform};
/// use std::path::Path;
///
/// let cmd = generate_link_command(
///     Platform::Linux,
///     Path::new("input.o"),
///     Path::new("libreml_runtime.a"),
///     Path::new("libreml_runtime_rust.a"),
///     Path::new("a.out"),
/// ).expect("link command");
/// assert_eq!(cmd.program(), "clang");
/// ```
#[derive(Clone, Debug)]
pub struct LinkCommand {
    /// Name of the program to execute.
    program: String,
    /// Arguments to pass to the program.
    args: Vec<OsString>,
}

impl LinkCommand {
    /// Returns the executable name for the linker.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_llvm_backend::runtime_link::{generate_link_command, Platform};
    /// use std::path::Path;
    ///
    /// let cmd = generate_link_command(
    ///     Platform::Linux,
    ///     Path::new("input.o"),
    ///     Path::new("libreml_runtime.a"),
    ///     Path::new("libreml_runtime_rust.a"),
    ///     Path::new("a.out"),
    /// ).expect("link command");
    /// assert_eq!(cmd.program(), "clang");
    /// ```
    pub fn program(&self) -> &str {
        &self.program
    }

    /// Returns the command arguments.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use reml_llvm_backend::runtime_link::{generate_link_command, Platform};
    /// use std::path::Path;
    ///
    /// let cmd = generate_link_command(
    ///     Platform::Linux,
    ///     Path::new("input.o"),
    ///     Path::new("libreml_runtime.a"),
    ///     Path::new("libreml_runtime_rust.a"),
    ///     Path::new("a.out"),
    /// ).expect("link command");
    /// assert!(cmd.args().len() >= 4);
    /// ```
    pub fn args(&self) -> &[OsString] {
        &self.args
    }

    /// Converts the invocation into a `std::process::Command`.
    fn to_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        cmd
    }
}

/// Errors that can occur while linking the runtime.
///
/// # Notes
///
/// - `Io` contains the underlying I/O error.
#[derive(Debug)]
pub enum RuntimeLinkError {
    /// I/O error.
    Io(io::Error),
    /// The specified runtime library was not found.
    RuntimeLibraryMissing {
        env_value: Option<OsString>,
        candidates: Vec<PathBuf>,
    },
    /// The Rust runtime static library was not found.
    RustRuntimeLibraryMissing {
        env_value: Option<OsString>,
        candidates: Vec<PathBuf>,
    },
    /// Unsupported platform.
    UnsupportedPlatform(String),
    /// An external command failed.
    CommandFailed {
        program: String,
        exit_status: Option<i32>,
        stdout: String,
        stderr: String,
    },
}

impl fmt::Display for RuntimeLinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuntimeLinkError::Io(err) => write!(f, "I/O エラー: {}", err),
            RuntimeLinkError::RuntimeLibraryMissing {
                env_value,
                candidates,
            } => {
                write!(
                    f,
                    "ランタイムライブラリが見つかりません (REML_RUNTIME_PATH={:?})。\n\
                     検査した候補: {:?}",
                    env_value, candidates
                )
            }
            RuntimeLinkError::RustRuntimeLibraryMissing {
                env_value,
                candidates,
            } => {
                write!(
                    f,
                    "Rust runtime staticlib が見つかりません (REML_RUST_RUNTIME_PATH={:?})。\n\
                     検査した候補: {:?}",
                    env_value, candidates
                )
            }
            RuntimeLinkError::UnsupportedPlatform(platform) => {
                write!(
                    f,
                    "ランタイムリンクはサポートされていないプラットフォーム: {}",
                    platform
                )
            }
            RuntimeLinkError::CommandFailed {
                program,
                exit_status,
                stdout,
                stderr,
            } => write!(
                f,
                "`{}` が失敗 (code={:?}) stdout={} stderr={}",
                program, exit_status, stdout, stderr
            ),
        }
    }
}

impl std::error::Error for RuntimeLinkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RuntimeLinkError::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for RuntimeLinkError {
    fn from(err: io::Error) -> Self {
        RuntimeLinkError::Io(err)
    }
}

/// Lists candidate paths for the runtime library.
fn runtime_library_candidates() -> Vec<PathBuf> {
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut candidates = vec![
        PathBuf::from("runtime/native/build/libreml_runtime.a"),
        PathBuf::from("/usr/local/lib/reml/libreml_runtime.a"),
    ];
    if cfg!(windows) {
        candidates.splice(
            0..0,
            [
                compiler.join("../runtime/native/build/reml_runtime.lib"),
                PathBuf::from("runtime/native/build/reml_runtime.lib"),
            ],
        );
        for crate_name in ["execution", "frontend", "../runtime"] {
            let build_root = compiler.join(crate_name).join("target/debug/build");
            let Ok(entries) = fs::read_dir(build_root) else {
                continue;
            };
            for entry in entries.flatten() {
                let candidate = entry.path().join("out/native-build/reml_runtime.lib");
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
    }
    candidates
}

/// Lists candidate paths for the Rust runtime static library.
fn rust_runtime_library_candidates() -> Vec<PathBuf> {
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut candidates = vec![
        PathBuf::from("runtime/target/debug/libreml_runtime.a"),
        PathBuf::from("/usr/local/lib/reml/libreml_runtime_rust.a"),
    ];
    if cfg!(windows) {
        candidates.splice(
            0..0,
            [
                compiler.join("../runtime/target/debug/deps/reml_runtime.lib"),
                compiler.join("../tools/reml/target/debug/deps/reml_runtime.lib"),
                compiler.join("execution/target/debug/deps/reml_runtime.lib"),
                compiler.join("frontend/target/debug/deps/reml_runtime.lib"),
                PathBuf::from("runtime/target/debug/deps/reml_runtime.lib"),
            ],
        );
    }
    candidates
}

/// Searches `REML_RUNTIME_PATH` and the default locations for the runtime library.
///
/// # Examples
///
/// ```no_run
/// use reml_llvm_backend::runtime_link::find_runtime_library;
/// let _path = find_runtime_library();
/// ```
///
/// # Errors
///
/// - Returns `RuntimeLibraryMissing` if neither the specified path nor a default location exists.
pub fn find_runtime_library() -> Result<PathBuf, RuntimeLinkError> {
    let env_value = env::var_os("REML_RUNTIME_PATH");
    if let Some(path) = env_value.as_ref() {
        let candidate = PathBuf::from(path);
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    for candidate in runtime_library_candidates() {
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(RuntimeLinkError::RuntimeLibraryMissing {
        env_value,
        candidates: runtime_library_candidates(),
    })
}

/// Searches `REML_RUST_RUNTIME_PATH` and the default locations for the Rust runtime static library.
pub fn find_rust_runtime_library() -> Result<PathBuf, RuntimeLinkError> {
    let env_value = env::var_os("REML_RUST_RUNTIME_PATH");
    if let Some(path) = env_value.as_ref() {
        let candidate = PathBuf::from(path);
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    for candidate in rust_runtime_library_candidates() {
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(RuntimeLinkError::RustRuntimeLibraryMissing {
        env_value,
        candidates: rust_runtime_library_candidates(),
    })
}

/// Extracts standard output and standard error from a command result.
fn describe_execution(output: &Output) -> (String, String) {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    (stdout, stderr)
}

/// Builds a `RuntimeLinkError` from the failure details.
fn map_failure(
    program: &str,
    status: &ExitStatus,
    stdout: String,
    stderr: String,
) -> RuntimeLinkError {
    RuntimeLinkError::CommandFailed {
        program: program.to_string(),
        exit_status: status.code(),
        stdout,
        stderr,
    }
}

/// Runs the linker command and attaches details if it fails.
fn execute_command(cmd: LinkCommand) -> Result<(), RuntimeLinkError> {
    let output = cmd.to_command().output()?;
    if output.status.success() {
        Ok(())
    } else {
        let (stdout, stderr) = describe_execution(&output);
        Err(map_failure(&cmd.program, &output.status, stdout, stderr))
    }
}

/// Compiles an LLVM IR file into an object file.
///
/// # Examples
///
/// ```no_run
/// use reml_llvm_backend::runtime_link::compile_ir_with_llc;
/// use std::path::Path;
///
/// let _ = compile_ir_with_llc(Path::new("input.ll"), Path::new("output.o"));
/// ```
///
/// # Errors
///
/// - Returns `CommandFailed` when `llc` fails.
/// - Returns `Io` on an input or output error.
pub fn compile_ir_with_llc(ir_file: &Path, obj_file: &Path) -> Result<(), RuntimeLinkError> {
    let llc = env::var_os("REML_LLC").unwrap_or_else(|| OsString::from("llc"));
    let output = Command::new(&llc)
        .arg("-filetype=obj")
        .arg(ir_file)
        .arg("-o")
        .arg(obj_file)
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        let (stdout, stderr) = describe_execution(&output);
        Err(map_failure(
            &llc.to_string_lossy(),
            &output.status,
            stdout,
            stderr,
        ))
    }
}

/// Builds the command that links the object file with the runtime.
///
/// # Examples
///
/// ```no_run
/// use reml_llvm_backend::runtime_link::{generate_link_command, Platform};
/// use std::path::Path;
///
/// let cmd = generate_link_command(
///     Platform::Linux,
///     Path::new("input.o"),
///     Path::new("libreml_runtime.a"),
///     Path::new("libreml_runtime_rust.a"),
///     Path::new("a.out"),
/// ).expect("link command");
/// assert_eq!(cmd.program(), "clang");
/// ```
///
/// # Errors
///
/// - Returns `UnsupportedPlatform` for an unsupported platform.
///
/// # Notes
///
/// - In the macOS pipeline that uses `clang -fuse-ld=lld`,
///   the caller must pass `-isysroot <SDKROOT>` and `-Wl,-syslibroot,<SDKROOT>`.
pub fn generate_link_command(
    platform: Platform,
    obj_file: &Path,
    runtime_lib: &Path,
    rust_runtime_lib: &Path,
    output_file: &Path,
) -> Result<LinkCommand, RuntimeLinkError> {
    generate_link_command_with_pcre2(
        platform,
        obj_file,
        runtime_lib,
        rust_runtime_lib,
        output_file,
        None,
    )
}

/// Links against the resolved PCRE2 import library on Windows.
pub fn generate_link_command_with_pcre2(
    platform: Platform,
    obj_file: &Path,
    runtime_lib: &Path,
    rust_runtime_lib: &Path,
    output_file: &Path,
    windows_pcre2_import: Option<&Path>,
) -> Result<LinkCommand, RuntimeLinkError> {
    let mut args = Vec::new();
    match platform {
        // CargoのRustアーカイブにはnative objectが同梱される。先にRustを指定し、
        // 後ろのnativeアーカイブから不足している定義だけを取り出す。
        Platform::MacOS => {
            let mut command = macos_link_command(
                vec![obj_file.into(), rust_runtime_lib.into(), runtime_lib.into()],
                output_file,
            );
            command
                .args
                .extend(MACOS_EXECUTABLE_STRIP_ARGS.iter().map(OsString::from));
            Ok(command)
        }
        Platform::Linux => {
            args.push(obj_file.as_os_str().to_owned());
            args.push(rust_runtime_lib.as_os_str().to_owned());
            args.push(runtime_lib.as_os_str().to_owned());
            args.push(OsString::from("-Wl,-u,reml_runtime_unicode_to_casefold"));
            args.push(OsString::from("-lpcre2-8"));
            linux_gui_link_args(
                &mut args,
                env::var_os("REML_GUI_RESKIA_BUILD_DIR"),
                env::var_os("REML_GUI_ANGLE_INCLUDE_DIR").is_some(),
                env::var_os("REML_GUI_ACCESSKIT_DIR"),
            );
            args.push(OsString::from("-o"));
            args.push(output_file.as_os_str().to_owned());
            args.push(OsString::from("-lc"));
            args.push(OsString::from("-lm"));
            Ok(LinkCommand {
                program: "clang".into(),
                args,
            })
        }
        Platform::Windows => {
            args.push(OsString::from("-fuse-ld=lld"));
            args.push(obj_file.as_os_str().to_owned());
            args.push(rust_runtime_lib.as_os_str().to_owned());
            args.push(runtime_lib.as_os_str().to_owned());
            args.push(OsString::from(format!("/Fe:{}", output_file.display())));
            args.push(OsString::from("/link"));
            args.push(OsString::from("/INCLUDE:reml_runtime_unicode_to_casefold"));
            if let Some(prefix) = env::var_os("VCPKG_ROOT") {
                let library_dir = PathBuf::from(prefix).join("installed/x64-windows/lib");
                args.push(OsString::from(format!(
                    "/LIBPATH:{}",
                    library_dir.display()
                )));
            }
            args.push(
                windows_pcre2_import
                    .map(|path| path.as_os_str().to_owned())
                    .unwrap_or_else(|| OsString::from("pcre2-8.lib")),
            );
            args.extend([
                OsString::from("ws2_32.lib"),
                OsString::from("bcrypt.lib"),
                OsString::from("advapi32.lib"),
                OsString::from("userenv.lib"),
                OsString::from("synchronization.lib"),
                OsString::from("ntdll.lib"),
                OsString::from("shell32.lib"),
                OsString::from("ole32.lib"),
            ]);
            if cfg!(all(windows, target_arch = "x86_64", target_env = "msvc")) {
                windows_gui_link_args(
                    &mut args,
                    env::var_os("REML_GUI_RESKIA_BUILD_DIR"),
                    env::var_os("REML_GUI_ACCESSKIT_DIR"),
                );
            }
            Ok(LinkCommand {
                program: env::var("REML_CLANG_CL").unwrap_or_else(|_| "clang-cl".into()),
                args,
            })
        }
        Platform::Unknown => Err(RuntimeLinkError::UnsupportedPlatform("unknown".into())),
    }
}

fn windows_gui_link_args(
    args: &mut Vec<OsString>,
    reskia: Option<OsString>,
    accesskit: Option<OsString>,
) {
    use reml_contracts::runtime_link_contract::windows_gui::{ACCESSKIT_DIR, RESKIA, SYSTEM};
    let Some(dir) = reskia.filter(|path| !path.is_empty()) else {
        return;
    };
    // 開発用のライブラリを個別に指定し、他の .lib の探索順は維持する。
    if let Some(sdk) = accesskit.filter(|path| !path.is_empty()) {
        args.push(
            PathBuf::from(sdk)
                .join(ACCESSKIT_DIR)
                .join("accesskit.lib")
                .into_os_string(),
        );
    }
    args.push(
        PathBuf::from(dir)
            .join(format!("{RESKIA}.lib"))
            .into_os_string(),
    );
    args.extend(
        SYSTEM
            .iter()
            .map(|name| OsString::from(format!("{name}.lib"))),
    );
}

fn linux_gui_link_args(
    args: &mut Vec<OsString>,
    reskia: Option<OsString>,
    gpu: bool,
    accesskit: Option<OsString>,
) {
    use reml_contracts::runtime_link_contract::linux_gui::{accesskit_dir, shared_libraries};
    let Some(dir) = reskia.filter(|path| !path.is_empty()) else {
        return;
    };
    // 空白やカンマを含む開発用の検索先を単一の引数で渡す。
    args.extend([
        "-L".into(),
        dir.clone(),
        "-Xlinker".into(),
        "-rpath".into(),
        "-Xlinker".into(),
        dir,
    ]);
    if let Some(sdk) = accesskit.filter(|path| !path.is_empty()) {
        let dir = accesskit_dir(Path::new(&sdk), env::consts::ARCH).into_os_string();
        args.extend([
            "-L".into(),
            dir.clone(),
            "-Xlinker".into(),
            "-rpath".into(),
            "-Xlinker".into(),
            dir,
            "-laccesskit".into(),
        ]);
    }
    args.extend(shared_libraries(gpu).map(|lib| OsString::from(format!("-l{lib}"))));
}

/// macOSの外部JITが読み込むランタイムの共有ライブラリを生成する。
pub fn generate_macos_lli_runtime_link(
    runtime_lib: &Path,
    rust_runtime_lib: &Path,
    output_file: &Path,
) -> LinkCommand {
    macos_link_command(
        vec![
            "-dynamiclib".into(),
            "-Xlinker".into(),
            "-force_load".into(),
            "-Xlinker".into(),
            rust_runtime_lib.into(),
            runtime_lib.into(),
            "-liconv".into(),
        ],
        output_file,
    )
}

/// Dead-strips unreferenced runtime objects from macOS executables.
///
/// Without this, every object pulled out of the 99 MB Rust runtime archive stays in the
/// executable (a hello world is 54 MB instead of 3 MB). `-x` drops local symbols only.
/// `-exported_symbol` keeps the symbols the runtime resolves by name with `dlsym`
/// (stage constructor predicates in `capability_abi_decode.rs` and the Rust casefold
/// hook in `std_text_unicode_exports.c`); dead-strip would otherwise remove them.
const MACOS_EXECUTABLE_STRIP_ARGS: &[&str] = &[
    "-Wl,-dead_strip",
    "-Wl,-x",
    "-Wl,-exported_symbol,_main",
    "-Wl,-exported_symbol,_reml_is_ctor_*",
    "-Wl,-exported_symbol,_reml_ctor_payload_*",
    "-Wl,-exported_symbol,_reml_runtime_unicode_to_casefold",
];

/// Frameworks that `macos_link_command` always adds for the runtime's optional features.
const MACOS_DEFAULT_FRAMEWORKS: &[&str] = &[
    "CoreFoundation",
    "CoreServices",
    "Foundation",
    "Metal",
    "ImageIO",
    "CoreGraphics",
    "AppKit",
    "UserNotifications",
];

/// Returns link arguments without the default frameworks, `-lpcre2-8` and `-lobjc`.
///
/// Most programs never reach the runtime code that needs them, and dead-stripping removes
/// those references, so the executable starts without loading nine dylibs. If the program
/// does reach them the link fails with undefined symbols, and the caller retries with the
/// original arguments. Returns `None` for non-macOS arguments (no default framework).
pub fn macos_minimal_link_args(args: &[String]) -> Option<Vec<String>> {
    let mut minimal = Vec::with_capacity(args.len());
    let mut removed_framework = false;
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        let default_framework = arg == "-framework"
            && iter
                .peek()
                .is_some_and(|name| MACOS_DEFAULT_FRAMEWORKS.contains(&name.as_str()));
        if default_framework {
            removed_framework = true;
            iter.next();
        } else if arg != "-lpcre2-8" && arg != "-lobjc" {
            minimal.push(arg.clone());
        }
    }
    removed_framework.then_some(minimal)
}

fn macos_link_command(inputs: Vec<OsString>, output_file: &Path) -> LinkCommand {
    let mut args = Vec::new();
    if let Some(sdk_root) = macos_sdk_root() {
        args.push("-isysroot".into());
        args.push(sdk_root.clone());
        args.push(format!("-Wl,-syslibroot,{}", PathBuf::from(sdk_root).display()).into());
    }
    args.extend(inputs);
    if let Some(prefix) = env::var_os("PCRE2_PREFIX").filter(|value| !value.is_empty()) {
        args.push("-L".into());
        args.push(PathBuf::from(prefix).join("lib").into_os_string());
    }
    use reml_contracts::stdlib::v3::{graphics_target_supported, PROFILE_GUI_ID};
    if let Some(dir) = env::var_os("REML_GUI_RESKIA_BUILD_DIR").filter(|value| {
        !value.is_empty() && graphics_target_supported(PROFILE_GUI_ID, "macos", env::consts::ARCH)
    }) {
        args.extend([
            "-L".into(),
            dir.clone(),
            "-lreskia".into(),
            "-Xlinker".into(),
            "-rpath".into(),
            "-Xlinker".into(),
            dir,
        ]);
        for framework in [
            "CoreText",
            "QuartzCore",
            "GameController",
            "UniformTypeIdentifiers",
        ] {
            args.extend(["-framework".into(), framework.into()]);
        }
        if let Some(sdk) = env::var_os("REML_GUI_ACCESSKIT_DIR") {
            let lib = PathBuf::from(sdk)
                .join("lib/macos/arm64/shared")
                .into_os_string();
            args.extend([
                "-L".into(),
                lib.clone(),
                "-laccesskit".into(),
                "-Xlinker".into(),
                "-rpath".into(),
                "-Xlinker".into(),
                lib,
            ]);
        }
    }
    args.extend([
        "-lpcre2-8".into(),
        "-Wl,-u,_reml_runtime_unicode_to_casefold".into(),
        "-framework".into(),
        "CoreFoundation".into(),
        "-framework".into(),
        "CoreServices".into(),
        "-framework".into(),
        "Foundation".into(),
        "-framework".into(),
        "Metal".into(),
        "-framework".into(),
        "ImageIO".into(),
        "-framework".into(),
        "CoreGraphics".into(),
        "-framework".into(),
        "AppKit".into(),
        "-framework".into(),
        "UserNotifications".into(),
        "-lobjc".into(),
        "-o".into(),
        output_file.into(),
        "-lSystem".into(),
    ]);
    LinkCommand {
        program: "clang".into(),
        args,
    }
}

/// Resolves the macOS SDK from SDKROOT or xcrun.
fn macos_sdk_root() -> Option<OsString> {
    if let Some(value) = env::var_os("SDKROOT").filter(|value| !value.is_empty()) {
        return Some(value);
    }
    let output = Command::new("xcrun").arg("--show-sdk-path").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?;
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| OsString::from(trimmed))
}

/// Links an object file with the runtime libraries.
///
/// # Examples
///
/// ```no_run
/// use reml_llvm_backend::runtime_link::{link_object_with_runtime, Platform};
/// use std::path::Path;
///
/// let _ = link_object_with_runtime(
///     Path::new("input.o"),
///     Path::new("a.out"),
///     Platform::Linux,
///     Path::new("libreml_runtime.a"),
///     Path::new("libreml_runtime_rust.a"),
/// );
/// ```
///
/// # Errors
///
/// - Returns `CommandFailed` if linking fails.
/// - Returns `Io` on an I/O error.
/// - Returns `UnsupportedPlatform` for an unsupported platform.
pub fn link_object_with_runtime(
    obj_file: &Path,
    output_file: &Path,
    platform: Platform,
    runtime_lib: &Path,
    rust_runtime_lib: &Path,
) -> Result<(), RuntimeLinkError> {
    let link_cmd = generate_link_command(
        platform,
        obj_file,
        runtime_lib,
        rust_runtime_lib,
        output_file,
    )?;
    execute_command(link_cmd)
}

/// Builds an executable from LLVM IR and removes the object file after linking.
///
/// # Examples
///
/// ```no_run
/// use reml_llvm_backend::runtime_link::link_with_runtime;
/// use std::path::Path;
///
/// let _ = link_with_runtime(Path::new("input.ll"), Path::new("a.out"));
/// ```
///
/// # Errors
///
/// - Returns `CommandFailed` if `llc` or the linker fails.
/// - Returns `RuntimeLibraryMissing` if the runtime library is missing.
/// - Returns `Io` on an I/O error.
pub fn link_with_runtime(ir_file: &Path, output_file: &Path) -> Result<(), RuntimeLinkError> {
    let obj_file = env::temp_dir().join(link_object_name());
    let runtime_lib = find_runtime_library()?;
    let rust_runtime_lib = find_rust_runtime_library()?;
    let platform = Platform::detect();
    let result = compile_ir_with_llc(ir_file, &obj_file).and_then(|_| {
        link_object_with_runtime(
            &obj_file,
            output_file,
            platform,
            &runtime_lib,
            &rust_runtime_lib,
        )
    });
    let _ = fs::remove_file(&obj_file);
    result
}

/// Generates a temporary object file name.
fn link_object_name() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    format!(
        "reml_runtime_{}{}",
        timestamp,
        if cfg!(windows) { ".obj" } else { ".o" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;

    #[test]
    fn platform_from_name() {
        assert_eq!(Platform::from_os_name("linux"), Platform::Linux);
        assert_eq!(Platform::from_os_name("macos"), Platform::MacOS);
        assert_eq!(Platform::from_os_name("darwin"), Platform::MacOS);
        assert_eq!(Platform::from_os_name("windows"), Platform::Windows);
        assert_eq!(Platform::from_os_name("unknown-os"), Platform::Unknown);
    }

    #[test]
    fn linux_gui_link_separates_cli_cpu_and_gpu() {
        let mut args = Vec::new();
        linux_gui_link_args(&mut args, None, true, Some("sdk".into()));
        linux_gui_link_args(&mut args, Some(OsString::new()), false, None);
        assert!(args.is_empty());
        let dir = OsString::from("/tmp/描画, 試験");
        for gpu in [false, true] {
            args.clear();
            linux_gui_link_args(&mut args, Some(dir.clone()), gpu, None);
            assert!(!args.contains(&"-laccesskit".into()));
            assert_eq!(args[1], dir);
            assert_eq!(args[5], dir);
            for flag in [
                "-lreskia",
                "-lwayland-client",
                "-lxkbcommon",
                "-lpangoft2-1.0",
            ] {
                assert!(args.contains(&flag.into()));
            }
            assert!(args.contains(&"-ldl".into()));
            assert_eq!(args.contains(&"-lwayland-egl".into()), gpu);
            for flag in ["-lEGL", "-lGLESv2", "-lopenal", "-framework"] {
                assert!(!args.contains(&flag.into()));
            }
        }
        args.clear();
        linux_gui_link_args(&mut args, Some(dir), false, Some("SDK 共有".into()));
        let path = PathBuf::from("SDK 共有/lib/linux")
            .join(env::consts::ARCH)
            .join("shared");
        // パス区切りは OS で異なるため、構成要素で比較する。
        assert_eq!(args.iter().filter(|a| Path::new(a) == path).count(), 2);
        assert!(args.contains(&"-laccesskit".into()));
    }

    #[test]
    fn generate_link_command_linux() {
        let platform = Platform::Linux;
        let obj = PathBuf::from("/tmp/test.o");
        let runtime = PathBuf::from("/tmp/libreml_runtime.a");
        let rust_runtime = PathBuf::from("/tmp/libreml_runtime_rust.a");
        let output = PathBuf::from("/tmp/result");
        let cmd = generate_link_command(platform, &obj, &runtime, &rust_runtime, &output).unwrap();
        assert_eq!(cmd.program(), "clang");
        let args: Vec<String> = cmd
            .args()
            .iter()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        assert!(args.contains(&obj.to_string_lossy().to_string()));
        assert!(args.contains(&runtime.to_string_lossy().to_string()));
        assert!(args.contains(&rust_runtime.to_string_lossy().to_string()));
        let native_index = args
            .iter()
            .position(|arg| arg == runtime.to_str().unwrap())
            .unwrap();
        let rust_index = args
            .iter()
            .position(|arg| arg == rust_runtime.to_str().unwrap())
            .unwrap();
        assert!(rust_index < native_index);
        assert!(args.contains(&output.to_string_lossy().to_string()));
        assert!(args.contains(&"-lpcre2-8".to_string()));
        assert!(args.contains(&"-lc".to_string()));
        assert!(args.contains(&"-lm".to_string()));
    }

    #[test]
    fn generate_link_command_macos() {
        let platform = Platform::MacOS;
        let obj = PathBuf::from("/tmp/test.o");
        let runtime = PathBuf::from("/tmp/libreml_runtime.a");
        let rust_runtime = PathBuf::from("/tmp/libreml_runtime_rust.a");
        let output = PathBuf::from("/tmp/result");
        let cmd = generate_link_command(platform, &obj, &runtime, &rust_runtime, &output).unwrap();
        assert_eq!(cmd.program(), "clang");
        let args: Vec<String> = cmd
            .args()
            .iter()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        assert!(args.contains(&obj.to_string_lossy().to_string()));
        assert!(args.contains(&runtime.to_string_lossy().to_string()));
        assert!(args.contains(&rust_runtime.to_string_lossy().to_string()));
        let native_index = args
            .iter()
            .position(|arg| arg == runtime.to_str().unwrap())
            .unwrap();
        let rust_index = args
            .iter()
            .position(|arg| arg == rust_runtime.to_str().unwrap())
            .unwrap();
        assert!(rust_index < native_index);
        assert!(args.contains(&output.to_string_lossy().to_string()));
        let pcre2_index = args.iter().position(|arg| arg == "-lpcre2-8").unwrap();
        assert!(native_index < pcre2_index);
        assert!(args.contains(&"-lSystem".to_string()));
        assert!(args.contains(&"CoreFoundation".to_string()));
        assert!(args.contains(&"CoreServices".to_string()));
    }

    #[test]
    fn macos_executable_link_dead_strips_and_keeps_dlsym_roots() {
        let cmd = generate_link_command(
            Platform::MacOS,
            Path::new("/tmp/a.o"),
            Path::new("/tmp/native.a"),
            Path::new("/tmp/rust.a"),
            Path::new("/tmp/out"),
        )
        .unwrap();
        let args: Vec<String> = cmd
            .args()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"-Wl,-dead_strip".to_string()));
        assert!(args.contains(&"-Wl,-exported_symbol,_reml_is_ctor_*".to_string()));
        assert!(
            args.contains(&"-Wl,-exported_symbol,_reml_runtime_unicode_to_casefold".to_string())
        );
        let lli = generate_macos_lli_runtime_link(
            Path::new("n.a"),
            Path::new("r.a"),
            Path::new("o.dylib"),
        );
        assert!(!lli.args().iter().any(|a| a == "-Wl,-dead_strip"));
    }

    #[test]
    fn minimal_link_args_drop_default_frameworks_only() {
        let full: Vec<String> = [
            "a.o",
            "-lpcre2-8",
            "-framework",
            "CoreFoundation",
            "-framework",
            "CoreText",
            "-framework",
            "AppKit",
            "-lobjc",
            "-o",
            "out",
            "-lSystem",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let minimal = macos_minimal_link_args(&full).unwrap();
        assert_eq!(
            minimal,
            ["a.o", "-framework", "CoreText", "-o", "out", "-lSystem"]
        );
        let linux: Vec<String> = ["a.o", "-lpcre2-8", "-o", "out"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(macos_minimal_link_args(&linux).is_none());
    }

    #[test]
    fn macos_lli_runtime_loads_all_rust_objects_before_the_native_fallback_archive() {
        let link = generate_macos_lli_runtime_link(
            Path::new("native.a"),
            Path::new("rust.a"),
            Path::new("runtime.dylib"),
        );
        let args = link.args();
        let inputs = [
            "-dynamiclib",
            "-Xlinker",
            "-force_load",
            "-Xlinker",
            "rust.a",
            "native.a",
        ];
        assert!(args.windows(inputs.len()).any(|part| part == inputs));
        assert!(args.iter().any(|arg| arg == "-liconv"));
        assert!(args.windows(2).any(|part| part == ["-o", "runtime.dylib"]));
    }

    #[test]
    fn windows_gui_link_keeps_cli_and_angle_separate() {
        let mut args = Vec::new();
        windows_gui_link_args(&mut args, None, Some("sdk".into()));
        windows_gui_link_args(&mut args, Some(OsString::new()), None);
        assert!(args.is_empty());
        let dir = PathBuf::from(r"C:\Reml GUI\検証用");
        windows_gui_link_args(&mut args, Some(dir.clone().into_os_string()), None);
        assert_eq!(args[0], dir.join("libreskia.lib").as_os_str());
        for name in [
            "user32", "gdi32", "comctl32", "imm32", "dwrite", "winmm", "xinput",
        ] {
            let expected = OsString::from(format!("{name}.lib"));
            assert_eq!(args.iter().filter(|arg| **arg == expected).count(), 1);
        }
        assert_eq!(args.len(), 8);
        let mut enabled = Vec::new();
        windows_gui_link_args(
            &mut enabled,
            Some(dir.into_os_string()),
            Some("SDK 共有".into()),
        );
        // Windows では結合した区切りが `\` になるため、パスの構成要素で比較する。
        assert_eq!(
            Path::new(&enabled[0]),
            Path::new("SDK 共有/lib/windows/x86_64/msvc/shared/accesskit.lib")
        );
        assert_eq!(enabled[1..], args);
    }

    #[test]
    fn generate_link_command_windows() {
        let obj = PathBuf::from(r"C:\temp\test.obj");
        let runtime = PathBuf::from(r"C:\temp\reml_runtime.lib");
        let rust_runtime = PathBuf::from(r"C:\temp\reml_runtime_rust.lib");
        let output = PathBuf::from(r"C:\temp\result.exe");
        let cmd = generate_link_command(Platform::Windows, &obj, &runtime, &rust_runtime, &output)
            .unwrap();
        assert_eq!(cmd.program(), "clang-cl");
        let args: Vec<String> = cmd
            .args()
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&obj.to_string_lossy().into_owned()));
        assert!(args.contains(&runtime.to_string_lossy().into_owned()));
        assert!(args.contains(&rust_runtime.to_string_lossy().into_owned()));
        assert!(args.contains(&format!("/Fe:{}", output.display())));
        assert!(args.contains(&"pcre2-8.lib".to_string()));

        let import = Path::new(r"C:\Reml tools\pcre2-8.lib");
        let cmd = generate_link_command_with_pcre2(
            Platform::Windows,
            &obj,
            &runtime,
            &rust_runtime,
            &output,
            Some(import),
        )
        .unwrap();
        assert!(cmd.args().iter().any(|arg| arg == import.as_os_str()));
        assert!(!cmd.args().iter().any(|arg| arg == "pcre2-8.lib"));
    }

    #[test]
    fn find_runtime_library_prefers_env() {
        let temp_path = env::temp_dir().join("reml_runtime_test_dummy.a");
        fs::write(&temp_path, b"dummy").unwrap();
        env::set_var("REML_RUNTIME_PATH", &temp_path);
        let found = find_runtime_library().expect("Runtime path should be found");
        assert_eq!(found, temp_path);
        env::remove_var("REML_RUNTIME_PATH");
        let _ = fs::remove_file(&temp_path);
    }
}
