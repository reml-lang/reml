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
        "reml_std_system_diagnostics_emit",
        "Test_u002Eassert_snapshot",
        "Test_u002Etable_test",
        "Test_u002Efuzz_bytes",
        "Lsp_u002Erange",
        "Lsp_u002Ediagnostic",
        "Lsp_u002Eencode_publish",
        "Lsp_u002Eencode_publish_versioned",
        "Lsp_u002Ediagnostic_related",
        "Lsp_u002Eposition",
        "Lsp_u002Eutf16_character",
        "reml_std_parse_run_config_default",
        "reml_std_parse_run",
        "reml_std_system_runtime_register_bridge",
        "reml_std_system_runtime_describe_bridge",
        "reml_std_system_runtime_acquire_bridge",
        "reml_std_concurrency_actor_system_release_v1",
        "reml_std_concurrency_actor_system_drop_v1",
        "reml_std_concurrency_channel_release_v1",
        "reml_std_concurrency_channel_drop_v1",
        "reml_std_concurrency_channel_metrics_release_v1",
        "reml_std_concurrency_channel_metrics_drop_v1",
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

#[test]
fn platform_info_exposes_rust_entry_points_and_accepts_null_shared_owners() {
    let create: extern "C" fn() -> *mut std::ffi::c_void = reml_runtime::reml_runtime_platform_info;
    let retain: unsafe extern "C" fn(*mut std::ffi::c_void) =
        reml_runtime::reml_runtime_platform_info_retain;
    let release: unsafe extern "C" fn(*mut std::ffi::c_void) =
        reml_runtime::reml_runtime_platform_info_release;
    unsafe {
        retain(std::ptr::null_mut());
        release(std::ptr::null_mut());
    }
    let info = create();
    assert!(!info.is_null());
    unsafe {
        retain(info);
        release(info);
        release(info);
    }
}

#[test]
fn schema_shared_handles_expose_rust_entry_points_and_preserve_lifetimes() {
    use std::ffi::c_void;
    let pairs: [(extern "C" fn(*mut c_void), extern "C" fn(*mut c_void)); 5] = [
        (
            reml_runtime::reml_runtime_data_schema_retain,
            reml_runtime::reml_runtime_data_schema_release,
        ),
        (
            reml_runtime::reml_runtime_data_patch_retain,
            reml_runtime::reml_runtime_data_patch_release,
        ),
        (
            reml_runtime::reml_runtime_column_stats_retain,
            reml_runtime::reml_runtime_column_stats_release,
        ),
        (
            reml_runtime::reml_runtime_schema_version_retain,
            reml_runtime::reml_runtime_schema_version_release,
        ),
        (
            reml_runtime::reml_runtime_compatibility_result_retain,
            reml_runtime::reml_runtime_compatibility_result_release,
        ),
    ];
    for (retain, release) in pairs {
        retain(std::ptr::null_mut());
        release(std::ptr::null_mut());
    }
    let name = "PublicOwner";
    let schema = reml_runtime::reml_runtime_data_schema(
        reml_runtime::parse::ffi::reml_string_t {
            data: name.as_ptr().cast(),
            length: name.len() as i64,
        },
        std::ptr::null_mut(),
    );
    assert!(!schema.is_null());
    reml_runtime::reml_runtime_data_schema_retain(schema);
    reml_runtime::reml_runtime_data_schema_release(schema);
    reml_runtime::reml_runtime_data_schema_release(schema);
}
