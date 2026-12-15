//! Tests control flow output, rejected inputs, and boundaries.
use super::*;

#[test]
fn comment_block_lowering_preserves_delimiters_nested_bool_and_cleanup() {
    let mut outputs = Vec::new();
    let (kind, source_types) = (BuiltinCallKind::LexCommentBlock, vec!["Str", "Str", "Bool"]);
    let context = CodegenContext::new(
        crate::target_machine::TargetMachineBuilder::new().build(),
        Vec::new(),
    );
    let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "comment_fixture");
    let values: Vec<_> = source_types
        .iter()
        .enumerate()
        .map(|(id, ty)| {
            let name = format!("arg{id}");
            // Use the opaque carrier pointer already supplied by the MIR binder.
            let llvm_ty = map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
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
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/lex_comment_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn block_value_lowering_preserves_defer_exit_owner_escape_and_scope_restore() {
    let mut outputs = Vec::new();
    for mode in [
        "unit",
        "int",
        "mismatch",
        "return",
        "return_none",
        "propagate",
        "panic",
        "panic_none",
        "str_param",
        "ptr_param",
        "owned_return",
        "missing",
    ] {
        for with_defer in [false, true] {
            let context = CodegenContext::new(
                crate::target_machine::TargetMachineBuilder::new().build(),
                Vec::new(),
            );
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "block_value_fixture");
            ssa.param_types.insert(
                "source".into(),
                if mode == "ptr_param" {
                    ssa.pointer_type()
                } else {
                    ssa.string_type()
                },
            );
            let mut exprs = vec![
                MirExpr {
                    id: 1,
                    span: None,
                    ty: "Int64".into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Literal {
                        summary: r#"{"kind":"int","value":7,"raw":"7","base":"base10"}"#.into(),
                    },
                },
                MirExpr {
                    id: 2,
                    span: None,
                    ty: "Str".into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Literal {
                        summary: r#"{"kind":"string","value":"owned"}"#.into(),
                    },
                },
                MirExpr {
                    id: 4,
                    span: None,
                    ty: "Str".into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Identifier {
                        summary: "owned".into(),
                    },
                },
            ];
            for id in [5, 6] {
                exprs.push(MirExpr {
                    id,
                    span: None,
                    ty: "Int64".into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Literal {
                        summary: format!(
                            r#"{{"kind":"int","value":{id},"raw":"{id}","base":"base10"}}"#
                        ),
                    },
                });
            }
            let (tail, result_ty) = match mode {
                "unit" => (None, "Unit"),
                "int" => (Some(1), "Int64"),
                "mismatch" => (Some(1), "Pointer"),
                "missing" => (Some(usize::MAX), "Pointer"),
                _ => {
                    let (kind, ty) = match mode {
                        "return" => (MirExprKind::Return { value: Some(1) }, "Int64"),
                        "return_none" => (MirExprKind::Return { value: None }, "Unit"),
                        "owned_return" => (MirExprKind::Return { value: Some(4) }, "Str"),
                        "propagate" => (MirExprKind::Propagate { expr: 1 }, "Int64"),
                        "panic" => (MirExprKind::Panic { argument: Some(1) }, "Int64"),
                        "panic_none" => (MirExprKind::Panic { argument: None }, "Unit"),
                        "str_param" => (
                            MirExprKind::Identifier {
                                summary: "source".into(),
                            },
                            "Str",
                        ),
                        "ptr_param" => (
                            MirExprKind::Identifier {
                                summary: "source".into(),
                            },
                            "Point",
                        ),
                        _ => unreachable!(),
                    };
                    exprs.push(MirExpr {
                        id: 3,
                        span: None,
                        ty: ty.into(),
                        std_api_id: None,
                        runtime_call_id: None,
                        kind,
                    });
                    (Some(3), ty)
                }
            };
            exprs.push(MirExpr {
                id: 0,
                span: None,
                ty: result_ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Block {
                    statements: vec![
                        MirStmt {
                            kind: MirStmtKind::Let {
                                pattern: MirPattern {
                                    ty: None,
                                    kind: MirPatternKind::Var {
                                        name: "owned".into(),
                                    },
                                },
                                value: 2,
                                mutable: false,
                            },
                        },
                        MirStmt {
                            kind: MirStmtKind::Expr { expr: 1 },
                        },
                    ],
                    tail,
                    defers: Vec::new(),
                    defer_lifo: if with_defer { vec![6, 5] } else { Vec::new() },
                },
            });
            let map: HashMap<_, _> = exprs.iter().map(|expr| (expr.id, expr)).collect();
            let value = emit_value_expr(0, &map, &mut ssa);
            assert_eq!(ssa.scopes.len(), 1);
            assert!(ssa.resolve_local("owned").is_none());
            assert!(ssa.parse_arg_cleanup_scopes.is_empty());
            assert!(ssa.closure_arg_cleanup_scopes.is_empty());
            outputs.push(serde_json::json!({"mode":mode,"with_defer":with_defer,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
        }
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/block_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn value_control_lowering_preserves_evaluation_marker_and_propagation_owner() {
    let mut outputs = Vec::new();
    for mode in [
        "return_none",
        "return_some",
        "panic_none",
        "panic_some",
        "propagate_owned",
        "propagate_fresh",
        "effect",
        "unsafe",
        "if_equal",
        "if_mismatch",
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "control_fixture");
        ssa.bind_local(
            "owner".into(),
            LocalBinding {
                ptr: String::new(),
                value_operand: Some("%owner".into()),
                ty: ssa.pointer_type(),
                source_ty: Some("Cell<Int64>".into()),
                is_parse_parser: false,
            },
        );
        let kind = match mode {
            "return_none" => MirExprKind::Return { value: None },
            "return_some" => MirExprKind::Return { value: Some(1) },
            "panic_none" => MirExprKind::Panic { argument: None },
            "panic_some" => MirExprKind::Panic { argument: Some(1) },
            "propagate_owned" => MirExprKind::Propagate { expr: 3 },
            "propagate_fresh" => MirExprKind::Propagate { expr: 1 },
            "effect" => MirExprKind::EffectBlock { body: 1 },
            "unsafe" => MirExprKind::Unsafe { body: 1 },
            "if_equal" => MirExprKind::IfElse {
                condition: 4,
                then_branch: 1,
                else_branch: 1,
            },
            "if_mismatch" => MirExprKind::IfElse {
                condition: 4,
                then_branch: 1,
                else_branch: 2,
            },
            _ => unreachable!(),
        };
        let exprs = [
            MirExpr {
                id: 0,
                span: Some(MirSourceSpan {
                    start: 100,
                    end: 101,
                }),
                ty: "Unit".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind,
            },
            MirExpr {
                id: 1,
                span: None,
                ty: "Int64".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: r#"{"kind":"int","value":7,"raw":"7","base":"base10"}"#.into(),
                },
            },
            MirExpr {
                id: 2,
                span: None,
                ty: "Str".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: r#"{"kind":"string","value":"rhs"}"#.into(),
                },
            },
            MirExpr {
                id: 3,
                span: None,
                ty: "Cell<Int64>".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "owner".into(),
                },
            },
            MirExpr {
                id: 4,
                span: None,
                ty: "Bool".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: r#"{"kind":"bool","value":true}"#.into(),
                },
            },
        ];
        let map: HashMap<_, _> = exprs.iter().map(|expr| (expr.id, expr)).collect();
        let value = emit_value_expr(0, &map, &mut ssa);
        assert_eq!(ssa.scopes.len(), 1);
        assert!(ssa.resolve_local("owner").is_some());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"mode":mode,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/value_control_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
