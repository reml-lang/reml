//! Tests parse output, rejected inputs, and boundaries.
use super::*;

#[test]
fn official_parse_generic_abi_keeps_logical_arguments_separate_from_descriptors() {
    let (_, mut builder) = test_builder();
    for (symbol, arity) in [
        ("reml_official_parse_tooling_concrete_tree_v1", 1),
        ("reml_official_parse_tooling_diagnostics_v1", 1),
        (
            "reml_official_parse_tooling_encode_publish_diagnostics_v1",
            3,
        ),
        ("reml_official_parse_tooling_parse_document_v1", 3),
        ("reml_official_parse_tooling_source_map_v1", 1),
        ("reml_official_parse_tooling_update_v1", 2),
    ] {
        assert_eq!(
            super::super::native_closure_signature(symbol, &builder)
                .map(|(parameters, _)| parameters.len()),
            Some(arity),
            "{symbol}"
        );
    }
    let descriptor = super::super::emit_official_parse_descriptor_bundle(&mut builder);
    assert!(matches!(
        descriptor.instrs.as_slice(),
        [LlvmInstr::Call { callee, args, .. }]
            if callee == "@reml_official_parse_descriptor_bundle_v1" && args.is_empty()
    ));
}

#[test]
fn parser_arc_bindings_move_fresh_values_retain_copies_and_release_both_owners() {
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "parser".into(),
        },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "parser_copy".into(),
        },
    };
    let moved = bind_pattern_operand(
        &original,
        "%parser".into(),
        "ptr".into(),
        Some("Parser<String>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%parser".into(),
        "ptr".into(),
        Some("Parser<String>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("parse_parser_retain"));
    assert_eq!(
        format!("{retained:?}")
            .matches("parse_parser_retain")
            .count(),
        1
    );
    assert_eq!(
        format!("{released:?}")
            .matches("parse_parser_release")
            .count(),
        2
    );
}

#[test]
fn parse_i64_result_is_released_as_a_generic_reml_arc() {
    let (_codegen, mut builder) = test_builder();
    let released = builder
        .release_discarded_owned_value("%parse_i64_result", Some("Result<Int, StringError>"));
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 1);
}

#[test]
fn parse_u64_requires_two_arguments_including_the_radix() {
    assert!(explicit_parse_builtin_arity_is_valid(
        BuiltinCallKind::ParseU64,
        2
    ));
    assert!(!explicit_parse_builtin_arity_is_valid(
        BuiltinCallKind::ParseU64,
        1
    ));
    assert!(!explicit_parse_builtin_arity_is_valid(
        BuiltinCallKind::ParseU64,
        3
    ));
}

#[test]
fn copied_parse_result_values_retain_nested_owners_until_scope_exit() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "parsed".into(),
        },
    };
    let retained = bind_pattern_operand(
        &pattern,
        "%parse_result".into(),
        super::super::parse_result_llvm_type(&builder),
        Some("ParseResult<Int>"),
        true,
        &mut builder,
    );
    assert_eq!(
        format!("{retained:?}")
            .matches("reml_std_parse_result_retain")
            .count(),
        1
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);
    assert_eq!(
        format!("{released:?}")
            .matches("reml_std_parse_result_release")
            .count(),
        1
    );
}

#[test]
fn lexer_output_to_json_uses_the_raw_string_lifecycle_for_owned_strings() {
    let (codegen, mut builder) = test_builder();
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "Str".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 2,
                args: vec![3, 4],
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "(LexerOutput, Bool) -> Str".into(),
            std_api_id: Some(StdApiId::from_canonical_path(
                "std.parse.lexer_output.to_json",
            )),
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "Parse.lexer_output.to_json".into(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "LexerOutput".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "()".into(),
            },
        },
        MirExpr {
            id: 4,
            span: None,
            ty: "Bool".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "false".into(),
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let emitted = emit_value_expr(1, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("callee: \"@reml_std_parse_lexer_output_to_json\""));
    drop(builder);
    assert!(!diagnostic_codes(codegen)
        .iter()
        .any(|code| code == "backend.lowering.owned_string_value_abi_unavailable"));
}

#[test]
fn parser_temporaries_passed_to_direct_native_calls_are_released_afterward() {
    let (_codegen, mut builder) = test_builder();
    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "Parser<()>".into(),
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
    let released = release_borrowed_call_temporary(1, "%temporary_parser", &expr_map, &mut builder);
    assert!(format!("{released:?}").contains("reml_std_parse_parser_release"));
}

#[test]
fn parser_arc_temporaries_passed_to_direct_calls_are_released_afterward() {
    let (_codegen, mut builder) = test_builder();
    let expressions = [
        MirExpr {
            id: 1,
            span: None,
            ty: "ParseResult<Unit>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 2,
                args: vec![3, 5],
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "(Parser<Unit>, Str)->ParseResult<Unit>".into(),
            std_api_id: Some(StdApiId::from_canonical_path("std.parse.run")),
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "Parse.run".into(),
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "Parser<Unit>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 4,
                args: Vec::new(),
            },
        },
        MirExpr {
            id: 4,
            span: None,
            ty: "()->Parser<Unit>".into(),
            std_api_id: Some(StdApiId::from_canonical_path("std.parse.eof")),
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "Parse.eof".into(),
            },
        },
        MirExpr {
            id: 5,
            span: None,
            ty: "Str".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "\"\"".into(),
            },
        },
    ];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let emitted = emit_value_expr(1, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    let run = rendered
        .find(super::super::INTRINSIC_PARSE_RUN)
        .expect("outer parse.run call");
    let release = rendered
        .find("reml_std_parse_parser_release")
        .expect("temporary parser release");

    assert_eq!(rendered.matches("reml_std_parse_parser_release").count(), 1);
    assert!(
        run < release,
        "temporary must stay alive through parse.run: {rendered}"
    );
    assert!(builder.owned_parse_temporaries.is_empty());
    assert!(builder.parse_arg_cleanup_scopes.is_empty());
}

#[test]
fn temporary_lambda_parse_callbacks_are_released_after_the_consumer_call() {
    let (_codegen, mut builder) = test_builder();
    builder.begin_parse_arg_cleanup_scope();
    builder.owned_closure_temporaries.insert("%lambda".into());
    let (operand, instrs) = emit_parse_callback_arg(
        EmittedValue {
            ty: builder.pointer_type(),
            operand: "%lambda".into(),
            instrs: Vec::new(),
        },
        &mut builder,
        "parse.and_then",
    );
    let cleanup = builder.finish_parse_arg_cleanup_scope();

    assert_eq!(operand, "%lambda");
    assert!(instrs.is_empty());
    assert_eq!(format!("{cleanup:?}").matches("dec_ref").count(), 1);
    assert!(builder.owned_closure_temporaries.is_empty());
    assert!(builder.closure_arg_cleanup_scopes.is_empty());
}

#[test]
fn inline_json_parser_temporaries_are_released_after_the_consumer_call() {
    let (_codegen, mut builder) = test_builder();
    let args = serde_json::json!([
        {
            "kind": "call",
            "callee": {
                "kind": "field_access",
                "target": {"kind": "identifier", "name": "Parse"},
                "field": "eof"
            },
            "args": []
        },
        {"kind": "literal", "value": {"kind": "string", "value": ""}}
    ]);
    let emitted = emit_inline_builtin_call(
        BuiltinCallKind::ParseRun,
        args.as_array().expect("inline args"),
        &mut builder,
    )
    .expect("inline parse.run lowering");
    let rendered = format!("{:?}", emitted.instrs);
    let run = rendered
        .find(super::super::INTRINSIC_PARSE_RUN)
        .expect("parse.run call");
    let release = rendered
        .find("reml_std_parse_parser_release")
        .expect("inline parser temporary release");

    assert_eq!(rendered.matches("reml_std_parse_parser_release").count(), 1);
    assert!(
        run < release,
        "inline temporary must outlive consumer: {rendered}"
    );
    assert!(builder.owned_parse_temporaries.is_empty());
    assert!(builder.parse_arg_cleanup_scopes.is_empty());
}

#[test]
fn captured_parser_arcs_use_foreign_owners_in_reml_rc_lambda_environments() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "captured".into(),
        },
    };
    let _ = bind_pattern_operand(
        &pattern,
        "%parser".into(),
        "ptr".into(),
        Some("Parser<String>"),
        false,
        &mut builder,
    );
    let capture = MirLambdaCapture {
        name: "captured".into(),
        ty: "Parser<String>".into(),
        mutable: false,
    };

    let env = emit_lambda_env_tuple(std::slice::from_ref(&capture), false, &mut builder);
    let rendered = format!("{:?}", env.instrs);
    let retain = rendered.find("parse_parser_retain").expect("parser retain");
    let wrap = rendered.find("foreign_owner_new").expect("foreign wrapper");
    let tuple = rendered.find("tuple_from").expect("closure env tuple");
    let balance = rendered.find("dec_ref").expect("temporary wrapper balance");
    assert!(
        retain < wrap && wrap < tuple && tuple < balance,
        "{rendered}"
    );

    let mut bind_instrs = Vec::new();
    super::super::bind_lambda_env_captures(
        &[capture],
        "%env",
        false,
        None,
        &mut builder,
        &mut bind_instrs,
    );
    assert!(format!("{bind_instrs:?}").contains("foreign_owner_payload"));

    builder.bind_local(
        "nested".into(),
        LocalBinding {
            ptr: "%nested.addr".into(),
            value_operand: Some("%outer_parser_param".into()),
            ty: "ptr".into(),
            source_ty: None,
            is_parse_parser: false,
        },
    );
    let nested_capture = MirLambdaCapture {
        name: "nested".into(),
        ty: "Parser<String>".into(),
        mutable: false,
    };
    let nested_env = emit_lambda_env_tuple(&[nested_capture], false, &mut builder);
    let nested_rendered = format!("{:?}", nested_env.instrs);
    assert!(
        nested_rendered.contains("parse_parser_retain"),
        "{nested_rendered}"
    );
    assert!(
        nested_rendered.contains("foreign_owner_new"),
        "{nested_rendered}"
    );
}

#[test]
fn shared_parse_lowering_emits_the_selected_intrinsic() {
    let (_, mut builder) = test_builder();
    let pointer = EmittedValue {
        ty: builder.pointer_type(),
        operand: "null".into(),
        instrs: Vec::new(),
    };
    let string = EmittedValue {
        ty: builder.string_type(),
        operand: "zeroinitializer".into(),
        instrs: Vec::new(),
    };

    for (kind, args, expected_callee) in [
        (
            BuiltinCallKind::ParseEof,
            Vec::new(),
            super::super::INTRINSIC_PARSE_EOF,
        ),
        (
            BuiltinCallKind::ParseRun,
            vec![pointer.clone(), string.clone()],
            super::super::INTRINSIC_PARSE_RUN,
        ),
        (
            BuiltinCallKind::ParseRunWithCst,
            vec![pointer.clone(), string],
            super::super::INTRINSIC_PARSE_RUN_WITH_CST,
        ),
        (
            BuiltinCallKind::ParseRunConfigDefault,
            Vec::new(),
            super::super::INTRINSIC_PARSE_RUN_CONFIG_DEFAULT,
        ),
    ] {
        let emitted = emit_shared_parse_builtin_call(kind, &args, &mut builder);
        let callee = emitted.instrs.iter().rev().find_map(|instr| match instr {
            LlvmInstr::Call { callee, .. } => Some(callee.as_str()),
            _ => None,
        });
        assert_eq!(callee, Some(expected_callee));
    }
}

#[test]
fn parse_run_tokens_extracts_result_value_from_the_native_aggregate() {
    let (_codegen, mut builder) = test_builder();
    let callee = MirExpr {
        id: 1,
        span: None,
        ty: "(Parser<TokenView>, LexerOutput, RunConfig) -> ParseResult<TokenView>".into(),
        std_api_id: Some(StdApiId::from_canonical_path("std.parse.run_tokens")),
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "Parse.run_tokens".into(),
        },
    };
    let call = MirExpr {
        id: 2,
        span: None,
        ty: "ParseResult<TokenView>".into(),
        std_api_id: Some(StdApiId::from_canonical_path("std.parse.run_tokens")),
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 1,
            args: Vec::new(),
        },
    };
    let value = MirExpr {
        id: 3,
        span: None,
        ty: "Option<TokenView>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 2,
            field: "value".into(),
        },
    };
    let expr_map = HashMap::from([(1, &callee), (2, &call), (3, &value)]);
    let emitted = emit_value_expr(3, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);

    assert_eq!(emitted.ty, builder.pointer_type());
    assert!(
        rendered.contains("reml_std_parse_run_tokens_v1"),
        "{rendered}"
    );
    assert!(rendered.contains("ExtractValue"), "{rendered}");
    let retain = rendered.find("@inc_ref").expect("extracted payload retain");
    let release = rendered
        .find("reml_std_parse_result_release")
        .expect("temporary ParseResult release");
    assert!(
        retain < release,
        "payload must survive result release: {rendered}"
    );
    assert!(!rendered.contains("record_values_ptr"), "{rendered}");
}

#[test]
fn parse_prefix_direct_result_already_has_canonical_layout() {
    let (_codegen, mut builder) = test_builder();
    let callee = MirExpr {
        id: 1,
        span: None,
        ty: "(Parser<Int>, Str, ParseLimits) -> ParseResultWithRest<Int>".into(),
        std_api_id: Some(StdApiId::from_canonical_path("std.parse.parse_prefix")),
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "Parse.parse_prefix".into(),
        },
    };
    let call = MirExpr {
        id: 2,
        span: None,
        ty: "ParseResultWithRest<Int>".into(),
        std_api_id: Some(StdApiId::from_canonical_path("std.parse.parse_prefix")),
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 1,
            args: Vec::new(),
        },
    };
    let expr_map = HashMap::from([(1, &callee), (2, &call)]);
    let emitted = emit_value_expr(2, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);

    assert_eq!(emitted.ty, builder.pointer_type());
    assert!(rendered.contains("reml_std_parse_parse_prefix_v1"));
    assert!(!rendered.contains("record ABI conversion ParseResultWithRest"));
}

#[test]
fn typed_std_api_ids_resolve_parse_builtins_regardless_of_source_spelling() {
    let callee = MirExpr {
        id: 0,
        span: None,
        ty: "(Int)->Parser<Int>".to_string(),
        std_api_id: Some(StdApiId::from_canonical_path("std.parse.ok")),
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "source_spelling_is_not_a_dispatch_key".to_string(),
        },
    };
    let expr_map = HashMap::from([(callee.id, &callee)]);
    assert_eq!(
        resolve_builtin_call_kind(callee.id, &expr_map),
        Some(BuiltinCallKind::ParseOk)
    );
}

#[test]
fn parse_ok_with_a_unit_argument_lowers_to_the_unit_runtime_entry() {
    let (_codegen, mut builder) = test_builder();
    let unit = MirExpr {
        id: 1,
        span: None,
        ty: "()".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "()".into(),
        },
    };
    let expr_map = HashMap::from([(unit.id, &unit)]);
    let emitted = emit_builtin_call(
        BuiltinCallKind::ParseOk,
        &[unit.id],
        &expr_map,
        &mut builder,
    )
    .expect("Parse.ok(()) custom lowering");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(
        rendered.contains("callee: \"@reml_std_parse_ok\""),
        "{rendered}"
    );
    assert!(!rendered.contains("@reml_std_parse_ok_value"), "{rendered}");
}
