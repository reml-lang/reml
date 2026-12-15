use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.platform.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_platform;

    #[test]
    fn platform_provider_profile_has_canonical_and_internal_exports() {
        assert_eq!(generated_v3_platform::EXPORTS.len(), 39);
        assert_eq!(generated_v3_platform::PROVIDERS.len(), 41);
        assert_eq!(
            generated_v3_platform::PROVIDERS
                .iter()
                .filter(|p| p.strength == "platform_specific")
                .count(),
            25
        );
        assert_eq!(
            generated_v3_platform::PROVIDERS
                .iter()
                .filter(|p| p.strength == "strong_rust")
                .count(),
            16
        );
        assert_eq!(
            generated_v3_platform::PROVIDERS
                .iter()
                .filter(|p| p.role == "internal")
                .count(),
            2
        );
    }
}
