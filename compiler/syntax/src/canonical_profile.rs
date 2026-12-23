//! Canonical profile adapter shared by the parser, formatter, diagnostics, and LSP.

use std::sync::OnceLock;

use reml_contracts::canonical_language_profile::{
    registry, CanonicalEntry, CanonicalLanguageProfile, CompatibilityAlias, DiagnosticLifecycle,
    SemanticRole,
};

static REGISTRY: OnceLock<CanonicalLanguageProfile> = OnceLock::new();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanonicalProfileConsumer {
    Parser,
    Formatter,
    Diagnostic,
    Lsp,
    Typeck,
}

#[derive(Clone, Copy, Debug)]
pub struct CanonicalProfileAdapter {
    consumer: CanonicalProfileConsumer,
    profile: &'static CanonicalLanguageProfile,
}

impl CanonicalProfileAdapter {
    pub fn for_consumer(consumer: CanonicalProfileConsumer) -> Self {
        Self {
            consumer,
            profile: REGISTRY.get_or_init(registry),
        }
    }

    pub fn consumer(self) -> CanonicalProfileConsumer {
        self.consumer
    }

    pub fn profile(self) -> &'static CanonicalLanguageProfile {
        self.profile
    }

    pub fn canonical_entry(self, id: &str) -> Option<&'static CanonicalEntry> {
        self.profile.entries.iter().find(|entry| entry.id == id)
    }

    pub fn compatibility_alias(
        self,
        role: SemanticRole,
        spelling: &str,
    ) -> Option<&'static CompatibilityAlias> {
        self.profile
            .aliases
            .iter()
            .find(|alias| alias.role == role && alias.spelling == spelling)
    }

    pub fn compatibility_alias_by_id(self, id: &str) -> Option<&'static CompatibilityAlias> {
        self.profile.aliases.iter().find(|alias| alias.id == id)
    }

    /// Replaces role aliases with their canonical spelling once warnings have been enabled for them.
    ///
    /// Works on identifier tokens and preserves ordinary identifiers and provenance-only aliases whose warning period has not started.
    pub fn canonicalize_warning_alias_tokens(self, role: SemanticRole, input: &str) -> String {
        let mut output = String::with_capacity(input.len());
        let mut token = String::new();
        let flush = |token: &mut String, output: &mut String| {
            if token.is_empty() {
                return;
            }
            let replacement = self
                .compatibility_alias(role, token)
                .filter(|alias| alias.diagnostic_lifecycle == DiagnosticLifecycle::Warning)
                .and_then(|alias| alias.redirect_id.as_deref())
                .and_then(|id| self.canonical_entry(id))
                .map(|entry| entry.canonical_spelling.as_str())
                .unwrap_or(token.as_str());
            output.push_str(replacement);
            token.clear();
        };
        for ch in input.chars() {
            if ch.is_alphanumeric() || ch == '_' {
                token.push(ch);
            } else {
                flush(&mut token, &mut output);
                output.push(ch);
            }
        }
        flush(&mut token, &mut output);
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_frontend_consumers_share_one_profile_instance() {
        let adapters = [
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser),
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Formatter),
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Diagnostic),
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Lsp),
            CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Typeck),
        ];
        for adapter in adapters {
            assert!(std::ptr::eq(adapters[0].profile(), adapter.profile()));
            assert_eq!(adapter.profile().version, 7);
        }
    }

    #[test]
    fn retired_aliases_are_not_exposed_as_redirects() {
        let adapter = CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Parser);
        assert!(adapter
            .compatibility_alias(SemanticRole::BuiltinTypeName, "String")
            .is_none());
        let implicit = adapter
            .compatibility_alias_by_id("compat.path.implicit-domain")
            .expect("implicit imports have a diagnostic entry");
        assert!(implicit.redirect_id.is_none());
        assert!(adapter
            .compatibility_alias_by_id("compat.declaration.conductor")
            .is_some());
    }

    #[test]
    fn warning_alias_token_rewrite_does_not_revive_retired_aliases() {
        let adapter = CanonicalProfileAdapter::for_consumer(CanonicalProfileConsumer::Typeck);
        assert_eq!(
            adapter.canonicalize_warning_alias_tokens(
                SemanticRole::BuiltinTypeName,
                "fn(String, List<Text>) -> string"
            ),
            "fn(String, List<Text>) -> string"
        );
        assert_eq!(
            adapter.canonicalize_warning_alias_tokens(SemanticRole::BuiltinTypeName, "List<i8>"),
            "List<i8>"
        );
    }
}
