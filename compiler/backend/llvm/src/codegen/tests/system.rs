//! Tests system output, rejected inputs, and boundaries.
use super::*;

#[test]
fn codec_boundary_converts_only_diagnostics() {
    assert!(super::super::native_io_diagnostic_result(
        "reml_std_io_decode_stream"
    ));
    assert!(super::super::native_io_diagnostic_result(
        "reml_std_io_encode_stream"
    ));
    assert!(!super::super::native_io_diagnostic_result(
        "reml_std_io_log_io"
    ));
    assert_eq!(
        super::super::native_source_callback_symbol("reml_std_io_log_io"),
        "reml_std_io_log_io_source_v1"
    );
    assert!(!super::super::native_io_diagnostic_result(
        "reml_std_io_reader_open"
    ));
    assert!(super::super::native_io_error_result(
        "reml_std_io_reader_open"
    ));
    assert!(super::super::native_io_error_result("reml_std_io_open"));
    assert!(super::super::native_io_error_result("reml_std_io_create"));
    assert!(super::super::native_io_error_result(
        "reml_std_io_write_text"
    ));
    assert!(!super::super::native_io_error_result(
        "reml_std_io_decode_stream"
    ));

    let (_codegen, mut builder) = test_builder();
    let converted =
        super::super::emit_io_diagnostic_result_conversion("%result", false, &mut builder);
    let rendered = converted
        .instrs
        .iter()
        .map(super::super::LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("record_envelope"));
    let inline = builder
        .inline_lambda_functions
        .borrow()
        .iter()
        .map(super::super::LlvmFunction::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(inline.contains("record ABI conversion Diagnostic to_native=false"));
    assert!(inline.contains("record ABI conversion Span to_native=false"));
    assert!(inline.contains("record ABI conversion InputPosition to_native=false"));
    assert!(inline.contains("record ABI conversion AuditEnvelope to_native=false"));
    assert!(inline.contains("__reml_record_list_"));
}

#[test]
fn result_constructors_delegate_reader_retention_to_the_runtime_once() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "reader".into(),
        LocalBinding {
            ptr: "%reader_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Reader".into()),
            is_parse_parser: false,
        },
    );
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "(Reader) -> Result<Reader, IoError>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "Ok".into(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "Reader".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "reader".into(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "Result<Reader, IoError>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 1,
                args: vec![2],
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let emitted = emit_value_expr(3, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert_eq!(rendered.matches("reml_adt_new").count(), 1, "{rendered}");
    assert!(
        !rendered.contains("inc_ref"),
        "二重retainを生成した: {rendered}"
    );
    assert!(
        !rendered.contains("dec_ref"),
        "借用payloadを消費した: {rendered}"
    );
}

#[test]
fn darwin_arm64_lowers_related_diagnostic_strings_to_c_abi_arrays() {
    let (_codegen, mut builder) = test_builder();
    let value = EmittedValue {
        ty: builder.string_type(),
        operand: "%text".into(),
        instrs: Vec::new(),
    };
    let normalized = normalize_darwin_arm64_string_call_arg(value, &mut builder);
    assert_eq!(normalized.ty, "[2 x i64]");
    let rendered = format!("{:?}", normalized.instrs);
    assert!(rendered.contains("darwin_string_abi_addr"));
    assert!(rendered.contains("[2 x i64]"));
}

#[test]
fn five_managed_audit_and_config_types_lower_copies_and_scope_exits_symmetrically() {
    let (_codegen, mut builder) = test_builder();
    let types = [
        "AuditPolicy",
        "AuditSink",
        "AuditError",
        "CompatibilityLayer",
        "ConfigCompatibility",
    ];
    let mut retained_count = 0;
    for (index, source_ty) in types.into_iter().enumerate() {
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("original_{index}"),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("copy_{index}"),
            },
        };
        let operand = format!("%managed_{index}");
        let moved = bind_pattern_operand(
            &original,
            operand.clone(),
            "ptr".into(),
            Some(source_ty),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            operand,
            "ptr".into(),
            Some(source_ty),
            true,
            &mut builder,
        );
        assert!(!format!("{moved:?}").contains("inc_ref"), "{source_ty}");
        retained_count += format!("{retained:?}").matches("inc_ref").count();
    }
    let released = emit_current_scope_managed_releases(None, &mut builder);
    assert_eq!(retained_count, 5);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 10);
}

#[test]
fn five_managed_config_and_cli_types_lower_copies_and_scope_exits_by_carrier() {
    let (_codegen, mut builder) = test_builder();
    let types = [
        ("ResolveCompatOptions", "inc_ref", "dec_ref"),
        ("ResolvedConfigCompatibility", "inc_ref", "dec_ref"),
        (
            "CliCommand<Str>",
            "reml_std_system_cli_command_retain_v1",
            "reml_std_system_cli_command_release_v1",
        ),
        ("CliError", "inc_ref", "dec_ref"),
        (
            "ArgDecoder<Bool>",
            "reml_std_system_cli_arg_decoder_retain_v1",
            "reml_std_system_cli_arg_decoder_release_v1",
        ),
    ];
    for (index, (source_ty, retain_symbol, _)) in types.iter().enumerate() {
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("original_{index}"),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("copy_{index}"),
            },
        };
        let operand = format!("%system_managed_{index}");
        let moved = bind_pattern_operand(
            &original,
            operand.clone(),
            "ptr".into(),
            Some(source_ty),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            operand,
            "ptr".into(),
            Some(source_ty),
            true,
            &mut builder,
        );
        assert!(!format!("{moved:?}").contains(retain_symbol), "{source_ty}");
        assert!(
            format!("{retained:?}").contains(retain_symbol),
            "{source_ty}"
        );
    }
    let released = format!(
        "{:?}",
        emit_current_scope_managed_releases(None, &mut builder)
    );
    for (source_ty, _, release_symbol) in types {
        assert!(released.contains(release_symbol), "{source_ty}: {released}");
    }
}

#[test]
fn audit_emit_lowers_to_the_two_argument_diagnostic_and_sink_callback_abi() {
    let (_codegen, mut builder) = test_builder();
    let values =
        [(1, "Diagnostic", "diagnostic"), (2, "AuditSink", "sink")].map(|(id, ty, summary)| {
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
    assert!(emit_builtin_call(BuiltinCallKind::AuditEmit, &[1], &expr_map, &mut builder).is_none());
    let emitted = emit_builtin_call(BuiltinCallKind::AuditEmit, &[1, 2], &expr_map, &mut builder)
        .expect("two-argument audit callback lowering");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(
        rendered.contains("@reml_std_system_audit_emit"),
        "{rendered}"
    );
}

#[test]
fn checked_platform_role_conversion_preserves_target_kind_and_source_width() {
    let source = MirExpr {
        id: 1,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "42".into(),
        },
    };
    let expr_map = HashMap::from([(source.id, &source)]);
    let (_codegen, mut native) = test_builder();
    let converted = emit_builtin_call_with_result(
        BuiltinCallKind::MathTryInto,
        &[source.id],
        &expr_map,
        &mut native,
        Some("Result<MemorySize, NumericConversionError>"),
    )
    .expect("Int -> MemorySize checked conversion");
    let rendered = converted
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("@reml_std_math_try_from_i64_v1"));
    assert!(rendered.contains("i32 3"), "{rendered}");

    let source = MirExpr {
        id: 2,
        span: None,
        ty: "MemoryOffset".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "-1".into(),
        },
    };
    let expr_map = HashMap::from([(source.id, &source)]);
    let codegen = CodegenContext::new(
        TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build(),
        Vec::new(),
    );
    let shared = codegen.llvm_shared_context();
    let mut wasm = LlvmBuilder::new(&shared, "checked_platform_role");
    let converted = emit_builtin_call_with_result(
        BuiltinCallKind::MathTryInto,
        &[source.id],
        &expr_map,
        &mut wasm,
        Some("Result<Int, NumericConversionError>"),
    )
    .expect("MemoryOffset -> Int checked conversion");
    let rendered = converted
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("sext i32 -1 to i64"), "{rendered}");
    assert!(rendered.contains("i32 0"), "{rendered}");
}

#[test]
fn diagnostic_builder_operations_lower_to_versioned_abis() {
    let values = [
        (1, "Str", "text"),
        (2, "DiagnosticBuilder", "builder"),
        (3, "Hint", "hint"),
        (4, "AuditEnvelope", "audit"),
        (5, "Diagnostic", "diagnostic"),
        (6, "DiagnosticDomain", "domain"),
        (7, "Severity", "severity"),
        (8, "Span", "span"),
        (9, "Bool", "condition"),
        (10, "() -> Str", "error_thunk"),
        (11, "Option<Str>", "optional"),
    ]
    .map(|(id, ty, summary)| MirExpr {
        id,
        span: None,
        ty: ty.into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: summary.into(),
        },
    });
    let expr_map = values
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    for (kind, args, symbol) in [
        (
            BuiltinCallKind::DiagnosticBuilder,
            &[1][..],
            "reml_std_errors_diagnostic_builder_v1",
        ),
        (
            BuiltinCallKind::DiagnosticWithCode,
            &[2, 1][..],
            "reml_std_errors_diagnostic_with_code_v1",
        ),
        (
            BuiltinCallKind::DiagnosticWithDomain,
            &[2, 6][..],
            "reml_std_errors_diagnostic_with_domain_v1",
        ),
        (
            BuiltinCallKind::DiagnosticWithSeverity,
            &[2, 7][..],
            "reml_std_errors_diagnostic_with_severity_v1",
        ),
        (
            BuiltinCallKind::DiagnosticWithSpan,
            &[2, 8][..],
            "reml_std_errors_diagnostic_with_span_v1",
        ),
        (
            BuiltinCallKind::DiagnosticAddHint,
            &[2, 3][..],
            "reml_std_errors_diagnostic_add_hint_v1",
        ),
        (
            BuiltinCallKind::DiagnosticAttachAudit,
            &[2, 4][..],
            "reml_std_errors_diagnostic_attach_audit_v1",
        ),
        (
            BuiltinCallKind::DiagnosticFinish,
            &[2][..],
            "reml_std_errors_diagnostic_finish_v1",
        ),
        (
            BuiltinCallKind::DiagnosticEmit,
            &[5][..],
            "reml_std_errors_diagnostic_emit_v1",
        ),
        (
            BuiltinCallKind::DiagnosticsEmit,
            &[5][..],
            "reml_std_system_diagnostics_emit",
        ),
        (
            BuiltinCallKind::DiagnosticNewUuid,
            &[][..],
            "reml_std_errors_diagnostic_new_uuid_v1",
        ),
        (
            BuiltinCallKind::ErrorsEnsure,
            &[9, 10][..],
            "reml_std_errors_ensure_v1",
        ),
        (
            BuiltinCallKind::ErrorsEnsureNotNull,
            &[11, 10][..],
            "reml_std_errors_ensure_not_null_v1",
        ),
    ] {
        let (_codegen, mut builder) = test_builder();
        let emitted = emit_builtin_call(kind, args, &expr_map, &mut builder)
            .unwrap_or_else(|| panic!("{kind:?}"));
        let rendered = format!("{:?}", emitted.instrs);
        assert!(rendered.contains(symbol), "{kind:?}: {rendered}");
        let to_native = match kind {
            BuiltinCallKind::DiagnosticFinish => false,
            BuiltinCallKind::DiagnosticEmit | BuiltinCallKind::DiagnosticsEmit => true,
            _ => continue,
        };
        for record in ["Diagnostic", "AuditEnvelope"] {
            let boundary = format!("record ABI conversion {record} to_native={to_native}");
            assert!(rendered.contains(&boundary), "{kind:?}: {boundary}");
        }
    }
}
