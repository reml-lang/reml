//! Tests interop output, rejected inputs, and boundaries.
use super::*;

#[test]
fn raw_lowering_preserves_layout_ownership_and_rejection() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (BuiltinCallKind::RawAddrOf, vec!["Int"]),
        (BuiltinCallKind::RawDebugRepr, vec!["Ptr<Int>"]),
        (BuiltinCallKind::RawCheckAlignment, vec!["Ptr<Int>"]),
        (
            BuiltinCallKind::RawBoundsCheck,
            vec!["Ptr<Int>", "MemoryOffset", "BoundsHandle"],
        ),
        (BuiltinCallKind::RawRead, vec!["Ptr<Int>"]),
        (BuiltinCallKind::RawReadUnaligned, vec!["Ptr<Int>"]),
        (BuiltinCallKind::RawRequireNonNull, vec!["Ptr<Int>"]),
        (BuiltinCallKind::RawWrite, vec!["MutPtr<Int>", "Int"]),
        (
            BuiltinCallKind::RawWriteUnaligned,
            vec!["MutPtr<Int>", "Int"],
        ),
        (
            BuiltinCallKind::RawCopyTo,
            vec!["Ptr<Int>", "MutPtr<Int>", "MemorySize"],
        ),
        (
            BuiltinCallKind::RawCopyNonoverlapping,
            vec!["Ptr<Int>", "MutPtr<Int>", "MemorySize"],
        ),
        (
            BuiltinCallKind::RawFill,
            vec!["MutPtr<Int>", "Int", "MemorySize"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "raw_fixture");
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
        serde_json::from_str(include_str!("../../../tests/fixtures/raw_lowering.json")).unwrap();
    assert_eq!(actual, expected);
}
