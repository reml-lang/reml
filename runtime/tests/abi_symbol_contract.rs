use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use regex::Regex;

fn collect_rust_sources(root: &Path, output: &mut Vec<String>) {
    for entry in fs::read_dir(root).expect("runtime source directory") {
        let entry = entry.expect("runtime source entry");
        let path = entry.path();
        if path.is_dir() {
            collect_rust_sources(&path, output);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            output.push(fs::read_to_string(path).expect("runtime source text"));
        }
    }
}

#[test]
fn exported_c_abi_symbols_are_unique_and_keep_critical_v1_entries() {
    let mut sources = Vec::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for source in include_str!("../rust-sources.txt").lines() {
        collect_rust_sources(&root.join(source), &mut sources);
    }
    let pattern = Regex::new(r#"#\[export_name\s*=\s*"([^"]+)"\]"#).expect("export regex");
    let mut symbols = BTreeSet::new();
    let mut total = 0_usize;
    for source in &sources {
        for captures in pattern.captures_iter(source) {
            total += 1;
            let symbol = captures.get(1).expect("symbol capture").as_str();
            assert!(
                symbols.insert(symbol.to_string()),
                "duplicate C ABI export_name: {symbol}"
            );
        }
    }

    assert!(total >= 240, "unexpected loss of runtime exports: {total}");
    for required in [
        "reml_std_errors_diagnostic_builder",
        "reml_std_parse_run_config_default",
        "reml_std_parse_run",
    ] {
        assert!(
            symbols.contains(required),
            "critical ABI symbol drifted: {required}"
        );
    }
}

#[test]
fn runtime_manifest_keeps_native_link_and_default_feature_contract() {
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("crate-type = [\"rlib\", \"cdylib\", \"staticlib\"]"));
    assert!(manifest.contains("default = [\"iter_ffi_exports\"]"));
    assert!(manifest.contains("iter_ffi_exports = []"));
}
