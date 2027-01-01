//! Checks the generated provider profile for `std.parse`.

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_parse;

    #[test]
    fn parse_provider_profile_has_rust_and_native_c_exports() {
        assert_eq!(generated_v3_parse::EXPORTS.len(), 79);
        assert_eq!(generated_v3_parse::PROVIDERS.len(), 79);
        assert_eq!(
            generated_v3_parse::PROVIDERS
                .iter()
                .filter(|provider| provider.strength == "strong_rust")
                .count(),
            78
        );
        assert_eq!(
            generated_v3_parse::PROVIDERS
                .iter()
                .filter(|provider| {
                    provider.strength == "strong_c" && provider.target == "native"
                })
                .count(),
            1
        );
    }
}
