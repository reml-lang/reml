//! Tests snapshot output, rejected inputs, and boundaries.
use super::*;

#[test]
fn w3_snapshot_preserves_target_and_verified_projection_bytes() {
    // This fixture includes target differences between an Arm64 macOS host and Windows.
    // Fix the host platform so Linux and Windows can check the same byte-for-byte output.
    let platform = crate::target_diagnostics::PlatformInfo {
        os: "macos".into(),
        arch: "aarch64".into(),
        family: "unix".into(),
        ..crate::target_diagnostics::PlatformInfo::detect()
    };
    let snapshot = super::super::snapshot_generation::generate_w3_snapshot_with_platform(platform);
    let actual = snapshot.to_pretty_json();
    assert_eq!(
        actual,
        include_str!("../../../tests/fixtures/w3_snapshot_bytes.txt")
    );
}

#[test]
fn snapshot_format_preserves_all_fields_bytes_and_optional_toolchain() {
    let text = "quote\" slash\\ newline\n 日本語".to_string();
    let record = BackendFunctionRecord {
        name: text.clone(),
        return_layout: "i64".into(),
        calling_conv: "ccc".into(),
        attributes: vec![text.clone(), "nounwind".into()],
        lowered_calls: vec![text.clone()],
        branch_plans: vec![text.clone()],
        basic_blocks: vec![text.clone()],
        llvm_blocks: vec![text.clone()],
        llvm_instruction_debug_expr_ids: vec![Some(7), None],
        llvm_ir: text.clone(),
    };
    let mut snapshot = BackendDiffSnapshot {
        module_name: text.clone(),
        target_triple: "x86_64-pc-windows-msvc".into(),
        backend_abi: "win64".into(),
        data_layout: "e-m:w".into(),
        windows_toolchain: Some(text.clone()),
        llvm_decls: vec![text.clone()],
        llvm_globals: vec![text.clone()],
        functions: vec![record.clone(), record],
        diagnostics: vec![text.clone()],
        lowering_diagnostics: vec![LoweringDiagnostic::recovery_error(
            "backend.lowering.fixture",
            "f",
            Some(7),
            "i64",
            "Unknown",
            &text,
        )],
        audit_entries: vec![text.clone()],
        bridge_metadata: vec![text],
        c_abi_source: None,
        passed: false,
    };
    let mut actual = vec![snapshot.to_pretty_json()];
    snapshot.windows_toolchain = None;
    snapshot.passed = true;
    snapshot.functions.clear();
    snapshot.llvm_decls.clear();
    snapshot.llvm_globals.clear();
    snapshot.diagnostics.clear();
    snapshot.lowering_diagnostics.clear();
    snapshot.audit_entries.clear();
    snapshot.bridge_metadata.clear();
    actual.push(snapshot.to_pretty_json());
    let expected: Vec<String> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/snapshot_format_bytes.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn llvm_ir_format_call_lowers_to_std_text_format_symbol() -> Result<(), MirSnapshotError> {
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
            "template": "hex={:x}",
            "args": [1]
          }
        },
        {
          "id": 1,
          "ty": "Int",
          "kind": {
            "kind": "literal",
            "value": {"kind": "int", "value": 255, "raw": "255", "base": "base10"}
          }
        }
      ],
      "body": 0
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_format_call_ir.json");
    fs::write(&tmp, spec)?;
    let snapshot =
        generate_snapshot_from_mir_json(&tmp, test_target_machine(), vec![], vec![], "mir_test")?;
    let llvm_ir = snapshot
        .functions
        .iter()
        .map(|function| function.llvm_ir.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        llvm_ir.contains("@reml_std_text_format"),
        "format_call が reml_std_text_format へ lower されること"
    );
    assert!(
        !llvm_ir.contains("unsupported -> fallback null"),
        "format_call で fallback null が残らないこと"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn llvm_ir_effect_handler_resume_and_return_do_not_fallback() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "main",
      "return_type": "i64",
      "exprs": [
        {
          "id": 0,
          "ty": "()",
          "kind": {
            "kind": "literal",
            "value": { "kind": "unit" }
          }
        },
        {
          "id": 1,
          "ty": "i64",
          "kind": {
            "kind": "perform_call",
            "call": {
              "effect_op_id": 6335806727100030653,
              "effect": { "name": "Counter::next", "span": {"start": 1, "end": 2} },
              "argument": 0
            }
          }
        },
        {
          "id": 2,
          "ty": "i64",
          "kind": {
            "kind": "literal",
            "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}
          }
        },
        {
          "id": 3,
          "ty": "i64",
          "kind": {
            "kind": "resume",
            "value": 2
          }
        },
        {
          "id": 4,
          "ty": "i64",
          "kind": {
            "kind": "block",
            "tail": 3
          }
        },
        {
          "id": 5,
          "ty": "i64",
          "kind": {
            "kind": "identifier",
            "ident": { "name": "value", "span": {"start": 0, "end": 0} }
          }
        },
        {
          "id": 6,
          "ty": "i64",
          "kind": {
            "kind": "block",
            "tail": 5
          }
        },
        {
          "id": 7,
          "ty": "i64",
          "kind": {
            "kind": "handle",
            "target": 1,
            "handler": {
              "name": "Counter",
              "span": {"start": 0, "end": 8},
              "entries": [
                {
                  "kind": "operation",
                  "name": "next",
                  "params": [
                    { "name": "_unit", "span": {"start": 1, "end": 2}, "ty": "Unit" },
                    { "name": "resume", "span": {"start": 2, "end": 3}, "ty": "" }
                  ],
                  "body": 4,
                  "span": {"start": 1, "end": 5}
                },
                {
                  "kind": "return",
                  "value_ident": "value",
                  "body": 6,
                  "span": {"start": 5, "end": 7}
                }
              ]
            }
          }
        }
      ],
      "body": 7
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_effect_handler_resume_return_ir.json");
    fs::write(&tmp, spec)?;
    let snapshot =
        generate_snapshot_from_mir_json(&tmp, test_target_machine(), vec![], vec![], "mir_test")?;
    let llvm_ir = &snapshot
        .functions
        .first()
        .expect("関数が1件あること")
        .llvm_ir;
    assert!(
        !llvm_ir.contains("fallback"),
        "effect handler lowering に fallback が残らないこと"
    );
    assert!(
        llvm_ir.contains("resume unbox i64"),
        "resume 結果が i64 として復元されること"
    );
    assert!(
        llvm_ir.contains("reml_effect_handle_run") && llvm_ir.contains("reml_effect_target"),
        "return clause を含む target が delimited handle runner 経由で生成されること"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Checks the lowering of an Option pattern.
fn llvm_ir_option_canonical_has_ctor_payload_and_expr_lowering() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-bnf-matchexpr-option-canonical.json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec!["phase=test".into()],
        "mir_test",
    )?;
    let describe = snapshot
        .functions
        .iter()
        .find(|func| func.name == "describe")
        .expect("describe 関数が存在すること");
    let llvm_ir = &describe.llvm_ir;
    assert!(
        llvm_ir.contains("call ptr @reml_option_payload("),
        "Some の束縛でランタイム ABI からペイロードを取得すること"
    );
    assert!(
        llvm_ir.contains("@reml_field_access") && llvm_ir.contains("@reml_call"),
        "FieldAccess/Call が IR に含まれること"
    );
    assert!(
        llvm_ir.contains("@reml_str_concat"),
        "文字列結合が IR に含まれること"
    );
    assert!(
        !llvm_ir.contains("match_result <- #"),
        "`match_result <- #...` のフォールバックが残らないこと"
    );
    Ok(())
}

#[test]
/// Checks that FFI DSL value access lowers from a typed API ID to its canonical symbol.
fn llvm_ir_ffi_value_access_uses_typed_api_id() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "@json_main",
      "return_type": "FfiType",
      "exprs": [
        {
          "id": 0,
          "ty": "Unknown",
          "kind": {
            "kind": "identifier",
            "ident": {
              "name": "ffi", "span": {"start": 0, "end": 0}
            }
          }
        },
        {
          "id": 1,
          "ty": "FfiType",
          "std_api_id": 14785707828524280328,
          "kind": {
            "kind": "field_access",
            "target": 0,
            "field": "double"
          }
        }
      ],
      "body": 1
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_ffi_alias_value.json");
    fs::write(&tmp, spec)?;
    let snapshot =
        generate_snapshot_from_mir_json(&tmp, test_target_machine(), vec![], vec![], "mir_test")?;
    let llvm_ir = &snapshot
        .functions
        .first()
        .expect("関数が1件あること")
        .llvm_ir;
    assert!(
        llvm_ir.contains("@reml_std_interop_c_dsl_double()"),
        "typed IDがcanonical symbolへlowerされること"
    );
    assert!(
        !llvm_ir.contains("ptr %ffi,"),
        "未解決の module alias 参照が残らないこと"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Checks that a direct call with a typed API ID lowers to its canonical symbol.
fn llvm_ir_ffi_direct_call_uses_typed_api_id() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "@json_main",
      "return_type": "Result<FfiLibrary, FfiError>",
      "exprs": [
        {
          "id": 0,
          "ty": "(Str) -> Result<FfiLibrary, FfiError>",
          "std_api_id": 16272152226181289937,
          "kind": {
            "kind": "identifier",
            "ident": {
              "name": "ffi.bind_library", "span": {"start": 0, "end": 0}
            }
          }
        },
        {
          "id": 1,
          "ty": "Str",
          "kind": {
            "kind": "literal",
            "value": {
              "kind": "string",
              "value": "m",
              "string_kind": "normal"
            }
          }
        },
        {
          "id": 2,
          "ty": "Result<FfiLibrary, FfiError>",
          "kind": {
            "kind": "call",
            "callee": 0,
            "args": [1]
          }
        }
      ],
      "body": 2
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_ffi_alias_call.json");
    fs::write(&tmp, spec)?;
    let snapshot =
        generate_snapshot_from_mir_json(&tmp, test_target_machine(), vec![], vec![], "mir_test")?;
    let llvm_ir = &snapshot
        .functions
        .first()
        .expect("関数が1件あること")
        .llvm_ir;
    assert!(
        llvm_ir.contains("@reml_std_interop_c_bind_library"),
        "typed IDがcanonical symbolへlowerされること"
    );
    assert!(
        !llvm_ir.contains("@ffi_u002Ebind_library"),
        "alias 名のままの symbol を残さないこと"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Checks that `FfiLibrary.bind_fn` lowers directly to its dedicated symbol.
fn llvm_ir_ffi_bind_fn_method_is_lowered_to_direct_symbol() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "@json_main",
      "return_type": "Result<FfiRawFn, FfiError>",
      "params": [
        {"name": "lib", "span": {"start": 0, "end": 0}, "ty": "pointer"},
        {"name": "sig", "span": {"start": 0, "end": 0}, "ty": "pointer"}
      ],
      "exprs": [
        {
          "id": 0,
          "ty": "FfiLibrary",
          "kind": {
            "kind": "identifier",
            "ident": {
              "name": "lib", "span": {"start": 0, "end": 0}
            }
          }
        },
        {
          "id": 1,
          "ty": "(Str, FfiFnSig) -> Result<FfiRawFn, FfiError>",
          "kind": {
            "kind": "field_access",
            "target": 0,
            "field": "bind_fn"
          }
        },
        {
          "id": 2,
          "ty": "Str",
          "kind": {
            "kind": "literal",
            "value": {
              "kind": "string",
              "value": "cos",
              "string_kind": "normal"
            }
          }
        },
        {
          "id": 3,
          "ty": "FfiFnSig",
          "kind": {
            "kind": "identifier",
            "ident": {
              "name": "sig", "span": {"start": 0, "end": 0}
            }
          }
        },
        {
          "id": 4,
          "ty": "Result<FfiRawFn, FfiError>",
          "kind": {
            "kind": "call",
            "callee": 1,
            "args": [2, 3]
          }
        }
      ],
      "body": 4
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_ffi_bind_fn_method.json");
    fs::write(&tmp, spec)?;
    let snapshot =
        generate_snapshot_from_mir_json(&tmp, test_target_machine(), vec![], vec![], "mir_test")?;
    let llvm_ir = &snapshot
        .functions
        .first()
        .expect("関数が1件あること")
        .llvm_ir;
    assert!(
        llvm_ir.contains("@reml_std_interop_c_dsl_bind_fn"),
        "bind_fn メソッドが専用シンボルへ lower されること"
    );
    assert!(
        !llvm_ir.contains("@reml_field_access"),
        "bind_fn メソッド lowering で field_access を経由しないこと"
    );
    let bind_call = llvm_ir
        .find("call ptr @reml_std_interop_c_dsl_bind_fn")
        .expect("bind_fn call が存在すること");
    let boxed_symbol_release = llvm_ir
        .find("call void @dec_ref(ptr %box")
        .expect("borrowed symbol literal の一時 box を解放すること");
    assert!(
        bind_call < boxed_symbol_release,
        "symbol literal は bind_fn が借用し終えた後に解放すること"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Checks the lowering of Result pattern guards and else branches.
fn llvm_ir_result_guard_else_has_ctor_payload_and_guard_eval() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-bnf-matchexpr-result-guard-else-ok.json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec!["phase=test".into()],
        "mir_test",
    )?;
    let classify = snapshot
        .functions
        .iter()
        .find(|func| func.name == "classify")
        .expect("classify 関数が存在すること");
    let llvm_ir = &classify.llvm_ir;
    assert!(
        llvm_ir.contains("@reml_ctor_payload_Ok") && llvm_ir.contains("@reml_ctor_payload_Err"),
        "Ok/Err の payload 抽出が IR に含まれること"
    );
    assert!(
        llvm_ir.contains("srem i64") && !llvm_ir.contains("@reml_fixed_int_propagating"),
        "ガード式（%）で定数除数を LLVM に渡すこと"
    );
    assert!(
        !llvm_ir.contains("match_result <- #"),
        "`match_result <- #...` のフォールバックが残らないこと"
    );
    Ok(())
}

#[test]
/// Checks the sanitization of emoji identifiers.
fn llvm_ir_sanitizes_emoji_identifiers() -> Result<(), MirSnapshotError> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "@main\uD83D\uDE80",
      "params": [],
      "return_type": "i32",
      "exprs": [{"id": 0, "ty": "i32", "kind": {"kind": "literal", "value": {"kind": "int", "value": 0, "raw": "0", "base": "base10"}}}],
      "body": 0
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_emoji_ident.json");
    fs::write(&tmp, spec)?;
    let snapshot = generate_snapshot_from_mir_json(
        &tmp,
        test_target_machine(),
        vec![],
        vec!["phase=test".into()],
        "mir_test",
    )?;
    let func = snapshot
        .functions
        .iter()
        .find(|func| func.name == "@main\u{1F680}")
        .expect("emoji 識別子の関数が存在すること");
    assert!(
        func.llvm_ir.contains("@main_u01F680"),
        "LLVM IR では emoji 識別子がサニタイズされること"
    );
    assert!(
        !func.llvm_ir.contains("\u{1F680}"),
        "LLVM IR に生の emoji が残らないこと"
    );
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
/// Checks the IR for complex literals.
fn llvm_ir_literal_snapshots_cover_complex_literals() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-literals-backend.json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec!["phase=test".into()],
        "mir_test",
    )?;

    let float_fn = snapshot
        .functions
        .iter()
        .find(|func| func.name == "literal_float")
        .expect("literal_float 関数が存在すること");
    assert!(
        float_fn.llvm_ir.contains("@reml_box_float"),
        "Float literal が reml_box_float に変換されること"
    );

    let char_fn = snapshot
        .functions
        .iter()
        .find(|func| func.name == "literal_char")
        .expect("literal_char 関数が存在すること");
    assert!(
        char_fn.llvm_ir.contains("@reml_box_char"),
        "Char literal が reml_box_char に変換されること"
    );

    let tuple_fn = snapshot
        .functions
        .iter()
        .find(|func| func.name == "literal_tuple")
        .expect("literal_tuple 関数が存在すること");
    assert!(
        tuple_fn.llvm_ir.contains("tuple literal len=2")
            && tuple_fn.llvm_ir.contains("@reml_tuple_from"),
        "Tuple literal の JSON 形状が len=2 として処理されること"
    );

    let array_fn = snapshot
        .functions
        .iter()
        .find(|func| func.name == "literal_array")
        .expect("literal_array 関数が存在すること");
    assert!(
        array_fn.llvm_ir.contains("@reml_array_from"),
        "Array literal が reml_array_from に変換されること"
    );

    let record_fn = snapshot
        .functions
        .iter()
        .find(|func| func.name == "literal_record")
        .expect("literal_record 関数が存在すること");
    assert!(
        record_fn.llvm_ir.contains("@reml_record_from"),
        "Record literal が reml_record_from に変換されること"
    );

    Ok(())
}

#[test]
/// Checks the output for different array literal forms.
fn llvm_ir_array_literal_snapshots_cover_array_shapes() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-array-literals.json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec!["phase=test".into()],
        "mir_test",
    )?;

    let empty = snapshot
        .functions
        .iter()
        .find(|func| func.name == "array_empty_dynamic")
        .expect("array_empty_dynamic 関数が存在すること");
    assert!(
        empty.llvm_ir.contains("; array literal dynamic len=0")
            && empty.llvm_ir.contains("@reml_array_from(i64 0"),
        "空配列は len=0 の reml_array_from で生成されること"
    );

    let single = snapshot
        .functions
        .iter()
        .find(|func| func.name == "array_single_dynamic")
        .expect("array_single_dynamic 関数が存在すること");
    assert!(
        single.llvm_ir.contains("; array literal dynamic len=1")
            && single.llvm_ir.contains("array element 0"),
        "単一要素配列は len=1 かつ element 0 のコメントが含まれること"
    );

    let multi = snapshot
        .functions
        .iter()
        .find(|func| func.name == "array_multi_dynamic")
        .expect("array_multi_dynamic 関数が存在すること");
    assert!(
        multi.llvm_ir.contains("; array literal dynamic len=3")
            && multi.llvm_ir.contains("array element 2"),
        "複数要素配列は len=3 かつ element 2 のコメントが含まれること"
    );

    let fixed_match = snapshot
        .functions
        .iter()
        .find(|func| func.name == "array_fixed_matched")
        .expect("array_fixed_matched 関数が存在すること");
    assert!(
        fixed_match
            .llvm_ir
            .contains("array literal fixed-length matched: expected=2, actual=2"),
        "固定長配列は length matched コメントが含まれること"
    );

    let fixed_mismatch = snapshot
        .functions
        .iter()
        .find(|func| func.name == "array_fixed_mismatch")
        .expect("array_fixed_mismatch 関数が存在すること");
    assert!(
        fixed_mismatch
            .llvm_ir
            .contains("array literal fixed-length mismatch: expected=3, actual=2"),
        "固定長配列の不一致は mismatch コメントが含まれること"
    );

    let nested = snapshot
        .functions
        .iter()
        .find(|func| func.name == "array_nested")
        .expect("array_nested 関数が存在すること");
    let array_from_calls = nested.llvm_ir.matches("@reml_array_from").count();
    assert!(
        array_from_calls >= 3,
        "ネスト配列は複数回の reml_array_from 呼び出しが含まれること"
    );

    Ok(())
}

#[test]
/// Checks the field order of record literals.
fn llvm_ir_record_literal_layout_is_sorted_by_field_name() -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-record-layout.json");
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        test_target_machine(),
        vec![],
        vec!["phase=test".into()],
        "mir_test",
    )?;

    let point_yxz = snapshot
        .functions
        .iter()
        .find(|func| func.name == "record_layout_point_yxz")
        .expect("record_layout_point_yxz 関数が存在すること");
    let llvm_ir = &point_yxz.llvm_ir;
    assert!(
        llvm_ir.contains("record literal field_count=3 type_name=Point"),
        "type_name 付き record のコメントが含まれること"
    );
    assert_ordered_occurrences(
        llvm_ir,
        &[
            "record field 0 -> y",
            "record field 1 -> x",
            "record field 2 -> z",
        ],
        "record field の評価順序",
    );
    assert_ordered_occurrences(
        llvm_ir,
        &[
            "record slot 0 = x",
            "record slot 1 = y",
            "record slot 2 = z",
        ],
        "record slot の格納順序",
    );

    let point_xzy = snapshot
        .functions
        .iter()
        .find(|func| func.name == "record_layout_point_xzy")
        .expect("record_layout_point_xzy 関数が存在すること");
    let llvm_ir = &point_xzy.llvm_ir;
    assert_ordered_occurrences(
        llvm_ir,
        &[
            "record field 0 -> x",
            "record field 1 -> z",
            "record field 2 -> y",
        ],
        "record field の評価順序 (別順序)",
    );
    assert_ordered_occurrences(
        llvm_ir,
        &[
            "record slot 0 = x",
            "record slot 1 = y",
            "record slot 2 = z",
        ],
        "record slot の格納順序 (別順序)",
    );

    let dup_fields = snapshot
        .functions
        .iter()
        .find(|func| func.name == "record_layout_duplicate_fields")
        .expect("record_layout_duplicate_fields 関数が存在すること");
    let llvm_ir = &dup_fields.llvm_ir;
    assert_ordered_occurrences(
        llvm_ir,
        &[
            "record field 0 -> a",
            "record field 1 -> a",
            "record field 2 -> b",
        ],
        "record field の評価順序 (duplicate)",
    );
    assert_ordered_occurrences(
        llvm_ir,
        &[
            "record slot 0 = a",
            "record slot 1 = a",
            "record slot 2 = b",
        ],
        "record slot の格納順序 (duplicate)",
    );

    Ok(())
}

#[test]
fn native_embedding_audit_records_stable_identity_and_toolchain_context(
) -> Result<(), MirSnapshotError> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mir/mir-inline-asm-aarch64-e2e.json");
    let target_machine = TargetMachineBuilder::for_triple(Triple::AppleDarwinArm64)
        .with_optimization_level(OptimizationLevel::O2)
        .build();
    let snapshot = generate_snapshot_from_mir_json(
        &path,
        target_machine,
        vec![],
        vec![],
        "native_audit_test",
    )?;

    for expected in [
        "compiler.version=",
        "native.llvm.required_major=19",
        "backend.opt_level=O2",
        "native.inline_asm.used=true",
        "native.inline_asm.expr_id=2",
        "native.inline_asm.source_span=9:30",
        "asm.template_hash=",
        "asm.constraints=",
        "asm.options=",
    ] {
        assert!(
            snapshot
                .audit_entries
                .iter()
                .any(|entry| entry.starts_with(expected)),
            "native audit entry がありません: {expected:?}; entries={:?}",
            snapshot.audit_entries
        );
    }

    Ok(())
}
