//! Tests text output, rejected inputs, and boundaries.
use super::*;

#[test]
fn copying_owned_text_retains_it_and_all_owners_are_released() {
    for source_ty in ["Grapheme", "GraphemeSeq", "LocaleId", "Doc"] {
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
