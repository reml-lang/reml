//! JIT がリンク時に保持するランタイムシンボルに、実装側の定義元があることを確かめる。
//!
//! `orc-jit` を有効にしたビルドは、契約に載るシンボルをすべて `-u` で要求する。
//! ランタイムから定義を削除して契約に名前を残すと、LLVM のある環境でだけリンクが失敗するため、
//! ここでは LLVM なしでソースの識別子を照合する。定義の有無の最終確認はリンカが担う。

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use reml_contracts::execution::{
    jit_runtime_symbols, jit_std_parse_provider_image, JIT_PLUGIN_BOOTSTRAP_SYMBOL,
};

fn collect_identifiers(directory: &Path, extension: &str, identifiers: &mut BTreeSet<String>) {
    for entry in fs::read_dir(directory).expect("ランタイムのソースディレクトリ") {
        let path = entry.expect("ディレクトリ項目").path();
        if path.is_dir() {
            collect_identifiers(&path, extension, identifiers);
        } else if path.extension().is_some_and(|value| value == extension) {
            let source = fs::read_to_string(&path).expect("ランタイムのソース");
            identifiers.extend(
                source
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .map(str::to_owned),
            );
        }
    }
}

#[test]
fn every_retained_jit_symbol_has_a_runtime_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut identifiers = BTreeSet::new();
    for source in include_str!("../../../runtime/rust-sources.txt").lines() {
        collect_identifiers(&root.join(source), "rs", &mut identifiers);
    }
    collect_identifiers(&root.join("runtime/native/src"), "c", &mut identifiers);

    let image = jit_std_parse_provider_image().expect("std.parse の JIT provider image");
    let missing: BTreeSet<String> = jit_runtime_symbols()
        .chain([JIT_PLUGIN_BOOTSTRAP_SYMBOL])
        .map(str::to_owned)
        .chain(image.into_iter().map(|entry| entry.symbol))
        .filter(|symbol| !identifiers.contains(symbol))
        .collect();

    assert!(
        missing.is_empty(),
        "ランタイムに定義元がない JIT シンボル: {missing:?}"
    );
}

#[test]
fn profile_abi_and_authority_match_the_provider_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sources: BTreeSet<_> = include_str!("../../../runtime/rust-sources.txt")
        .lines()
        .collect();
    for name in [
        "audio", "gpu", "gui", "host", "media", "net", "package", "platform", "service", "system",
        "web",
    ] {
        let directory = format!("runtime/profiles/{name}");
        let package = format!("reml-profile-{name}");
        let path = root.join(&directory).join(format!("{package}.json"));
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(manifest["profile"]["id"], package);
        let activation = &manifest["activation"];
        assert_eq!(activation["requiresResolvedArtifact"], true, "{name}");
        assert_eq!(activation["coreStdRegistrationAllowed"], false, "{name}");
        let provider = &manifest["provider"];
        let authorities: &[&str] = if name == "web" {
            &[
                "ambientBrowserAuthority",
                "ambientNetworkAuthority",
                "ambientStorageAuthority",
            ]
        } else {
            &["ambientOsAuthority"]
        };
        for authority in authorities {
            assert_eq!(provider[*authority], false, "{name}: {authority}");
        }

        let source = format!("{directory}/src");
        assert!(sources.contains(source.as_str()), "{source}");
        assert_eq!(provider["runtimeOwner"], format!("{source}/mod.rs"));
        assert!(root.join(&source).join("mod.rs").is_file(), "{name}");
        let mut identifiers = BTreeSet::new();
        collect_identifiers(&root.join(source), "rs", &mut identifiers);
        let values = manifest["values"].as_array().unwrap();
        let routes = manifest["abi"]["routes"].as_array().unwrap();
        let mut routed = BTreeSet::new();
        for route in routes {
            let operation = route["path"].as_str().unwrap();
            let symbol = route["symbol"].as_str().unwrap();
            assert!(routed.insert(operation), "経路の重複: {operation}");
            assert!(identifiers.contains(symbol), "{operation}: {symbol}");
        }
        let declared: BTreeSet<_> = values.iter().map(|v| v.as_str().unwrap()).collect();
        assert_eq!(values.len(), declared.len(), "{name}");
        assert_eq!(routed, declared, "{name}");
    }
}
