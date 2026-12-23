//! Tests type output, rejected inputs, and boundaries.
use super::*;

#[test]
fn type_token_mapping_preserves_recovery_and_diagnostic_boundaries() {
    let tokens: Vec<String> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/type_token_cases.json"
    ))
    .unwrap();
    let actual: Vec<Value> = tokens
        .into_iter()
        .map(|token| {
            let mut diagnostics = Vec::new();
            let ty = parse_reml_type_with_diagnostics(&token, Some(&mut diagnostics));
            serde_json::json!({"token":token, "type": format!("{ty:?}"), "diagnostics":diagnostics})
        })
        .collect();
    let expected: Vec<Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/type_token_mapping.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn backend_internal_mir_retains_erased_param_tokens_and_layout_requirements() {
    let value = serde_json::json!({
        "name": "aligned",
        "span": {"start": 0, "end": 10},
        "params": [{"name": "ptr", "span": {"start": 1, "end": 4}, "ty": "Ptr<'t7>"}],
        "generic_layout_params": [{
            "schema_version": "reml.generic-layout-param/1",
            "type_variable": "'t7",
            "copy_witness_trait": "language.prelude::Copy"
        }],
        "return_type": "Bool",
        "body": 0,
        "exprs": [{
            "id": 0,
            "span": {"start": 5, "end": 9},
            "ty": "Bool",
            "dict_ref_ids": [],
            "kind": {"kind": "literal", "value": {"kind": "bool", "value": true}}
        }],
        "dict_ref_ids": []
    });
    let envelope = serde_json::from_value(value).expect("generic function envelope");
    let function = super::super::conversion::function_envelope_into_mir(envelope, &[], &[]);
    assert_eq!(function.param_type_tokens, vec!["Ptr<'t7>"]);
    assert_eq!(function.generic_layout_params.len(), 1);
    assert_eq!(
        function.generic_layout_params[0]
            .copy_witness_trait
            .as_deref(),
        Some("language.prelude::Copy")
    );
}

#[test]
/// Checks parsing of type synonyms.
fn parse_reml_type_synonyms() {
    assert_eq!(parse_reml_type("Char"), RemlType::Char);
    assert_eq!(parse_reml_type("Int8"), RemlType::I8);
    assert_eq!(parse_reml_type("i32"), RemlType::I32);
    assert_eq!(parse_reml_type("Int64"), RemlType::I64);
    assert_eq!(parse_reml_type("UInt32"), RemlType::U32);
    assert_eq!(parse_reml_type("UInt"), RemlType::U64);
    assert_eq!(parse_reml_type("Float32"), RemlType::F32);
    assert_eq!(parse_reml_type("MemorySize"), RemlType::MemorySize);
    assert_eq!(parse_reml_type("MemoryOffset"), RemlType::MemoryOffset);
    assert_eq!(parse_reml_type("MemoryAddress"), RemlType::MemoryAddress);
    assert_eq!(parse_reml_type("std.interop.c.types.size_t"), RemlType::CSize);
    assert_eq!(parse_reml_type("std.interop.c.types.ptrdiff_t"), RemlType::CPtrDiff);
    assert_eq!(parse_reml_type("ptr"), RemlType::Pointer);
    assert_eq!(parse_reml_type("unknown"), RemlType::Pointer);
    assert_eq!(
        parse_reml_type("[[i8; 2]; 4]"),
        RemlType::Array {
            element: Box::new(RemlType::Array {
                element: Box::new(RemlType::I8),
                length: 2
            }),
            length: 4,
        }
    );
    assert_eq!(parse_reml_type("ParseResult<Unit>"), RemlType::ParseResult);
    assert_eq!(
        parse_reml_type("Set<Str>"),
        RemlType::Set(Box::new(RemlType::String))
    );
    assert_eq!(
        parse_reml_type("&i64"),
        RemlType::Ref {
            mutable: false,
            to: Box::new(RemlType::I64)
        }
    );
    assert_eq!(
        parse_reml_type("&write [i32]"),
        RemlType::Ref {
            mutable: true,
            to: Box::new(RemlType::Slice(Box::new(RemlType::I32)))
        }
    );
}

#[test]
fn c_integer_layout_uses_the_selected_target() {
    use crate::{TargetMachineBuilder, Triple, TypeMappingContext};
    use reml_mir::c_scalar::CIntegerType;

    let ty = parse_reml_type(CIntegerType::Long.mir_token());
    assert_eq!(ty, RemlType::CInteger(CIntegerType::Long));
    for (triple, bytes) in [
        (Triple::AppleDarwinArm64, 8),
        (Triple::LinuxGNU, 8),
        (Triple::WindowsMSVC, 4),
    ] {
        let target = TargetMachineBuilder::new().with_triple(triple).build();
        let layout = TypeMappingContext::for_target(&target).layout_of(&ty);
        assert_eq!((layout.size, layout.align), (bytes, bytes));
    }
}

#[test]
fn fixed_width_numeric_mir_preserves_function_abi_and_literal_width() {
    let cases = [
        ("int8", "Int8", "i8"),
        ("int16", "Int16", "i16"),
        ("int32", "Int32", "i32"),
        ("int64", "Int64", "i64"),
        ("uint8", "UInt8", "i8"),
        ("uint16", "UInt16", "i16"),
        ("uint32", "UInt32", "i32"),
        ("uint64", "UInt64", "i64"),
    ];
    let mut functions = Vec::new();
    for (name, reml_ty, _) in cases {
        functions.push(serde_json::json!({
            "name": format!("literal_{name}"),
            "params": [],
            "return_type": reml_ty,
            "body": 0,
            "exprs": [{
                "id": 0,
                "ty": reml_ty,
                "kind": {"kind": "literal", "value": {
                    "kind": "int", "value": 7, "raw": "7", "base": "base10"
                }}
            }]
        }));
        functions.push(serde_json::json!({
            "name": format!("identity_{name}"),
            "params": [{"name": "value", "span": {"start": 0, "end": 0}, "ty": reml_ty}],
            "return_type": reml_ty,
            "body": 0,
            "exprs": [{
                "id": 0,
                "ty": reml_ty,
                "kind": {"kind": "identifier", "ident": {
                    "name": "value", "span": {"start": 0, "end": 0}
                }}
            }]
        }));
    }
    for (name, reml_ty, _) in [
        ("float32", "Float32", "float"),
        ("float64", "Float64", "double"),
    ] {
        functions.push(serde_json::json!({
            "name": format!("literal_{name}"),
            "params": [],
            "return_type": reml_ty,
            "body": 0,
            "exprs": [{
                "id": 0,
                "ty": reml_ty,
                "kind": {"kind": "literal", "value": {"kind": "float", "raw": "3.5"}}
            }]
        }));
        functions.push(serde_json::json!({
            "name": format!("identity_{name}"),
            "params": [{"name": "value", "span": {"start": 0, "end": 0}, "ty": reml_ty}],
            "return_type": reml_ty,
            "body": 0,
            "exprs": [{
                "id": 0,
                "ty": reml_ty,
                "kind": {"kind": "identifier", "ident": {
                    "name": "value", "span": {"start": 0, "end": 0}
                }}
            }]
        }));
    }

    let spec: MirModuleSpec = serde_json::from_value(serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name": "reml-frontend", "version": "0.0.0"},
        "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
        "module": "fixed_width_numeric",
        "functions": functions
    }))
    .expect("fixed-width MIR fixture");
    let snapshot = super::super::generate_snapshot(
        "fixed_width_numeric",
        test_target_machine(),
        vec![],
        vec![],
        spec.into_functions().expect("fixed-width MIR functions"),
    );

    for (name, _, llvm_ty) in cases {
        for prefix in ["literal", "identity"] {
            let function = snapshot
                .functions
                .iter()
                .find(|function| function.name == format!("{prefix}_{name}"))
                .expect("numeric function");
            assert!(
                function.llvm_ir.contains(&format!("define {llvm_ty} ")),
                "{} must return {llvm_ty}:\n{}",
                function.name,
                function.llvm_ir
            );
            assert!(
                function.llvm_ir.contains(&format!("ret {llvm_ty} ")),
                "{} must preserve {llvm_ty} literal/argument:\n{}",
                function.name,
                function.llvm_ir
            );
        }
    }
    for (name, _, llvm_ty) in [
        ("float32", "Float32", "float"),
        ("float64", "Float64", "double"),
    ] {
        for prefix in ["literal", "identity"] {
            let function = snapshot
                .functions
                .iter()
                .find(|function| function.name == format!("{prefix}_{name}"))
                .expect("float function");
            assert!(function.llvm_ir.contains(&format!("define {llvm_ty} ")));
            assert!(function.llvm_ir.contains(&format!("ret {llvm_ty} ")));
        }
    }
    assert!(
        snapshot
            .diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.contains("backend.lowering")),
        "{:?}",
        snapshot.diagnostics
    );
}

#[test]
fn memory_and_c_abi_nominal_types_follow_target_without_changing_source_contract() {
    let fixture = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name": "reml-frontend", "version": "0.0.0"},
        "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
        "module": "target_sized_nominal",
        "functions": [
            {
                "name": "memory_size_identity",
                "params": [{"name": "value", "span": {"start": 0, "end": 0}, "ty": "MemorySize"}],
                "return_type": "MemorySize",
                "body": 0,
                "exprs": [{
                    "id": 0,
                    "ty": "MemorySize",
                    "kind": {"kind": "identifier", "ident": {
                        "name": "value", "span": {"start": 0, "end": 0}
                    }}
                }]
            },
            {
                "name": "c_size_identity",
                "params": [{"name": "value", "span": {"start": 0, "end": 0}, "ty": "std.interop.c.types.size_t"}],
                "return_type": "std.interop.c.types.size_t",
                "body": 0,
                "exprs": [{
                    "id": 0,
                    "ty": "std.interop.c.types.size_t",
                    "kind": {"kind": "identifier", "ident": {
                        "name": "value", "span": {"start": 0, "end": 0}
                    }}
                }]
            }
        ]
    });

    for (machine, llvm_ty) in [
        (test_target_machine(), "i64"),
        (
            TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build(),
            "i32",
        ),
    ] {
        let spec: MirModuleSpec =
            serde_json::from_value(fixture.clone()).expect("target-sized nominal fixture");
        let snapshot = super::super::generate_snapshot(
            "target_sized_nominal",
            machine,
            vec![],
            vec![],
            spec.into_functions()
                .expect("target-sized nominal functions"),
        );
        for function in snapshot.functions.iter().filter(|function| {
            matches!(
                function.name.as_str(),
                "memory_size_identity" | "c_size_identity"
            )
        }) {
            assert!(
                function.llvm_ir.contains(&format!("define {llvm_ty} ")),
                "{}:\n{}",
                function.name,
                function.llvm_ir
            );
            assert!(function.llvm_ir.contains(&format!("({llvm_ty} %value)")));
            assert!(function.llvm_ir.contains(&format!("ret {llvm_ty} %value")));
        }
    }
}

#[test]
/// Checks parsing of fixed-length arrays.
fn parse_reml_type_fixed_array() {
    let mut diagnostics = Vec::new();
    let ty = parse_reml_type_with_diagnostics("[i64; 6]", Some(&mut diagnostics));
    assert_eq!(
        ty,
        RemlType::Array {
            element: Box::new(RemlType::I64),
            length: 6
        }
    );
    assert!(diagnostics.is_empty(), "diagnostic が空であること");
}

#[test]
/// Checks the diagnostic for an invalid fixed-length array length.
fn parse_reml_type_fixed_array_invalid_length() {
    let mut diagnostics = Vec::new();
    let ty = parse_reml_type_with_diagnostics("[i64; X]", Some(&mut diagnostics));
    assert_eq!(ty, RemlType::Pointer);
    assert_fixed_array_diagnostic(&diagnostics, "length_not_decimal");

    diagnostics.clear();
    let ty = parse_reml_type_with_diagnostics("[i64; -1]", Some(&mut diagnostics));
    assert_eq!(ty, RemlType::Pointer);
    assert_fixed_array_diagnostic(&diagnostics, "length_negative");

    diagnostics.clear();
    let ty =
        parse_reml_type_with_diagnostics("[i64; 18446744073709551616]", Some(&mut diagnostics));
    assert_eq!(ty, RemlType::Pointer);
    assert_fixed_array_diagnostic(&diagnostics, "length_overflow");
}
