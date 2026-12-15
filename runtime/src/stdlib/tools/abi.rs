use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.tools.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_tools;

    #[test]
    fn tools_provider_profile_has_41_strong_rust_exports() {
        assert_eq!(generated_v3_tools::EXPORTS.len(), 41);
        assert_eq!(generated_v3_tools::PROVIDERS.len(), 41);
        assert!(generated_v3_tools::PROVIDERS
            .iter()
            .all(|provider| provider.strength == "strong_rust"));
    }
}
