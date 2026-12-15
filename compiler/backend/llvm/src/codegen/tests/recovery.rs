//! Tests recovery output, rejected inputs, and boundaries.
use super::*;

#[test]
fn text_relocation_uses_the_physical_path_for_provider_diagnostics() {
    let api = StdApiId::from_canonical_path("std.text.regex.options.default");
    for (target, name, diagnostic) in [
        (
            Triple::AppleDarwinArm64,
            "std.text.regex.options.default",
            Some("backend.lowering.unsupported_std_text_api"),
        ),
        (
            Triple::AppleDarwinArm64,
            "official.text.regex.options.default",
            None,
        ),
        (
            Triple::Wasm32WasiP2,
            "official.text.regex.options.default",
            Some("official.text.unsupported_target"),
        ),
    ] {
        let target = TargetMachineBuilder::new().with_triple(target).build();
        let codegen = CodegenContext::new(target, Vec::new());
        let mut builder = LlvmBuilder::new(&codegen.llvm_shared_context(), "test");
        let callee = MirExpr {
            id: 1,
            span: None,
            ty: "() -> RegexOptions".into(),
            std_api_id: Some(api),
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: name.into(),
            },
        };
        let call = MirExpr {
            id: 2,
            span: None,
            ty: "RegexOptions".into(),
            std_api_id: Some(api),
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 1,
                args: Vec::new(),
            },
        };
        let expr_map = HashMap::from([(1, &callee), (2, &call)]);
        emit_value_expr(2, &expr_map, &mut builder);
        drop(builder);
        assert_eq!(
            diagnostic_codes(codegen),
            diagnostic.into_iter().collect::<Vec<_>>()
        );
    }
}

#[test]
fn protected_template_function_values_forward_the_launch_id() {
    let (_codegen, mut builder) = test_builder();
    let register = MirExpr {
        id: 1,
        span: None,
        ty: "(TemplateFilters, Str, (TemplateValue, List<TemplateValue>) -> Result<TemplateValue, TemplateError>, CapabilityId, StageId) -> Result<TemplateFilters, TemplateError>".into(),
        std_api_id: Some(StdApiId::from_canonical_path(
            reml_contracts::stdlib::v3::OFFICIAL_TEXT_REGISTER_SECURE_FILTER,
        )),
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "pkg__text__official.text.template.filters.register_secure".into(),
        },
    };
    let emitted = emit_value_expr(1, &HashMap::from([(1, &register)]), &mut builder);
    assert_ne!(emitted.operand, "null");
    let wrappers = builder.inline_lambda_functions.borrow();
    let [wrapper] = wrappers.as_slice() else {
        panic!("expected one native closure wrapper");
    };
    assert!(wrapper
        .blocks
        .iter()
        .flat_map(|block| &block.instrs)
        .any(|instruction| matches!(
            instruction,
            LlvmInstr::Call { callee, args, .. }
                if callee == "@reml_official_text_template_filters_register_secure_v1"
                    && args.len() == 6
                    && args[5].0 == "i64"
                    && args[5].1.starts_with("%capability_launch")
        )));
}

#[test]
fn recovery_profile_copies_and_temporaries_use_generated_lifecycle_symbols() {
    let (_codegen, mut builder) = test_builder();
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "profile_copy".into(),
        },
    };
    let retained = bind_pattern_operand(
        &copied,
        "%profile".into(),
        "ptr".into(),
        Some("RecoveryProfile"),
        true,
        &mut builder,
    );
    assert!(format!("{retained:?}").contains("reml_std_parse_recovery_profile_retain_v1"));

    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "RecoveryProfile".into(),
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
        release_borrowed_call_temporary(1, "%temporary_profile", &expr_map, &mut builder);
    assert!(format!("{released:?}").contains("reml_std_parse_recovery_profile_release_v1"));
}

#[test]
fn unknown_propagate_flavor_is_publish_blocking_instead_of_result_fallback() {
    let (codegen, builder) = test_builder();
    assert!(matches!(
        infer_propagate_flavor("Int", &builder),
        PropagateFlavor::Invalid
    ));
    drop(builder);

    let diagnostics = codegen.finish_module("fallback_test").lowering_diagnostics;
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "backend.propagate.flavor_invalid");
    assert!(diagnostics[0].publish_blocking);
    assert!(diagnostics[0].recovery_generated);
}

#[test]
fn known_propagate_flavors_do_not_record_recovery_errors() {
    let (codegen, builder) = test_builder();
    assert!(matches!(
        infer_propagate_flavor("Option<Int>", &builder),
        PropagateFlavor::Option
    ));
    assert!(matches!(
        infer_propagate_flavor("Result<Int, Str>", &builder),
        PropagateFlavor::Result
    ));
    drop(builder);

    assert!(diagnostic_codes(codegen).is_empty());
}

#[test]
fn numeric_zero_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let value = EmittedValue {
        ty: "double".to_string(),
        operand: "1.5".to_string(),
        instrs: Vec::new(),
    };
    let (operand, _) = emit_parse_i64_arg(value, &mut builder, "parse.repeat");
    assert_eq!(operand, "0");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_numeric_argument"));
}

#[test]
fn repeat_max_minus_one_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let args = serde_json::json!([null, 0, true]);
    let _ = emit_inline_builtin_call(
        BuiltinCallKind::ParseRepeat,
        args.as_array().expect("array"),
        &mut builder,
    )
    .expect("parse repeat fallback");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_repeat_max"));
}

#[test]
fn empty_string_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let value = EmittedValue {
        ty: "i64".to_string(),
        operand: "7".to_string(),
        instrs: Vec::new(),
    };
    let emitted = ensure_string_value(value, &mut builder, "format");
    assert_eq!(emitted.ty, builder.string_type());
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_string_argument"));
}

#[test]
fn missing_capture_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let capture = MirLambdaCapture {
        name: "missing".to_string(),
        ty: "Int".to_string(),
        mutable: false,
    };
    let emitted = emit_lambda_env_tuple(&[capture], false, &mut builder);
    assert!(!emitted.instrs.is_empty());
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.missing_capture"));
}

#[test]
fn missing_body_operand_recovery_records_publish_blocking_diagnostic() {
    let (codegen, builder) = test_builder();
    let recovered = recover_missing_body_operand(None, &builder);
    assert_eq!(recovered.0, "null");
    drop(builder);
    let codes = diagnostic_codes(codegen);
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.missing_body_operand"));
}

#[test]
fn missing_guard_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let expr_map = HashMap::new();
    let (cond, _) = emit_guard_cond(7, &expr_map, &mut builder);
    assert_eq!(cond, "true");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.missing_guard"));
}

#[test]
fn unsupported_guard_operator_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let exprs = [
        MirExpr {
            id: 1,
            span: None,
            ty: "Bool".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Binary {
                operator: "xor".to_string(),
                left: 2,
                right: 3,
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "Bool".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "true".to_string(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "Bool".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "false".to_string(),
            },
        },
    ];
    let expr_map = exprs.iter().map(|expr| (expr.id, expr)).collect();
    let _ = emit_guard_cond(1, &expr_map, &mut builder);
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_guard"));
}

#[test]
fn typed_poison_recovery_records_publish_blocking_diagnostic() {
    let (codegen, builder) = test_builder();
    let emitted = emit_typed_fallback_value(&builder, "i64", "test typed poison");
    assert_eq!(emitted.operand, "0");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.typed_poison"));
}

#[test]
fn unsupported_callee_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let exprs = [
        MirExpr {
            id: 1,
            span: None,
            ty: "Int".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 2,
                args: Vec::new(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "Int".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "1".to_string(),
            },
        },
    ];
    let expr_map = exprs.iter().map(|expr| (expr.id, expr)).collect();
    let emitted = emit_value_expr(1, &expr_map, &mut builder);
    assert!(!emitted.instrs.is_empty());
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_callee_type"));
}

#[test]
fn unsupported_embedded_dsl_aot_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let expr = MirExpr {
        id: 1,
        span: None,
        ty: "(Str, Str, Str, Parser<()>, Option<LspServer>, EmbeddedMode, ContextBridge) -> Parser<EmbeddedNode<()>>".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "embedded_dsl".to_string(),
        },
    };
    let expr_map = HashMap::from([(1, &expr)]);
    let emitted = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(emitted.operand, "null");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_embedded_dsl_aot"));
}

#[test]
fn unsupported_embedded_dsl_aot_call_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "Parser<EmbeddedNode<()>>".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 2,
                args: Vec::new(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "(Str, Str, Str, Parser<()>, Option<LspServer>, EmbeddedMode, ContextBridge) -> Parser<EmbeddedNode<()>>".to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "embedded_dsl".to_string(),
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let emitted = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(emitted.operand, "null");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_embedded_dsl_aot"));
}

#[test]
fn unsupported_call_arg_recovery_records_publish_blocking_diagnostic() {
    let (codegen, mut builder) = test_builder();
    let emitted = ensure_call_arg_pointer(
        EmittedValue {
            ty: "{ i64, i64 }".to_string(),
            operand: "zeroinitializer".to_string(),
            instrs: Vec::new(),
        },
        &mut builder,
    );
    assert_eq!(emitted.operand, "null");
    drop(builder);
    assert!(diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.unsupported_call_argument"));
}

#[test]
fn unsupported_parse_args_record_distinct_diagnostics() {
    let (codegen, mut builder) = test_builder();
    let parser = EmittedValue {
        ty: "i64".to_string(),
        operand: "1".to_string(),
        instrs: Vec::new(),
    };
    let string = EmittedValue {
        ty: "i64".to_string(),
        operand: "1".to_string(),
        instrs: Vec::new(),
    };
    assert_eq!(
        emit_parse_parser_arg(parser, &mut builder, "test").0,
        "null"
    );
    assert_eq!(
        emit_parse_string_ptr_arg(string, &mut builder, "test").0,
        "null"
    );
    drop(builder);
    let codes = diagnostic_codes(codegen);
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.unsupported_parse_parser_argument"));
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.unsupported_parse_string_argument"));
}

#[test]
fn unsupported_collection_and_record_values_record_diagnostics() {
    let (codegen, mut builder) = test_builder();
    let unsupported = EmittedValue {
        ty: "{ i64, i64 }".to_string(),
        operand: "zeroinitializer".to_string(),
        instrs: Vec::new(),
    };
    assert_eq!(
        ensure_array_element_pointer(unsupported.clone(), &mut builder).operand,
        "null"
    );
    assert_eq!(
        ensure_record_field_pointer(unsupported, &mut builder).operand,
        "null"
    );
    assert_eq!(
        emit_array_element_expr(&serde_json::json!({"kind": "unsupported"}), &mut builder).operand,
        "null"
    );
    assert_eq!(
        emit_record_field_expr(&serde_json::json!({"kind": "unsupported"}), &mut builder).operand,
        "null"
    );
    drop(builder);
    let codes = diagnostic_codes(codegen);
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.unsupported_array_element"));
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.unsupported_record_field"));
}

#[test]
fn class_a_residual_recoveries_record_publish_blocking_diagnostics() {
    let (codegen, mut builder) = test_builder();
    let missing_map = HashMap::new();
    assert_eq!(
        emit_value_expr(999, &missing_map, &mut builder).operand,
        "null"
    );

    let match_expr = MirExpr {
        id: 1,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Match {
            target: 2,
            arms: Vec::new(),
            lowering: None,
        },
    };
    let match_map = HashMap::from([(1, &match_expr)]);
    assert_eq!(emit_value_expr(1, &match_map, &mut builder).operand, "null");

    assert_eq!(
        emit_array_element_expr(&serde_json::json!({"kind": "lambda"}), &mut builder).operand,
        "null"
    );
    assert_eq!(
        emit_array_element_expr(&serde_json::json!({"kind": "call"}), &mut builder).operand,
        "null"
    );
    drop(builder);

    let codes = diagnostic_codes(codegen);
    for expected in [
        "backend.lowering.missing_expr_reference",
        "backend.lowering.misplaced_match_expression",
        "backend.lowering.missing_inline_lambda_body",
        "backend.lowering.malformed_inline_call",
    ] {
        assert!(codes.iter().any(|code| code == expected), "{expected}");
    }
}

#[test]
fn class_b_residual_recoveries_record_publish_blocking_diagnostics() {
    let (codegen, mut builder) = test_builder();
    let unsupported_binary = MirExpr {
        id: 1,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Binary {
            operator: "future_op".to_string(),
            left: 2,
            right: 3,
        },
    };
    let lhs = MirExpr {
        id: 2,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "1".to_string(),
        },
    };
    let rhs = MirExpr {
        id: 3,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "2".to_string(),
        },
    };
    let expr_map = HashMap::from([(1, &unsupported_binary), (2, &lhs), (3, &rhs)]);
    assert_eq!(emit_value_expr(1, &expr_map, &mut builder).operand, "null");

    for value in [
        serde_json::json!({"kind": "binary", "operator": "Sub"}),
        serde_json::json!({"kind": "tuple_access"}),
        serde_json::json!({"kind": "field_access"}),
        serde_json::json!({
            "kind": "call",
            "callee": {"kind": "identifier", "ident": {"name": "Some"}},
            "args": []
        }),
        serde_json::json!({
            "kind": "call",
            "callee": {"kind": "identifier", "ident": {"name": "Ok"}},
            "args": []
        }),
    ] {
        let _ = emit_array_element_expr(&value, &mut builder);
    }
    assert_eq!(
        emit_set_element_expr(&serde_json::json!({"kind": "future"}), &mut builder).operand,
        "null"
    );
    drop(builder);

    let codes = diagnostic_codes(codegen);
    for expected in [
        "backend.lowering.unsupported_binary_operator",
        "backend.lowering.unsupported_inline_binary_operator",
        "backend.lowering.unsupported_inline_tuple_access",
        "backend.lowering.invalid_inline_field_access",
        "backend.lowering.malformed_inline_call",
        "backend.lowering.missing_constructor_payload",
        "backend.lowering.unsupported_set_element",
    ] {
        assert!(codes.iter().any(|code| code == expected), "{expected}");
    }
}

#[test]
fn class_c_field_recoveries_record_publish_blocking_diagnostics() {
    let (codegen, mut builder) = test_builder();
    let parse_target = MirExpr {
        id: 1,
        span: None,
        ty: "ParseResult<Unit>".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "None".to_string(),
        },
    };
    let unsupported_parse_field = MirExpr {
        id: 2,
        span: None,
        ty: "Unit".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 1,
            field: "future".to_string(),
        },
    };
    let null_parse_field = MirExpr {
        id: 3,
        span: None,
        ty: "Unit".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 1,
            field: "value".to_string(),
        },
    };
    let missing_record = MirExpr {
        id: 4,
        span: None,
        ty: "Record<Int>".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "missing_record".to_string(),
        },
    };
    let null_record_field = MirExpr {
        id: 5,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 4,
            field: "0".to_string(),
        },
    };
    let expr_map = HashMap::from([
        (1, &parse_target),
        (2, &unsupported_parse_field),
        (3, &null_parse_field),
        (4, &missing_record),
        (5, &null_record_field),
    ]);
    assert_eq!(emit_value_expr(2, &expr_map, &mut builder).operand, "null");
    assert_eq!(emit_value_expr(3, &expr_map, &mut builder).operand, "null");
    assert_eq!(emit_value_expr(5, &expr_map, &mut builder).operand, "null");
    drop(builder);

    let codes = diagnostic_codes(codegen);
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.unsupported_parse_result_field"));
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.invalid_parse_result_target"));
    assert!(codes
        .iter()
        .any(|code| code == "backend.lowering.invalid_field_access_target"));
}
