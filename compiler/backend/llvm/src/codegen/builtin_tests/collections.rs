//! Tests collections output, rejected inputs, and boundaries.
use super::*;

#[test]
fn iter_fold_preserves_scalar_carrier_conversion_and_rejects_arity() {
    let mut output = Vec::new();
    for ty in ["Int64", "Bool", "Float64"] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "fold_fixture");
        let values: Vec<_> = ["Iter<Int64>", ty, "(Int64, Int64) -> Int64"]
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
        let value = emit_builtin_call_with_result(
            BuiltinCallKind::IterFold,
            &[0, 1, 2],
            &expr_map,
            &mut ssa,
            None,
        )
        .unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        output.push(serde_json::json!({"source_type":ty,"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries}));
    }
    for kind in [
        BuiltinCallKind::IterCollect,
        BuiltinCallKind::IterTryCollect,
        BuiltinCallKind::IterFold,
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "iter_rejection");
        assert!(emit_builtin_call_with_result(
            kind,
            &[usize::MAX; 6],
            &HashMap::new(),
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, 0);
        assert!(ssa.module_decls.borrow().entries.is_empty());
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    }
    let actual = serde_json::Value::Array(output);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/iter_fold_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
