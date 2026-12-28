//! Tests interop output, rejected inputs, and boundaries.
use super::*;

#[test]
fn official_package_records_use_the_authored_layout() {
    let layouts = super::super::collect_stdlib_record_layouts();
    assert_eq!(
        layouts["TomlOptions"],
        [
            "max_depth",
            "max_input_bytes",
            "max_output_bytes",
            "reject_duplicate_keys",
        ]
    );
}

#[test]
fn official_locale_results_convert_the_native_error_record() {
    use super::super::RecordBoundaryConversion;
    let plan = super::super::native_record_boundary_plan(
        "reml_official_locale_format_message_with_resolution_v1",
    )
    .expect("locale error layout");
    assert_eq!(
        plan.result,
        Some(RecordBoundaryConversion::Result {
            ok: None,
            err: Some(Box::new(RecordBoundaryConversion::Record(
                "LocaleError".into()
            ))),
        })
    );
}

#[test]
fn canonical_url_field_access_lowers_to_foreign_owner_projection() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "url_field_test");
    builder.bind_local(
        "url".into(),
        LocalBinding {
            ptr: "%url.addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Url".into()),
            is_parse_parser: false,
        },
    );
    let identifier = MirExpr {
        id: 1,
        span: None,
        ty: "Url".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "url".into(),
        },
    };
    for (id, field, ty, expected_index) in [
        (2, "scheme", "Str", 0),
        (3, "authority", "UrlAuthority", 1),
        (4, "path", "Str", 2),
        (5, "query", "Option<Str>", 3),
        (6, "fragment", "Option<Str>", 4),
    ] {
        let access = MirExpr {
            id,
            span: None,
            ty: ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::FieldAccess {
                target: 1,
                field: field.into(),
            },
        };
        let exprs = HashMap::from([(1, &identifier), (id, &access)]);
        let emitted = emit_value_expr(id, &exprs, &mut builder);
        let rendered = format!("{:?}", emitted.instrs);
        let expected_symbol = if matches!(field, "scheme" | "path") {
            "@reml_std_net_url_string_field_v1"
        } else {
            "@reml_std_net_url_field_v1"
        };
        assert!(rendered.contains(expected_symbol), "{field}: {rendered}");
        assert!(
            rendered.contains(&format!("i64\", \"{expected_index}")),
            "{field}: {rendered}"
        );
        assert!(
            !rendered.contains("record_field_access"),
            "{field}: {rendered}"
        );
    }
}

#[test]
fn result_string_propagation_retains_the_raw_owner_before_releasing_the_payload() {
    let (_codegen, mut builder) = test_builder();
    let mut instrs = Vec::new();
    let (value, ty) = super::super::convert_propagate_payload(
        &super::super::EmittedValue {
            ty: "ptr".into(),
            operand: "%owned_string_payload".into(),
            instrs: Vec::new(),
        },
        "Result<string, string>",
        &mut builder,
        &mut instrs,
    );
    assert!(value.starts_with("%propagate_value"));
    assert_eq!(ty, builder.string_type());
    let rendered = instrs.iter().map(LlvmInstr::describe).collect::<Vec<_>>();
    let retain = rendered
        .iter()
        .position(|line| line.contains("@reml_string_retain"))
        .expect("raw string retain");
    let release = rendered
        .iter()
        .position(|line| line.contains("@dec_ref"))
        .expect("payload box release");
    assert!(retain < release, "{rendered:?}");
}

#[test]
fn raw_short_circuit_branches_use_the_final_block_as_the_phi_predecessor() {
    let instrs = vec![
        LlvmInstr::Comment("condition".into()),
        LlvmInstr::Located {
            instr: Box::new(LlvmInstr::Raw("short_circuit_end7:".into())),
            debug_expr_id: 7,
        },
        LlvmInstr::Load {
            result: "%value".into(),
            ty: "i1".into(),
            ptr: "%slot".into(),
        },
    ];
    assert_eq!(
        effective_predecessor_label("if.then", &instrs),
        "short_circuit_end7"
    );
}

#[test]
fn copying_a_raw_string_retains_the_buffer_and_releases_it_at_scope_exit() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "copy".into(),
        },
    };
    let string_ty = builder.string_type();
    let bound = bind_pattern_operand(
        &pattern,
        "%string".into(),
        string_ty,
        Some("String"),
        true,
        &mut builder,
    );
    assert!(format!("{bound:?}").contains("@reml_string_retain"));
    let released = emit_current_scope_managed_releases(None, &mut builder);
    assert!(format!("{released:?}").contains("@reml_string_release"));
    let transferred = emit_current_scope_managed_releases(Some("copy"), &mut builder);
    assert!(!format!("{transferred:?}").contains("@reml_string_release"));
}

#[test]
fn official_locale_constructor_tags_are_package_contract_stable() {
    for (owner, constructor, tag) in [
        ("LocaleErrorKind", "InvalidLocale", 0),
        ("LocaleErrorKind", "SystemLocaleUnavailable", 10),
        ("MessageValue", "Decimal", 2),
        ("PluralKind", "Ordinal", 1),
        ("PluralCategory", "Two", 2),
        ("PluralCategory", "Other", 5),
    ] {
        assert_eq!(
            super::super::standard_enum_ctor_tag(owner, constructor),
            Some(tag),
            "{owner}::{constructor}"
        );
    }
}

#[test]
fn variadic_ffi_is_publish_blocking_instead_of_silent_stub() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let function = MirFunction::new("variadic_owner", "ccc").with_ffi_call(FfiCallSignature {
        name: "printf".into(),
        calling_conv: "c".into(),
        args: vec![RemlType::I32],
        ret: Some(RemlType::I32),
        variadic: true,
        ownership_contracts: Vec::new(),
    });
    codegen.emit_function(&function);
    let diagnostics = codegen.finish_module("variadic_test").lowering_diagnostics;
    let diagnostic = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "backend.ffi.variadic.unsupported")
        .expect("variadic FFI diagnostic");
    assert!(diagnostic.publish_blocking);
}

#[test]
fn raw_addr_of_lowers_to_opaque_handle_registration_and_generated_scope_cleanup() {
    let callee = MirExpr {
        id: 0,
        span: None,
        ty: "(Int) -> Ptr<Int>".into(),
        std_api_id: Some(StdApiId::from_canonical_path("std.interop.c.raw.addr_of")),
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "raw.addr_of".into(),
        },
    };
    let value = MirExpr {
        id: 1,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "value".into(),
        },
    };
    let expr_map = HashMap::from([(callee.id, &callee), (value.id, &value)]);
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "value".into(),
        LocalBinding {
            ptr: "%value.addr".into(),
            value_operand: None,
            ty: "i64".into(),
            source_ty: Some("Int".into()),
            is_parse_parser: false,
        },
    );
    builder.push_scope();

    assert_eq!(
        resolve_builtin_call_kind(callee.id, &expr_map),
        Some(BuiltinCallKind::RawAddrOf)
    );
    let emitted = emit_builtin_call(
        BuiltinCallKind::RawAddrOf,
        &[value.id],
        &expr_map,
        &mut builder,
    )
    .expect("raw addr_of lowering");
    let rendered = emitted
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(emitted.ty, "ptr");
    assert!(rendered.contains("ptrtoint ptr %value.addr to i64"));
    assert!(rendered.contains("@reml_raw_memory_register_handle_v1"));
    assert!(!rendered.contains("raw_addr_of_spill"));
    assert!(builder.scopes[0].values().all(|binding| {
        binding.source_ty.as_deref() != Some(super::super::RAW_MEMORY_SCOPE_OWNER_TYPE)
    }));
    assert!(builder.scopes[1].values().any(|binding| {
        binding.source_ty.as_deref() == Some(super::super::RAW_MEMORY_SCOPE_OWNER_TYPE)
    }));
    let releases = emit_current_scope_managed_releases(None, &mut builder)
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(releases.contains("call void @dec_ref(ptr %raw_scope_owner"));
    builder.pop_scope();
}

#[test]
fn raw_addr_of_spills_temporary_values_with_the_target_layout() {
    let value = MirExpr {
        id: 1,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "42".into(),
        },
    };
    let expr_map = HashMap::from([(value.id, &value)]);
    let (_codegen, mut builder) = test_builder();
    let emitted = emit_builtin_call(
        BuiltinCallKind::RawAddrOf,
        &[value.id],
        &expr_map,
        &mut builder,
    )
    .expect("raw addr_of temporary lowering");
    let rendered = emitted
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("raw_addr_of_spill"));
    assert!(rendered.contains("store i64 42"));
    assert!(rendered.contains("i64 8, i64 8, i1 1, i1 0"));
    assert!(builder.scopes[0].values().any(|binding| {
        binding.source_ty.as_deref() == Some(super::super::RAW_MEMORY_SCOPE_OWNER_TYPE)
    }));
}

#[test]
fn raw_observation_guards_lower_to_the_opaque_handle_runtime() {
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "Ptr<Int>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "handle".into(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "MemoryOffset".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "3".into(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "Tuple<MemorySize, MemorySize>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "bounds".into(),
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "handle".into(),
        LocalBinding {
            ptr: "null".into(),
            value_operand: Some("%handle".into()),
            ty: "ptr".into(),
            source_ty: Some("Ptr<Int>".into()),
            is_parse_parser: false,
        },
    );
    builder.bind_local(
        "bounds".into(),
        LocalBinding {
            ptr: "null".into(),
            value_operand: Some("%bounds".into()),
            ty: "ptr".into(),
            source_ty: Some("Tuple<MemorySize, MemorySize>".into()),
            is_parse_parser: false,
        },
    );

    let debug = emit_builtin_call(BuiltinCallKind::RawDebugRepr, &[1], &expr_map, &mut builder)
        .expect("raw debug_repr lowering");
    let debug_ir = debug
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(debug.ty, "{ptr, i64}");
    assert!(debug_ir.contains("@reml_raw_memory_debug_repr_handle_v1"));
    assert!(debug_ir.contains("@reml_take_unbox_string"));

    let alignment = emit_builtin_call(
        BuiltinCallKind::RawCheckAlignment,
        &[1],
        &expr_map,
        &mut builder,
    )
    .expect("raw check_alignment lowering");
    let alignment_ir = alignment
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(alignment.ty, "i1");
    assert!(alignment_ir.contains("@reml_raw_memory_check_alignment_handle_v1"));
    assert!(alignment_ir.contains("i64 8"));

    let bounds = emit_builtin_call(
        BuiltinCallKind::RawBoundsCheck,
        &[1, 2, 3],
        &expr_map,
        &mut builder,
    )
    .expect("raw bounds_check lowering");
    let bounds_ir = bounds
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(bounds.ty, "ptr");
    assert_eq!(bounds_ir.matches("@reml_tuple_get").count(), 2);
    assert!(bounds_ir.contains("@reml_raw_memory_bounds_check_handle_v1"));

    let codegen = CodegenContext::new(
        TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build(),
        Vec::new(),
    );
    let shared = codegen.llvm_shared_context();
    let mut wasm = LlvmBuilder::new(&shared, "raw_bounds_wasm32");
    wasm.bind_local(
        "handle".into(),
        LocalBinding {
            ptr: "null".into(),
            value_operand: Some("%handle".into()),
            ty: "ptr".into(),
            source_ty: Some("Ptr<Int>".into()),
            is_parse_parser: false,
        },
    );
    wasm.bind_local(
        "bounds".into(),
        LocalBinding {
            ptr: "null".into(),
            value_operand: Some("%bounds".into()),
            ty: "ptr".into(),
            source_ty: Some("Tuple<MemorySize, MemorySize>".into()),
            is_parse_parser: false,
        },
    );
    let bounds = emit_builtin_call(
        BuiltinCallKind::RawBoundsCheck,
        &[1, 2, 3],
        &expr_map,
        &mut wasm,
    )
    .expect("wasm32 raw bounds_check lowering");
    let bounds_ir = bounds
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(bounds_ir.contains("sext i32 3 to i64"), "{bounds_ir}");
    assert!(bounds_ir.contains("@reml_raw_memory_bounds_check_handle_v1(ptr %handle, i64"));
}

#[test]
fn raw_read_copy_and_fill_lower_to_runtime_calls_with_concrete_layouts() {
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "Ptr<Int>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "src".into(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "MutPtr<Int>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "dst".into(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "UInt".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "2".into(),
            },
        },
        MirExpr {
            id: 4,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "7".into(),
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    let (codegen, mut builder) = test_builder();
    for (name, operand, ty) in [("src", "%src", "Ptr<Int>"), ("dst", "%dst", "MutPtr<Int>")] {
        builder.bind_local(
            name.into(),
            LocalBinding {
                ptr: "null".into(),
                value_operand: Some(operand.into()),
                ty: "ptr".into(),
                source_ty: Some(ty.into()),
                is_parse_parser: false,
            },
        );
    }

    let read = emit_builtin_call(BuiltinCallKind::RawRead, &[1], &expr_map, &mut builder)
        .expect("raw read lowering");
    let read_ir = read
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(read_ir.contains("@reml_raw_memory_read_handle_v1"));
    assert!(read_ir.contains("i64 8, i64 8, i1 1, i32 1"));

    let unaligned_read = emit_builtin_call(
        BuiltinCallKind::RawReadUnaligned,
        &[1],
        &expr_map,
        &mut builder,
    )
    .expect("raw unaligned read lowering");
    let unaligned_read_ir = unaligned_read
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(unaligned_read_ir.contains("@reml_raw_memory_read_unaligned_handle_v1"));
    assert!(unaligned_read_ir.contains("i64 8, i64 8, i1 1, i32 1"));

    let non_null = emit_builtin_call(
        BuiltinCallKind::RawRequireNonNull,
        &[1],
        &expr_map,
        &mut builder,
    )
    .expect("raw require_non_null lowering");
    let non_null_ir = non_null
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(non_null_ir.contains("@reml_raw_memory_require_non_null_handle_v1"));

    for (kind, alignment) in [
        (BuiltinCallKind::RawWrite, "i1 1"),
        (BuiltinCallKind::RawWriteUnaligned, "i1 0"),
    ] {
        let written =
            emit_builtin_call(kind, &[2, 4], &expr_map, &mut builder).expect("raw write lowering");
        let written_ir = written
            .instrs
            .iter()
            .map(LlvmInstr::describe)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(written_ir.contains("raw_write_value"));
        assert!(written_ir.contains("@reml_raw_memory_write_handle_v1"));
        assert!(written_ir.contains(alignment));
    }

    for (kind, overlap) in [
        (BuiltinCallKind::RawCopyTo, "i1 1"),
        (BuiltinCallKind::RawCopyNonoverlapping, "i1 0"),
    ] {
        let copied = emit_builtin_call(kind, &[1, 2, 3], &expr_map, &mut builder)
            .expect("raw copy lowering");
        let copied_ir = copied
            .instrs
            .iter()
            .map(LlvmInstr::describe)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(copied_ir.contains("@reml_raw_memory_copy_handle_v1"));
        assert!(copied_ir.contains(overlap));
    }

    let fill = emit_builtin_call(
        BuiltinCallKind::RawFill,
        &[2, 4, 3],
        &expr_map,
        &mut builder,
    )
    .expect("raw fill lowering");
    let fill_ir = fill
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(fill_ir.contains("raw_fill_value"));
    assert!(fill_ir.contains("@reml_raw_memory_fill_handle_v1"));
    assert!(fill_ir.contains("i64 8, i64 8, i1 1"));

    let pointer = MirExpr {
        id: 5,
        span: None,
        ty: "Ptr<Ptr<Int>>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "pointer_src".into(),
        },
    };
    let pointer_map = HashMap::from([(pointer.id, &pointer)]);
    builder.bind_local(
        "pointer_src".into(),
        LocalBinding {
            ptr: "null".into(),
            value_operand: Some("%pointer_src".into()),
            ty: "ptr".into(),
            source_ty: Some("Ptr<Ptr<Int>>".into()),
            is_parse_parser: false,
        },
    );
    let pointer_read = emit_builtin_call(
        BuiltinCallKind::RawRead,
        &[pointer.id],
        &pointer_map,
        &mut builder,
    )
    .expect("raw pointer read lowering");
    let pointer_read_ir = pointer_read
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(pointer_read_ir.contains("i64 8, i64 8, i1 1, i32 3"));
    assert!(!diagnostic_codes(codegen).contains(&"backend.raw.read.carrier_unresolved".to_string()));
}

#[test]
fn raw_generic_bodies_lower_all_memory_operations_using_the_v2_layout_carrier() {
    let layout = reml_mir::MirGenericLayoutParam {
        schema_version: "reml.generic-layout-param/1".into(),
        type_variable: "'t7".into(),
        copy_witness_param: None,
        copy_witness_trait: Some("language.prelude::Copy".into()),
        dictionary_params: Vec::new(),
    };
    let mut function = MirFunction::new("generic_raw", "ccc");
    function.params = vec![RemlType::Pointer, RemlType::Pointer, RemlType::Pointer];
    function.param_names = vec![Some("value".into()), Some("src".into()), Some("dst".into())];
    function.param_type_tokens = vec!["'t7".into(), "Ptr<'t7>".into(), "MutPtr<'t7>".into()];
    function.generic_layout_params.push(layout);
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_function_signatures(&[function]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "generic_raw");
    for (name, source_ty) in [
        ("value", "'t7"),
        ("src", "Ptr<'t7>"),
        ("dst", "MutPtr<'t7>"),
    ] {
        builder.bind_local(
            name.into(),
            LocalBinding {
                ptr: "null".into(),
                value_operand: Some(format!("%{name}")),
                ty: "ptr".into(),
                source_ty: Some(source_ty.into()),
                is_parse_parser: false,
            },
        );
    }
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "'t7".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "value".into(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "Ptr<'t7>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "src".into(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "MutPtr<'t7>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "dst".into(),
            },
        },
        MirExpr {
            id: 4,
            span: None,
            ty: "UInt".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "2".into(),
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    let lowered = [
        emit_builtin_call(BuiltinCallKind::RawAddrOf, &[1], &expr_map, &mut builder)
            .expect("generic addr_of"),
        emit_builtin_call(
            BuiltinCallKind::RawCheckAlignment,
            &[2],
            &expr_map,
            &mut builder,
        )
        .expect("generic alignment"),
        emit_builtin_call(BuiltinCallKind::RawRead, &[2], &expr_map, &mut builder)
            .expect("generic read"),
        emit_builtin_call(
            BuiltinCallKind::RawCopyTo,
            &[2, 3, 4],
            &expr_map,
            &mut builder,
        )
        .expect("generic copy"),
        emit_builtin_call(
            BuiltinCallKind::RawFill,
            &[3, 1, 4],
            &expr_map,
            &mut builder,
        )
        .expect("generic fill"),
    ];
    let rendered = lowered
        .iter()
        .flat_map(|value| value.instrs.iter())
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        rendered.matches("@reml_raw_layout_bundle_get_v2").count(),
        5
    );
    assert!(rendered.contains("raw_addr_of_is_handle"));
    assert!(rendered.contains("raw_fill_is_handle"));
    assert!(rendered.contains("@reml_raw_memory_read_handle_v1"));
    assert!(rendered.contains("@reml_raw_memory_copy_handle_v1"));
    assert!(rendered.contains("@reml_raw_memory_fill_handle_v1"));
    assert!(diagnostic_codes(codegen).is_empty());
}

#[test]
fn interop_symbol_builds_argument_and_return_layouts_from_the_result_type() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "caller");
    let emitted = emit_interop_symbol_layout_bundle(
        "Result<std.interop.ffi.ForeignFunction<Float, Float>, FfiError>",
        &mut builder,
    )
    .expect("interop symbol layout bundle");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("@reml_raw_layout_bundle_new_v2"));
    assert_eq!(
        rendered.matches("@reml_raw_layout_bundle_set_v2").count(),
        2
    );
    assert_eq!(rendered.matches("(\"i8\", \"2\")").count(), 2);
}

#[test]
fn interop_marshal_and_unmarshal_build_one_layout_from_the_foreign_value_type() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();

    let mut marshal_builder = LlvmBuilder::new(&shared, "marshal_caller");
    let marshal = emit_interop_foreign_value_layout_bundle(
        "reml_std_interop_ffi_marshal_v1",
        "Result<std.interop.ffi.ForeignValue<Float>, FfiError>",
        &[],
        &HashMap::new(),
        &mut marshal_builder,
    )
    .expect("marshal layout bundle");
    let marshal_rendered = format!("{:?}", marshal.instrs);
    assert!(marshal_rendered.contains("@reml_raw_layout_bundle_new_v2"));
    assert_eq!(
        marshal_rendered
            .matches("@reml_raw_layout_bundle_set_v2")
            .count(),
        1
    );
    assert_eq!(marshal_rendered.matches("(\"i8\", \"2\")").count(), 1);

    let value = MirExpr {
        id: 0,
        span: None,
        ty: "std.interop.ffi.ForeignValue<Float>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "value".into(),
        },
    };
    let expr_map = HashMap::from([(0usize, &value)]);
    let mut unmarshal_builder = LlvmBuilder::new(&shared, "unmarshal_caller");
    let unmarshal = emit_interop_foreign_value_layout_bundle(
        "reml_std_interop_ffi_unmarshal_v1",
        "Result<Float, FfiError>",
        &[0],
        &expr_map,
        &mut unmarshal_builder,
    )
    .expect("unmarshal layout bundle");
    let unmarshal_rendered = format!("{:?}", unmarshal.instrs);
    assert!(unmarshal_rendered.contains("@reml_raw_layout_bundle_new_v2"));
    assert_eq!(
        unmarshal_rendered
            .matches("@reml_raw_layout_bundle_set_v2")
            .count(),
        1
    );
    assert_eq!(unmarshal_rendered.matches("(\"i8\", \"2\")").count(), 1);
}
