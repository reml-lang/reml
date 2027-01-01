use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.cli.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_cli;

    #[test]
    fn cli_provider_profile_has_strong_rust_exports() {
        assert_eq!(generated_v3_cli::EXPORTS.len(), 10);
        assert_eq!(generated_v3_cli::PROVIDERS.len(), 10);
        assert!(generated_v3_cli::PROVIDERS
            .iter()
            .all(|provider| provider.strength == "strong_rust"));
    }
}
