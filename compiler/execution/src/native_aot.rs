//! Native AOT code generation and linker selection.

use reml_llvm_backend::target_machine::Triple;
use std::path::{Path, PathBuf};

#[cfg(any(
    all(
        target_os = "macos",
        any(target_arch = "aarch64", target_arch = "x86_64")
    ),
    all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(target_os = "windows", target_env = "msvc", target_arch = "x86_64"),
))]
mod scalar;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NativeAotTarget {
    MacArm64,
    MacX64,
    LinuxX64,
    LinuxArm64,
    WindowsX64,
}

impl NativeAotTarget {
    pub(crate) fn host() -> Option<Self> {
        if cfg!(target_os = "macos") {
            match std::env::consts::ARCH {
                "aarch64" => Some(Self::MacArm64),
                "x86_64" => Some(Self::MacX64),
                _ => None,
            }
        } else if cfg!(all(target_os = "linux", target_env = "gnu")) {
            match std::env::consts::ARCH {
                "x86_64" => Some(Self::LinuxX64),
                "aarch64" => Some(Self::LinuxArm64),
                _ => None,
            }
        } else if cfg!(all(
            target_os = "windows",
            target_env = "msvc",
            target_arch = "x86_64"
        )) {
            Some(Self::WindowsX64)
        } else {
            None
        }
    }

    pub(crate) fn llvm_triple(self) -> Triple {
        match self {
            Self::MacArm64 => Triple::AppleDarwinArm64,
            Self::MacX64 => Triple::AppleDarwin,
            Self::LinuxX64 => Triple::LinuxGNU,
            Self::LinuxArm64 => Triple::LinuxGNUArm64,
            Self::WindowsX64 => Triple::WindowsMSVC,
        }
    }

    pub(crate) fn triple(self) -> &'static str {
        match self {
            Self::MacArm64 => "aarch64-apple-macosx15.0.0",
            Self::MacX64 => "x86_64-apple-macosx15.0.0",
            _ => self.llvm_triple().as_str(),
        }
    }

    pub(crate) fn qbe_target(self) -> &'static str {
        match self {
            Self::MacArm64 => "arm64_apple",
            Self::MacX64 => "amd64_apple",
            Self::LinuxX64 => "amd64_sysv",
            Self::LinuxArm64 => "arm64",
            Self::WindowsX64 => "amd64_win",
        }
    }

    pub(crate) fn is_macos(self) -> bool {
        matches!(self, Self::MacArm64 | Self::MacX64)
    }

    fn accepts(self, target: &str) -> bool {
        target == "native"
            || match self {
                Self::MacArm64 => matches!(
                    target,
                    "aarch64-macos" | "macos-aarch64" | "aarch64-apple-darwin"
                ),
                Self::MacX64 => matches!(
                    target,
                    "x86_64-macos" | "macos-x86_64" | "x86_64-apple-darwin"
                ),
                Self::LinuxX64 => matches!(target, "x86_64-linux" | "x86_64-unknown-linux-gnu"),
                Self::LinuxArm64 => matches!(target, "aarch64-linux" | "aarch64-unknown-linux-gnu"),
                Self::WindowsX64 => matches!(
                    target,
                    "x86_64-windows" | "x86_64-pc-windows-msvc" | "x86_64-windows-msvc"
                ),
            }
    }
}

#[cfg(test)]
mod tests {
    use super::{LlvmRoute, NativeAotOptions, NativeAotTarget, NativeBackend};

    #[test]
    fn mlir_requires_a_supported_native_llvm_host() {
        let direct = NativeAotOptions::default();
        assert_eq!(direct.llvm_route, LlvmRoute::Direct);
        assert_eq!(direct.selected_target("native").unwrap(), None);
        let supported = matches!(
            NativeAotTarget::host(),
            Some(NativeAotTarget::MacArm64 | NativeAotTarget::LinuxX64)
        );
        for optimize in [false, true] {
            let mlir = NativeAotOptions {
                llvm_route: LlvmRoute::Mlir { optimize },
                ..direct
            };
            assert_eq!(mlir.validate("native").is_ok(), supported);
            assert!(mlir.validate("wasm32-wasip2").is_err());
            for backend in [NativeBackend::Qbe, NativeBackend::Cranelift] {
                assert!(NativeAotOptions { backend, ..mlir }
                    .validate("native")
                    .is_err());
            }
        }
    }

    #[test]
    fn windows_msvc_accepts_the_public_cli_native_target_name() {
        let target = NativeAotTarget::WindowsX64;
        assert!(target.accepts("x86_64-windows"));
        assert!(!target.accepts("x86_64-pc-windows-gnu"));
        assert!(!target.accepts("aarch64-windows"));
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NativeBackend {
    #[default]
    Llvm,
    Qbe,
    Cranelift,
}

impl NativeBackend {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "llvm" => Some(Self::Llvm),
            "qbe" => Some(Self::Qbe),
            "cranelift" => Some(Self::Cranelift),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Llvm => "llvm",
            Self::Qbe => "qbe",
            Self::Cranelift => "cranelift",
        }
    }

    pub(crate) fn stages(self) -> &'static [&'static str] {
        match self {
            Self::Llvm => crate::AOT_STAGE_ORDER,
            Self::Qbe => &["frontend", "backend", "qbe", "assemble", "link"],
            Self::Cranelift => &["frontend", "backend", "link"],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NativeLinker {
    #[default]
    Default,
    Lld,
    Mold,
}

impl NativeLinker {
    const WINDOWS_MOLD_UNSUPPORTED: &str = "Windows x64 では mold を選択できません";

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Default),
            "lld" => Some(Self::Lld),
            "mold" => Some(Self::Mold),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Lld => "lld",
            Self::Mold => "mold",
        }
    }

    pub(crate) fn executable(self, target: NativeAotTarget) -> Result<Option<PathBuf>, String> {
        let (key, name) = match (self, target) {
            (Self::Default, _) => return Ok(None),
            (Self::Lld, NativeAotTarget::MacArm64 | NativeAotTarget::MacX64) => {
                ("REML_LD64_LLD", "ld64.lld")
            }
            (Self::Mold, NativeAotTarget::MacArm64 | NativeAotTarget::MacX64) => {
                ("REML_MOLD", "ld64.mold")
            }
            (Self::Lld, NativeAotTarget::LinuxX64 | NativeAotTarget::LinuxArm64) => {
                ("REML_LD_LLD", "ld.lld")
            }
            (Self::Mold, NativeAotTarget::LinuxX64 | NativeAotTarget::LinuxArm64) => {
                ("REML_MOLD", "mold")
            }
            (Self::Lld, NativeAotTarget::WindowsX64) => ("REML_LLD_LINK", "lld-link.exe"),
            (Self::Mold, NativeAotTarget::WindowsX64) => {
                return Err(Self::WINDOWS_MOLD_UNSUPPORTED.into());
            }
        };
        let path = tool_path(key, name)?;
        // Mach-O mode is selected from the invocation name, so retain the symbolic link name.
        if target.is_macos() && path.file_name().and_then(|part| part.to_str()) != Some(name) {
            return Err(format!(
                "{key} には {name} の名前で起動できるパスを指定してください"
            ));
        }
        if target == NativeAotTarget::WindowsX64
            && !path
                .file_name()
                .and_then(|part| part.to_str())
                .is_some_and(|part| part.eq_ignore_ascii_case(name))
        {
            return Err(format!("{key} に {name} のパスを指定してください"));
        }
        Ok(Some(path))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LlvmRoute {
    #[default]
    Direct,
    Mlir {
        optimize: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NativeAotOptions {
    pub llvm_route: LlvmRoute,
    pub backend: NativeBackend,
    pub linker: NativeLinker,
}

impl NativeAotOptions {
    pub fn validate(self, target: &str) -> Result<(), String> {
        self.selected_target(target).map(|_| ())
    }

    pub(crate) fn selected_target(self, target: &str) -> Result<Option<NativeAotTarget>, String> {
        if self == Self::default() {
            return Ok(None);
        }
        let host = NativeAotTarget::host()
            .filter(|host| host.accepts(target))
            .ok_or_else(|| {
                "バックエンドとリンカは macOS・GNU 系 Linux の x86-64／arm64 と Windows MSVC x64 のネイティブ AOT で選択できます".to_string()
            })?;
        if matches!(self.llvm_route, LlvmRoute::Mlir { .. })
            && (self.backend != NativeBackend::Llvm
                || !matches!(host, NativeAotTarget::MacArm64 | NativeAotTarget::LinuxX64))
        {
            return Err(
                "MLIR は macOS arm64 または GNU/Linux x86-64 のネイティブ LLVM AOT で使えます"
                    .into(),
            );
        }
        if host == NativeAotTarget::WindowsX64 && self.linker == NativeLinker::Mold {
            return Err(NativeLinker::WINDOWS_MOLD_UNSUPPORTED.into());
        }
        Ok(Some(host))
    }
}

pub(crate) fn tool_path(key: &str, name: &str) -> Result<PathBuf, String> {
    tool_path_from(
        std::env::var_os(key)
            .map(PathBuf::from)
            .unwrap_or_else(|| name.into()),
    )
    .ok_or_else(|| format!("{key} または PATH から {name} を見つけられません"))
}

pub(crate) fn tool_path_from(path: PathBuf) -> Option<PathBuf> {
    let located = if path.is_absolute() || path.components().count() > 1 {
        executable_file(path)
    } else {
        let paths = std::env::var_os("PATH")?;
        std::env::split_paths(&paths).find_map(|dir| executable_file(dir.join(&path)))
    }?;
    std::path::absolute(located).ok()
}

fn executable_file(path: PathBuf) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path);
    }
    if cfg!(windows) && path.extension().is_none() {
        let path = path.with_extension(std::env::consts::EXE_EXTENSION);
        return path.is_file().then_some(path);
    }
    None
}

pub const INTERNAL_CODEGEN: &str = "__native-aot-codegen";
pub const INTERNAL_CRANELIFT_JIT: &str = "__cranelift-jit-run";
pub(crate) const UNSUPPORTED_CODEGEN_EXIT: i32 = 65;

pub enum CodegenError {
    Unsupported(String),
    #[cfg(any(
        all(
            target_os = "macos",
            any(target_arch = "aarch64", target_arch = "x86_64")
        ),
        all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(target_os = "windows", target_env = "msvc", target_arch = "x86_64"),
    ))]
    Failed(String),
}

impl From<String> for CodegenError {
    fn from(message: String) -> Self {
        Self::Unsupported(message)
    }
}

impl CodegenError {
    pub fn report(self) -> ! {
        match self {
            Self::Unsupported(message) => {
                eprintln!("{message}");
                std::process::exit(UNSUPPORTED_CODEGEN_EXIT);
            }
            #[cfg(any(
                all(
                    target_os = "macos",
                    any(target_arch = "aarch64", target_arch = "x86_64")
                ),
                all(
                    target_os = "linux",
                    target_env = "gnu",
                    any(target_arch = "x86_64", target_arch = "aarch64")
                ),
                all(target_os = "windows", target_env = "msvc", target_arch = "x86_64"),
            ))]
            Self::Failed(message) => {
                eprintln!("{message}");
                std::process::exit(1);
            }
        }
    }
}

pub fn emit(
    backend: NativeBackend,
    mir: &Path,
    output: &Path,
    optimization: &str,
) -> Result<(), CodegenError> {
    #[cfg(any(
        all(
            target_os = "macos",
            any(target_arch = "aarch64", target_arch = "x86_64")
        ),
        all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(target_os = "windows", target_env = "msvc", target_arch = "x86_64"),
    ))]
    {
        let target = NativeAotTarget::host().expect("代替コード生成のビルド対象");
        scalar::emit(backend, target, mir, output, optimization)
    }
    #[cfg(not(any(
        all(
            target_os = "macos",
            any(target_arch = "aarch64", target_arch = "x86_64")
        ),
        all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(target_os = "windows", target_env = "msvc", target_arch = "x86_64"),
    )))]
    {
        let _ = (backend, mir, output, optimization);
        Err(CodegenError::Unsupported(
            "対象ホストで代替コード生成を利用できません".into(),
        ))
    }
}

#[cfg(feature = "cranelift-jit")]
pub fn run_cranelift_jit(mir: &Path, optimization: &str) -> Result<i32, CodegenError> {
    let target = NativeAotTarget::host().ok_or_else(|| {
        CodegenError::Unsupported("対象ホストで Cranelift JIT を利用できません".into())
    })?;
    scalar::run_jit(target, mir, optimization)
}

#[cfg(feature = "cranelift-jit")]
pub struct CraneliftJitOutput {
    pub status: std::process::ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
}

#[cfg(feature = "cranelift-jit")]
pub fn run_cranelift_jit_isolated(
    executor: &Path,
    mir: &Path,
    optimization: &str,
    timeout_ms: Option<u64>,
) -> std::io::Result<CraneliftJitOutput> {
    let args = vec![
        INTERNAL_CRANELIFT_JIT.to_string(),
        mir.to_string_lossy().into_owned(),
        optimization.to_string(),
    ];
    let out = crate::command_output(executor, &args, None, timeout_ms, false)?;
    Ok(CraneliftJitOutput {
        status: out.status,
        stdout: out.stdout,
        stderr: out.stderr,
        timed_out: out.timed_out,
    })
}
