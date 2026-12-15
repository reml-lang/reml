//! Tests closure output, rejected inputs, and boundaries.
use super::*;

#[test]
fn errors_generic_lowering_preserves_pointer_boxing_evaluation_and_rejection() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::ErrorsOptionMap,
            vec!["Option<Str>", "(Str) -> Str"],
        ),
        (
            BuiltinCallKind::DiagnosticWithDomain,
            vec!["DiagnosticBuilder", "DiagnosticDomain"],
        ),
        (
            BuiltinCallKind::DiagnosticWithSeverity,
            vec!["DiagnosticBuilder", "Severity"],
        ),
        (
            BuiltinCallKind::DiagnosticWithSpan,
            vec!["DiagnosticBuilder", "Span"],
        ),
        (BuiltinCallKind::ErrorsEnsure, vec!["Bool", "() -> Str"]),
        (
            BuiltinCallKind::ErrorsEnsureNotNull,
            vec!["Option<Str>", "() -> Str"],
        ),
        (BuiltinCallKind::ErrorsOptionNone, vec![]),
        (
            BuiltinCallKind::ErrorsOptionOkOr,
            vec!["Option<Str>", "Str"],
        ),
        (BuiltinCallKind::ErrorsOptionSome, vec!["Int64"]),
        (
            BuiltinCallKind::ErrorsResultAndThen,
            vec!["Result<Str, Str>", "(Str) -> Str"],
        ),
        (BuiltinCallKind::ErrorsResultErr, vec!["Str"]),
        (BuiltinCallKind::ErrorsResultIsErr, vec!["Result<Str, Str>"]),
        (BuiltinCallKind::ErrorsResultIsOk, vec!["Result<Str, Str>"]),
        (
            BuiltinCallKind::ErrorsResultMap,
            vec!["Result<Str, Str>", "(Str) -> Str"],
        ),
        (
            BuiltinCallKind::ErrorsResultMapError,
            vec!["Result<Str, Str>", "(Str) -> Str"],
        ),
        (BuiltinCallKind::ErrorsResultOk, vec!["Int64"]),
        (
            BuiltinCallKind::ErrorsResultUnwrapOr,
            vec!["Result<Str, Str>", "Str"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "errors_generic_fixture");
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
        "../../../tests/fixtures/errors_generic_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn closure_value_lowering_preserves_capture_balance_and_rec_state() {
    let mut outputs = Vec::new();
    for capture_ty in [None, Some("Int64"), Some("Parser<Int64>")] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "closure_value_fixture");
        let captures = capture_ty
            .map(|ty| {
                let llvm_ty =
                    map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
                ssa.bind_local(
                    "captured".into(),
                    LocalBinding {
                        ptr: String::new(),
                        value_operand: Some("%captured".into()),
                        ty: llvm_ty,
                        source_ty: Some(ty.into()),
                        is_parse_parser: false,
                    },
                );
                vec![MirLambdaCapture {
                    name: "captured".into(),
                    ty: ty.into(),
                    mutable: false,
                }]
            })
            .unwrap_or_default();
        let expr = MirExpr {
            id: 0,
            span: None,
            ty: "() -> Int64".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Lambda {
                params: Vec::new(),
                body: usize::MAX,
                captures,
            },
        };
        let map = HashMap::from([(0, &expr)]);
        let value = emit_value_expr(0, &map, &mut ssa);
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        outputs.push(serde_json::json!({"capture":capture_ty,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries}));
    }
    for (binding, ident, ty) in [
        (None, None, "Int64"),
        (None, Some("other"), "Int64"),
        (Some("loop"), Some("other"), "Int64"),
        (Some("loop"), Some("loop"), "Int64"),
        (Some("loop"), None, "Int64"),
        (Some("loop"), Some("loop"), "Parser<Int64>"),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "rec_value_fixture");
        ssa.set_rec_binding_name(binding.map(str::to_owned));
        ssa.set_rec_inline_override(Some("outer".into()));
        let expressions = [
            MirExpr {
                id: 0,
                span: None,
                ty: ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Rec {
                    target: if ty.starts_with("Parser") {
                        usize::MAX
                    } else {
                        1
                    },
                    ident: ident.map(str::to_owned),
                },
            },
            MirExpr {
                id: 1,
                span: None,
                ty: "Int64".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: "7".into(),
                },
            },
        ];
        let map: HashMap<_, _> = expressions.iter().map(|expr| (expr.id, expr)).collect();
        for iteration in 0..2 {
            let value = emit_value_expr(0, &map, &mut ssa);
            assert_eq!(ssa.rec_binding_name(), binding);
            assert_eq!(ssa.rec_inline_override(), Some("outer"));
            assert_eq!(ssa.rec_cell_in_use(), ty.starts_with("Parser"));
            assert!(ssa.lowering_diagnostics.borrow().is_empty());
            outputs.push(serde_json::json!({"binding":binding,"ident":ident,"source_type":ty,"iteration":iteration,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"rec_cell":ssa.rec_cell_operand()}));
        }
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/closure_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
