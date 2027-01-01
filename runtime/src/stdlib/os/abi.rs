use super::super::GeneratedExpectedExport;

pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.os.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_os;

    #[test]
    fn os_provider_profile_has_canonical_and_internal_exports() {
        assert_eq!(generated_v3_os::EXPORTS.len(), 52);
        let count = |selected: &dyn Fn(&generated_v3_os::GeneratedV3Provider) -> bool| {
            generated_v3_os::PROVIDERS
                .iter()
                .filter(|provider| selected(provider))
                .count()
        };
        // The daemon keeps two internal ABIs besides its two public operations.
        assert_eq!(count(&|provider| provider.role == "internal"), 2);
        assert_eq!(count(&|provider| provider.role == "canonical"), 52);
        // `signal.from_runtime_info` and `signal.wait` exist on every native target.
        assert_eq!(count(&|provider| provider.strength == "strong_rust"), 34);
        assert_eq!(
            count(&|provider| provider.strength == "platform_specific"),
            20
        );
    }
}
