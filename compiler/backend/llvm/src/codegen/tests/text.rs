//! Tests text output, rejected inputs, and boundaries.
use super::*;

#[test]
fn lsp_severity_values_lower_by_std_api_id() {
    use crate::codegen::{
        expr_binding_requires_managed_retain, INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_ERROR,
        INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_HINT, INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_INFORMATION,
        INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING,
    };
    use reml_api_ids::StdApiId;
    for (variant, symbol) in [
        ("Error", INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_ERROR),
        ("Warning", INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_WARNING),
        ("Information", INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_INFORMATION),
        ("Hint", INTRINSIC_LSP_DIAGNOSTIC_SEVERITY_HINT),
    ] {
        let (_codegen, mut builder) = test_builder();
        let identity = format!("std.tools.lsp.DiagnosticSeverity::{variant}");
        let value = MirExpr {
            id: 0,
            span: None,
            ty: "LspDiagnosticSeverity".into(),
            std_api_id: Some(StdApiId::from_canonical_path(&identity)),
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "imported_severity".into(),
            },
        };
        let expr_map = HashMap::from([(0, &value)]);
        let emitted = emit_value_expr(0, &expr_map, &mut builder);
        assert!(
            emitted.instrs.iter().any(|instruction| {
                let instruction = match instruction {
                    LlvmInstr::Located { instr, .. } => instr.as_ref(),
                    instruction => instruction,
                };
                matches!(instruction, LlvmInstr::Call { callee, args, .. } if callee == symbol && args.is_empty())
            }),
            "{identity}: {:?}",
            emitted.instrs
        );
        assert!(!expr_binding_requires_managed_retain(
            0, &expr_map, &builder
        ));
        let cleanup = release_borrowed_call_temporary(0, &emitted.operand, &expr_map, &mut builder);
        assert!(format!("{cleanup:?}").contains("reml_std_tools_lsp_severity_release_v1"));
    }
}

#[test]
fn copying_owned_text_retains_it_and_all_owners_are_released() {
    for source_ty in ["Grapheme", "GraphemeSeq", "LocaleId", "Doc", "CstPrinter"] {
        let (_codegen, mut builder) = test_builder();
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "original".into(),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "copied".into(),
            },
        };

        let moved = bind_pattern_operand(
            &original,
            "%fresh".into(),
            "ptr".into(),
            Some(source_ty),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            "%fresh".into(),
            "ptr".into(),
            Some(source_ty),
            true,
            &mut builder,
        );
        let released = emit_current_scope_managed_releases(None, &mut builder);

        assert!(!format!("{moved:?}").contains("inc_ref"), "{source_ty}");
        assert_eq!(
            format!("{retained:?}").matches("inc_ref").count(),
            1,
            "{source_ty}"
        );
        assert_eq!(
            format!("{released:?}").matches("dec_ref").count(),
            2,
            "{source_ty}"
        );
    }
}

#[test]
fn cli_decoder_copies_and_temporaries_use_generated_lifecycle_symbols() {
    let (_codegen, mut builder) = test_builder();
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "decoder_copy".into(),
        },
    };
    let retained = bind_pattern_operand(
        &copied,
        "%decoder".into(),
        "ptr".into(),
        Some("ArgDecoder<Bool>"),
        true,
        &mut builder,
    );
    assert!(format!("{retained:?}").contains("reml_std_system_cli_arg_decoder_retain_v1"));

    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "ArgDecoder<Bool>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 2,
            args: Vec::new(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let released =
        release_borrowed_call_temporary(1, "%temporary_decoder", &expr_map, &mut builder);
    assert!(format!("{released:?}").contains("reml_std_system_cli_arg_decoder_release_v1"));
}

#[test]
fn tools_dto_copies_and_temporaries_use_generated_lifecycle_symbols() {
    let (_codegen, mut builder) = test_builder();
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "diagnostic_copy".into(),
        },
    };
    let retained = bind_pattern_operand(
        &copied,
        "%diagnostic".into(),
        "ptr".into(),
        Some("LspDiagnostic"),
        true,
        &mut builder,
    );
    assert!(format!("{retained:?}").contains("reml_std_tools_lsp_diagnostic_retain_v1"));

    let severity_copy = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "severity_copy".into(),
        },
    };
    let retained_severity = bind_pattern_operand(
        &severity_copy,
        "%severity".into(),
        "ptr".into(),
        Some("LspDiagnosticSeverity"),
        true,
        &mut builder,
    );
    assert!(format!("{retained_severity:?}").contains("reml_std_tools_lsp_severity_retain_v1"));

    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "DeriveModel".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 2,
            args: Vec::new(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let released = release_borrowed_call_temporary(1, "%temporary_model", &expr_map, &mut builder);
    assert!(format!("{released:?}").contains("reml_std_tools_syntax_derive_model_release_v1"));

    let severity_expressions = [MirExpr {
        id: 3,
        span: None,
        ty: "LspDiagnosticSeverity".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 4,
            args: Vec::new(),
        },
    }];
    let severity_expr_map = severity_expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let released_severity =
        release_borrowed_call_temporary(3, "%temporary_severity", &severity_expr_map, &mut builder);
    assert!(format!("{released_severity:?}").contains("reml_std_tools_lsp_severity_release_v1"));
}

#[test]
fn shared_stream_copies_and_temporaries_use_generated_lifecycle_symbols() {
    let (_codegen, mut builder) = test_builder();
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "outcome_copy".into(),
        },
    };
    let retained = bind_pattern_operand(
        &copied,
        "%outcome".into(),
        "ptr".into(),
        Some("StreamOutcome<Int>"),
        true,
        &mut builder,
    );
    assert!(format!("{retained:?}").contains("reml_std_parse_stream_outcome_retain_v1"));
    let released = emit_current_scope_managed_releases(None, &mut builder);
    assert!(format!("{released:?}").contains("reml_std_parse_stream_outcome_drop_v1"));
}

#[test]
fn component_string_wrapper_flattens_and_lifts_target_sized_string() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let wrapper = build_component_string_wrapper("echo_string", "{ptr, i32}", "i32");
    let ir = codegen.llvm_ir_builder.render_ir(&wrapper);
    assert!(ir.contains("define ptr @reml_component_echo_string(ptr %data, i32 %length)"));
    assert!(ir.contains("call {ptr, i32} @echo_string({ptr, i32} %input)"));
    assert!(ir.contains("call ptr @mem_alloc(i32 8)"));
    assert!(ir.contains("getelementptr i8, ptr %return_area, i32 4"));
}

#[test]
fn wasi_println_wrapper_flattens_private_string_abi() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let wrapper = build_wasi_println_wrapper("{ptr, i32}", "i32");
    let ir = codegen.llvm_ir_builder.render_ir(&wrapper);
    assert!(ir.contains("define ptr @reml_println_str({ptr, i32} %value)"));
    assert!(ir.contains("call ptr @reml_wasi_println_str(ptr %data, i32 %length)"));
}

#[test]
fn wasi_eprintln_wrapper_flattens_private_string_abi() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let wrapper = build_wasi_eprintln_wrapper("{ptr, i32}", "i32");
    let ir = codegen.llvm_ir_builder.render_ir(&wrapper);
    assert!(ir.contains("define ptr @reml_eprintln_str({ptr, i32} %value)"));
    assert!(ir.contains("call ptr @reml_wasi_eprintln_str(ptr %data, i32 %length)"));
}

#[test]
fn owned_string_call_temporaries_are_released_after_borrowed_use() {
    let (_codegen, mut builder) = test_builder();
    let call = MirExpr {
        id: 1,
        span: None,
        ty: "Str".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 2,
            args: Vec::new(),
        },
    };
    let exprs = HashMap::from([(1, &call)]);

    let cleanup = release_borrowed_call_temporary(1, "%temporary_string", &exprs, &mut builder);
    let rendered = format!("{cleanup:?}");
    assert!(rendered.contains("@reml_string_release"), "{rendered}");
}
