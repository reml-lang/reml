//! Configuration types for LLVM target machines.
//!
//! These types hold target triples, optimization levels, ABIs, and data layouts
//! for the Reml LLVM backend. [`TargetMachineBuilder`] assembles the configuration.

use std::fmt;

use crate::target_diagnostics::RunConfigTarget;

/// Target triple supported by the Reml LLVM backend.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::Triple;
///
/// let triple = Triple::LinuxGNU;
/// assert_eq!(triple.as_str(), "x86_64-unknown-linux-gnu");
/// ```
///
/// # Notes
///
/// - `Triple` is a copyable enum.
/// - It stores its value independently of any borrowed lifetime.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Triple {
    /// `x86_64-unknown-linux-gnu` for x86-64 Linux with the GNU ABI.
    LinuxGNU,
    /// `aarch64-unknown-linux-gnu` for Arm64 Linux with the GNU ABI.
    LinuxGNUArm64,
    /// `x86_64-apple-darwin` for x86-64 macOS.
    AppleDarwin,
    /// `arm64-apple-darwin` for Arm64 macOS.
    AppleDarwinArm64,
    /// `x86_64-pc-windows-gnu` for x86-64 Windows with the GNU ABI.
    WindowsGNU,
    /// `x86_64-pc-windows-msvc` for x86-64 Windows with the MSVC ABI.
    WindowsMSVC,
    /// Core WebAssembly target with no host convention.
    Wasm32UnknownUnknown,
    /// Core module target for the WASI 0.2 Component Model.
    Wasm32WasiP2,
}

impl Triple {
    /// Default target for the host running the backend.
    pub fn native() -> Self {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos" | "darwin", "aarch64" | "arm64") => Self::AppleDarwinArm64,
            ("macos" | "darwin", _) => Self::AppleDarwin,
            ("windows", _) => Self::WindowsMSVC,
            ("linux", "aarch64") => Self::LinuxGNUArm64,
            _ => Self::LinuxGNU,
        }
    }

    /// Returns the LLVM target triple string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::Triple;
    ///
    /// assert_eq!(Triple::AppleDarwin.as_str(), "x86_64-apple-darwin");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `&'static str` without transferring ownership.
    /// - The string is stored in static memory and has a `'static` lifetime.
    /// - The string is immutable and can be shared safely between threads.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Triple::LinuxGNU => "x86_64-unknown-linux-gnu",
            Triple::LinuxGNUArm64 => "aarch64-unknown-linux-gnu",
            Triple::AppleDarwin => "x86_64-apple-darwin",
            Triple::AppleDarwinArm64 => "arm64-apple-darwin",
            Triple::WindowsGNU => "x86_64-pc-windows-gnu",
            Triple::WindowsMSVC => "x86_64-pc-windows-msvc",
            Triple::Wasm32UnknownUnknown => "wasm32-unknown-unknown",
            Triple::Wasm32WasiP2 => "wasm32-unknown-wasip2",
        }
    }
}

impl Triple {
    /// Platform label for the Reml backend.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::Triple;
    ///
    /// assert_eq!(Triple::LinuxGNU.platform_label(), "linux-x86_64");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `&'static str` without transferring ownership.
    /// - The string is stored in static memory and has a `'static` lifetime.
    /// - The string is immutable and can be shared safely between threads.
    pub fn platform_label(&self) -> &'static str {
        match self {
            Triple::LinuxGNU => "linux-x86_64",
            Triple::LinuxGNUArm64 => "linux-arm64",
            Triple::AppleDarwin => "macos-x86_64",
            Triple::AppleDarwinArm64 => "macos-arm64",
            Triple::WindowsGNU | Triple::WindowsMSVC => "windows-msvc-x64",
            Triple::Wasm32UnknownUnknown => "wasm32-core",
            Triple::Wasm32WasiP2 => "wasm32-wasip2",
        }
    }

    /// Normalized CPU architecture name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::Triple;
    ///
    /// assert_eq!(Triple::AppleDarwinArm64.canonical_arch(), "arm64");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `&'static str` without transferring ownership.
    /// - The string is stored in static memory and has a `'static` lifetime.
    /// - The string is immutable and can be shared safely between threads.
    pub fn canonical_arch(&self) -> &'static str {
        match self {
            Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64 => "arm64",
            Triple::AppleDarwin => "x86_64",
            Triple::Wasm32UnknownUnknown | Triple::Wasm32WasiP2 => "wasm32",
            _ => "x86_64",
        }
    }
}

impl Triple {
    /// Resolves a `Triple` from a string.
    fn from_str(triple: &str) -> Option<Self> {
        match triple.to_ascii_lowercase().as_str() {
            "x86_64-unknown-linux-gnu" | "x86_64-linux-gnu" | "x86_64-linux" => {
                Some(Triple::LinuxGNU)
            }
            "aarch64-unknown-linux-gnu" | "aarch64-linux-gnu" | "aarch64-linux" => {
                Some(Triple::LinuxGNUArm64)
            }
            "x86_64-apple-darwin" => Some(Triple::AppleDarwin),
            "arm64-apple-darwin" | "aarch64-apple-darwin" => Some(Triple::AppleDarwinArm64),
            "x86_64-pc-windows-gnu" | "x86_64-windows-gnu" | "x86_64-pc-windows-gcc" => {
                Some(Triple::WindowsGNU)
            }
            "x86_64-pc-windows-msvc" | "x86_64-windows-msvc" => Some(Triple::WindowsMSVC),
            "wasm32-unknown-unknown" => Some(Triple::Wasm32UnknownUnknown),
            "wasm32-wasip2" | "wasm32-unknown-wasip2" => Some(Triple::Wasm32WasiP2),
            _ => None,
        }
    }
}

impl fmt::Display for Triple {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Relocation model.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::RelocModel;
///
/// let model = RelocModel::PIC;
/// let _ = model;
/// ```
///
/// # Notes
///
/// - `RelocModel` is a copyable enum.
/// - It stores its value independently of any borrowed lifetime.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Copy, Debug)]
pub enum RelocModel {
    /// Uses the target default.
    Default,
    /// For static linking.
    Static,
    /// For position-independent code.
    PIC,
    /// Equivalent to `-mdynamic-no-pic`.
    DynamicNoPic,
}

/// Code model.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::CodeModel;
///
/// let model = CodeModel::Small;
/// let _ = model;
/// ```
///
/// # Notes
///
/// - `CodeModel` is a copyable enum.
/// - It stores its value independently of any borrowed lifetime.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Copy, Debug)]
pub enum CodeModel {
    /// Uses the target default.
    Default,
    /// Assumes small code and data regions.
    Small,
    /// Assumes a kernel address space.
    Kernel,
    /// Assumes a medium address space.
    Medium,
    /// Assumes a large address space.
    Large,
}

/// Optimization level.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::OptimizationLevel;
///
/// let level = OptimizationLevel::O2;
/// let _ = level;
/// ```
///
/// # Notes
///
/// - `OptimizationLevel` is a copyable enum.
/// - It stores its value independently of any borrowed lifetime.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Copy, Debug)]
pub enum OptimizationLevel {
    /// No optimization.
    O0,
    /// Basic optimization.
    O1,
    /// Standard optimization.
    O2,
    /// Highest optimization level.
    O3,
    /// Optimizes for size.
    Os,
}

/// Data layout string and related information.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::DataLayoutSpec;
///
/// let layout = DataLayoutSpec::system_v();
/// assert!(layout.description.contains("e-m:e"));
/// ```
///
/// # Notes
///
/// - `DataLayoutSpec` owns the `description` string.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct DataLayoutSpec {
    /// LLVM data layout string.
    pub description: String,
}

impl DataLayoutSpec {
    /// Creates a specification from a data layout string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::DataLayoutSpec;
    ///
    /// let layout = DataLayoutSpec::new("e-m:e");
    /// assert_eq!(layout.description, "e-m:e");
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `layout` into `DataLayoutSpec`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn new(layout: impl Into<String>) -> Self {
        Self {
            description: layout.into(),
        }
    }

    /// Default data layout for the System V ABI.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::DataLayoutSpec;
    ///
    /// let layout = DataLayoutSpec::system_v();
    /// let _ = layout;
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `DataLayoutSpec` owns its string.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn system_v() -> Self {
        Self::new(TargetSpec::for_triple(Triple::LinuxGNU).data_layout)
    }

    /// Returns the pointer size of the specified address space in bits.
    ///
    /// LLVM defaults to a 64-bit pointer when the data layout omits a default pointer
    /// specification. Address spaces without an explicit specification use
    /// the default pointer specification.
    pub fn pointer_size_bits(&self, address_space: u32) -> u32 {
        self.pointer_component(address_space)
            .and_then(|component| component.split(':').nth(1))
            .and_then(|value| value.parse().ok())
            .or_else(|| {
                self.pointer_component(0)
                    .and_then(|component| component.split(':').nth(1))
                    .and_then(|value| value.parse().ok())
            })
            .unwrap_or(64)
    }

    /// Returns the pointer ABI alignment of the specified address space in bits.
    pub fn pointer_abi_alignment_bits(&self, address_space: u32) -> u32 {
        self.pointer_component(address_space)
            .and_then(|component| component.split(':').nth(2))
            .and_then(|value| value.parse().ok())
            .or_else(|| {
                self.pointer_component(0)
                    .and_then(|component| component.split(':').nth(2))
                    .and_then(|value| value.parse().ok())
            })
            .unwrap_or(64)
    }

    fn pointer_component(&self, address_space: u32) -> Option<&str> {
        self.description.split('-').find(|component| {
            let Some(rest) = component.strip_prefix('p') else {
                return false;
            };
            let address = rest
                .split(':')
                .next()
                .filter(|value| !value.is_empty())
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            address == address_space
        })
    }
}

/// Windows toolchain configuration.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::WindowsToolchainConfig;
///
/// let config = WindowsToolchainConfig {
///     toolchain_name: "msvc".to_string(),
///     llc_path: "C:\\llvm\\bin\\llc.exe".to_string(),
///     opt_path: "C:\\llvm\\bin\\opt.exe".to_string(),
/// };
/// let _ = config;
/// ```
///
/// # Notes
///
/// - `WindowsToolchainConfig` owns each path string.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct WindowsToolchainConfig {
    /// Toolchain identifier, such as `msvc`.
    pub toolchain_name: String,
    /// Path to the `llc` executable.
    pub llc_path: String,
    /// Path to the `opt` executable.
    pub opt_path: String,
}

/// Internal defaults for a target machine selected by `Triple`.
#[derive(Clone, Copy, Debug)]
struct TargetSpec {
    /// Target triple.
    triple: Triple,
    /// LLVM CPU name.
    cpu: &'static str,
    /// Default CPU feature string.
    default_features: &'static str,
    /// Default data layout string.
    data_layout: &'static str,
    /// Backend ABI name.
    abi: &'static str,
}

impl TargetSpec {
    /// Builds the defaults for the specified target triple.
    fn for_triple(triple: Triple) -> Self {
        match triple {
            Triple::LinuxGNU => TargetSpec {
                triple,
                cpu: "x86-64",
                default_features: "+sse4.2,+popcnt",
                // Use LLVM 19's x86-64 Linux data layout. Matching ORC's host target machine
                // avoids a layout mismatch when adding a module to the JIT.
                data_layout: "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
                abi: "system_v",
            },
            Triple::LinuxGNUArm64 => TargetSpec {
                triple,
                cpu: "generic",
                default_features: "",
                // Use the same layout as LLVM 19 for GNU AArch64.
                data_layout: "e-m:e-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128-Fn32",
                abi: "aapcs64",
            },
            Triple::AppleDarwin => TargetSpec {
                triple,
                cpu: "x86-64",
                default_features: "",
                data_layout: "e-m:o-i64:64-f80:128-n8:16:32:64-S128",
                abi: "darwin_amd64",
            },
            Triple::AppleDarwinArm64 => TargetSpec {
                triple,
                cpu: "apple-m1",
                default_features: "",
                // LLVM 19's AArch64 Darwin target machine includes Fn32.
                // Keeping this canonical layout is required when the same
                // module is handed to ORC instead of going through llc.
                data_layout: "e-m:o-i64:64-i128:128-n32:64-S128-Fn32",
                abi: "darwin_aapcs64",
            },
            Triple::WindowsGNU => TargetSpec {
                triple,
                cpu: "x86-64",
                default_features: "+sse4.2,+popcnt",
                data_layout: "e-m:w-p:64:64-f64:64:64-v128:128:128-a:0:64",
                abi: "gnu",
            },
            Triple::WindowsMSVC => TargetSpec {
                triple,
                cpu: "x86-64",
                default_features: "+sse4.2,+popcnt",
                // LLVM 19's x86_64-pc-windows-msvc layout. ORC requires the
                // module layout to match its host target machine exactly.
                data_layout: "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
                abi: "msvc",
            },
            Triple::Wasm32UnknownUnknown => TargetSpec {
                triple,
                cpu: "generic",
                default_features: "",
                data_layout: "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-n32:64-S128-ni:1:10:20",
                abi: "wasm",
            },
            Triple::Wasm32WasiP2 => TargetSpec {
                triple,
                cpu: "generic",
                default_features: "",
                data_layout: "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-n32:64-S128-ni:1:10:20",
                abi: "wasm_component",
            },
        }
    }

    /// Derives defaults from the runtime configuration.
    fn from_run_config(run_config: &RunConfigTarget) -> Self {
        let triple = Self::resolve_triple(run_config);
        Self::for_triple(triple)
    }

    /// Determines the `Triple` from the runtime configuration.
    fn resolve_triple(run_config: &RunConfigTarget) -> Triple {
        if let Some(triple_name) = &run_config.triple {
            if let Some(triple) = Triple::from_str(triple_name) {
                return triple;
            }
        }
        let os = run_config.os.to_ascii_lowercase();
        let arch = run_config.arch.to_ascii_lowercase();
        if os.starts_with("mac") || os.starts_with("darwin") {
            if arch.starts_with("aarch64") || arch.starts_with("arm64") {
                return Triple::AppleDarwinArm64;
            }
            return Triple::AppleDarwin;
        }
        if os.starts_with("windows") || os.starts_with("win") {
            if let Some(abi) = &run_config.abi {
                if abi.to_ascii_lowercase().contains("msvc") {
                    return Triple::WindowsMSVC;
                }
            }
            return Triple::WindowsGNU;
        }
        if arch == "wasm32" || os == "wasi" || os == "wasip2" {
            if os == "wasi" || os == "wasip2" || run_config.env.as_deref() == Some("wasip2") {
                return Triple::Wasm32WasiP2;
            }
            return Triple::Wasm32UnknownUnknown;
        }
        if os == "linux" && matches!(arch.as_str(), "aarch64" | "arm64") {
            return Triple::LinuxGNUArm64;
        }
        Triple::LinuxGNU
    }

    /// Combines default and additional features.
    fn merge_features(&self, extras: &[String]) -> String {
        let mut parts = Vec::new();
        if !self.default_features.trim().is_empty() {
            parts.push(self.default_features.trim().to_string());
        }
        for feature in extras {
            let trimmed = feature.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
        parts.join(",")
    }
}

/// Builder for a target machine.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{TargetMachineBuilder, Triple};
///
/// let machine = TargetMachineBuilder::for_triple(Triple::LinuxGNU).build();
/// let _ = machine;
/// ```
///
/// # Notes
///
/// - `TargetMachineBuilder` owns its settings and stores no borrows.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetMachineBuilder {
    /// Target triple.
    triple: Triple,
    /// LLVM CPU name.
    cpu: String,
    /// LLVM CPU feature string.
    features: String,
    /// Relocation model.
    reloc_model: RelocModel,
    /// Code model.
    code_model: CodeModel,
    /// Optimization level.
    opt_level: OptimizationLevel,
    /// Data layout configuration.
    data_layout: DataLayoutSpec,
    /// Windows toolchain configuration.
    windows_toolchain: Option<WindowsToolchainConfig>,
    /// Backend ABI name.
    backend_abi: String,
}

impl Default for TargetMachineBuilder {
    fn default() -> Self {
        let spec = TargetSpec::for_triple(Triple::LinuxGNU);
        Self {
            triple: spec.triple,
            cpu: spec.cpu.into(),
            features: spec.default_features.into(),
            reloc_model: RelocModel::Default,
            code_model: CodeModel::Default,
            opt_level: OptimizationLevel::O2,
            data_layout: DataLayoutSpec::new(spec.data_layout),
            windows_toolchain: None,
            backend_abi: spec.abi.into(),
        }
    }
}

impl TargetMachineBuilder {
    /// Creates a builder with default settings.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let builder = TargetMachineBuilder::new();
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `TargetMachineBuilder` owns its settings and stores no borrows.
    /// - It holds no references, so it has no borrowed lifetime constraints.
    /// - It has no shared mutable state and can be shared safely between threads.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a builder using defaults for the specified target triple.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{TargetMachineBuilder, Triple};
    ///
    /// let builder = TargetMachineBuilder::for_triple(Triple::AppleDarwinArm64);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `TargetMachineBuilder` owns its settings and stores no borrows.
    /// - It holds no references, so it has no borrowed lifetime constraints.
    /// - It has no shared mutable state and can be shared safely between threads.
    pub fn for_triple(triple: Triple) -> Self {
        let spec = TargetSpec::for_triple(triple);
        Self {
            triple: spec.triple,
            cpu: spec.cpu.into(),
            features: spec.default_features.into(),
            reloc_model: RelocModel::Default,
            code_model: CodeModel::Default,
            opt_level: OptimizationLevel::O2,
            data_layout: DataLayoutSpec::new(spec.data_layout),
            windows_toolchain: None,
            backend_abi: spec.abi.into(),
        }
    }

    /// Loads settings from a `RunConfigTarget`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{RunConfigTarget, TargetMachineBuilder};
    ///
    /// let mut run_config = RunConfigTarget::default();
    /// run_config.os = "macos".to_string();
    /// run_config.arch = "aarch64".to_string();
    ///
    /// let builder = TargetMachineBuilder::new().from_run_config(&run_config);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows `run_config` without taking ownership.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn from_run_config(mut self, run_config: &RunConfigTarget) -> Self {
        let spec = TargetSpec::from_run_config(run_config);
        let merged_features = spec.merge_features(&run_config.features);
        self.triple = spec.triple;
        self.cpu = spec.cpu.into();
        self.features = spec.default_features.into();
        self.data_layout = DataLayoutSpec::new(spec.data_layout);
        self.backend_abi = spec.abi.into();
        if !merged_features.is_empty() && merged_features != spec.default_features {
            self.features = merged_features;
        }
        self
    }

    /// Sets the target triple.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{TargetMachineBuilder, Triple};
    ///
    /// let builder = TargetMachineBuilder::new().with_triple(Triple::WindowsMSVC);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `triple`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_triple(mut self, triple: Triple) -> Self {
        self.triple = triple;
        self
    }

    /// Sets the CPU name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let builder = TargetMachineBuilder::new().with_cpu("x86-64");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `cpu` into `TargetMachineBuilder`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_cpu(mut self, cpu: impl Into<String>) -> Self {
        self.cpu = cpu.into();
        self
    }

    /// Sets the CPU feature string.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let builder = TargetMachineBuilder::new().with_features("+sse4.2,+popcnt");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `features` into `TargetMachineBuilder`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_features(mut self, features: impl Into<String>) -> Self {
        self.features = features.into();
        self
    }

    /// Sets the relocation model.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{RelocModel, TargetMachineBuilder};
    ///
    /// let builder = TargetMachineBuilder::new().with_relocation_model(RelocModel::PIC);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `model`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_relocation_model(mut self, model: RelocModel) -> Self {
        self.reloc_model = model;
        self
    }

    /// Sets the code model.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{CodeModel, TargetMachineBuilder};
    ///
    /// let builder = TargetMachineBuilder::new().with_code_model(CodeModel::Small);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `model`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_code_model(mut self, model: CodeModel) -> Self {
        self.code_model = model;
        self
    }

    /// Sets the optimization level.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{OptimizationLevel, TargetMachineBuilder};
    ///
    /// let builder = TargetMachineBuilder::new().with_optimization_level(OptimizationLevel::O3);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Copies `level`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_optimization_level(mut self, level: OptimizationLevel) -> Self {
        self.opt_level = level;
        self
    }

    /// Sets the data layout.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{DataLayoutSpec, TargetMachineBuilder};
    ///
    /// let layout = DataLayoutSpec::system_v();
    /// let builder = TargetMachineBuilder::new().with_data_layout(layout);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `layout` into `TargetMachineBuilder`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_data_layout(mut self, layout: DataLayoutSpec) -> Self {
        self.data_layout = layout;
        self
    }

    /// Sets the Windows toolchain configuration.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{TargetMachineBuilder, WindowsToolchainConfig};
    ///
    /// let config = WindowsToolchainConfig {
    ///     toolchain_name: "msvc".to_string(),
    ///     llc_path: "C:\\llvm\\bin\\llc.exe".to_string(),
    ///     opt_path: "C:\\llvm\\bin\\opt.exe".to_string(),
    /// };
    /// let builder = TargetMachineBuilder::new().with_windows_toolchain(config);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `config` into `TargetMachineBuilder`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_windows_toolchain(mut self, config: WindowsToolchainConfig) -> Self {
        self.windows_toolchain = Some(config);
        self
    }

    /// Sets the backend ABI name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let builder = TargetMachineBuilder::new().with_backend_abi("system_v");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `abi` into `TargetMachineBuilder`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn with_backend_abi(mut self, abi: impl Into<String>) -> Self {
        self.backend_abi = abi.into();
        self
    }

    /// Builds a target machine.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let _ = machine;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of the configuration into `TargetMachine`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - The returned value has no shared mutable state and can be shared safely between threads.
    pub fn build(self) -> TargetMachine {
        TargetMachine {
            triple: self.triple,
            cpu: self.cpu,
            features: self.features,
            reloc_model: self.reloc_model,
            code_model: self.code_model,
            opt_level: self.opt_level,
            data_layout: self.data_layout,
            windows_toolchain: self.windows_toolchain,
            backend_abi: self.backend_abi,
        }
    }
}

/// Configured target machine.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::TargetMachineBuilder;
///
/// let machine = TargetMachineBuilder::new().build();
/// let _ = machine;
/// ```
///
/// # Notes
///
/// - `TargetMachine` owns its settings and stores no borrows.
/// - It holds no references, so it has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct TargetMachine {
    /// Target triple.
    pub triple: Triple,
    /// LLVM CPU name.
    pub cpu: String,
    /// LLVM CPU feature string.
    pub features: String,
    /// Relocation model.
    pub reloc_model: RelocModel,
    /// Code model.
    pub code_model: CodeModel,
    /// Optimization level.
    pub opt_level: OptimizationLevel,
    /// Data layout configuration.
    pub data_layout: DataLayoutSpec,
    /// Windows toolchain configuration.
    pub windows_toolchain: Option<WindowsToolchainConfig>,
    /// Backend ABI name.
    backend_abi: String,
}

impl TargetMachine {
    /// Seals the backend's actual physical target and data layout in the proof artifact.
    pub fn physical_layout_artifact(
        &self,
        semantic_target_sha256: impl Into<String>,
    ) -> Result<
        reml_contracts::target_layout::PhysicalTargetLayoutArtifact,
        reml_contracts::target_layout::PhysicalTargetLayoutError,
    > {
        let features = self
            .features
            .split(',')
            .map(str::trim)
            .filter(|feature| !feature.is_empty())
            .map(str::to_string)
            .collect();
        reml_contracts::target_layout::PhysicalTargetLayoutArtifact::seal(
            semantic_target_sha256.into(),
            self.triple.as_str().into(),
            self.cpu.clone(),
            features,
            self.backend_abi.clone(),
            self.data_layout.description.clone(),
            u16::try_from(self.data_layout.pointer_size_bits(0))
                .expect("pointer width fits target layout artifact"),
            u16::try_from(self.data_layout.pointer_abi_alignment_bits(0))
                .expect("pointer alignment fits target layout artifact"),
        )
    }

    /// Checks whether the target generates a core WebAssembly module or a component.
    pub const fn is_wasm(&self) -> bool {
        matches!(
            self.triple,
            Triple::Wasm32UnknownUnknown | Triple::Wasm32WasiP2
        )
    }

    /// Returns the backend ABI name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// assert_eq!(machine.backend_abi(), "system_v");
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a borrowed `&str` without transferring ownership.
    /// - The returned borrow is tied to `self`.
    /// - The returned string is immutable and can be shared safely between threads.
    pub fn backend_abi(&self) -> &str {
        &self.backend_abi
    }

    /// Returns a string describing the target machine.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::TargetMachineBuilder;
    ///
    /// let machine = TargetMachineBuilder::new().build();
    /// let summary = machine.describe();
    /// assert!(summary.contains("Triple="));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned string.
    /// - The string holds no references and has no borrowed lifetime constraints.
    /// - The returned string is immutable through shared references and can be shared safely between threads.
    pub fn describe(&self) -> String {
        format!(
            "Triple={} ABI={} CPU={} features={} layout={}",
            self.triple, self.backend_abi, self.cpu, self.features, self.data_layout.description
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{DataLayoutSpec, TargetMachineBuilder, Triple};

    #[test]
    fn wasm_targets_keep_canonical_llvm_triples_and_32_bit_layout() {
        for (triple, expected) in [
            (Triple::Wasm32UnknownUnknown, "wasm32-unknown-unknown"),
            (Triple::Wasm32WasiP2, "wasm32-unknown-wasip2"),
        ] {
            let machine = TargetMachineBuilder::for_triple(triple).build();
            assert_eq!(machine.triple.as_str(), expected);
            assert_eq!(machine.data_layout.pointer_size_bits(0), 32);
            assert_eq!(machine.data_layout.pointer_abi_alignment_bits(0), 32);
            assert_eq!(machine.triple.canonical_arch(), "wasm32");
        }
    }

    #[test]
    fn physical_layout_artifact_separates_native_and_wasm_target_identity() {
        let native = TargetMachineBuilder::for_triple(Triple::AppleDarwinArm64)
            .build()
            .physical_layout_artifact("a".repeat(64))
            .unwrap();
        let wasm = TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown)
            .build()
            .physical_layout_artifact("a".repeat(64))
            .unwrap();
        assert_eq!(native.pointer_width_bits, 64);
        assert_eq!(wasm.pointer_width_bits, 32);
        assert_ne!(native.target_triple, wasm.target_triple);
        assert_ne!(native.layout_sha256, wasm.layout_sha256);
    }

    #[test]
    fn pointer_layout_uses_address_space_override_then_default() {
        let layout = DataLayoutSpec::new("e-p:32:32-p10:8:8");
        assert_eq!(layout.pointer_size_bits(0), 32);
        assert_eq!(layout.pointer_abi_alignment_bits(0), 32);
        assert_eq!(layout.pointer_size_bits(10), 8);
        assert_eq!(layout.pointer_abi_alignment_bits(10), 8);
        assert_eq!(layout.pointer_size_bits(20), 32);
    }

    #[test]
    fn omitted_pointer_component_uses_llvm_default() {
        let layout = DataLayoutSpec::new("e-m:o-i64:64-n32:64-S128");
        assert_eq!(layout.pointer_size_bits(0), 64);
        assert_eq!(layout.pointer_abi_alignment_bits(0), 64);
    }

    #[test]
    fn windows_msvc_layout_matches_llvm_19_host_machine() {
        let machine = TargetMachineBuilder::for_triple(Triple::WindowsMSVC).build();
        assert_eq!(
            machine.data_layout.description,
            "e-m:w-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
        );
    }
}
