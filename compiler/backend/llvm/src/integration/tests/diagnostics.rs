//! Tests diagnostic output, rejected inputs, and boundaries.
use super::*;

#[test]
fn semantic_diagnostics_preserve_family_order_and_repeated_function_state() {
    let function = serde_json::json!({
        "name":"f", "return_type":"[Int; 0]", "is_async":true, "attributes":["inline"],
        "generic_layout_params":[
            {"schema_version":"bad/2", "type_variable":"T", "copy_witness_param":"copy", "copy_witness_trait":"std::Clone"},
            {"schema_version":"reml.generic-layout-param/1", "type_variable":"T"}
        ],
        "capability_requirements":[
            {"schema_version":"reml.capability-requirement/1", "target":"other", "stage":"unknown"},
            {"schema_version":"bad/2", "target":"other", "id":"wrong", "stage":"stable"}
        ],
        "exprs":[
            {"id":0,"ty":"() -> Int","kind":{"kind":"identifier","ident":{"name":"f","span":{"start":0,"end":1}}}},
            {"id":1,"ty":"Int","kind":{"kind":"call","callee":0,"args":[]}},
            {"id":2,"ty":"Int","kind":{"kind":"async","body":1,"is_move":false}},
            {"id":3,"ty":"Int","kind":{"kind":"await","expr":1}}
        ], "body":3
    });
    let spec: MirModuleSpec = serde_json::from_value(serde_json::json!({
        "module":"diagnostic_order", "functions":[function.clone(),function],
        "externs":[{"name":"c","symbol":"c","abi":"C","span":{"start":0,"end":1}}],
        "impl_registry_duplicates":["dup1","dup2"],"impl_registry_unresolved":["missing"]
    }))
    .unwrap();
    let actual = spec.collect_todo_diagnostics();
    let expected: Vec<String> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/semantic_diagnostics_order.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn trait_impl_without_associated_type_is_not_backend_todo() -> Result<(), MirSnapshotError> {
    let tmp = env::temp_dir().join("reml_mir_plain_trait_impl.json");
    fs::write(
        &tmp,
        r#"{
  "schema_version":"frontend-mir/0.8",
  "producer":{"name":"reml-frontend","version":"0.0.0"},
  "target_contract":{"name":"reml-backend-mir","version":"0.4"},
  "functions":[],
  "impls":{"Show::i64":{"trait":"Show","target":"i64","methods":["show"]}}
}"#,
    )?;
    let module = MirModuleSpec::from_file(&tmp)?;
    let diagnostics = module.collect_todo_diagnostics();
    fs::remove_file(tmp)?;
    assert!(!diagnostics
        .iter()
        .any(|diagnostic| diagnostic.contains("impl.associated_types_missing")));
    Ok(())
}

#[test]
/// Checks that diagnostics for unimplemented features are collected.
fn collect_todo_diagnostics_from_async_effect_unsafe_externs() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "json_module",
  "externs": [
    {
      "name": "c_func",
      "abi": "C",
      "symbol": "c_func",
      "span": {"start": 0, "end": 1}
    }
  ],
  "functions": [
    {
      "name": "@json_main",
      "return_type": "unit",
      "is_async": true,
      "exprs": [
        {"id": 0, "ty": "unit", "kind": {"kind": "effect_block", "body": 1}},
        {"id": 1, "ty": "unit", "kind": {"kind": "async", "body": 2, "is_move": true}},
        {"id": 2, "ty": "unit", "kind": {"kind": "await", "expr": 3}},
        {"id": 3, "ty": "unit", "kind": {"kind": "unsafe", "body": 4}},
        {"id": 4, "ty": "unit", "kind": {"kind": "block"}}
      ],
      "body": 0
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_todo_diagnostics.json");
    fs::write(&tmp, spec)?;
    let module = MirModuleSpec::from_file(&tmp)?;
    let diagnostics = module.collect_todo_diagnostics();
    let expected = [
        "internal.backend.todo.async_function: function=@json_main",
        "internal.backend.todo.async: function=@json_main expr_id=1",
        "internal.backend.todo.await: function=@json_main expr_id=2",
        "backend.mir.extern.signature_contract_missing: name=c_func abi=C symbol=c_func",
    ];
    for entry in expected {
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic == entry),
            "{entry} が含まれること"
        );
    }
    for obsolete in ["effect_block", "unsafe_block", "qualified_call_missing"] {
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| !diagnostic.contains(obsolete)),
            "lowering済みまたは観測不能な{obsolete}をTODO扱いしないこと"
        );
    }
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "todo_verdict",
    )?;
    assert!(!snapshot.passed, "TODO loweringを成功扱いにしないこと");
    assert!(
        snapshot
            .lowering_diagnostics
            .iter()
            .any(
                |diagnostic| diagnostic.code == "backend.lowering.todo_async_function"
                    && diagnostic.publish_blocking
            ),
        "async TODOがpublish-blocking structured diagnosticになること"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn ffi_ownership_v1_contract_is_read_without_losing_subject_identity() {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "ownership_v1",
      "externs": [{
        "name": "transform",
        "abi": "C",
        "symbol": "transform",
        "params": [{"name": "input", "ty": "Ptr<Int>"}],
        "return_type": "Ptr<Int>",
        "ownership_contracts": [
          {
            "schema_version": "reml.ffi-ownership/1",
            "extern_name": "transform",
            "subject": {"kind": "parameter", "index": 0, "name": "input"},
            "mode": "borrowed",
            "lifetime": "call"
          },
          {
            "schema_version": "reml.ffi-ownership/1",
            "extern_name": "transform",
            "subject": {"kind": "return"},
            "mode": "owned",
            "allocator_domain": "fixture",
            "destructor_symbol": "fixture_free"
          }
        ],
        "span": {"start": 0, "end": 1}
      }],
      "functions": []
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_ownership_v1.json");
    fs::write(&tmp, spec).expect("fixture write");
    let module = MirModuleSpec::from_file(&tmp).expect("ownership v1 should deserialize");
    assert_eq!(module.externs[0].ownership_contracts.len(), 2);
    assert_eq!(
        module.externs[0].ownership_contracts[0].extern_name,
        "transform"
    );
    fs::remove_file(tmp).expect("fixture cleanup");
}

#[test]
fn ffi_ownership_unknown_schema_is_publish_blocking() {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "ownership_future",
      "externs": [{
        "name": "read",
        "abi": "C",
        "symbol": "read",
        "params": [{"name": "input", "ty": "Ptr<Int>"}],
        "return_type": "Int",
        "ownership_contracts": [{
          "schema_version": "reml.ffi-ownership/99",
          "extern_name": "read",
          "subject": {"kind": "parameter", "index": 0, "name": "input"},
          "mode": "borrowed",
          "lifetime": "call"
        }],
        "span": {"start": 0, "end": 1}
      }],
      "functions": []
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_ownership_future.json");
    fs::write(&tmp, spec).expect("fixture write");
    let error = MirModuleSpec::from_file(&tmp).expect_err("future schema must fail");
    assert!(
        error
            .to_string()
            .contains("backend.mir.extern.ownership.schema_unsupported"),
        "{error}"
    );
    fs::remove_file(tmp).expect("fixture cleanup");
}

#[test]
fn transferred_parameter_reuse_is_publish_blocking() {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "ownership_transfer_reuse",
      "externs": [{
        "name": "take",
        "abi": "C",
        "symbol": "fixture_take",
        "params": [{"name": "value", "ty": "Ptr<Int>"}],
        "return_type": "Int",
        "ownership_contracts": [{
          "schema_version": "reml.ffi-ownership/1",
          "extern_name": "take",
          "subject": {"kind": "parameter", "index": 0, "name": "value"},
          "mode": "transferred",
          "allocator_domain": "fixture",
          "destructor_symbol": "fixture_free"
        }],
        "span": {"start": 0, "end": 1}
      }],
      "functions": [{
        "name": "main",
        "span": {"start": 2, "end": 20},
        "params": [{"name": "handle", "span": {"start": 2, "end": 8}, "ty": "Ptr<Int>"}],
        "return_type": "Int",
        "exprs": [
          {"id": 0, "ty": "Ptr<Int>", "kind": {"kind": "identifier", "ident": {"name": "handle", "span": {"start": 2, "end": 8}}}},
          {"id": 1, "ty": "(Ptr<Int>) -> Int", "kind": {"kind": "identifier", "ident": {"name": "take", "span": {"start": 9, "end": 13}}}},
          {"id": 2, "ty": "Int", "kind": {"kind": "call", "callee": 1, "args": [0], "extern_binding": "take"}},
          {"id": 3, "ty": "Ptr<Int>", "kind": {"kind": "identifier", "ident": {"name": "handle", "span": {"start": 14, "end": 20}}}}
        ],
        "body": 2
      }]
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_ownership_transfer_reuse.json");
    fs::write(&tmp, spec).expect("fixture write");
    let module = MirModuleSpec::from_file(&tmp).expect("valid ownership artifact");
    let diagnostics = module.collect_todo_diagnostics();
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.contains("backend.mir.extern.ownership.use_after_transfer")
    }));
    assert!(!diagnostics
        .iter()
        .any(|diagnostic| diagnostic.contains("ownership_unsupported")));
    fs::remove_file(tmp).expect("fixture cleanup");
}

#[test]
fn extern_target_and_callconv_mismatch_are_publish_blocking() -> Result<(), MirSnapshotError> {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "target_mismatch",
      "externs": [{
        "name": "native",
        "abi": "C",
        "symbol": "native",
        "params": [],
        "return_type": "Int",
        "calling_convention": "win64",
        "target": "x86_64-pc-windows-msvc",
        "span": {"start": 0, "end": 1}
      }],
      "functions": []
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_extern_target_mismatch.json");
    fs::write(&tmp, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        TargetMachineBuilder::for_triple(Triple::LinuxGNU).build(),
        Vec::new(),
        Vec::new(),
        "target_mismatch",
    )?;
    assert!(!snapshot.passed);
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.extern.target_mismatch" && diagnostic.publish_blocking
    }));
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.extern.callconv_target_mismatch"
            && diagnostic.publish_blocking
    }));
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn unsupported_pointer_and_extern_signature_mismatch_fail_closed() -> Result<(), MirSnapshotError> {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "extern_negative_shapes",
      "externs": [
        {"name": "sum", "abi": "C", "symbol": "native_sum", "params": [{"name": "left", "ty": "Int"}, {"name": "right", "ty": "Int"}], "return_type": "Int", "calling_convention": "c", "span": {"start": 0, "end": 1}},
        {"name": "read_ptr", "abi": "C", "symbol": "read_ptr", "params": [{"name": "value", "ty": "Ptr<Int>"}], "return_type": "Int", "calling_convention": "c", "span": {"start": 2, "end": 3}}
      ],
      "functions": [{
        "name": "main", "span": {"start": 4, "end": 20}, "params": [], "return_type": "Int",
        "exprs": [
          {"id": 0, "ty": "(Int, Int) -> Int", "kind": {"kind": "identifier", "ident": {"name": "sum", "span": {"start": 4, "end": 7}}}},
          {"id": 1, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 20, "raw": "20", "base": "base10"}}},
          {"id": 2, "ty": "Int", "kind": {"kind": "call", "callee": 0, "args": [1], "extern_binding": "sum"}}
        ],
        "body": 2
      }]
    }
    "#;
    let path = env::temp_dir().join("reml_mir_extern_negative_shapes.json");
    fs::write(&path, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "extern_negative_shapes",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.extern.pointer_ownership_missing"
            && diagnostic.publish_blocking
    }));
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.extern.signature_mismatch" && diagnostic.publish_blocking
    }));
    fs::remove_file(path)?;
    Ok(())
}

#[test]
fn capability_requirement_is_rechecked_at_artifact_runtime_boundary() -> Result<(), MirSnapshotError>
{
    let denied = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "capability_denied",
      "functions": [{
        "name": "privileged",
        "span": {"start": 0, "end": 1},
        "attributes": ["requires_capability:id=net.connect;stage=beta"],
        "capability_requirements": [{
          "schema_version": "reml.capability-requirement/2",
          "target": "privileged",
          "id": "net.connect",
          "stage": "beta",
          "compile_grant_stage": "experimental",
          "runtime_effective_grants": []
        }],
        "params": [],
        "return_type": "Int",
        "exprs": [{"id": 0, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}],
        "body": 0
      }]
    }
    "#;
    let denied_path = env::temp_dir().join("reml_mir_capability_artifact_denied.json");
    fs::write(&denied_path, denied)?;
    let error = super::super::load_native_aot_module(&denied_path, Triple::LinuxGNU)
        .err()
        .expect("代替AOTも不正なMIRを拒否する");
    assert!(error.contains("backend.mir.capability.compile_grant_missing"));
    assert!(error.contains("backend.mir.capability.runtime_grant_missing"));
    let snapshot = generate_snapshot_from_mir_json(
        &denied_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_denied",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.compile_grant_missing"
            && diagnostic.publish_blocking
    }));
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.runtime_grant_missing"
            && diagnostic.publish_blocking
    }));

    let granted = denied
        .replace(
            "\"compile_grant_stage\": \"experimental\"",
            "\"compile_grant_stage\": \"stable\"",
        )
        .replace(
            "\"runtime_effective_grants\": []",
            "\"runtime_effective_grants\": [\"net.connect@stable\"]",
        );
    let granted_path = env::temp_dir().join("reml_mir_capability_artifact_granted.json");
    fs::write(&granted_path, &granted)?;
    assert!(super::super::load_native_aot_module(&granted_path, Triple::LinuxGNU).is_ok());
    let snapshot = generate_snapshot_from_mir_json(
        &granted_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_granted",
    )?;
    assert!(snapshot
        .lowering_diagnostics
        .iter()
        .all(|diagnostic| !diagnostic.code.starts_with("backend.mir.capability.")));
    let privileged = snapshot
        .functions
        .iter()
        .find(|function| function.name == "privileged")
        .unwrap();
    assert!(privileged
        .llvm_ir
        .contains("call i1 @reml_check_launch_capability_v1"));
    assert!(privileged
        .llvm_ir
        .contains("label %launch_capability_denied"));

    let wrong_id = granted.replace("net.connect@stable", "fs.read@stable");
    let wrong_id_path = env::temp_dir().join("reml_mir_capability_wrong_id.json");
    fs::write(&wrong_id_path, wrong_id)?;
    assert!(
        super::super::load_native_aot_module(&wrong_id_path, Triple::LinuxGNU)
            .err()
            .is_some_and(|error| error.contains("backend.mir.capability.runtime_grant_missing"))
    );
    let snapshot = generate_snapshot_from_mir_json(
        &wrong_id_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_wrong_id",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.runtime_grant_missing"
            && diagnostic.publish_blocking
    }));

    let low_stage = granted.replace("net.connect@stable", "net.connect@experimental");
    fs::write(&wrong_id_path, low_stage)?;
    assert!(
        super::super::load_native_aot_module(&wrong_id_path, Triple::LinuxGNU)
            .err()
            .is_some_and(
                |error| error.contains("backend.mir.capability.runtime_grant_stage_insufficient")
            )
    );
    let snapshot = generate_snapshot_from_mir_json(
        &wrong_id_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_runtime_stage_insufficient",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.runtime_grant_stage_insufficient"
            && diagnostic.publish_blocking
    }));

    let legacy = granted.replace(
        "reml.capability-requirement/2",
        "reml.capability-requirement/1",
    );
    let legacy_path = env::temp_dir().join("reml_mir_capability_legacy_v1.json");
    fs::write(&legacy_path, legacy)?;
    let snapshot = generate_snapshot_from_mir_json(
        &legacy_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_legacy_v1",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.legacy_schema" && diagnostic.publish_blocking
    }));

    let unknown_schema = granted.replace(
        "reml.capability-requirement/2",
        "reml.capability-requirement/999",
    );
    let unknown_schema_path = env::temp_dir().join("reml_mir_capability_unknown_schema.json");
    fs::write(&unknown_schema_path, unknown_schema)?;
    let snapshot = generate_snapshot_from_mir_json(
        &unknown_schema_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_unknown_schema",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.schema_unsupported"
            && diagnostic.publish_blocking
    }));
    let mut missing: Value = serde_json::from_str(&granted).unwrap();
    missing["functions"][0]["capability_requirements"] = serde_json::json!([]);
    fs::write(&wrong_id_path, serde_json::to_vec(&missing).unwrap())?;
    assert!(
        super::super::load_native_aot_module(&wrong_id_path, Triple::LinuxGNU)
            .err()
            .is_some_and(|error| error.contains("backend.mir.capability.attribute_mismatch"))
    );
    let snapshot = generate_snapshot_from_mir_json(
        &wrong_id_path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "capability_attributes_unmatched",
    )?;
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.mir.capability.attribute_mismatch"
            && diagnostic.publish_blocking
    }));
    fs::remove_file(denied_path)?;
    fs::remove_file(granted_path)?;
    fs::remove_file(wrong_id_path)?;
    fs::remove_file(legacy_path)?;
    fs::remove_file(unknown_schema_path)?;
    Ok(())
}

#[test]
fn inline_requests_reach_llvm_function_attributes() -> Result<(), MirSnapshotError> {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "inline_requests",
      "functions": [
        {"name": "hinted", "span": {"start": 0, "end": 1}, "attributes": ["inline"], "params": [], "return_type": "Int", "exprs": [{"id": 0, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}], "body": 0},
        {"name": "forced", "span": {"start": 2, "end": 3}, "attributes": ["inline:always"], "params": [], "return_type": "Int", "exprs": [{"id": 0, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}], "body": 0},
        {"name": "forbidden", "span": {"start": 4, "end": 5}, "attributes": ["inline:never"], "params": [], "return_type": "Int", "exprs": [{"id": 0, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}], "body": 0},
        {"name": "async_hinted", "span": {"start": 6, "end": 7}, "attributes": ["inline"], "is_async": true, "params": [], "return_type": "Int", "exprs": [{"id": 0, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}], "body": 0},
        {"name": "recursive_hinted", "span": {"start": 8, "end": 9}, "attributes": ["inline:always"], "params": [], "return_type": "Int", "exprs": [
          {"id": 0, "ty": "() -> Int", "kind": {"kind": "identifier", "ident": {"name": "recursive_hinted", "span": {"start": 8, "end": 9}}}},
          {"id": 1, "ty": "Int", "kind": {"kind": "call", "callee": 0, "args": []}}
        ], "body": 1}
      ]
    }
    "#;
    let path = env::temp_dir().join("reml_mir_inline_requests.json");
    fs::write(&path, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "inline_requests",
    )?;
    let ir = |name: &str| {
        snapshot
            .functions
            .iter()
            .find(|function| function.name == name)
            .expect("inline fixture function must exist")
            .llvm_ir
            .as_str()
    };
    assert!(ir("hinted").contains("inlinehint {"));
    assert!(ir("forced").contains("alwaysinline {"));
    assert!(ir("forbidden").contains("noinline {"));
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.inline.unsupported_async"
            && diagnostic.message.contains("async_hinted")
    }));
    assert!(snapshot.lowering_diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "backend.inline.unsupported_recursive"
            && diagnostic.message.contains("recursive_hinted")
    }));
    fs::remove_file(path)?;
    Ok(())
}

#[test]
fn wasm_extern_decl_is_target_specific_publish_blocking_diagnostic() -> Result<(), MirSnapshotError>
{
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "wasm_extern",
      "externs": [
        {
          "name": "native_puts",
          "abi": "C",
          "symbol": "puts",
          "span": {"start": 0, "end": 1}
        }
      ],
      "functions": [
        {
          "name": "main",
          "return_type": "i64",
          "exprs": [
            {"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}}
          ],
          "body": 0
        }
      ]
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_wasm_extern_rejected.json");
    fs::write(&tmp, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build(),
        Vec::new(),
        Vec::new(),
        "wasm_extern",
    )?;
    assert!(!snapshot.passed);
    assert!(snapshot
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.starts_with("target.wasm.native_ffi_unsupported:")));
    assert!(snapshot
        .lowering_diagnostics
        .iter()
        .any(|diagnostic| diagnostic.publish_blocking));
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn wasm_accepts_module_qualified_constructor_defined_in_llvm_ir() -> Result<(), MirSnapshotError> {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "span",
      "run_config": {
        "extensions": {"target": {
          "profile_id": "wasm-core",
          "triple": "wasm32-unknown-unknown",
          "requested": {"os": "unknown", "family": "wasm", "arch": "wasm32"}
        }}
      },
      "sum_types": [{"name": "span.SpanError", "variants": [{"name": "Reversed", "parameters": ["i64"]}]}],
      "functions": [
        {
          "name": "invalid_span",
          "return_type": "span.SpanError",
          "exprs": [
            {"id": 0, "ty": "(i64) -> span.SpanError", "kind": {"kind": "identifier", "ident": {"name": "span.SpanError::Reversed", "span": {"start": 0, "end": 1}}}},
            {"id": 1, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 42, "raw": "42", "base": "base10"}}},
            {"id": 2, "ty": "span.SpanError", "kind": {"kind": "call", "callee": 0, "args": [1]}}
          ],
          "body": 2
        }
      ]
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_wasm_defined_constructor.json");
    fs::write(&tmp, spec)?;
    let result = generate_snapshot_from_mir_json(
        &tmp,
        TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build(),
        Vec::new(),
        Vec::new(),
        "span",
    );
    fs::remove_file(tmp)?;
    let snapshot = result?;
    assert!(snapshot.passed, "{:?}", snapshot.diagnostics);
    let symbol = "span_u002ESpanError_u003A_u003AReversed";
    let definition = format!("define ptr @{symbol}(");
    assert!(snapshot
        .llvm_decls
        .iter()
        .any(|item| item.starts_with(&definition)));
    let call = format!("call ptr @{symbol}(");
    assert!(snapshot
        .functions
        .iter()
        .any(|function| function.llvm_ir.contains(&call)));
    Ok(())
}

#[test]
/// Checks that an unsafe expression lowerable as a transparent wrapper does not produce a TODO diagnostic.
fn unsafe_expr_is_not_reported_as_todo() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "json_module",
  "functions": [
    {
      "name": "@unsafe_main",
      "return_type": "unit",
      "exprs": [
        {"id": 0, "ty": "unit", "kind": {"kind": "unsafe", "body": 1}},
        {"id": 1, "ty": "unit", "kind": {"kind": "block"}}
      ],
      "body": 0
    }
  ]
}

"#;
    let tmp = env::temp_dir().join("reml_mir_unsafe_expr.json");
    fs::write(&tmp, spec)?;
    let module = MirModuleSpec::from_file(&tmp)?;
    let diagnostics = module.collect_todo_diagnostics();
    assert!(!diagnostics
        .iter()
        .any(|entry| entry.contains("unsafe_block")));
    fs::remove_file(tmp)?;
    Ok(())
}
