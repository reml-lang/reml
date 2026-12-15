//! Tests parse output, rejected inputs, and boundaries.
use super::*;

#[test]
fn precedence_lowering_preserves_builder_abi_and_owned_fixity() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::ParsePrecedence, vec!["Parser<Int64>"]),
        (
            BuiltinCallKind::ParsePrecedence,
            vec!["Parser<Int64>", "PrecedenceConfig"],
        ),
        (
            BuiltinCallKind::ParsePrecedenceLevel,
            vec!["PrecedenceBuilder", "PrecedenceLevel"],
        ),
        (
            BuiltinCallKind::ParsePrecedenceBuild,
            vec!["PrecedenceBuilder"],
        ),
        (BuiltinCallKind::ParseOpBuilderNew, vec![]),
        (
            BuiltinCallKind::ParseOpBuilderLevel,
            vec!["OpBuilder", "Int64", "Str", "List<Str>"],
        ),
        (
            BuiltinCallKind::ParseOpBuilderBuild,
            vec!["OpBuilder", "Parser<Int64>"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "precedence_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![
                usize::MAX;
                if kind == BuiltinCallKind::ParsePrecedence {
                    3
                } else {
                    args.len() + 1
                }
            ],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/precedence_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn primitive_lowering_preserves_parser_string_and_unit_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::ParseSpace, vec![]),
        (BuiltinCallKind::ParseOk, vec![]),
        (BuiltinCallKind::ParseOk, vec!["Unit"]),
        (BuiltinCallKind::ParseOk, vec!["Int64"]),
        (BuiltinCallKind::ParseFail, vec!["Str"]),
        (BuiltinCallKind::ParseFailError, vec!["ParseError"]),
        (BuiltinCallKind::ParseRule, vec!["Str", "Parser<Int64>"]),
        (BuiltinCallKind::ParseLabel, vec!["Str", "Parser<Int64>"]),
        (BuiltinCallKind::ParseRuleWith, vec!["Parser<Int64>", "Str"]),
        (
            BuiltinCallKind::ParseLabelWith,
            vec!["Parser<Int64>", "Str"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "primitive_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![
                usize::MAX;
                if kind == BuiltinCallKind::ParseOk {
                    2
                } else {
                    args.len() + 1
                }
            ],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/parse_primitive_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn composition_lowering_preserves_callback_parser_and_repeat_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::ParseThen,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseAndThen,
            vec!["Parser<Int64>", "(Int64) -> Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseSkipL,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseSkipR,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseOr,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseMap,
            vec!["Parser<Int64>", "(Int64) -> Int64"],
        ),
        (BuiltinCallKind::ParseChoice, vec!["List<Parser<Int64>>"]),
        (BuiltinCallKind::ParseCut, vec!["Parser<Int64>"]),
        (BuiltinCallKind::ParseCutHere, vec![]),
        (BuiltinCallKind::ParseAttempt, vec!["Parser<Int64>"]),
        (BuiltinCallKind::ParseTrace, vec!["Parser<Int64>"]),
        (BuiltinCallKind::ParseOpt, vec!["Parser<Int64>"]),
        (BuiltinCallKind::ParseMany, vec!["Parser<Int64>"]),
        (BuiltinCallKind::ParseMany1, vec!["Parser<Int64>"]),
        (
            BuiltinCallKind::ParseRepeat,
            vec!["Parser<Int64>", "Int64", "Int64"],
        ),
        (
            BuiltinCallKind::ParseSepBy,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseSepBy1,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseManyTill,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseBetween,
            vec!["Parser<Int64>", "Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParsePreceded,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseTerminated,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseDelimited,
            vec!["Parser<Int64>", "Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseMap,
            vec!["Parser<Int64>", "(Int64) -> Unit"],
        ),
        (
            BuiltinCallKind::ParseRepeat,
            vec!["Parser<Int64>", "Int64", "Option<Int64>"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "composition_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/parse_composition_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn adapter_lowering_preserves_parser_arguments_and_cleanup() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::ParseLexeme,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseLexemeWith,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParsePadded,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::LexTrimWith,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (BuiltinCallKind::ParseLookahead, vec!["Parser<Int64>"]),
        (BuiltinCallKind::ParseNotFollowedBy, vec!["Parser<Int64>"]),
        (
            BuiltinCallKind::ParseChainl1,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseChainr1,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "adapter_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/parse_adapter_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_simple_constructor_preserves_intrinsic_symbols_and_arity() {
    let values: Vec<_> = (0..5)
        .map(|id| MirExpr {
            id,
            span: None,
            ty: "Int64".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: format!(
                    r#"{{"kind":"int","value":{},"raw":"{}","base":"base10"}}"#,
                    id + 1,
                    id + 1
                ),
            },
        })
        .collect();
    let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
    let mut output = Vec::new();
    for (kind, arity) in [
        (BuiltinCallKind::LexLineEnding, 0),
        (BuiltinCallKind::LexBol, 0),
        (BuiltinCallKind::LexEol, 0),
        (BuiltinCallKind::LexColumn, 0),
        (BuiltinCallKind::LexPeek, 0),
        (BuiltinCallKind::LexWhitespace, 0),
        (BuiltinCallKind::LexSpaces0, 0),
        (BuiltinCallKind::LexHspace0, 0),
        (BuiltinCallKind::LexHspace1, 0),
        (BuiltinCallKind::LexVspace0, 0),
        (BuiltinCallKind::LexGrapheme, 0),
        (BuiltinCallKind::LexIdentifier, 0),
        (BuiltinCallKind::LexForbidBidiControls, 0),
        (BuiltinCallKind::LexInt10, 0),
        (BuiltinCallKind::LexIntAuto, 0),
        (BuiltinCallKind::LexFloat, 0),
        (BuiltinCallKind::LexStringLit, 0),
        (BuiltinCallKind::LexStringRaw, 0),
        (BuiltinCallKind::LexCharLit, 0),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_simple_fixture");
        let args: Vec<_> = (0..arity).collect();
        let value =
            emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, Some("Result<Int64>"))
                .unwrap_or_else(|| panic!("{kind:?}"));
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let declarations = ssa.module_decls.borrow().entries.clone();
        let invalid = vec![usize::MAX; arity + 1];
        assert!(
            emit_builtin_call_with_result(kind, &invalid, &expr_map, &mut ssa, None).is_none(),
            "{kind:?}"
        );
        assert_eq!(ssa.counter, counter, "拒否時に子式を評価しない: {kind:?}");
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert_eq!(ssa.module_decls.borrow().entries.clone(), declarations);
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        output.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"counter":counter,"declarations":declarations}));
    }
    let actual = serde_json::Value::Array(output);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_simple_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_argument_lowering_preserves_callback_string_and_context_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::LexSatisfy, vec!["(Char) -> Bool"]),
        (BuiltinCallKind::LexTakeWhile, vec!["(Char) -> Bool"]),
        (BuiltinCallKind::LexTakeWhile1, vec!["(Char) -> Bool"]),
        (BuiltinCallKind::LexString, vec!["Str"]),
        (BuiltinCallKind::LexOneOf, vec!["Str"]),
        (BuiltinCallKind::LexNoneOf, vec!["Str"]),
        (BuiltinCallKind::LexCommentLine, vec!["Str"]),
        (BuiltinCallKind::LexUnicodeCategory, vec!["Str"]),
        (BuiltinCallKind::LexUnicodeScript, vec!["Str"]),
        (BuiltinCallKind::LexUnicodeProperty, vec!["Str"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_argument_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_argument_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_config_lowering_preserves_profile_parser_string_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::LexConfigTrivia, vec!["TriviaProfile"]),
        (
            BuiltinCallKind::LexConfigLexeme,
            vec!["TriviaProfile", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::LexConfigSymbol,
            vec!["TriviaProfile", "Str"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_config_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_config_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_config_nested_calls_preserve_evaluation_and_instruction_order() {
    let context = CodegenContext::new(
        crate::target_machine::TargetMachineBuilder::new().build(),
        Vec::new(),
    );
    let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_config_nested_fixture");
    for (name, ty) in [
        ("make_profile", "() -> TriviaProfile"),
        ("make_parser", "() -> Parser<Int64>"),
    ] {
        ssa.bind_local(
            name.into(),
            LocalBinding {
                ptr: String::new(),
                value_operand: Some(format!("%{name}")),
                ty: ssa.pointer_type(),
                source_ty: Some(ty.into()),
                is_parse_parser: false,
            },
        );
    }
    let values: Vec<_> = [
        (
            0,
            "TriviaProfile",
            MirExprKind::Call {
                callee: 2,
                args: vec![],
            },
        ),
        (
            1,
            "Parser<Int64>",
            MirExprKind::Call {
                callee: 3,
                args: vec![],
            },
        ),
        (
            2,
            "() -> TriviaProfile",
            MirExprKind::Identifier {
                summary: "make_profile".into(),
            },
        ),
        (
            3,
            "() -> Parser<Int64>",
            MirExprKind::Identifier {
                summary: "make_parser".into(),
            },
        ),
    ]
    .into_iter()
    .map(|(id, ty, kind)| MirExpr {
        id,
        span: None,
        ty: ty.into(),
        std_api_id: None,
        runtime_call_id: None,
        kind,
    })
    .collect();
    let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
    let value = emit_builtin_call_with_result(
        BuiltinCallKind::LexConfigLexeme,
        &[0, 1],
        &expr_map,
        &mut ssa,
        None,
    )
    .unwrap();
    assert!(ssa.counter > 2, "両子式がSSAを更新する入力");
    assert!(ssa.lowering_diagnostics.borrow().is_empty());
    assert!(ssa.parse_arg_cleanup_scopes.is_empty());
    assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    let actual = serde_json::json!({"type":value.ty,"operand":value.operand,
        "instructions":format!("{:?}",value.instrs),"counter":ssa.counter,
        "declarations":ssa.module_decls.borrow().entries});
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_config_nested_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_numeric_lowering_preserves_string_scalar_span_order() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::LexNumericOverflowError,
            vec!["Str", "Str", "Str", "Str", "Int64", "Span"],
        ),
        (
            BuiltinCallKind::LexNumericParseError,
            vec!["Str", "Str", "Span"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_numeric_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_numeric_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_scalar_lowering_preserves_radix_count_indent_and_bool_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::LexInt, vec!["Int64"]),
        (BuiltinCallKind::LexTake, vec!["Int64"]),
        (BuiltinCallKind::LexTakeCodepoints, vec!["Int64"]),
        (BuiltinCallKind::LexIndentEq, vec!["Int64"]),
        (BuiltinCallKind::LexIndentGt, vec!["Int64"]),
        (BuiltinCallKind::LexStringRawHash, vec!["Int64"]),
        (BuiltinCallKind::LexStringMultiline, vec!["Bool"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_scalar_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_scalar_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_adapter_lowering_preserves_parser_arguments_and_cleanup() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::LexSkipMany, vec!["Parser<Int64>"]),
        (BuiltinCallKind::LexTill, vec!["Parser<Int64>"]),
        (
            BuiltinCallKind::LexTrim,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::LexToken,
            vec!["Parser<Int64>", "Parser<Int64>"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_adapter_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_adapter_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lex_layout_lowering_preserves_profile_and_token_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::LexLayout, vec!["TriviaProfile"]),
        (
            BuiltinCallKind::ParseLayoutToken,
            vec!["TriviaProfile", "Str"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lex_layout_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_layout_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn parse_execution_lowering_preserves_result_message_and_builder_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::ParseDiagnosticsFirstMessage,
            vec!["ParseResult<Int64>"],
        ),
        (BuiltinCallKind::ParseRunConfigBuilder, vec![]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "parse_execution_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty = if *ty == "ParseResult<Int64>" {
                    parse_result_llvm_type(&ssa)
                } else {
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type())
                };
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/parse_execution_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn shared_parse_lowering_preserves_result_config_truncation_and_rejection() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::ParseEof, vec![]),
        (BuiltinCallKind::ParseRunConfigDefault, vec![]),
        (BuiltinCallKind::ParseRun, vec!["Parser<Int64>", "Str"]),
        (
            BuiltinCallKind::ParseRun,
            vec!["Parser<Int64>", "Str", "RunConfig"],
        ),
        (
            BuiltinCallKind::ParseRun,
            vec!["Parser<Int64>", "Str", "RunConfig", "FourthUnreachable"],
        ),
        (
            BuiltinCallKind::ParseRunPartial,
            vec!["Parser<Int64>", "Str"],
        ),
        (
            BuiltinCallKind::ParseRunPartial,
            vec!["Parser<Int64>", "Str", "RunConfig"],
        ),
        (
            BuiltinCallKind::ParseRunPartial,
            vec!["Parser<Int64>", "Str", "RunConfig", "FourthUnreachable"],
        ),
        (
            BuiltinCallKind::ParseRunWithCst,
            vec!["Parser<Int64>", "Str"],
        ),
        (
            BuiltinCallKind::ParseRunWithCst,
            vec!["Parser<Int64>", "Str", "RunConfig"],
        ),
        (
            BuiltinCallKind::ParseRunWithCst,
            vec!["Parser<Int64>", "Str", "RunConfig", "FourthUnreachable"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "shared_parse_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let mut args: Vec<_> = (0..source_types.len()).collect();
        if args.len() == 4 {
            args[3] = usize::MAX;
        }
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(
            emit_builtin_call_with_result(kind, &[usize::MAX], &expr_map, &mut ssa, None).is_none()
        );
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/shared_parse_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn explicit_parse_lowering_preserves_scalar_string_pointer_abi_and_rejection() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::ParseChar, vec!["Char"]),
        (BuiltinCallKind::ParseDoNotation, vec!["BuildParser"]),
        (BuiltinCallKind::ParseExpectKeyword, vec!["Str"]),
        (BuiltinCallKind::ParseExpectSymbol, vec!["Str"]),
        (BuiltinCallKind::ParseRequireNfc, vec!["Str"]),
        (BuiltinCallKind::ParseStringCaseInsensitive, vec!["Str"]),
        (BuiltinCallKind::ParseWarnConfusable, vec!["Str"]),
        (
            BuiltinCallKind::ParseFailWithExpectations,
            vec!["Str", "List<ExpectedItem>", "Str"],
        ),
        (BuiltinCallKind::ParseU64, vec!["Str", "Int64"]),
        (BuiltinCallKind::ParseSpanEmpty, vec![]),
        (BuiltinCallKind::ParseStreamDemandHint, vec![]),
        (
            BuiltinCallKind::ParseStreamOutcome,
            vec!["StreamOutcome<Int64>"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "explicit_parse_fixture");
        let values: Vec<_> = source_types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
                // Use the opaque carrier pointer already supplied by the MIR binder.
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    name.clone(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some(format!("%arg{id}")),
                        ty: llvm_ty,
                        source_ty: Some((*ty).into()),
                        is_parse_parser: false,
                    },
                );
                MirExpr {
                    id,
                    span: None,
                    ty: (*ty).into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier { summary: name },
                }
            })
            .collect();
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..source_types.len()).collect();
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let decls = ssa.module_decls.borrow().entries.clone();
        assert!(emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; args.len() + 1],
            &expr_map,
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, counter);
        assert_eq!(ssa.module_decls.borrow().entries, decls);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/explicit_parse_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn field_value_lowering_preserves_native_wrapper_and_parse_result_paths() {
    let mut outputs = Vec::new();
    for (path, ty) in [
        (
            "std.io.decode_stream",
            "(Reader, TextDecodeOptions) -> Result<Str, IoError>",
        ),
        (
            "std.io.encode_stream",
            "(Writer, Str, TextEncodeOptions) -> Result<Unit, IoError>",
        ),
        ("std.io.open", "(Path) -> Result<Reader, IoError>"),
        ("std.io.decode_options", "() -> TextDecodeOptions"),
        ("std.io.decode_options_default", "() -> TextDecodeOptions"),
        ("std.io.decode_options_default", "TextDecodeOptions"),
        ("std.io.decode_options", "TextDecodeOptions"),
        ("std.parse.token_any", "Parser<Token>"),
        ("std.io.decode_stream", "(Reader) -> Result<Str, IoError>"),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "field_value_fixture");
        let expr = MirExpr {
            id: 0,
            span: None,
            ty: ty.into(),
            std_api_id: Some(StdApiId::from_canonical_path(path)),
            runtime_call_id: None,
            kind: MirExprKind::FieldAccess {
                target: usize::MAX,
                field: path.rsplit('.').next().unwrap().into(),
            },
        };
        let map = HashMap::from([(0, &expr)]);
        let value = emit_value_expr(0, &map, &mut ssa);
        outputs.push(serde_json::json!({"path":path,"source_type":ty,"value":format!("{value:?}"),"wrappers":format!("{:?}",ssa.inline_lambda_functions.borrow()),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    }
    for null in [false, true] {
        for (field, ty) in [
            ("value", "Option<Int64>"),
            ("span", "Span"),
            ("recovered", "Bool"),
            ("unsupported", "Unit"),
        ] {
            let context = CodegenContext::new(
                crate::target_machine::TargetMachineBuilder::new().build(),
                Vec::new(),
            );
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "parse_field_fixture");
            ssa.bind_local(
                "parsed".into(),
                LocalBinding {
                    ptr: String::new(),
                    value_operand: Some(if null { "null" } else { "%parsed" }.into()),
                    ty: parse_result_llvm_type(&ssa),
                    source_ty: Some("ParseResult<Int64>".into()),
                    is_parse_parser: false,
                },
            );
            let exprs = [
                MirExpr {
                    id: 0,
                    span: None,
                    ty: ty.into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::FieldAccess {
                        target: 1,
                        field: field.into(),
                    },
                },
                MirExpr {
                    id: 1,
                    span: None,
                    ty: "ParseResult<Int64>".into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier {
                        summary: "parsed".into(),
                    },
                },
            ];
            let map: HashMap<_, _> = exprs.iter().map(|expr| (expr.id, expr)).collect();
            let value = emit_value_expr(0, &map, &mut ssa);
            outputs.push(serde_json::json!({"field":field,"null":null,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
        }
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/field_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn projection_value_lowering_preserves_parser_payload_scalar_unbox_and_index_abi() {
    let mut outputs = Vec::new();
    for (mode, ty) in [
        ("tuple", "Int64"),
        ("tuple", "UInt16"),
        ("tuple", "Bool"),
        ("tuple", "Char"),
        ("tuple", "Float64"),
        ("tuple", "Float32"),
        ("tuple", "Str"),
        ("tuple", "Parser<Int64>"),
        ("tuple", "Pointer"),
        ("index", "Int64"),
        ("index", "Int8"),
        ("index", "Bool"),
        ("index", "Pointer"),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "projection_fixture");
        for (name, source_ty) in [("aggregate", "Pointer"), ("index", ty)] {
            let llvm_ty =
                map_type_token_to_llvm(source_ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
            ssa.bind_local(
                name.into(),
                LocalBinding {
                    ptr: String::new(),
                    value_operand: Some(format!("%{name}")),
                    ty: llvm_ty,
                    source_ty: Some(source_ty.into()),
                    is_parse_parser: false,
                },
            );
        }
        let source = MirExpr {
            id: 1,
            span: None,
            ty: "Pointer".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "aggregate".into(),
            },
        };
        let index = MirExpr {
            id: 2,
            span: None,
            ty: ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "index".into(),
            },
        };
        let project = MirExpr {
            id: 0,
            span: None,
            ty: ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: if mode == "tuple" {
                MirExprKind::TupleAccess {
                    target: 1,
                    index: 2,
                }
            } else {
                MirExprKind::Index {
                    target: 1,
                    index: 2,
                }
            },
        };
        let map = HashMap::from([(0, &project), (1, &source), (2, &index)]);
        let value = emit_value_expr(0, &map, &mut ssa);
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"mode":mode,"source_type":ty,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/projection_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
