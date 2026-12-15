//! Native code embedding capability contract shared by the frontend and runtime.

/// Static descriptor of the native embedding capability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativeEmbeddingCapabilityContract {
    pub id: &'static str,
    pub stage: &'static str,
    pub primary_effect_scope: &'static [&'static str],
    pub auxiliary_effect_scope: &'static [&'static str],
    pub runtime_effect_scope: &'static [&'static str],
}

pub const INLINE_ASM_PRIMARY_EFFECT_SCOPE: &[&str] = &["native.inline_asm"];
pub const LLVM_IR_PRIMARY_EFFECT_SCOPE: &[&str] = &["native.llvm_ir"];
pub const NATIVE_EMBEDDING_AUXILIARY_EFFECT_SCOPE: &[&str] = &["unsafe", "security", "audit"];
pub const NATIVE_EMBEDDING_RUNTIME_EFFECT_SCOPE: &[&str] =
    &["native", "unsafe", "security", "audit"];

pub fn native_embedding_stable_target(os: &str, arch: &str) -> bool {
    os == "macos" && matches!(arch, "aarch64" | "arm64")
}

pub const NATIVE_EMBEDDING_CAPABILITIES: &[NativeEmbeddingCapabilityContract] = &[
    NativeEmbeddingCapabilityContract {
        id: "native.inline_asm",
        stage: "experimental",
        primary_effect_scope: INLINE_ASM_PRIMARY_EFFECT_SCOPE,
        auxiliary_effect_scope: NATIVE_EMBEDDING_AUXILIARY_EFFECT_SCOPE,
        runtime_effect_scope: NATIVE_EMBEDDING_RUNTIME_EFFECT_SCOPE,
    },
    NativeEmbeddingCapabilityContract {
        id: "native.llvm_ir",
        stage: "experimental",
        primary_effect_scope: LLVM_IR_PRIMARY_EFFECT_SCOPE,
        auxiliary_effect_scope: NATIVE_EMBEDDING_AUXILIARY_EFFECT_SCOPE,
        runtime_effect_scope: NATIVE_EMBEDDING_RUNTIME_EFFECT_SCOPE,
    },
];

pub fn native_embedding_capability(id: &str) -> Option<&'static NativeEmbeddingCapabilityContract> {
    NATIVE_EMBEDDING_CAPABILITIES
        .iter()
        .find(|contract| contract.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_embedding_contracts_are_unique_and_experimental() {
        assert_eq!(NATIVE_EMBEDDING_CAPABILITIES.len(), 2);
        assert_ne!(
            NATIVE_EMBEDDING_CAPABILITIES[0].id,
            NATIVE_EMBEDDING_CAPABILITIES[1].id
        );
        for contract in NATIVE_EMBEDDING_CAPABILITIES {
            assert_eq!(contract.stage, "experimental");
            for effect in ["unsafe", "security", "audit"] {
                assert!(contract.auxiliary_effect_scope.contains(&effect));
                assert!(contract.runtime_effect_scope.contains(&effect));
            }
        }
    }
}
