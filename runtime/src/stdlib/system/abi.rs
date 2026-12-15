use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.system.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_system;

    #[test]
    fn system_provider_profile_has_strong_rust_exports() {
        assert_eq!(generated_v3_system::EXPORTS.len(), 84);
        assert_eq!(generated_v3_system::PROVIDERS.len(), 84);
        assert!(generated_v3_system::PROVIDERS
            .iter()
            .all(|provider| provider.strength == "strong_rust"));
    }
}
