//! Capability resolution and runtime requirement utilities.
//!
//! Infers capabilities from effect names and structures the configuration supplied by the CLI.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use smol_str::SmolStr;

use super::env::StageId;
use crate::span::Span;

/// Maps Reml effects to capabilities.
struct CapabilityPattern {
    prefix: &'static str,
    id: &'static str,
}

impl CapabilityPattern {
    /// Defines a mapping from an effect prefix to a capability ID.
    const fn new(prefix: &'static str, id: &'static str) -> Self {
        Self { prefix, id }
    }
}

/// Known effect prefixes and their capabilities.
const CAPABILITY_PATTERNS: &[CapabilityPattern] = &[
    CapabilityPattern::new("io.", "io"),
    CapabilityPattern::new("file.", "io"),
    CapabilityPattern::new("fs.", "io"),
    CapabilityPattern::new("async.", "runtime.async"),
    CapabilityPattern::new("time.", "time"),
    CapabilityPattern::new("text.", "unicode"),
    CapabilityPattern::new("process.", "process"),
    CapabilityPattern::new("thread.", "thread"),
    CapabilityPattern::new("system.", "syscall"),
    CapabilityPattern::new("memory.", "memory"),
    CapabilityPattern::new("signal.", "signal"),
    CapabilityPattern::new("hardware.", "hardware"),
    CapabilityPattern::new("realtime.", "realtime"),
    CapabilityPattern::new("diagnostics.audit_ctx.", "audit"),
    CapabilityPattern::new("security.", "security"),
    CapabilityPattern::new("trace.", "trace"),
    CapabilityPattern::new("debug.", "debug"),
    CapabilityPattern::new("collection.", "mem"),
];

/// Capability names with special handling.
const SPECIAL_CAPABILITIES: &[(&str, &str)] = &[
    ("panic", "panic"),
    ("unsafe", "unsafe"),
    ("ffi", "ffi"),
    ("io", "io"),
    ("io.network.raw", "io.network.raw"),
    ("io.network.raw.tcp", "io.network.raw.tcp"),
    ("io.network.raw.udp", "io.network.raw.udp"),
    ("io.network.raw.packet", "io.network.raw.packet"),
    ("io.filesystem.raw", "io.filesystem.raw"),
    ("io.filesystem.raw.posix", "io.filesystem.raw.posix"),
    ("io.filesystem.raw.win32", "io.filesystem.raw.win32"),
    ("syscall", "syscall"),
    ("thread", "thread"),
    ("thread.local", "thread.local"),
    ("debug", "debug"),
    ("unicode", "unicode"),
    ("unicode.casefold.simple", "unicode.casefold.simple"),
    ("unicode.casefold.full", "unicode.casefold.full"),
    ("unicode.nfc", "unicode.nfc"),
    ("unicode.nfd", "unicode.nfd"),
    ("unicode.nfkc", "unicode.nfkc"),
    ("unicode.nfkd", "unicode.nfkd"),
    ("process", "process"),
    ("signal", "signal"),
    ("hardware", "hardware"),
    ("realtime", "realtime"),
    ("runtime", "runtime"),
    ("runtime.async", "runtime.async"),
    ("io.async", "runtime.async"),
    ("runtime.actor", "runtime.actor"),
    ("metrics", "metrics"),
    ("audit", "audit"),
    ("time", "time"),
    ("memory", "memory"),
    ("mem", "mem"),
    ("security", "security"),
    ("trace", "trace"),
    ("native.embed", "native.embed"),
    ("native.inline_asm", "native.inline_asm"),
    ("native.llvm_ir", "native.llvm_ir"),
    (
        "platform.win32.kernel32.call",
        "platform.win32.kernel32.call",
    ),
    (
        "platform.macos.cocoa.foundation.call",
        "platform.macos.cocoa.foundation.call",
    ),
    (
        "platform.macos.cocoa.foundation.objc.call",
        "platform.macos.cocoa.foundation.objc.call",
    ),
    ("platform.posix.libc.call", "platform.posix.libc.call"),
    (
        "platform.posix.libc.gnu.call",
        "platform.posix.libc.gnu.call",
    ),
    (
        "platform.posix.libc.gnu.v2.call",
        "platform.posix.libc.gnu.v2.call",
    ),
    (
        "platform.posix.libc.gnu.v3.call",
        "platform.posix.libc.gnu.v3.call",
    ),
    (
        "platform.posix.libc.gnu.v4.call",
        "platform.posix.libc.gnu.v4.call",
    ),
    (
        "platform.posix.libc.musl.call",
        "platform.posix.libc.musl.call",
    ),
    (
        "platform.posix.libc.musl.v2.call",
        "platform.posix.libc.musl.v2.call",
    ),
    (
        "platform.posix.libc.musl.v3.call",
        "platform.posix.libc.musl.v3.call",
    ),
    (
        "platform.posix.libc.musl.v4.call",
        "platform.posix.libc.musl.v4.call",
    ),
    ("platform.posix.signal.call", "platform.posix.signal.call"),
    (
        "platform.win32.kernel32.wide.call",
        "platform.win32.kernel32.wide.call",
    ),
];

/// An effect use extracted from the AST.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::EffectUsage;
/// use reml_frontend::Span;
///
/// let usage = EffectUsage::new("io.print".to_string(), Span { start: 1, end: 2 });
/// assert_eq!(usage.effect_name, "io.print");
/// ```
pub struct EffectUsage {
    /// The effect name.
    pub effect_name: String,
    /// Span of the effect use.
    pub span: Span,
}

impl EffectUsage {
    /// Creates an effect use from its name and span.
    pub fn new(effect_name: String, span: Span) -> Self {
        Self { effect_name, span }
    }
}

/// Capability metadata.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::CapabilityDescriptor;
///
/// let descriptor = CapabilityDescriptor::resolve("time.now");
/// assert_eq!(descriptor.id().as_str(), "time");
/// ```
#[derive(Debug)]
pub struct CapabilityDescriptor {
    id: SmolStr,
    stage: StageId,
    user_defined: bool,
}

impl CapabilityDescriptor {
    /// Returns the capability ID.
    pub fn id(&self) -> &SmolStr {
        &self.id
    }

    /// Returns the required capability stage.
    pub fn stage(&self) -> &StageId {
        &self.stage
    }

    /// Returns whether this is a user-defined capability.
    pub fn is_user_defined(&self) -> bool {
        self.user_defined
    }

    /// Infers capability information from an effect name.
    pub fn resolve(effect_name: &str) -> Self {
        let trimmed = effect_name.trim();
        if trimmed.is_empty() {
            return Self::with_user_defined_id("unknown");
        }
        let normalized = trimmed.trim_start_matches(':').to_ascii_lowercase();
        let has_console_segment = normalized.contains("::")
            && normalized
                .split("::")
                .filter(|segment| !segment.is_empty())
                .any(|segment| segment == "console");
        if has_console_segment {
            return Self::with_stage(&normalized, StageId::beta());
        }
        let normalized_pattern = normalized.replace("::", ".");
        for (key, id) in SPECIAL_CAPABILITIES {
            if normalized_pattern == *key {
                return Self::with_id(id);
            }
        }
        for pattern in CAPABILITY_PATTERNS {
            if normalized_pattern.starts_with(pattern.prefix) {
                return Self::with_id(pattern.id);
            }
        }
        // Fallback: use first segment of the identifier as capability, but treat it as
        // user-defined and keep the runtime stage at `stable`.
        let fallback = normalized_pattern
            .split('.')
            .next()
            .unwrap_or(normalized_pattern.as_str())
            .trim();
        if fallback.is_empty() {
            Self::with_user_defined_id("unknown")
        } else {
            Self::with_user_defined_id(fallback)
        }
    }

    /// Creates capability information with the default stage for a known ID.
    fn with_id(id: &str) -> Self {
        let stage = match id {
            "runtime.async" => StageId::stable(),
            "runtime.actor" | "native.embed" | "native.inline_asm" | "native.llvm_ir" => {
                StageId::experimental()
            }
            "panic"
            | "unsafe"
            | "ffi"
            | "runtime"
            | "platform.win32.kernel32.call"
            | "platform.win32.kernel32.wide.call"
            | "platform.macos.cocoa.foundation.call"
            | "platform.macos.cocoa.foundation.objc.call"
            | "platform.posix.libc.call"
            | "platform.posix.libc.gnu.call"
            | "platform.posix.libc.gnu.v2.call"
            | "platform.posix.libc.gnu.v3.call"
            | "platform.posix.libc.gnu.v4.call"
            | "platform.posix.libc.musl.call"
            | "platform.posix.libc.musl.v2.call"
            | "platform.posix.libc.musl.v3.call"
            | "platform.posix.libc.musl.v4.call"
            | "platform.posix.signal.call" => StageId::experimental(),
            _ => StageId::beta(),
        };
        Self::with_stage(id, stage)
    }

    /// Creates capability information with an explicit stage.
    fn with_stage(id: &str, stage: StageId) -> Self {
        Self {
            id: SmolStr::new(id.to_ascii_lowercase()),
            stage,
            user_defined: false,
        }
    }

    /// Creates information for a user-defined capability.
    fn with_user_defined_id(id: &str) -> Self {
        let normalized = id.trim();
        let label = if normalized.is_empty() {
            "unknown".to_string()
        } else {
            normalized.to_ascii_lowercase()
        };
        Self {
            id: SmolStr::new(label),
            stage: StageId::stable(),
            user_defined: true,
        }
    }
}

/// A runtime capability supplied by the CLI or configuration.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::RuntimeCapability;
///
/// let cap = RuntimeCapability::parse("io@beta").expect("parse");
/// assert_eq!(cap.id(), "io");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeCapability {
    id: SmolStr,
    stage: StageId,
}

impl RuntimeCapability {
    /// Parses a runtime capability from a string.
    ///
    /// Accepts either `id@stage` or `id:stage`.
    pub fn parse(value: &str) -> Option<Self> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (id_part, stage_part) = if let Some(idx) = trimmed.find('@') {
            (&trimmed[..idx], trimmed[idx + 1..].trim())
        } else if let Some(idx) = trimmed.find(':') {
            (&trimmed[..idx], trimmed[idx + 1..].trim())
        } else {
            (trimmed, "")
        };
        let id = id_part.trim().to_ascii_lowercase();
        if id.is_empty() {
            return None;
        }
        let stage = StageId::from_str(stage_part).unwrap_or_else(|_| StageId::stable());
        Some(Self {
            id: SmolStr::new(id),
            stage,
        })
    }

    /// Returns the capability ID.
    pub fn id(&self) -> &SmolStr {
        &self.id
    }

    /// Returns the capability stage.
    pub fn stage(&self) -> &StageId {
        &self.stage
    }

    /// Creates a runtime capability with the given ID and stage.
    pub fn new(id: impl Into<SmolStr>, stage: StageId) -> Self {
        Self {
            id: id.into(),
            stage,
        }
    }
}

impl fmt::Display for RuntimeCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stage_label = self.stage().as_str();
        if stage_label.eq_ignore_ascii_case("stable") {
            write!(f, "{}", self.id())
        } else {
            write!(f, "{}@{}", self.id(), stage_label)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_capability_parsing_basic() {
        let cap = RuntimeCapability::parse("io").expect("should parse");
        assert_eq!(cap.id(), "io");
        assert_eq!(cap.stage().as_str(), "stable");

        let cap_with_stage = RuntimeCapability::parse("metrics@beta").expect("should parse");
        assert_eq!(cap_with_stage.id(), "metrics");
        assert_eq!(cap_with_stage.stage().as_str(), "beta");

        let cap_colon = RuntimeCapability::parse("audit:experimental").expect("should parse");
        assert_eq!(cap_colon.id(), "audit");
        assert_eq!(cap_colon.stage().as_str(), "experimental");
    }

    #[test]
    fn descriptor_resolves_prefixes() {
        let descriptor = CapabilityDescriptor::resolve("io.print");
        assert_eq!(descriptor.id().as_str(), "io");

        let descriptor2 = CapabilityDescriptor::resolve("system.syscall");
        assert_eq!(descriptor2.id().as_str(), "syscall");

        let descriptor3 = CapabilityDescriptor::resolve("custom.unknown");
        assert_eq!(descriptor3.id().as_str(), "custom");
    }

    #[test]
    fn descriptor_resolves_runtime_async_aliases_with_stable_stage() {
        let direct = CapabilityDescriptor::resolve("runtime.async");
        assert_eq!(direct.id().as_str(), "runtime.async");
        assert_eq!(direct.stage().as_str(), "stable");
        assert!(!direct.is_user_defined());

        let alias = CapabilityDescriptor::resolve("io.async");
        assert_eq!(alias.id().as_str(), "runtime.async");
        assert_eq!(alias.stage().as_str(), "stable");
        assert!(!alias.is_user_defined());

        let effect = CapabilityDescriptor::resolve("async.spawn");
        assert_eq!(effect.id().as_str(), "runtime.async");
        assert_eq!(effect.stage().as_str(), "stable");
        assert!(!effect.is_user_defined());
    }
}
