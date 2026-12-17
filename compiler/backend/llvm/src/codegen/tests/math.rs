//! Tests math output, rejected inputs, and boundaries.
use super::*;

#[test]
fn fixed_width_numeric_casts_preserve_source_extension_and_result_width() {
    let (_codegen, mut builder) = test_builder();
    let source = MirExpr {
        id: 0,
        span: None,
        ty: "UInt8".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"int","value":255,"raw":"255","base":"base10"}"#.into(),
        },
    };
    let widen = MirExpr {
        id: 1,
        span: None,
        ty: "UInt64".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::AsCast {
            expr: 0,
            target: MirCastTarget::UnsignedInt { bits: 64 },
        },
    };
    let narrow = MirExpr {
        id: 2,
        span: None,
        ty: "Int8".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::AsCast {
            expr: 1,
            target: MirCastTarget::SignedInt { bits: 8 },
        },
    };
    let expr_map = HashMap::from([(0usize, &source), (1, &widen), (2, &narrow)]);

    let widened = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(widened.ty, "i64");
    assert!(format!("{:?}", widened.instrs).contains("zext i8 255 to i64"));

    let narrowed = emit_value_expr(2, &expr_map, &mut builder);
    assert_eq!(narrowed.ty, "i8");
    assert!(format!("{:?}", narrowed.instrs).contains("trunc i64"));
}

#[test]
fn fixed_width_float_casts_preserve_f32_and_f64() {
    let (_codegen, mut builder) = test_builder();
    let source = MirExpr {
        id: 0,
        span: None,
        ty: "Float32".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"float","raw":"3.5"}"#.into(),
        },
    };
    let widen = MirExpr {
        id: 1,
        span: None,
        ty: "Float64".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::AsCast {
            expr: 0,
            target: MirCastTarget::Float { bits: 64 },
        },
    };
    let narrow = MirExpr {
        id: 2,
        span: None,
        ty: "Float32".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::AsCast {
            expr: 1,
            target: MirCastTarget::Float { bits: 32 },
        },
    };
    let expr_map = HashMap::from([(0usize, &source), (1, &widen), (2, &narrow)]);

    let widened = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(widened.ty, "double");
    assert!(format!("{:?}", widened.instrs).contains("fpext float 3.5 to double"));

    let narrowed = emit_value_expr(2, &expr_map, &mut builder);
    assert_eq!(narrowed.ty, "float");
    assert!(format!("{:?}", narrowed.instrs).contains("fptrunc double"));
}

#[test]
fn fixed_width_numeric_record_carrier_round_trips_width() {
    let (_codegen, mut builder) = test_builder();
    let boxed = ensure_record_field_pointer(
        EmittedValue {
            ty: "i8".into(),
            operand: "-1".into(),
            instrs: vec![],
        },
        &mut builder,
    );
    assert_eq!(boxed.ty, "ptr");
    let unboxed =
        coerce_emitted_value_to_llvm_type(boxed, "i8", &mut builder, "record field roundtrip");
    assert_eq!(unboxed.ty, "i8");
    let rendered = format!("{:?}", unboxed.instrs);
    assert!(rendered.contains("sext i8 -1 to i64"));
    assert!(rendered.contains("@reml_box_i64_shared"));
    assert!(rendered.contains("@reml_unbox_i64"));
    assert!(rendered.contains("trunc i64"));

    let boxed = ensure_record_field_pointer(
        EmittedValue {
            ty: "float".into(),
            operand: "3.5".into(),
            instrs: vec![],
        },
        &mut builder,
    );
    let unboxed =
        coerce_emitted_value_to_llvm_type(boxed, "float", &mut builder, "record field roundtrip");
    assert_eq!(unboxed.ty, "float");
    let rendered = format!("{:?}", unboxed.instrs);
    assert!(rendered.contains("fpext float 3.5 to double"));
    assert!(rendered.contains("@reml_box_float"));
    assert!(rendered.contains("@reml_unbox_float"));
    assert!(rendered.contains("fptrunc double"));
}

#[test]
fn math_record_bindings_retain_copies_and_release_each_owner_at_scope_exit() {
    for source_ty in ["HistogramBucket", "HistogramBucketState", "LinearModel"] {
        let (_codegen, mut builder) = test_builder();
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "original".into(),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "copied".into(),
            },
        };
        let moved = bind_pattern_operand(
            &original,
            "%fresh".into(),
            "ptr".into(),
            Some(source_ty),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            "%fresh".into(),
            "ptr".into(),
            Some(source_ty),
            true,
            &mut builder,
        );
        let released = emit_current_scope_managed_releases(None, &mut builder);

        assert!(!format!("{moved:?}").contains("inc_ref"), "{source_ty}");
        assert_eq!(
            format!("{retained:?}").matches("inc_ref").count(),
            1,
            "{source_ty}"
        );
        assert_eq!(
            format!("{released:?}").matches("dec_ref").count(),
            2,
            "{source_ty}"
        );
    }
}

#[test]
fn operation_generated_math_records_lower_to_structural_field_indices() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let builder = LlvmBuilder::new(&shared, "math_record_layout_test");

    for (ty, fields) in [
        (
            "HistogramBucket",
            vec![("label", 0usize), ("min", 2), ("max", 1)],
        ),
        (
            "HistogramBucketState",
            vec![("bucket", 0usize), ("count", 1), ("sum", 2)],
        ),
        (
            "LinearModel",
            vec![("slope", 2usize), ("intercept", 0), ("r_squared", 1)],
        ),
    ] {
        for (field, expected) in fields {
            assert_eq!(
                builder.record_field_index(ty, field),
                Some(expected),
                "{ty}.{field}"
            );
        }
    }
}

#[test]
fn record_literals_release_scalar_cast_boxes_after_transferring_the_record() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "record_cast_owner_test");
    let cast = serde_json::json!({
        "kind": {
            "kind": "as_cast",
            "expr": {"kind": {"kind": "literal", "value": {"kind": "int", "value": 64}}},
            "target": {"kind": {"kind": "ident", "name": {"name": "UInt"}}}
        }
    });
    let fields = vec![RecordLiteralField {
        key: "max_stdout_bytes".into(),
        value: cast,
    }];

    let emitted = emit_record_literal_value_from_fields(&fields, None, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("@reml_box_i64_shared"));
    assert!(rendered.contains("@dec_ref"));
}

#[test]
fn binary_operands_with_matches_use_operand_block_lowering() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    let literal = |id: usize, summary: &str| MirExpr {
        id,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: summary.into(),
        },
    };
    let wildcard_arm = |body| MirMatchArm {
        pattern: MirPattern {
            ty: None,
            kind: MirPatternKind::Wildcard,
        },
        guard: None,
        alias: None,
        body,
    };
    let exprs = vec![
        MirExpr {
            id: 0,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Block {
                statements: Vec::new(),
                tail: Some(1),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        },
        MirExpr {
            id: 1,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Binary {
                operator: "+".into(),
                left: 2,
                right: 5,
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Match {
                target: 3,
                arms: vec![wildcard_arm(4)],
                lowering: None,
            },
        },
        literal(3, "0"),
        literal(4, "20"),
        MirExpr {
            id: 5,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Match {
                target: 6,
                arms: vec![wildcard_arm(7)],
                lowering: None,
            },
        },
        literal(6, "0"),
        literal(7, "22"),
    ];

    let (_blocks, llvm_blocks) =
        super::super::lower_entry_expr_to_blocks("binary_matches", &exprs, 0, &[], "i64", &shared);
    let rendered = llvm_blocks
        .iter()
        .map(|block| format!("{block:?}"))
        .collect::<String>();
    assert!(rendered.contains("match2"), "{rendered}");
    assert!(rendered.contains("match5"), "{rendered}");
    assert!(
        rendered.contains("callee: \"@reml_int_add_checked\""),
        "{rendered}"
    );
    let diagnostics = codegen.finish_module("binary_matches").lowering_diagnostics;
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "backend.lowering.misplaced_match_expression"),
        "nested match operands must not reach value lowering: {diagnostics:?}"
    );
}

#[test]
fn float_binary_function_return_preserves_declared_llvm_scalar_type() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    let exprs = vec![
        MirExpr {
            id: 0,
            span: None,
            ty: "Float".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Binary {
                operator: "*".into(),
                left: 1,
                right: 2,
            },
        },
        MirExpr {
            id: 1,
            span: None,
            ty: "Float".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "2.0".into(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: "Float".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "3.0".into(),
            },
        },
    ];
    let (_blocks, llvm_blocks) =
        super::super::lower_entry_expr_to_blocks("float_mul", &exprs, 0, &[], "double", &shared);
    let rendered = format!("{:?}", llvm_blocks);
    assert!(rendered.contains("fmul"), "{rendered}");
    assert!(!rendered.contains("@reml_box_float"), "{rendered}");
    assert!(rendered.contains("Ret(Some(\"double "), "{rendered}");
}

#[test]
fn std_math_manifest_matches_backend_symbol_mangling() {
    let contract = reml_contracts::stdlib::v3::math_values_catalog_contract();
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.canonical_path.as_str()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut checked = 0;
    for abi in &contract.artifact_abis {
        let reml_contracts::stdlib::v3::AbiOwnerKey::Surface { key } = &abi.owner else {
            continue;
        };
        let path = surfaces[key];
        if !matches!(
            contract
                .execution
                .iter()
                .find(|entry| &entry.surface_key == key)
                .map(|entry| &entry.route),
            Some(reml_contracts::stdlib::v3::ExecutionRouteV3::DirectNative { .. })
        ) {
            continue;
        }
        let symbol = abi
            .providers
            .iter()
            .find(|provider| provider.role == reml_contracts::stdlib::v3::ProviderRole::Canonical)
            .expect("math canonical provider")
            .symbol
            .as_str();
        assert_eq!(
            sanitize_llvm_ident(path),
            symbol,
            "canonical memberのlowering symbolがmanifestと不一致です: {path}"
        );
        checked += 1;
    }
    assert_eq!(checked, 12);
}

#[test]
fn portable_math_lowers_to_versioned_runtime_abis_by_concrete_type() {
    let values = [
        (1, "Int", "signed"),
        (2, "Int", "signed_rhs"),
        (3, "UInt", "unsigned"),
        (4, "Float", "floating"),
        (5, "RoundingMode", "rounding_mode"),
    ]
    .map(|(id, ty, summary)| MirExpr {
        id,
        span: None,
        ty: ty.into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: summary.into(),
        },
    });
    let expr_map = values
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    for (kind, args, result_hint, symbol) in [
        (
            BuiltinCallKind::MathAbs,
            &[1][..],
            "Int",
            "reml_std_math_abs_i64_v1",
        ),
        (
            BuiltinCallKind::MathCheckedAdd,
            &[1, 2][..],
            "Option<Int>",
            "reml_std_math_checked_add_i64_v1",
        ),
        (
            BuiltinCallKind::MathTryInto,
            &[1][..],
            "Result<Float, NumericConversionError>",
            "reml_std_math_try_from_i64_v1",
        ),
        (
            BuiltinCallKind::MathRoundInto,
            &[4, 5][..],
            "Result<UInt, NumericConversionError>",
            "reml_std_math_round_into_f64_v1",
        ),
        (
            BuiltinCallKind::MathCos,
            &[4][..],
            "Float",
            "reml_std_math_cos_f64_v1",
        ),
        (
            BuiltinCallKind::MathExp,
            &[4][..],
            "Float",
            "reml_std_math_exp_f64_v1",
        ),
        (
            BuiltinCallKind::MathLog,
            &[4, 4][..],
            "Result<Float, DomainError>",
            "reml_std_math_log_f64_v1",
        ),
        (
            BuiltinCallKind::MathMax,
            &[1, 2][..],
            "Int",
            "reml_std_math_max_i64_v1",
        ),
        (
            BuiltinCallKind::MathMin,
            &[3, 3][..],
            "UInt",
            "reml_std_math_min_u64_v1",
        ),
        (
            BuiltinCallKind::MathPow,
            &[4, 4][..],
            "Float",
            "reml_std_math_pow_f64_v1",
        ),
        (
            BuiltinCallKind::MathSaturatingAdd,
            &[1, 2][..],
            "Int",
            "reml_std_math_saturating_add_i64_v1",
        ),
        (
            BuiltinCallKind::MathSign,
            &[4][..],
            "Ordering",
            "reml_std_math_sign_f64_v1",
        ),
        (
            BuiltinCallKind::MathSin,
            &[4][..],
            "Float",
            "reml_std_math_sin_f64_v1",
        ),
        (
            BuiltinCallKind::MathSqrt,
            &[4][..],
            "Result<Float, DomainError>",
            "reml_std_math_sqrt_f64_v1",
        ),
        (
            BuiltinCallKind::MathTan,
            &[4][..],
            "Float",
            "reml_std_math_tan_f64_v1",
        ),
        (
            BuiltinCallKind::MathWrappingAdd,
            &[1, 2][..],
            "Int",
            "reml_std_math_wrapping_add_i64_v1",
        ),
    ] {
        let (_codegen, mut builder) = test_builder();
        let emitted =
            emit_portable_math_call(kind, args, &expr_map, &mut builder, Some(result_hint))
                .expect("portable math lowering");
        assert!(format!("{:?}", emitted.instrs).contains(symbol));
    }
    let (_codegen, mut builder) = test_builder();
    let unsigned = emit_portable_math_call(
        BuiltinCallKind::MathCheckedSub,
        &[3, 3],
        &expr_map,
        &mut builder,
        Some("Option<UInt>"),
    )
    .expect("unsigned lowering");
    assert!(format!("{:?}", unsigned.instrs).contains("reml_std_math_checked_sub_u64_v1"));
}
