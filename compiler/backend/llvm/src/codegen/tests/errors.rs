//! Tests error output, rejected inputs, and boundaries.
use super::*;

#[test]
fn decode_options_use_structural_layout_and_borrow_at_native_boundaries() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "decode_options_layout");
    assert_eq!(
        builder.record_field_index("TextDecodeOptions", "bom_handling"),
        Some(0)
    );
    assert_eq!(
        builder.record_field_index("TextDecodeOptions", "buffer_size"),
        Some(1)
    );
    assert_eq!(
        builder.record_field_index("TextDecodeOptions", "max_output_bytes"),
        Some(3)
    );
    assert_eq!(
        builder.record_field_index("std.testing.TestFailure", "diagnostic"),
        Some(1)
    );
    for to_native in [false, true] {
        let value = super::super::emit_record_layout_conversion(
            "%source",
            "TextDecodeOptions",
            to_native,
            &mut builder,
        );
        let rendered = format!("{:?}", value.instrs);
        assert!(rendered.contains("@reml_record_from"));
        assert!(rendered.contains("@reml_source_metadata_register_record"));
        // The helper borrows its input, and the call boundary releases the temporary owner.
        assert!(!rendered.contains("@dec_ref"));
        assert_ne!(value.operand, "%source");
    }
}

#[test]
fn result_option_payload_unwraps_once_and_keeps_its_nullable_pointer() {
    let (_codegen, builder) = test_builder();
    assert_eq!(
        infer_propagate_payload_llvm_type("Result<Option<Str>, IoError>", &builder)
            .map(|payload| payload.llvm_ty)
            .as_deref(),
        Some("ptr")
    );
    assert_eq!(
        infer_propagate_payload_llvm_type("Result<Str, IoError>", &builder)
            .map(|payload| payload.llvm_ty)
            .as_deref(),
        Some("{ptr, i64}")
    );
}

#[test]
fn result_propagation_transfers_payload_ownership_and_consumes_the_outer_owner() {
    let (_codegen, mut builder) = test_builder();
    register_propagate_payload_decl(&mut builder, PropagateFlavor::Result, "Ok");
    assert_eq!(
        intrinsic_propagate_payload(PropagateFlavor::Result, "Ok", &builder),
        "@reml_take_ctor_payload_Ok"
    );
    assert!(format!("{builder:?}").contains("reml_take_ctor_payload_Ok"));

    let mut instrs = Vec::new();
    let (value, ty) = super::super::convert_propagate_payload(
        &super::super::EmittedValue {
            ty: "ptr".into(),
            operand: "%owned_payload".into(),
            instrs: Vec::new(),
        },
        "Result<i64, string>",
        &mut builder,
        &mut instrs,
    );
    assert!(value.starts_with("%propagate_value"));
    assert_eq!(ty, "i64");
    assert_eq!(format!("{instrs:?}").matches("dec_ref").count(), 1);
}

#[test]
fn result_locals_returned_from_if_branches_keep_an_owner_for_the_phi() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "copy_result".into(),
        LocalBinding {
            ptr: "%copy_result_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Result<UInt, IoError>".into()),
            is_parse_parser: false,
        },
    );
    let branch = MirExpr {
        id: 1,
        span: None,
        ty: "Result<UInt, IoError>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "copy_result".into(),
        },
    };
    let expr_map = HashMap::from([(1, &branch)]);

    let (_block, llvm_block, _phi_source) = super::super::lower_if_else_branch_value(
        "if.then".into(),
        1,
        &expr_map,
        "ptr",
        "if.end",
        &mut builder,
    );
    let rendered = format!("{:?}", llvm_block.instrs);

    assert!(rendered.contains("Load"), "{rendered}");
    assert_eq!(rendered.matches("inc_ref").count(), 1, "{rendered}");
}

#[test]
fn qualified_library_options_constructors_lower_to_explicit_contract_tags() {
    assert_eq!(
        super::super::standard_enum_ctor_tag("LibraryOptions", "Local"),
        Some(0)
    );
    assert_eq!(
        super::super::standard_enum_ctor_tag("std.interop.ffi.LibraryOptions", "Local"),
        Some(0)
    );
}

#[test]
fn repeat_max_option_passes_a_nullable_pointer_to_the_sentinel_conversion_helper() {
    let (_codegen, mut builder) = test_builder();
    let value = EmittedValue {
        ty: builder.pointer_type(),
        operand: "%max".into(),
        instrs: Vec::new(),
    };
    let (_operand, instrs) = emit_parse_repeat_max_value(value, &mut builder);
    assert!(instrs.iter().any(|instruction| matches!(
        instruction,
        LlvmInstr::Call { callee, .. }
            if callee == INTRINSIC_PARSE_REPEAT_MAX_OPTION_TO_I64
    )));
    assert!(inline_repeat_max_has_supported_type(&serde_json::json!({
        "kind": {"kind": "identifier", "ident": {"name": "max"}},
        "ty": "Option<i64>"
    })));
}

#[test]
fn option_and_result_apis_lower_from_typed_custom_routes_to_versioned_abis() {
    let values =
        [(1, "Option<Str>", "value"), (2, "(Str) -> Str", "closure")].map(|(id, ty, summary)| {
            MirExpr {
                id,
                span: None,
                ty: ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: summary.into(),
                },
            }
        });
    let expr_map = values
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    for (path, kind, args, symbol) in [
        (
            "base.builtin.option.map",
            BuiltinCallKind::ErrorsOptionMap,
            &[1, 2][..],
            "reml_std_errors_option_map_v1",
        ),
        (
            "base.builtin.option.none",
            BuiltinCallKind::ErrorsOptionNone,
            &[][..],
            "reml_std_errors_option_none_v1",
        ),
        (
            "base.builtin.option.ok_or",
            BuiltinCallKind::ErrorsOptionOkOr,
            &[1, 2][..],
            "reml_std_errors_option_ok_or_v1",
        ),
        (
            "base.builtin.option.some",
            BuiltinCallKind::ErrorsOptionSome,
            &[1][..],
            "reml_std_errors_option_some_v1",
        ),
        (
            "base.builtin.result.and_then",
            BuiltinCallKind::ErrorsResultAndThen,
            &[1, 2][..],
            "reml_std_errors_result_and_then_v1",
        ),
        (
            "base.builtin.result.err",
            BuiltinCallKind::ErrorsResultErr,
            &[1][..],
            "reml_std_errors_result_err_v1",
        ),
        (
            "base.builtin.result.is_err",
            BuiltinCallKind::ErrorsResultIsErr,
            &[1][..],
            "reml_std_errors_result_is_err_v1",
        ),
        (
            "base.builtin.result.is_ok",
            BuiltinCallKind::ErrorsResultIsOk,
            &[1][..],
            "reml_std_errors_result_is_ok_v1",
        ),
        (
            "base.builtin.result.map",
            BuiltinCallKind::ErrorsResultMap,
            &[1, 2][..],
            "reml_std_errors_result_map_v1",
        ),
        (
            "base.builtin.result.map_error",
            BuiltinCallKind::ErrorsResultMapError,
            &[1, 2][..],
            "reml_std_errors_result_map_error_v1",
        ),
        (
            "base.builtin.result.ok",
            BuiltinCallKind::ErrorsResultOk,
            &[1][..],
            "reml_std_errors_result_ok_v1",
        ),
        (
            "base.builtin.result.unwrap_or",
            BuiltinCallKind::ErrorsResultUnwrapOr,
            &[1, 2][..],
            "reml_std_errors_result_unwrap_or_v1",
        ),
    ] {
        assert_eq!(resolve_canonical(path), Some(kind), "{path}");
        let (_codegen, mut builder) = test_builder();
        let emitted = emit_builtin_call(kind, args, &expr_map, &mut builder)
            .unwrap_or_else(|| panic!("{path}"));
        let rendered = format!("{:?}", emitted.instrs);
        assert!(
            rendered.contains(&format!("@{symbol}")),
            "{path}: {rendered}"
        );
    }
}
