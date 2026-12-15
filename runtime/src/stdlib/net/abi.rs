use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.net.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_net;
    use std::collections::BTreeSet;

    #[test]
    fn net_provider_profile_covers_generated_exports_with_strong_rust_providers() {
        let exports: BTreeSet<_> = generated_v3_net::EXPORTS
            .iter()
            .map(|export| (export.canonical_path, export.symbol))
            .collect();
        let providers: BTreeSet<_> = generated_v3_net::PROVIDERS
            .iter()
            .map(|provider| (provider.logical_operation, provider.symbol))
            .collect();
        assert!(!exports.is_empty());
        assert_eq!(exports.len(), generated_v3_net::EXPORTS.len());
        assert_eq!(providers.len(), generated_v3_net::PROVIDERS.len());
        assert_eq!(exports, providers);
        assert!(generated_v3_net::PROVIDERS
            .iter()
            .all(|provider| provider.strength == "strong_rust"));
    }
}
