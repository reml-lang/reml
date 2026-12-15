//! Tests recovery output, rejected inputs, and boundaries.
use super::*;

#[test]
fn recovery_lowering_preserves_parser_string_value_abi_and_cleanup() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::ParseRecover,
            vec!["Parser<Int64>", "Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseRecoverWithDefault,
            vec!["Parser<Int64>", "Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseRecoverUntil,
            vec!["Parser<Int64>", "Parser<Int64>", "Parser<Int64>"],
        ),
        (
            BuiltinCallKind::ParseRecoverWithInsert,
            vec!["Parser<Int64>", "Parser<Int64>", "Str", "Int64"],
        ),
        (
            BuiltinCallKind::ParseRecoverWithContext,
            vec!["Parser<Int64>", "Parser<Int64>", "Str", "Int64"],
        ),
        (
            BuiltinCallKind::ParseRecoverMissing,
            vec!["Parser<Int64>", "Parser<Int64>", "Str", "Int64"],
        ),
        (
            BuiltinCallKind::ParsePanicUntil,
            vec!["Parser<Int64>", "Parser<Int64>", "Int64"],
        ),
        (
            BuiltinCallKind::ParsePanicBlock,
            vec!["Parser<Int64>", "Parser<Int64>", "Parser<Int64>", "Int64"],
        ),
        (BuiltinCallKind::ParseSyncTo, vec!["Parser<Int64>"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "recovery_fixture");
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
        "../../../tests/fixtures/parse_recovery_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn cast_value_lowering_preserves_source_kind_width_runtime_abi_and_recovery() {
    let mut outputs = Vec::new();
    let mut targets = Vec::new();
    for bits in [8, 16, 32, 64] {
        targets.push(MirCastTarget::SignedInt { bits });
        targets.push(MirCastTarget::UnsignedInt { bits });
    }
    targets.extend([
        MirCastTarget::SignedInt { bits: 7 },
        MirCastTarget::Float { bits: 32 },
        MirCastTarget::Float { bits: 64 },
        MirCastTarget::Float { bits: 16 },
        MirCastTarget::Bool,
        MirCastTarget::Char,
    ]);
    for target in targets {
        for source_ty in [
            "Bool", "Char", "Float32", "Float64", "Int8", "UInt8", "Int64", "UInt64", "Pointer",
        ] {
            let context = CodegenContext::new(
                crate::target_machine::TargetMachineBuilder::new().build(),
                Vec::new(),
            );
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "cast_value_fixture");
            let llvm_ty =
                map_type_token_to_llvm(source_ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
            ssa.bind_local(
                "source".into(),
                LocalBinding {
                    ptr: String::new(),
                    value_operand: Some("%source".into()),
                    ty: llvm_ty,
                    source_ty: Some(source_ty.into()),
                    is_parse_parser: false,
                },
            );
            let source = MirExpr {
                id: 1,
                span: None,
                ty: source_ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "source".into(),
                },
            };
            let cast = MirExpr {
                id: 0,
                span: None,
                ty: "Unit".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::AsCast {
                    expr: 1,
                    target: target.clone(),
                },
            };
            let map = HashMap::from([(0, &cast), (1, &source)]);
            let value = emit_value_expr(0, &map, &mut ssa);
            assert!(ssa.parse_arg_cleanup_scopes.is_empty());
            assert!(ssa.closure_arg_cleanup_scopes.is_empty());
            outputs.push(serde_json::json!({"target":format!("{target:?}"),"source_type":source_ty,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
        }
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/cast_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn malformed_control_recovery_does_not_evaluate_unresolved_children() {
    for (kind, expected_code) in [
        (
            MirExprKind::Match {
                target: usize::MAX,
                arms: Vec::new(),
                lowering: None,
            },
            Some("backend.lowering.misplaced_match_expression"),
        ),
        (
            MirExprKind::While {
                condition: usize::MAX,
                body: usize::MAX,
            },
            Some("backend.lowering.misplaced_while_expression"),
        ),
        (MirExprKind::Unknown, None),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "malformed_control");
        let expr = MirExpr {
            id: 7,
            span: Some(MirSourceSpan { start: 20, end: 25 }),
            ty: "Int64".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind,
        };
        let map = HashMap::from([(7, &expr)]);
        let value = emit_value_expr(7, &map, &mut ssa);
        assert_eq!(value.operand, "null");
        assert_eq!(ssa.counter, 0);
        let codes: Vec<_> = ssa
            .lowering_diagnostics
            .borrow()
            .iter()
            .map(|diagnostic| diagnostic.code.clone())
            .collect();
        assert_eq!(
            codes,
            expected_code
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        );
        assert_eq!(ssa.scopes.len(), 1);
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    }
}

#[test]
fn unsupported_api_preflight_preserves_typed_defaults_diagnostics_and_child_non_evaluation() {
    let mut outputs = Vec::new();
    for path in [
        "std.collections.map.contains",
        "std.concurrency.plan.builder.add_source",
        "std.concurrency.plan.builder.add_step",
        "std.concurrency.plan.builder.connect",
        "std.concurrency.plan.builder.create",
        "std.concurrency.plan.builder.finish",
        "std.concurrency.plan.builder.order_before",
        "std.concurrency.plan.fail_on_error",
        "std.concurrency.plan.flow",
        "std.concurrency.plan.run",
        "std.concurrency.plan.then_step",
        "std.concurrency.plan.validate",
        "std.errors.diagnostic.from_str",
        "std.interop.c.raw.span_from_raw_parts",
        "std.interop.c.raw.span_split_at",
        "std.platform.system.env.cache_dir",
        "std.platform.system.env.config_dir",
        "std.platform.system.env.get_env",
        "std.platform.system.env.get_temp_dir",
        "std.system.runtime.family_tag",
        "std.system.runtime.get_capability_registry",
        "std.system.runtime.get_default_scheduler",
        "std.tools.ContextBridge::inherit",
    ] {
        for ty in ["Float64", "Unit", "Bool", "Pointer", "Int64"] {
            let context = CodegenContext::new(
                crate::target_machine::TargetMachineBuilder::new().build(),
                Vec::new(),
            );
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "preflight_fixture");
            let expr = MirExpr {
                id: 0,
                span: None,
                ty: ty.into(),
                std_api_id: Some(StdApiId::from_canonical_path(path)),
                runtime_call_id: None,
                kind: if path == "std.errors.diagnostic.from_str" {
                    MirExprKind::Unknown
                } else {
                    MirExprKind::Call {
                        callee: usize::MAX,
                        args: vec![usize::MAX],
                    }
                },
            };
            let map = HashMap::from([(0, &expr)]);
            let value = emit_value_expr(0, &map, &mut ssa);
            assert_eq!(ssa.counter, 0);
            assert!(ssa.parse_arg_cleanup_scopes.is_empty());
            assert!(ssa.closure_arg_cleanup_scopes.is_empty());
            outputs.push(serde_json::json!({"path":path,"result_type":ty,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
        }
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/unsupported_api_preflight.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
