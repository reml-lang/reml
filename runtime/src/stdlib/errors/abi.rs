use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.errors.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_errors;

    #[test]
    fn errors_provider_profile_has_30_strong_rust_exports() {
        assert_eq!(generated_v3_errors::EXPORTS.len(), 30);
        assert_eq!(generated_v3_errors::PROVIDERS.len(), 30);
        assert!(generated_v3_errors::PROVIDERS
            .iter()
            .all(|provider| provider.strength == "strong_rust"));
    }
}
