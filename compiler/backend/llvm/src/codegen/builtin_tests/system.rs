//! Tests system output, rejected inputs, and boundaries.
use super::*;

#[test]
fn diagnostic_dictionary_hint_and_borrowed_emit_preserve_outputs_and_rejection() {
    let mut output = Vec::new();
    for (kind, types) in [
        (BuiltinCallKind::DiagnosticFromError, vec!["Str"]),
        (BuiltinCallKind::DiagnosticFromError, vec!["CollectError"]),
        (BuiltinCallKind::DiagnosticFromError, vec!["Str", "Int64"]),
        (BuiltinCallKind::DiagnosticHintText, vec!["Str"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "diagnostic_fixture");
        let values: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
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
        let args: Vec<_> = (0..types.len()).collect();
        let emitted =
            emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        output.push(serde_json::json!({"kind":format!("{kind:?}"),"types":types,"type":emitted.ty,"operand":emitted.operand,"instructions":format!("{:?}",emitted.instrs),"declarations":ssa.module_decls.borrow().entries,"counter":ssa.counter}));
    }
    for kind in [
        BuiltinCallKind::DiagnosticBuilder,
        BuiltinCallKind::DiagnosticWithCode,
        BuiltinCallKind::DiagnosticAddHint,
        BuiltinCallKind::DiagnosticFromError,
        BuiltinCallKind::DiagnosticHintText,
        BuiltinCallKind::DiagnosticFinish,
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "diagnostic_rejection");
        assert!(emit_builtin_call_with_result(
            kind,
            &[usize::MAX; 5],
            &HashMap::new(),
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, 0, "{kind:?}");
        assert!(ssa.module_decls.borrow().entries.is_empty());
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    }
    let context = CodegenContext::new(
        crate::target_machine::TargetMachineBuilder::new().build(),
        Vec::new(),
    );
    let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "unsupported_dictionary");
    let error = MirExpr {
        id: 0,
        span: None,
        ty: "Int64".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"int","value":7,"raw":"7","base":"base10"}"#.into(),
        },
    };
    assert!(emit_builtin_call_with_result(
        BuiltinCallKind::DiagnosticFromError,
        &[0],
        &HashMap::from([(0, &error)]),
        &mut ssa,
        None
    )
    .is_none());
    assert!(ssa.counter > 0, "元の拒否は引数評価/boxingの後で行う");
    assert!(ssa.parse_arg_cleanup_scopes.is_empty());
    assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    output.push(serde_json::json!({"unsupported_dictionary_counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    let actual = serde_json::Value::Array(output);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/diagnostic_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
