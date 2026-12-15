//! Tests text output, rejected inputs, and boundaries.
use super::*;

#[test]
fn text_lowering_preserves_output_transfer_and_arity_rejection() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::TextPrettyCstPrinter, vec![]),
        (
            BuiltinCallKind::TextPrettyCstDoc,
            vec!["CstPrinter", "CstNode"],
        ),
        (BuiltinCallKind::TextPrettyRender, vec!["Doc", "Int64"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "text_fixture");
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
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/text_lowering.json")).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn line_output_lowering_preserves_string_abi_and_cleanup() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::PrintStr, vec!["Str"]),
        (BuiltinCallKind::PrintlnStr, vec!["Str"]),
        (BuiltinCallKind::EprintlnStr, vec!["Str"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "line_output_fixture");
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
        "../../../tests/fixtures/line_output_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn position_symbol_lowering_preserves_coordinates_argument_order_and_abi() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::ParsePosition, vec![]),
        (BuiltinCallKind::ParseSpanned, vec!["Parser<Int64>"]),
        (
            BuiltinCallKind::ParseSpan,
            vec!["Int64", "Int64", "Int64", "Int64", "Int64", "Int64"],
        ),
        (BuiltinCallKind::ParseSymbol, vec!["Parser<Unit>", "Str"]),
        (BuiltinCallKind::ParseKeyword, vec!["Parser<Unit>", "Str"]),
        (
            BuiltinCallKind::ParseSymbolWith,
            vec!["Str", "Parser<Unit>"],
        ),
        (
            BuiltinCallKind::ParseKeywordWith,
            vec!["Str", "Parser<Unit>"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "position_fixture");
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
        "../../../tests/fixtures/parse_position_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn span_nested_coordinates_preserve_child_ssa_and_instruction_order() {
    let context = CodegenContext::new(
        crate::target_machine::TargetMachineBuilder::new().build(),
        Vec::new(),
    );
    let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "span_nested_fixture");
    let mut values = Vec::new();
    for id in 0..6 {
        values.push(MirExpr {
            id,
            span: None,
            ty: "Int64".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Binary {
                operator: "+".into(),
                left: 6 + id * 2,
                right: 7 + id * 2,
            },
        });
    }
    for id in 6..18 {
        values.push(MirExpr {
            id,
            span: None,
            ty: "Int64".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: format!(
                    r#"{{"kind":"int","value":{},"raw":"{}","base":"base10"}}"#,
                    id, id
                ),
            },
        });
    }
    let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
    let value = emit_builtin_call_with_result(
        BuiltinCallKind::ParseSpan,
        &[0, 1, 2, 3, 4, 5],
        &expr_map,
        &mut ssa,
        None,
    )
    .unwrap();
    assert!(ssa.counter > 1, "子式が実際にSSAを更新する入力");
    assert!(ssa.lowering_diagnostics.borrow().is_empty());
    assert!(ssa.parse_arg_cleanup_scopes.is_empty());
    assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    let actual = serde_json::json!({"type":value.ty, "operand":value.operand,
        "instructions":format!("{:?}",value.instrs),"counter":ssa.counter,
        "declarations":ssa.module_decls.borrow().entries});
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/span_nested_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
