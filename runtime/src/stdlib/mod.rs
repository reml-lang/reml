//! ABI contracts for `std.*`.
//!
//! Family modules implement the operations. This layer provides the export facade
//! and checks exported symbols against generated expectations.

#[cfg(test)]
#[path = "generated/v3/audio.rs"]
mod generated_v3_audio;
#[cfg(test)]
#[path = "generated/v3/builtin.rs"]
mod generated_v3_builtin;
#[cfg(test)]
#[path = "generated/v3/cli.rs"]
mod generated_v3_cli;
#[cfg(test)]
#[path = "generated/v3/collections.rs"]
mod generated_v3_collections;
#[cfg(test)]
#[path = "generated/v3/concurrency.rs"]
mod generated_v3_concurrency;
#[cfg(test)]
#[path = "generated/v3/encode.rs"]
mod generated_v3_encode;
#[cfg(test)]
#[path = "generated/v3/errors.rs"]
mod generated_v3_errors;
#[cfg(test)]
#[path = "generated/v3/gpu.rs"]
mod generated_v3_gpu;
#[cfg(test)]
#[path = "generated/v3/gui.rs"]
mod generated_v3_gui;
#[cfg(test)]
#[path = "generated/v3/image.rs"]
mod generated_v3_image;
#[cfg(test)]
#[path = "generated/v3/interop.rs"]
mod generated_v3_interop;
#[cfg(test)]
#[path = "generated/v3/interop-platform.rs"]
mod generated_v3_interop_platform;
#[cfg(test)]
#[path = "generated/v3/intrinsics.rs"]
mod generated_v3_intrinsics;
#[cfg(test)]
#[path = "generated/v3/io.rs"]
mod generated_v3_io;
#[cfg(test)]
#[path = "generated/v3/log.rs"]
mod generated_v3_log;
#[cfg(test)]
#[path = "generated/v3/math.rs"]
mod generated_v3_math;
#[cfg(test)]
#[path = "generated/v3/net.rs"]
mod generated_v3_net;
#[path = "generated/v3/os.rs"]
mod generated_v3_os;
#[cfg(test)]
#[path = "generated/v3/parse.rs"]
mod generated_v3_parse;
#[cfg(test)]
#[path = "generated/v3/path.rs"]
mod generated_v3_path;
#[cfg(test)]
#[path = "generated/v3/prelude.rs"]
mod generated_v3_prelude;
#[cfg(test)]
#[path = "generated/v3/random-crypto-identity.rs"]
mod generated_v3_random_crypto_identity;
#[cfg(test)]
#[path = "generated/v3/testing-tooling.rs"]
mod generated_v3_testing_tooling;
#[cfg(test)]
#[path = "generated/v3/text.rs"]
mod generated_v3_text;
#[cfg(test)]
#[path = "generated/v3/time.rs"]
mod generated_v3_time;

pub(crate) mod cli;
pub(crate) mod collections;
pub(crate) mod concurrency;
pub(crate) mod errors;
pub(crate) mod interop;
pub(crate) mod io;
pub(crate) mod math;
pub(crate) mod net;
pub(crate) mod observability;
pub(crate) mod os;
pub(crate) mod parse;
pub(crate) mod path;
pub(crate) mod random_crypto_identity;
pub(crate) mod text;
pub(crate) mod time;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GeneratedExpectedExport {
    pub canonical_path: &'static str,
    pub symbol: &'static str,
    pub abi_kind: &'static str,
    pub checked_symbol: Option<&'static str>,
}

#[cfg(test)]
pub(crate) fn generated_expected_exports() -> Vec<GeneratedExpectedExport> {
    generated_v3_collections::EXPORTS
        .iter()
        .map(|export| GeneratedExpectedExport {
            canonical_path: export.canonical_path,
            symbol: export.symbol,
            abi_kind: export.abi_kind,
            checked_symbol: export.checked_symbol,
        })
        .chain(
            generated_v3_builtin::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_errors::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_io::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_interop::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(generated_v3_interop_platform::EXPORTS.iter().map(|export| {
            GeneratedExpectedExport {
                canonical_path: export.canonical_path,
                symbol: export.symbol,
                abi_kind: export.abi_kind,
                checked_symbol: export.checked_symbol,
            }
        }))
        .chain(
            generated_v3_math::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_net::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_audio::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_gpu::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_gui::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_image::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_log::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_random_crypto_identity::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_path::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_parse::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_cli::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_os::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_time::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .chain(
            generated_v3_text::EXPORTS
                .iter()
                .map(|export| GeneratedExpectedExport {
                    canonical_path: export.canonical_path,
                    symbol: export.symbol,
                    abi_kind: export.abi_kind,
                    checked_symbol: export.checked_symbol,
                }),
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::generated_expected_exports;

    #[test]
    fn canonical_providers_match_every_export_and_symbol() {
        // 同じ操作を複数の対象環境で提供できる。内部用シンボルは公開操作に含めない。
        macro_rules! check {
            ($family:ident) => {{
                use super::$family::{EXPORTS, PROVIDERS};
                let expected: BTreeSet<_> = EXPORTS
                    .iter()
                    .map(|entry| (entry.canonical_path, entry.symbol))
                    .collect();
                let provided: BTreeSet<_> = PROVIDERS
                    .iter()
                    .filter(|provider| provider.role == "canonical")
                    .map(|provider| (provider.logical_operation, provider.symbol))
                    .collect();
                assert_eq!(expected.len(), EXPORTS.len(), stringify!($family));
                assert_eq!(expected, provided, stringify!($family));
            }};
        }
        check!(generated_v3_builtin);
        check!(generated_v3_cli);
        check!(generated_v3_os);
        check!(generated_v3_collections);
        check!(generated_v3_concurrency);
        check!(generated_v3_encode);
        check!(generated_v3_errors);
        check!(generated_v3_interop);
        check!(generated_v3_interop_platform);
        check!(generated_v3_intrinsics);
        check!(generated_v3_io);
        check!(generated_v3_math);
        check!(generated_v3_net);
        check!(generated_v3_gpu);
        check!(generated_v3_gui);
        check!(generated_v3_image);
        check!(generated_v3_log);
        check!(generated_v3_parse);
        check!(generated_v3_path);
        check!(generated_v3_prelude);
        check!(generated_v3_random_crypto_identity);
        check!(generated_v3_testing_tooling);
        check!(generated_v3_text);
        check!(generated_v3_time);
    }

    #[test]
    fn generated_expected_exports_are_unique() {
        let mut path_symbols = BTreeSet::new();
        let mut symbols = std::collections::BTreeMap::new();
        let mut checked_symbols = BTreeSet::new();
        for export in generated_expected_exports() {
            assert!(
                path_symbols.insert((export.canonical_path, export.symbol)),
                "duplicate canonical path and symbol"
            );
            if let Some(previous) =
                symbols.insert(export.symbol, (export.abi_kind, export.checked_symbol))
            {
                assert_eq!(
                    previous,
                    (export.abi_kind, export.checked_symbol),
                    "shared runtime symbol must keep one physical ABI"
                );
            }
            assert!(
                !checked_symbols.contains(export.symbol),
                "canonical runtime symbol conflicts with a checked symbol"
            );
            if let Some(checked) = export.checked_symbol {
                assert!(
                    !symbols.contains_key(checked),
                    "checked runtime symbol conflicts with a canonical symbol"
                );
                assert!(
                    checked_symbols.insert(checked),
                    "duplicate checked runtime symbol"
                );
            }
        }
    }

    #[test]
    fn family_owners_cover_every_generated_export() {
        for export in generated_expected_exports() {
            let owned = super::math::abi::owns(&export)
                || super::collections::abi::owns(&export)
                || super::io::abi::owns(&export)
                || super::interop::abi::owns(&export)
                || super::net::abi::owns(&export)
                || super::observability::abi::owns(&export)
                || super::errors::abi::owns(&export)
                || super::cli::abi::owns(&export)
                || crate::std_audio::owns(&export)
                || crate::std_gpu::owns(&export)
                || crate::std_gui::owns(&export)
                || crate::std_image::owns(&export)
                || super::os::abi::owns(&export)
                || super::path::abi::owns(&export)
                || super::parse::owns(&export)
                || super::random_crypto_identity::abi::owns(&export)
                || super::text::abi::owns(&export)
                || super::time::abi::owns(&export);
            assert!(owned, "ABI owner missing for {}", export.canonical_path);
        }
    }
}
