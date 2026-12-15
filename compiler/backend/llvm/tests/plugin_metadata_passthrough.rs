use std::collections::BTreeSet;
use std::fs;

use reml_llvm_backend::integration::BACKEND_METADATA_PASSTHROUGH_KEYS;
use reml_llvm_backend::{
    generate_snapshot, generate_snapshot_from_mir_json, MirFunction, RemlType, TargetMachineBuilder,
};

fn sample_function() -> MirFunction {
    MirFunction::new("@main", "ccc").with_return(RemlType::I64)
}

#[test]
fn backend_metadata_passthrough_keys_include_plugin_route_and_policy() {
    assert!(
        BACKEND_METADATA_PASSTHROUGH_KEYS.contains(&"plugin.install.route"),
        "plugin.install.route を透過キーとして扱う必要があります"
    );
    assert!(
        BACKEND_METADATA_PASSTHROUGH_KEYS.contains(&"plugin.install.locator"),
        "plugin.install.locator を透過キーとして扱う必要があります"
    );
    assert!(
        BACKEND_METADATA_PASSTHROUGH_KEYS.contains(&"plugin.capability.class"),
        "plugin.capability.class を透過キーとして扱う必要があります"
    );
    assert!(
        BACKEND_METADATA_PASSTHROUGH_KEYS.contains(&"plugin.policy.stage"),
        "plugin.policy.stage を透過キーとして扱う必要があります"
    );
    assert!(
        BACKEND_METADATA_PASSTHROUGH_KEYS.contains(&"plugin.policy.mode"),
        "plugin.policy.mode を透過キーとして扱う必要があります"
    );
    assert!(
        BACKEND_METADATA_PASSTHROUGH_KEYS.contains(&"plugin.sandbox.profile"),
        "plugin.sandbox.profile を透過キーとして扱う必要があります"
    );

    let unique = BACKEND_METADATA_PASSTHROUGH_KEYS
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    assert_eq!(
        unique.len(),
        BACKEND_METADATA_PASSTHROUGH_KEYS.len(),
        "透過キーに重複があると backend 側の扱いが不安定になります"
    );
}

#[test]
fn backend_verdict_is_independent_from_plugin_policy_metadata_values() {
    let target = TargetMachineBuilder::new().build();
    let strict_snapshot = generate_snapshot(
        "backend_passthrough",
        target.clone(),
        vec![],
        vec![
            "plugin.policy.mode=strict".to_string(),
            "plugin.install.route=bundle".to_string(),
            "plugin.failure_class=integrity_failure".to_string(),
        ],
        vec![sample_function()],
    );
    let permissive_snapshot = generate_snapshot(
        "backend_passthrough",
        target,
        vec![],
        vec![
            "plugin.policy.mode=permissive".to_string(),
            "plugin.install.route=registry".to_string(),
            "plugin.failure_class=policy_violation".to_string(),
        ],
        vec![sample_function()],
    );

    assert_eq!(
        strict_snapshot.passed, permissive_snapshot.passed,
        "plugin policy metadata の違いで backend の合否が変わってはいけません"
    );
    assert_eq!(
        strict_snapshot.diagnostics, permissive_snapshot.diagnostics,
        "plugin policy metadata の違いで backend 診断が変わってはいけません"
    );
    assert_eq!(
        strict_snapshot.audit_entries, permissive_snapshot.audit_entries,
        "plugin policy metadata の違いで backend 監査が変わってはいけません"
    );
}

#[test]
fn backend_verdict_is_independent_from_plugin_class_and_profile_metadata_values() {
    let target = TargetMachineBuilder::new().build();
    let strict_snapshot = generate_snapshot(
        "backend_passthrough",
        target.clone(),
        vec![],
        vec![
            "plugin.capability.class=safe".to_string(),
            "plugin.policy.mode=strict".to_string(),
            "plugin.sandbox.profile=strict".to_string(),
        ],
        vec![sample_function()],
    );
    let permissive_snapshot = generate_snapshot(
        "backend_passthrough",
        target,
        vec![],
        vec![
            "plugin.capability.class=unsafe".to_string(),
            "plugin.policy.mode=permissive".to_string(),
            "plugin.sandbox.profile=permissive".to_string(),
        ],
        vec![sample_function()],
    );

    assert_eq!(
        strict_snapshot.passed, permissive_snapshot.passed,
        "plugin class/profile metadata の違いで backend の合否が変わってはいけません"
    );
    assert_eq!(
        strict_snapshot.diagnostics, permissive_snapshot.diagnostics,
        "plugin class/profile metadata の違いで backend 診断が変わってはいけません"
    );
    assert_eq!(
        strict_snapshot.audit_entries, permissive_snapshot.audit_entries,
        "plugin class/profile metadata の違いで backend 監査が変わってはいけません"
    );
}

#[test]
fn backend_plugin_bootstrap_payload_emits_runtime_bootstrap_call() {
    let path =
        std::env::temp_dir().join(format!("reml-plugin-bootstrap-{}.json", std::process::id()));
    fs::write(
        &path,
        r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "plugin_bootstrap": [
    {
      "schema_version": "reml.plugin.install-cache/1",
      "plugin_id": "plugin.demo",
      "plugin_version": "0.1.0",
      "manifest_path": "plugin/reml.toml",
      "capabilities": [
        { "id": "plugin.demo.audit", "stage": "beta", "declared_effects": ["audit"] }
      ]
    }
  ],
  "functions": [
    { "name": "main", "return_type": "i64", "body": 0, "exprs": [{"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}}] }
  ]
}
"#,
    )
    .expect("write mir json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        TargetMachineBuilder::new().build(),
        vec![],
        vec![],
        "plugin_bootstrap",
    )
    .expect("snapshot");
    let _ = fs::remove_file(&path);

    let main_ir = snapshot
        .functions
        .iter()
        .rev()
        .find(|function| function.name == "main")
        .map(|function| function.llvm_ir.as_str())
        .expect("c abi main wrapper");
    assert!(
        snapshot
            .llvm_decls
            .iter()
            .any(|decl| decl.contains("reml_std_system_runtime_bootstrap_plugin")),
        "runtime bootstrap FFI 宣言が必要です: {:?}",
        snapshot.llvm_decls
    );
    assert!(
        main_ir.contains("@reml_std_system_runtime_bootstrap_plugin"),
        "main wrapper 冒頭で bootstrap FFI を呼ぶ必要があります: {main_ir}"
    );
    assert!(
        main_ir.contains("ret i32 70"),
        "bootstrap 失敗時は exit code 70 を返す必要があります: {main_ir}"
    );
}
