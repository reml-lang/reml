//! Groups the internal concurrency ABI exports. The scheduler and fiber implementations stay in their runtime modules.

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_concurrency;

    #[test]
    fn concurrency_preserves_direct_exports_and_internal_provider_profile() {
        assert_eq!(generated_v3_concurrency::EXPORTS.len(), 93);
        assert_eq!(generated_v3_concurrency::PROVIDERS.len(), 107);
        let internal = generated_v3_concurrency::PROVIDERS
            .iter()
            .filter(|provider| provider.role == "internal")
            .collect::<Vec<_>>();
        assert_eq!(internal.len(), 14);
        assert!(internal.iter().all(|provider| {
            provider.role == "internal"
                && provider.strength == "strong_c"
                && provider.target == "native"
        }));
    }
}
