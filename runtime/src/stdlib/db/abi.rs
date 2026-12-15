//! `std.db.migration` Rust strong ABI contract owner.
//!
//! The crate's migration bridge implements the current export bodies.
//! This module checks that they correspond one-to-one with generated providers.
//! SIC2-G10 moves the crate-root bodies after splitting helpers and handles by subfamily.

#[cfg(test)]
use super::super::GeneratedExpectedExport;

#[cfg(test)]
pub(crate) fn owns(export: &GeneratedExpectedExport) -> bool {
    export.canonical_path.starts_with("std.db.")
}

#[cfg(test)]
mod tests {
    use super::super::super::generated_v3_db;

    #[test]
    fn db_provider_profile_has_seven_strong_rust_exports() {
        assert_eq!(generated_v3_db::EXPORTS.len(), 7);
        assert_eq!(generated_v3_db::PROVIDERS.len(), 7);
        assert!(generated_v3_db::PROVIDERS
            .iter()
            .all(|provider| provider.strength == "strong_rust"));
    }
}
