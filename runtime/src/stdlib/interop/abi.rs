use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.interop.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_interop;

    #[test]
    fn interop_provider_profile_has_canonical_and_internal_exports() {
        assert_eq!(generated_v3_interop::EXPORTS.len(), 25);
        assert_eq!(generated_v3_interop::PROVIDERS.len(), 30);
        assert_eq!(
            generated_v3_interop::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "strong_rust")
                .count(),
            19
        );
        assert_eq!(
            generated_v3_interop::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "strong_c")
                .count(),
            6
        );
        assert_eq!(
            generated_v3_interop::PROVIDERS
                .iter()
                .filter(|provider| provider.role == "internal")
                .count(),
            5
        );
    }
}
