use reml_contracts::stdlib::v3::{
    AbiOwnerKey, ArtifactProviderStrength, ExecutionRouteV3, ProviderRole,
};
use reml_contracts::stdlib::NativeFallbackPolicyV2;

const RUST_MATH: &str = include_str!("../src/numeric_legacy_abi.rs");
const RUST_CHECKED_MATH: &str = include_str!("../src/numeric_checked_abi.rs");
const NATIVE_MATH: &str = include_str!("../native/src/std_math_exports.c");
const NATIVE_HEADER: &str = include_str!("../native/include/reml_runtime.h");

fn native_function(source: &'static str, symbol: &str) -> &'static str {
    let start = source
        .find(symbol)
        .unwrap_or_else(|| panic!("native symbolが見つかりません: {symbol}"));
    let rest = &source[start..];
    let end = rest[1..]
        .find("\nREML_WEAK")
        .map(|offset| offset + 1)
        .unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn manifest_symbols_exist_in_rust_runtime_and_native_header() {
    let contract = reml_contracts::stdlib::v3::math_values_catalog_contract();
    let mut checked = 0;
    for execution in &contract.execution {
        let ExecutionRouteV3::DirectNative { abi_key } = &execution.route else {
            continue;
        };
        let abi = contract
            .artifact_abis
            .iter()
            .find(|abi| &abi.abi_key == abi_key)
            .expect("statistics ABI");
        let symbol = &abi
            .providers
            .iter()
            .find(|provider| provider.role == ProviderRole::Canonical)
            .expect("canonical provider")
            .symbol;
        let checked_symbol = &abi
            .providers
            .iter()
            .find(|provider| {
                provider.role == ProviderRole::CheckedCompanion
                    && provider.strength == ArtifactProviderStrength::StrongRust
            })
            .expect("checked Rust provider")
            .symbol;
        let runtime_definition = format!("fn {symbol}");
        assert!(
            RUST_MATH.contains(&runtime_definition),
            "runtime symbolが見つかりません: {}",
            symbol
        );

        let checked_definition = format!("fn {checked_symbol}");
        assert!(
            RUST_CHECKED_MATH.contains(&checked_definition),
            "checked Rust symbolが見つかりません: {}",
            checked_symbol
        );
        assert!(
            NATIVE_MATH.contains(checked_symbol.as_str()),
            "checked native weak symbolが見つかりません: {}",
            checked_symbol
        );
        assert!(
            NATIVE_HEADER.contains(checked_symbol.as_str()),
            "checked C prototypeが見つかりません: {}",
            checked_symbol
        );
        checked += 1;
    }
    assert_eq!(checked, 12);
}

#[test]
fn manifest_native_fallback_policy_matches_weak_implementation() {
    let contract = reml_contracts::stdlib::v3::math_values_catalog_contract();
    for execution in &contract.execution {
        let ExecutionRouteV3::DirectNative { abi_key } = &execution.route else {
            continue;
        };
        let abi = contract
            .artifact_abis
            .iter()
            .find(|abi| &abi.abi_key == abi_key)
            .expect("statistics ABI");
        assert!(matches!(abi.owner, AbiOwnerKey::Surface { .. }));
        let checked_symbol = &abi
            .providers
            .iter()
            .find(|provider| {
                provider.role == ProviderRole::CheckedCompanion
                    && provider.strength == ArtifactProviderStrength::WeakC
            })
            .expect("checked native provider")
            .symbol;
        let function = native_function(NATIVE_MATH, checked_symbol);
        let reports_unavailable = function.contains("checked_feature_unavailable")
            || function.contains("checked_optional_unavailable");
        match &execution.native_fallback {
            NativeFallbackPolicyV2::ComputesCheckedResult { .. } => assert!(
                !reports_unavailable,
                "計算可能なnative checked symbolがunavailableを返します: {}",
                checked_symbol
            ),
            NativeFallbackPolicyV2::FeatureUnavailable { .. } => assert!(
                reports_unavailable,
                "native fallback policyがsourceと不一致です: {}",
                checked_symbol
            ),
            other => panic!("unexpected std.math native fallback: {other:?}"),
        }
    }
}
