use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.text.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_text;

    #[test]
    fn text_family_contract_owns_strong_rust_exports() {
        assert_eq!(generated_v3_text::EXPORTS.len(), 107);
        assert_eq!(generated_v3_text::PROVIDERS.len(), 107);
        assert_eq!(
            generated_v3_text::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "strong_rust")
                .count(),
            107
        );
        assert_eq!(
            generated_v3_text::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "weak_c")
                .count(),
            0
        );
    }
}
