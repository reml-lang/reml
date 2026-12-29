//! Tests reader output, rejected inputs, and boundaries.
use super::*;

#[test]
fn linux_buffer_support_is_limited_to_the_target_runtime() {
    use super::super::validate_buffer_io_native_boundary as check;
    use reml_api_ids::StdApiId;
    use reml_contracts::stdlib::v3::{
        BUFFER_FREEZE, BUFFER_GENERATE, BUFFER_GET, BUFFER_LEN, BUFFER_NEW, BUFFER_PUSH, BUFFER_SET,
    };

    for path in [
        BUFFER_NEW, BUFFER_PUSH, BUFFER_FREEZE, BUFFER_SET, BUFFER_LEN, BUFFER_GET,
        BUFFER_GENERATE, "std.io.read_line",
    ] {
        let module: MirModuleSpec = serde_json::from_value(serde_json::json!({
            "module": "list_builder",
            "functions": [{
                "name": "example", "return_type": "unit", "body": 0,
                "exprs": [{
                    "id": 0, "ty": "unit", "std_api_id": StdApiId::from_canonical_path(path),
                    "kind": {"kind": "identifier", "ident": {
                        "name": path, "span": {"start": 0, "end": 1}
                    }}
                }]
            }]
        })).unwrap();
        let result = check(&module, Some(&Triple::LinuxGNUArm64));
        if matches!(path, BUFFER_NEW | BUFFER_PUSH) {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(MirSnapshotError::BufferIoUnsupported)), "{path}");
        }
        let result = check(&module, Some(&Triple::LinuxGNU));
        if matches!(path, BUFFER_NEW | BUFFER_LEN | BUFFER_GET | BUFFER_SET) {
            result.unwrap();
        } else {
            assert!(matches!(result, Err(MirSnapshotError::BufferIoUnsupported)), "{path}");
        }
        for target in [None, Some(&Triple::Wasm32WasiP2)] {
            assert!(matches!(check(&module, target), Err(MirSnapshotError::BufferIoUnsupported)));
        }
        check(&module, Some(&Triple::AppleDarwinArm64)).unwrap();
    }
}

#[test]
fn backend_reader_retains_and_validates_trait_witness_identity() {
    let base = serde_json::json!({
        "module": "witness",
        "functions": [],
        "dict_refs": [{
            "id": 0,
            "impl_id": "Copy<>::Int",
            "requirements": [],
            "ty": "Int",
            "span": {"start": 0, "end": 1},
            "witness": {
                "schema": "reml.trait-witness/1",
                "trait_definition_package": "std",
                "trait_module_path": "std.prelude",
                "trait_declaration_name": "Copy",
                "trait_declaration_id": "std::Copy",
                "trait_schema_version": 1,
                "trait_identity": "std::std.prelude::Copy#std::Copy",
                "impl_identity": "Copy<>::Int",
                "self_type": "Int",
                "explicit_args": [],
                "substitution": [],
                "method_slots": [],
                "const_slots": [],
                "associated_type_slots": [],
                "nested_witnesses": []
            }
        }]
    });
    let module: MirModuleSpec = serde_json::from_value(base.clone()).expect("valid module");
    assert!(module.collect_todo_diagnostics().is_empty());

    let mut mismatched = base;
    mismatched["dict_refs"][0]["witness"]["impl_identity"] = Value::String("Copy<>::Other".into());
    let module: MirModuleSpec = serde_json::from_value(mismatched).expect("valid wire shape");
    assert!(module
        .collect_todo_diagnostics()
        .iter()
        .any(|item| item.contains("backend.mir.trait_witness.impl_mismatch")));
}

#[test]
/// Checks that a snapshot can be generated from a JSON file.
fn snapshot_from_json_file() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "json_module",
  "metadata": ["phase=json"],
  "functions": [
    {
      "name": "@json_main",
      "params": [
        {"name": "_arg0", "span": {"start": 0, "end": 0}, "ty": "pointer"},
        {"name": "_arg1", "span": {"start": 0, "end": 0}, "ty": "i64"}
      ],
      "return_type": "i32",
      "attributes": ["nounwind"],
      "body": 0,
      "exprs": [{"id": 0, "ty": "i32", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}}]
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_test.json");
    fs::write(&tmp, spec)?;
    let windows_toolchain = WindowsToolchainConfig {
        toolchain_name: "test-llvm".into(),
        llc_path: "llc".into(),
        opt_path: "opt".into(),
    };
    let target_machine = TargetMachineBuilder::new()
        .with_triple(Triple::LinuxGNU)
        .with_relocation_model(RelocModel::Static)
        .with_code_model(CodeModel::Small)
        .with_optimization_level(OptimizationLevel::O1)
        .with_data_layout(DataLayoutSpec::new("e-m:e-p:64:64-f64:64:64-a:0:64"))
        .with_windows_toolchain(windows_toolchain.clone())
        .build();
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        target_machine,
        vec!["mem_alloc".into()],
        vec!["runtime=json".into()],
        "json_module",
    )?;
    assert_eq!(snapshot.module_name, "json_module");
    assert!(
        snapshot
            .diagnostics
            .iter()
            .any(|entry| entry.contains("target.profile.missing")),
        "target profile missing diagnostic を含むこと"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Reads a list of functions from a JSON file.
fn load_functions_from_json_file() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {"name": "@json_main", "return_type": "unit", "body": 0, "exprs": [{"id": 0, "ty": "unit", "kind": {"kind": "block"}}]}
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_list.json");
    fs::write(&tmp, spec)?;
    let functions = load_mir_functions_from_json(&tmp)?;
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].name, "@json_main");
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn tracked_active_pattern_fixture_preserves_definition_and_match() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-active-pattern-partial-canonical.json");
    let functions = load_mir_functions_from_json(path)?;
    assert_eq!(functions.len(), 2);
    assert!(functions.iter().any(|function| function.name == "IsOne"));
    assert!(functions
        .iter()
        .any(|function| function.name == "main" && function.match_plans.len() == 1));
    Ok(())
}

#[test]
fn tracked_effect_handler_fixture_preserves_all_shared_variants() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-effect-handler-canonical.json");
    let functions = load_mir_functions_from_json(path)?;
    let function = functions.first().expect("effect fixture function");
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::PerformCall { .. })));
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::Handle { .. })));
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::Resume { .. })));
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::EffectBlock { .. })));
    Ok(())
}

#[test]
fn tracked_extern_native_fixture_preserves_shared_variants() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-extern-native-canonical.json");
    let spec = MirModuleSpec::from_file(&path)?;
    assert!(matches!(
        spec.functions[0].exprs[0].kind,
        MirExprKindJson::Literal { .. }
    ));
    assert_eq!(spec.externs.len(), 1);
    assert_eq!(spec.externs[0].symbol, "puts");
    let functions = spec.into_functions()?;
    let function = functions.first().expect("native function");
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::Unsafe { .. })));
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::Asm { .. })));
    assert!(function
        .exprs
        .iter()
        .any(|expr| matches!(expr.kind, MirExprKind::LlvmIr { .. })));
    Ok(())
}

#[test]
fn tracked_plugin_debug_fixture_uses_shared_contracts() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-plugin-debug-canonical.json");
    let spec = MirModuleSpec::from_file(&path)?;
    assert_eq!(spec.plugin_bootstrap[0].plugin_id, "plugin.demo");
    assert_eq!(
        spec.debug
            .as_ref()
            .map(|debug| debug.schema_version.as_str()),
        Some(MIR_DEBUG_SCHEMA_VERSION)
    );
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec![],
        "plugin_debug",
    )?;
    let main = snapshot
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main function");
    assert!(main.llvm_ir.contains("!dbg"));
    assert!(snapshot.functions.iter().any(|function| function
        .llvm_ir
        .contains("@reml_std_system_runtime_bootstrap_plugin")));
    Ok(())
}

#[test]
fn unknown_pilot_variant_is_rejected_with_stable_code() -> Result<(), io::Error> {
    let tmp = env::temp_dir().join("reml_mir_shared_subset_unknown.json");
    fs::write(
        &tmp,
        r#"{"schema_version":"frontend-mir/0.8","functions":[{"name":"pilot","return_type":"i64","body":0,"exprs":[{"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"decimal128","raw":"1.0"}}}]}]}"#,
    )?;
    let error = MirModuleSpec::from_file(&tmp).expect_err("unknown variant should fail closed");
    assert_eq!(error.code(), "backend.mir.subset.unsupported");
    assert!(error.to_string().contains("literal.decimal128"));
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Checks that async, effect, and unsafe expressions can be read.
fn load_async_effect_block_exprs_from_json() -> Result<(), MirSnapshotError> {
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
      "is_unsafe": true,
      "varargs": true,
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
    let tmp = env::temp_dir().join("reml_mir_async_kinds.json");
    fs::write(&tmp, spec)?;
    let functions = load_mir_functions_from_json(&tmp)?;
    let func = functions.first().expect("関数が読み込まれること");
    assert_eq!(func.name, "@json_main");
    assert_eq!(func.body, Some(0));
    assert_eq!(func.exprs.len(), 5);
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn extern_ownership_is_fail_closed_until_lifecycle_contract_exists() {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "ownership_rejected",
      "externs": [{
        "name": "allocate",
        "abi": "C",
        "symbol": "allocate",
        "params": [],
        "return_type": "Ptr<U8>",
        "ownership": "transferred",
        "span": {"start": 0, "end": 1}
      }],
      "functions": []
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_extern_ownership_rejected.json");
    fs::write(&tmp, spec).expect("fixture write");
    let error = MirModuleSpec::from_file(&tmp).expect_err("ownership must fail closed");
    assert!(
        error
            .to_string()
            .contains("backend.mir.extern.ownership.legacy"),
        "unexpected error: {error}"
    );
    fs::remove_file(tmp).expect("fixture cleanup");
}

#[test]
fn matching_extern_metadata_lowers_link_symbol_and_call() -> Result<(), MirSnapshotError> {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "native_lowering_selected_shape",
      "externs": [{
        "name": "native_sum",
        "abi": "C",
        "symbol": "native_sum",
        "params": [
          {"name": "left", "ty": "Int"},
          {"name": "right", "ty": "Int"}
        ],
        "return_type": "Int",
        "calling_convention": "c",
        "span": {"start": 0, "end": 1}
      }],
      "functions": [{
        "name": "main",
        "span": {"start": 2, "end": 20},
        "params": [],
        "return_type": "Int",
        "exprs": [
          {"id": 0, "ty": "(Int, Int) -> Int", "kind": {"kind": "identifier", "ident": {"name": "sum", "span": {"start": 2, "end": 5}}}},
          {"id": 1, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 20, "raw": "20", "base": "base10"}}},
          {"id": 2, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 22, "raw": "22", "base": "base10"}}},
          {"id": 3, "ty": "Int", "kind": {"kind": "call", "callee": 0, "args": [1, 2], "extern_binding": "native_sum"}}
        ],
        "body": 3
      }]
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_extern_lowering_selected_shape.json");
    fs::write(&tmp, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "native_lowering_selected_shape",
    )?;
    assert!(
        snapshot.lowering_diagnostics.is_empty(),
        "selected C/i64 extern shape must not emit lowering failures: {:?}",
        snapshot.lowering_diagnostics
    );
    let llvm_ir = &snapshot
        .functions
        .first()
        .expect("関数が1件あること")
        .llvm_ir;
    assert!(snapshot
        .llvm_decls
        .iter()
        .any(|declaration| declaration.contains("declare i64 @native_sum(i64, i64)")));
    assert!(llvm_ir.contains("call i64 @native_sum(i64 20, i64 22)"));
    fs::remove_file(tmp)?;
    Ok(())
}

/// 同じ C 関数を違う型で呼ぶと、型を持たない宣言と、それぞれの型の呼び出しになる。
#[test]
fn one_symbol_with_several_signatures_uses_a_neutral_declaration() -> Result<(), MirSnapshotError> {
    let external = |name: &str, ty: &str| {
        serde_json::json!({
            "name": name, "abi": "C", "symbol": "probe",
            "params": [{"name": "value", "ty": ty}], "return_type": ty,
            "calling_convention": "c", "span": {"start": 0, "end": 1}
        })
    };
    let function = |name: &str, ty: &str| {
        serde_json::json!({
            "name": format!("use_{name}"), "span": {"start": 2, "end": 20},
            "params": [{"name": "value", "ty": ty, "span": {"start": 6, "end": 7}}], "return_type": ty,
            "exprs": [
                {"id": 0, "ty": format!("({ty}) -> {ty}"), "kind": {"kind": "identifier", "ident": {"name": name, "span": {"start": 2, "end": 5}}}},
                {"id": 1, "ty": ty, "kind": {"kind": "identifier", "ident": {"name": "value", "span": {"start": 6, "end": 7}}}},
                {"id": 2, "ty": ty, "kind": {"kind": "call", "callee": 0, "args": [1], "extern_binding": name}}
            ],
            "body": 2
        })
    };
    let spec = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name": "reml-frontend", "version": "0.0.0"},
        "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
        "module": "extern_signatures",
        "externs": [external("whole", "i64"), external("real", "f64")],
        "functions": [function("whole", "i64"), function("real", "f64")]
    });
    let tmp = env::temp_dir().join(format!("reml_extern_signatures_{}.json", std::process::id()));
    fs::write(&tmp, spec.to_string())?;
    for triple in [
        Triple::AppleDarwinArm64,
        Triple::LinuxGNU,
        Triple::WindowsMSVC,
    ] {
        let target = TargetMachineBuilder::new().with_triple(triple).build();
        let snapshot = generate_snapshot_from_mir_json(
            &tmp,
            target,
            Vec::new(),
            Vec::new(),
            "extern_signatures",
        )?;
        assert!(
            snapshot.lowering_diagnostics.is_empty(),
            "{triple:?}: {:?}",
            snapshot.lowering_diagnostics
        );
        let declarations = snapshot
            .llvm_decls
            .iter()
            .filter(|declaration| declaration.contains("@probe("))
            .collect::<Vec<_>>();
        assert_eq!(declarations, ["declare void @probe()"], "{triple:?}");
        let calls = snapshot
            .functions
            .iter()
            .map(|function| function.llvm_ir.as_str())
            .collect::<String>();
        assert!(calls.contains("call i64 @probe(i64 "), "{triple:?}: {calls}");
        assert!(calls.contains("call double @probe(double "), "{triple:?}: {calls}");
    }
    fs::remove_file(tmp)?;
    Ok(())
}

/// C から呼ばれる関数の引数と戻り値を、それぞれの OS の Clang と同じ形で定義する。
#[test]
fn function_pointers_follow_the_c_abi_of_each_target() -> Result<(), MirSnapshotError> {
    let types = ["i8", "u8", "i16", "u16", "i32", "f32", "bool", "CPtr<u8>"];
    let span = serde_json::json!({"start": 0, "end": 1});
    let name = |index: usize| format!("same{index}");
    let identifier = |name: &str| serde_json::json!({"kind": "identifier", "ident": {"name": name, "span": span}});
    let mut functions = types
        .iter()
        .enumerate()
        .map(|(index, ty)| {
            serde_json::json!({
                "name": name(index),
                "params": [{"name": "value", "ty": ty, "span": span}],
                "return_type": ty,
                "exprs": [{"id": 0, "ty": ty, "kind": identifier("value")}],
                "body": 0
            })
        })
        .collect::<Vec<_>>();
    functions.extend(types.iter().enumerate().map(|(index, ty)| {
        let pointer = format!("std.interop.c.function.FnPtr<Tuple<{ty}>, {ty}>");
        serde_json::json!({
            "name": format!("address{index}"),
            "return_type": pointer,
            "exprs": [
                {"id": 0, "ty": format!("({ty}) -> {ty}"), "kind": identifier(&name(index))},
                {"id": 1, "ty": pointer, "kind": {"kind": "function_address", "function": 0}}
            ],
            "body": 1
        })
    }));
    let spec = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name": "reml-frontend", "version": "0.0.0"},
        "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
        "module": "function_pointer_abi",
        "functions": functions
    });
    let tmp = env::temp_dir().join(format!(
        "reml_function_pointer_abi_{}.json",
        std::process::id()
    ));
    fs::write(&tmp, spec.to_string())?;
    // Clang 19 で同じ型の C の関数を翻訳した結果。
    let extended = [
        "signext i8",
        "zeroext i8",
        "signext i16",
        "zeroext i16",
        "i32",
        "float",
        "zeroext i1",
        "ptr",
    ];
    let bool_only = [
        "i8",
        "i8",
        "i16",
        "i16",
        "i32",
        "float",
        "zeroext i1",
        "ptr",
    ];
    let plain = ["i8", "i8", "i16", "i16", "i32", "float", "i1", "ptr"];
    for (triple, expected) in [
        (Triple::AppleDarwinArm64, extended),
        (Triple::AppleDarwin, extended),
        (Triple::LinuxGNU, extended),
        (Triple::LinuxGNUArm64, plain),
        (Triple::WindowsMSVC, bool_only),
        (Triple::WindowsGNU, bool_only),
    ] {
        let snapshot = generate_snapshot_from_mir_json(
            &tmp,
            TargetMachineBuilder::new().with_triple(triple).build(),
            Vec::new(),
            Vec::new(),
            "function_pointer_abi",
        )?;
        assert!(
            snapshot.lowering_diagnostics.is_empty(),
            "{triple:?}: {:?}",
            snapshot.lowering_diagnostics
        );
        for (index, result) in expected.into_iter().enumerate() {
            let entry = format!("__reml_c_entry_{}", name(index));
            let function = snapshot
                .functions
                .iter()
                .find(|function| function.name == entry)
                .expect("C から呼ぶ入口");
            let parameter = match result.split_once(' ') {
                Some((extension, ty)) => format!("{ty} {extension}"),
                None => result.to_owned(),
            };
            let definition = function
                .llvm_ir
                .lines()
                .find(|line| line.starts_with("define "))
                .expect("関数の定義")
                // 番地に付けた別名は `ptr` と同じ。
                .replace(crate::type_mapping::C_ADDRESS_LLVM_TYPE, "ptr");
            assert_eq!(
                definition,
                format!("define {result} @{entry}({parameter} %argument0) {{"),
                "{triple:?}"
            );
        }
    }
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn borrowed_pointer_contract_reaches_llvm_call_lowering() -> Result<(), MirSnapshotError> {
    let spec = r#"
    {
      "schema_version": "frontend-mir/0.8",
      "producer": {"name": "reml-frontend", "version": "0.0.0"},
      "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
      "module": "borrowed_pointer_lowering",
      "externs": [{
        "name": "read_ptr",
        "abi": "C",
        "symbol": "read_ptr",
        "params": [{"name": "value", "ty": "Ptr<Int>"}],
        "return_type": "Int",
        "calling_convention": "c",
        "ownership_contracts": [{
          "schema_version": "reml.ffi-ownership/1",
          "extern_name": "read_ptr",
          "subject": {"kind": "parameter", "index": 0, "name": "value"},
          "mode": "borrowed",
          "lifetime": "call",
          "mutability": "const",
          "nullable": false
        }],
        "span": {"start": 0, "end": 1}
      }],
      "functions": [{
        "name": "read",
        "span": {"start": 2, "end": 20},
        "params": [{"name": "handle", "ty": "Ptr<Int>", "span": {"start": 2, "end": 8}}],
        "return_type": "Int",
        "exprs": [
          {"id": 0, "ty": "(Ptr<Int>) -> Int", "kind": {"kind": "identifier", "ident": {"name": "read_ptr", "span": {"start": 9, "end": 17}}}},
          {"id": 1, "ty": "Ptr<Int>", "kind": {"kind": "identifier", "ident": {"name": "handle", "span": {"start": 18, "end": 24}}}},
          {"id": 2, "ty": "Int", "kind": {"kind": "call", "callee": 0, "args": [1], "extern_binding": "read_ptr"}}
        ],
        "body": 2
      }]
    }
    "#;
    let tmp = env::temp_dir().join("reml_mir_borrowed_pointer_lowering.json");
    fs::write(&tmp, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "borrowed_pointer_lowering",
    )?;
    assert!(
        snapshot.lowering_diagnostics.is_empty(),
        "{:?}",
        snapshot.lowering_diagnostics
    );
    assert!(snapshot
        .llvm_decls
        .iter()
        .any(|declaration| declaration.contains("declare i64 @read_ptr(ptr)")));
    let thunk = snapshot
        .functions
        .iter()
        .find(|function| function.name.starts_with("__reml_c_borrow_"))
        .expect("C 借用境界");
    assert!(thunk
        .llvm_ir
        .contains("@reml_raw_memory_borrow_read_handle_v1"));
    assert!(thunk.llvm_ir.contains("call i64 @read_ptr(ptr %address0)"));
    assert!(thunk.llvm_ir.contains("label %failed"));
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn explicit_unknown_type_pointer_recovery_blocks_snapshot_publish() -> Result<(), MirSnapshotError>
{
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "unknown_type_module",
  "functions": [{
    "name": "@unknown_type",
    "params": [{"name": "_arg0", "span": {"start": 0, "end": 0}, "ty": "Unknown"}],
    "return_type": "i64",
    "exprs": [{"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}}],
    "body": 0
  }]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_unknown_type.json");
    fs::write(&tmp, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        test_target_machine(),
        Vec::new(),
        Vec::new(),
        "unknown_type",
    )?;
    fs::remove_file(tmp)?;

    assert!(!snapshot.passed);
    let diagnostic = snapshot
        .lowering_diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "backend.lowering.unknown_type")
        .expect("unknown type diagnostic");
    assert!(diagnostic.recovery_generated);
    assert!(diagnostic.publish_blocking);
    Ok(())
}

#[test]
fn load_format_call_from_json() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "@json_main",
      "return_type": "Str",
      "exprs": [
        {
          "id": 0,
          "ty": "Str",
          "kind": {
            "kind": "format_call",
            "template": "answer={}",
            "args": [1]
          }
        },
        {
          "id": 1,
          "ty": "Int",
          "kind": {
            "kind": "literal",
            "value": {"kind": "int", "value": 42, "raw": "42", "base": "base10"}
          }
        }
      ],
      "body": 0
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_format_call.json");
    fs::write(&tmp, spec)?;
    let functions = load_mir_functions_from_json(&tmp)?;
    let func = functions.first().expect("関数が読み込まれること");
    match &func.exprs.first().expect("expr が存在すること").kind {
        MirExprKind::FormatCall { template, args } => {
            assert_eq!(template, "answer={}");
            assert_eq!(args, &vec![1]);
        }
        other => panic!("期待: format_call, 実際: {other:?}"),
    }
    fs::remove_file(tmp)?;
    Ok(())
}
