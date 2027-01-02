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
