//! Tests async output, rejected inputs, and boundaries.
use super::*;

#[test]
fn async_lowering_preserves_declaration_order_and_arity_rejection() {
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
        (BuiltinCallKind::AsyncPayloadSleepMs, 1),
        (BuiltinCallKind::AsyncPayloadWaitIoMs, 1),
        (BuiltinCallKind::AsyncPayloadSleepMsCancelable, 2),
        (BuiltinCallKind::AsyncPayloadCancelAfterMs, 2),
        (BuiltinCallKind::AsyncPayloadTimeout, 3),
        (BuiltinCallKind::AsyncTimeout, 2),
        (BuiltinCallKind::AsyncCancelTokenNew, 0),
        (BuiltinCallKind::AsyncCancelTokenFree, 1),
        (BuiltinCallKind::AsyncCancelTokenCancel, 1),
        (BuiltinCallKind::AsyncWithTaskScope, 1),
        (BuiltinCallKind::AsyncWithTaskScopeOptions, 2),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "async_fixture");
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
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/async_lowering.json")).unwrap();
    assert_eq!(actual, expected);
}
