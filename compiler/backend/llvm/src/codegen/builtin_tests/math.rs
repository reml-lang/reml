//! Tests math output, rejected inputs, and boundaries.
use super::*;

#[test]
fn math_lowering_preserves_numeric_classes_result_roles_and_arity() {
    let mut outputs = Vec::new();
    for (kind, source_types, hint) in [
        (BuiltinCallKind::MathAbs, vec!["Int"], None),
        (BuiltinCallKind::MathAbs, vec!["Float"], None),
        (BuiltinCallKind::MathCheckedAdd, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathCheckedAdd, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathCheckedDiv, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathCheckedDiv, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathCheckedMul, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathCheckedMul, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathCheckedSub, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathCheckedSub, vec!["UInt", "UInt"], None),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<Int, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<UInt, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<Float, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<MemorySize, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<MemoryOffset, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<MemoryAddress, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<std.interop.c.types.size_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Int"],
            Some("Result<std.interop.c.types.ptrdiff_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<Int, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<UInt, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<Float, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<MemorySize, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<MemoryOffset, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<MemoryAddress, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<std.interop.c.types.size_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["UInt"],
            Some("Result<std.interop.c.types.ptrdiff_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<Int, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<UInt, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<Float, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<MemorySize, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<MemoryOffset, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<MemoryAddress, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<std.interop.c.types.size_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathTryInto,
            vec!["Float"],
            Some("Result<std.interop.c.types.ptrdiff_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<Int, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<UInt, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<Float, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<MemorySize, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<MemoryOffset, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<MemoryAddress, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<std.interop.c.types.size_t, NumericConversionError>"),
        ),
        (
            BuiltinCallKind::MathRoundInto,
            vec!["Float", "RoundingMode"],
            Some("Result<std.interop.c.types.ptrdiff_t, NumericConversionError>"),
        ),
        (BuiltinCallKind::MathCos, vec!["Float"], None),
        (BuiltinCallKind::MathExp, vec!["Float"], None),
        (BuiltinCallKind::MathSin, vec!["Float"], None),
        (BuiltinCallKind::MathSqrt, vec!["Float"], None),
        (BuiltinCallKind::MathTan, vec!["Float"], None),
        (BuiltinCallKind::MathLog, vec!["Float", "Float"], None),
        (BuiltinCallKind::MathMax, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathMax, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathMax, vec!["Float", "Float"], None),
        (BuiltinCallKind::MathMin, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathMin, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathMin, vec!["Float", "Float"], None),
        (BuiltinCallKind::MathPow, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathPow, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathPow, vec!["Float", "Float"], None),
        (BuiltinCallKind::MathSaturatingAdd, vec!["Int", "Int"], None),
        (
            BuiltinCallKind::MathSaturatingAdd,
            vec!["UInt", "UInt"],
            None,
        ),
        (BuiltinCallKind::MathSaturatingSub, vec!["Int", "Int"], None),
        (
            BuiltinCallKind::MathSaturatingSub,
            vec!["UInt", "UInt"],
            None,
        ),
        (BuiltinCallKind::MathWrappingAdd, vec!["Int", "Int"], None),
        (BuiltinCallKind::MathWrappingAdd, vec!["UInt", "UInt"], None),
        (BuiltinCallKind::MathSign, vec!["Int"], None),
        (BuiltinCallKind::MathSign, vec!["Float"], None),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "math_fixture");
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
        let value = emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, hint).unwrap();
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
        outputs.push(serde_json::json!({"kind":format!("{kind:?}"),"source_types":source_types,"hint":hint,"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"declarations":decls,"counter":counter}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/math_lowering.json")).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn math_rejection_preserves_when_children_are_evaluated() {
    let mut outputs = Vec::new();
    for (kind, source_ty, arity, hint, evaluates_child) in [
        (
            BuiltinCallKind::MathAbs,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            true,
        ),
        (
            BuiltinCallKind::MathCheckedAdd,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathCheckedDiv,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathCheckedMul,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathCheckedSub,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathTryInto,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathRoundInto,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathCos,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            true,
        ),
        (
            BuiltinCallKind::MathExp,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathSin,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathSqrt,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathTan,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathLog,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathMax,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathMin,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathPow,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathSaturatingAdd,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathSaturatingSub,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathWrappingAdd,
            "Bool",
            2,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (
            BuiltinCallKind::MathSign,
            "Bool",
            1,
            Some("Result<Int, NumericConversionError>"),
            false,
        ),
        (BuiltinCallKind::MathTryInto, "Int", 1, None, false),
        (
            BuiltinCallKind::MathTryInto,
            "Int",
            1,
            Some("invalid result"),
            false,
        ),
        (BuiltinCallKind::MathRoundInto, "Float", 2, None, false),
        (
            BuiltinCallKind::MathRoundInto,
            "Float",
            2,
            Some("invalid result"),
            false,
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "math_reject_fixture");
        let values = [
            MirExpr {
                id: 0,
                span: None,
                ty: source_ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Binary {
                    operator: if source_ty == "Bool" {
                        "==".into()
                    } else {
                        "+".into()
                    },
                    left: 10,
                    right: 11,
                },
            },
            MirExpr {
                id: 1,
                span: None,
                ty: "RoundingMode".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "rounding_mode".into(),
                },
            },
            MirExpr {
                id: 10,
                span: None,
                ty: "Int".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: "1".into(),
                },
            },
            MirExpr {
                id: 11,
                span: None,
                ty: "Int".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: "2".into(),
                },
            },
        ];
        let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
        let args: Vec<_> = (0..arity).collect();
        assert!(
            emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, hint).is_none(),
            "{kind:?}"
        );
        assert_eq!(
            ssa.counter > 0,
            evaluates_child,
            "{kind:?}/{source_ty}/{hint:?}"
        );
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(
            serde_json::json!({"kind":format!("{kind:?}"),"source_type":source_ty,"hint":hint,
            "counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries}),
        );
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/math_rejection_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn binary_value_lowering_preserves_dispatch_numeric_scalars_and_rejection() {
    let mut outputs = Vec::new();
    for (operator, lhs_ty, rhs_ty, result_ty) in [
        ("+", "Int64", "Int64", "Int64"),
        ("-", "Int64", "Int64", "Int64"),
        ("*", "Int64", "Int64", "Int64"),
        ("/", "Int64", "Int64", "Int64"),
        ("%", "Int64", "Int64", "Int64"),
        ("**", "Int64", "Int64", "Int64"),
        ("+", "Float64", "Float64", "Float64"),
        ("-", "Float64", "Float64", "Float64"),
        ("*", "Float64", "Float64", "Float64"),
        ("/", "Float64", "Float64", "Float64"),
        ("+", "Str", "Str", "Str"),
        ("+", "Str", "Int64", "Str"),
        ("+", "Float64", "Str", "Str"),
        ("..", "Int64", "Int64", "Range<Int64>"),
        ("&&", "Bool", "Bool", "Bool"),
        ("and", "Bool", "Bool", "Bool"),
        ("||", "Bool", "Bool", "Bool"),
        ("or", "Bool", "Bool", "Bool"),
        ("==", "Int64", "Int64", "Bool"),
        ("!=", "Int64", "Int64", "Bool"),
        ("<", "Int64", "Int64", "Bool"),
        ("<=", "Int64", "Int64", "Bool"),
        (">", "Int64", "Int64", "Bool"),
        (">=", "Int64", "Int64", "Bool"),
        ("unsupported", "Int64", "Int64", "Pointer"),
        ("%", "Float64", "Float64", "Int64"),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "binary_value_fixture");
        let mut exprs = Vec::new();
        for (id, ty, name) in [(1, lhs_ty, "lhs"), (2, rhs_ty, "rhs")] {
            let llvm_ty = map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
            ssa.bind_local(
                name.into(),
                LocalBinding {
                    ptr: String::new(),
                    value_operand: Some(format!("%{name}")),
                    ty: llvm_ty,
                    source_ty: Some(ty.into()),
                    is_parse_parser: false,
                },
            );
            exprs.push(MirExpr {
                id,
                span: None,
                ty: ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: name.into(),
                },
            });
        }
        exprs.push(MirExpr {
            id: 0,
            span: None,
            ty: result_ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Binary {
                operator: operator.into(),
                left: if operator == "unsupported" {
                    usize::MAX
                } else {
                    1
                },
                right: if operator == "unsupported" {
                    usize::MAX
                } else {
                    2
                },
            },
        });
        let map: HashMap<_, _> = exprs.iter().map(|expr| (expr.id, expr)).collect();
        let value = emit_value_expr(0, &map, &mut ssa);
        if operator == "unsupported" {
            assert_eq!(ssa.counter, 0);
        }
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"operator":operator,"lhs_type":lhs_ty,"rhs_type":rhs_ty,"result_type":result_ty,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/binary_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
