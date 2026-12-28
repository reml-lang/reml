//! Tests core output, rejected inputs, and boundaries.
use super::*;

#[test]
fn schema_diff_fields_use_their_generic_record_layout() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let builder = LlvmBuilder::new(&shared, "schema_diff_fields");

    assert_eq!(
        builder.record_field_index("Field<Json>", "description"),
        Some(1)
    );
    assert_eq!(
        builder.record_field_index("FieldChange<Json>", "current"),
        Some(1)
    );
    assert_eq!(builder.record_field_index("Field<Json>", "unknown"), None);
}

#[test]
fn never_call_propagates_panic_without_returning_a_value_to_the_caller() {
    let target = TargetMachineBuilder::new().build();
    let mut codegen = CodegenContext::new(target, Vec::new());
    let expr = |id, ty: &str, kind| MirExpr {
        id,
        span: None,
        ty: ty.into(),
        std_api_id: None,
        runtime_call_id: None,
        kind,
    };
    let stop = MirFunction::new("stop", "ccc")
        .with_return(RemlType::Unit)
        .with_exprs(
            Some(0),
            vec![expr(0, "Never", MirExprKind::Panic { argument: None })],
        );
    let main = MirFunction::new("main", "ccc")
        .with_return(RemlType::I64)
        .with_exprs(
            Some(1),
            vec![
                expr(
                    0,
                    "() -> Never",
                    MirExprKind::Identifier {
                        summary: "stop".into(),
                    },
                ),
                expr(
                    1,
                    "Never",
                    MirExprKind::Call {
                        callee: 0,
                        args: Vec::new(),
                    },
                ),
            ],
        );
    let functions = [stop, main];
    codegen.preload_function_names(&functions);
    codegen.preload_function_return_types(&functions);
    let ir = codegen.emit_function(&functions[1]).llvm_ir;
    assert!(ir.contains("call ptr @stop()"), "{ir}");
    assert!(ir.contains("ret i64 zeroinitializer"), "{ir}");
    assert!(ir.contains("unreachable"), "{ir}");
    assert!(!ir.contains("ret ptr"), "{ir}");
}

#[test]
fn expression_body_retains_a_borrowed_duration_before_returning_it() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let mut function = MirFunction::new("pass", "ccc")
        .with_param_named(Some("value".into()), RemlType::Pointer)
        .with_return(RemlType::Pointer)
        .with_exprs(
            Some(0),
            vec![MirExpr {
                id: 0,
                span: None,
                ty: "Duration".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: r#"{"name":"value"}"#.into(),
                },
            }],
        );
    function.param_type_tokens = vec!["Duration".into()];
    let ir = codegen.emit_function(&function).llvm_ir;
    assert!(ir.contains("call void @inc_ref(ptr %value)"), "{ir}");
    assert!(ir.contains("ret ptr %value"), "{ir}");
}

#[test]
fn windows_msvc_keeps_private_function_definitions_local_to_the_object() {
    let target = TargetMachineBuilder::new()
        .with_triple(Triple::WindowsMSVC)
        .build();
    let mut codegen = CodegenContext::new(target, Vec::new());
    let source_function = |name| {
        MirFunction::new(name, "ccc")
            .with_return(RemlType::I64)
            .with_exprs(
                Some(0),
                vec![MirExpr {
                    id: 0,
                    span: None,
                    ty: "Int64".into(),
                    std_api_id: None,
                    runtime_call_id: None,
                    kind: MirExprKind::Literal {
                        summary: r#"{"kind":"int","raw":"42"}"#.into(),
                    },
                }],
            )
    };
    let private = source_function("shutdown");
    let mut public = source_function("published");
    public.is_public = true;
    let main = source_function("main");
    for function in [&private, &public, &main] {
        codegen.emit_function(function);
    }
    let ir = codegen.finish_module("windows_visibility");
    let rendered = ir
        .functions
        .iter()
        .map(|function| function.llvm_ir.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("define internal i64 @shutdown("));
    assert!(rendered.contains("define i64 @published("));
    assert!(rendered.contains("define i64 @__reml_main("));
}

#[test]
fn float32_comparison_extends_operands_and_lowers_to_fcmp() {
    let (_codegen, mut builder) = test_builder();
    let left = MirExpr {
        id: 0,
        span: None,
        ty: "Float32".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"float","raw":"1.5"}"#.into(),
        },
    };
    let right = MirExpr {
        id: 1,
        span: None,
        ty: "Float32".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"float","raw":"1.5"}"#.into(),
        },
    };
    let compare = MirExpr {
        id: 2,
        span: None,
        ty: "Bool".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Binary {
            operator: "==".into(),
            left: 0,
            right: 1,
        },
    };
    let expr_map = HashMap::from([(0usize, &left), (1, &right), (2, &compare)]);

    let (_, instrs) = emit_bool_expr(2, &expr_map, &mut builder);
    let rendered = format!("{instrs:?}");
    assert!(rendered.contains("fpext float 1.5 to double"));
    assert!(rendered.contains("Fcmp"));
    assert!(rendered.contains("pred: \"oeq\""));
    assert!(!rendered.contains("Icmp"));
}

#[test]
fn boolean_and_evaluates_the_rhs_only_on_the_selected_branch() {
    let (_codegen, mut builder) = test_builder();
    let left = MirExpr {
        id: 0,
        span: None,
        ty: "Bool".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"bool","value":false}"#.into(),
        },
    };
    let rhs_left = MirExpr {
        id: 1,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"int","raw":"1"}"#.into(),
        },
    };
    let rhs_right = MirExpr {
        id: 2,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"int","raw":"1"}"#.into(),
        },
    };
    let right = MirExpr {
        id: 3,
        span: None,
        ty: "Bool".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Binary {
            operator: "==".into(),
            left: 1,
            right: 2,
        },
    };
    let and = MirExpr {
        id: 4,
        span: None,
        ty: "Bool".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Binary {
            operator: "&&".into(),
            left: 0,
            right: 3,
        },
    };
    let expr_map = HashMap::from([
        (0usize, &left),
        (1, &rhs_left),
        (2, &rhs_right),
        (3, &right),
        (4, &and),
    ]);

    let (_, instrs) = emit_bool_expr(4, &expr_map, &mut builder);
    let rendered = instrs.iter().map(LlvmInstr::describe).collect::<Vec<_>>();
    let branch = rendered
        .iter()
        .position(|line| line.starts_with("br i1 false"))
        .expect("short-circuit branch");
    let rhs_compare = rendered
        .iter()
        .position(|line| line.contains("icmp eq"))
        .unwrap_or_else(|| panic!("right-hand comparison: {rendered:?}"));
    assert!(branch < rhs_compare, "{rendered:?}");
    assert!(rendered.iter().all(|line| !line.contains(" = and i1 ")));
}

#[test]
fn memory_layout_query_is_target_aware_and_returns_memory_size_carrier() {
    use crate::TypeMappingContext;
    use reml_contracts::target_layout::MemoryLayoutQuery;

    let (_codegen, mut native) = test_builder();
    assert_eq!(
        memory_layout_query_value("type(MemoryLayout<Int>)::size", &native),
        Some(8)
    );
    assert_eq!(
        memory_layout_query_value("type(MemoryLayout<Float32>)::alignment", &native),
        Some(4)
    );

    let codegen = CodegenContext::new(
        TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build(),
        Vec::new(),
    );
    let shared = codegen.llvm_shared_context();
    let mut wasm = LlvmBuilder::new(&shared, "layout_query");
    assert_eq!(
        memory_layout_query_value("type(MemoryLayout<RawPointer>)::size", &wasm),
        Some(4)
    );
    assert_eq!(
        memory_layout_query_value("type(MemoryLayout<Int>)::stride", &wasm),
        Some(8)
    );
    let summary = serde_json::json!({"name": "type(MemoryLayout<RawPointer>)::size"}).to_string();
    let native_value =
        super::super::value::identifier::emit(&summary, "MemorySize", None, &mut native);
    let wasm_value = super::super::value::identifier::emit(&summary, "MemorySize", None, &mut wasm);
    assert_eq!(
        (native_value.ty.as_str(), native_value.operand.as_str()),
        ("i64", "8")
    );
    assert_eq!(
        (wasm_value.ty.as_str(), wasm_value.operand.as_str()),
        ("i32", "4")
    );

    for triple in [Triple::AppleDarwinArm64, Triple::Wasm32UnknownUnknown] {
        let target = TargetMachineBuilder::for_triple(triple).build();
        let physical = target.physical_layout_artifact("a".repeat(64)).unwrap();
        let mapping = TypeMappingContext::new(target.data_layout);
        let projection = mapping.layout_projection_artifact(&physical).unwrap();
        for ty in ["Int64", "Float32", "RawPointer", "Str", "MemorySize"] {
            let layout = projection
                .layouts
                .iter()
                .find(|layout| layout.type_identity == ty)
                .unwrap();
            for (item, expected) in [
                ("size", layout.size),
                ("alignment", layout.alignment),
                ("stride", layout.stride),
            ] {
                let identifier = format!("type(MemoryLayout<{ty}>)::{item}");
                let query = MemoryLayoutQuery::parse(&identifier).unwrap();
                assert_eq!(
                    super::super::evaluate_memory_layout_query(&mapping, query),
                    Some(expected),
                    "{triple:?} {identifier}"
                );
            }
        }
    }
}

#[test]
fn native_function_values_check_arity_and_explicit_abi() {
    let (_, builder) = test_builder();
    assert_eq!(
        super::super::native_function_arity("() -> TextDecodeOptions"),
        Some(0)
    );
    assert_eq!(
        super::super::native_function_arity("(Reader, {a: Int, f: (Int, Str) -> Str}) -> Str"),
        Some(2)
    );
    assert_eq!(
        super::super::native_function_arity("TextDecodeOptions"),
        None
    );
    assert_eq!(
        super::super::native_closure_signature("reml_std_io_decode_stream", &builder),
        Some((
            vec![builder.pointer_type(), builder.pointer_type()],
            builder.pointer_type()
        ))
    );
    assert_eq!(
        super::super::native_closure_signature("reml_std_io_encode_stream", &builder),
        Some((
            vec![
                builder.pointer_type(),
                builder.string_type(),
                builder.pointer_type()
            ],
            builder.pointer_type()
        ))
    );
    assert_eq!(
        super::super::native_closure_signature("reml_std_io_open", &builder),
        Some((vec![builder.pointer_type()], builder.pointer_type()))
    );
    assert_eq!(
        super::super::native_closure_signature("reml_std_io_create", &builder),
        Some((
            vec![builder.pointer_type(), builder.pointer_type()],
            builder.pointer_type()
        ))
    );
    assert_eq!(
        super::super::native_closure_signature("reml_std_io_log_io", &builder),
        Some((
            vec![
                builder.string_type(),
                builder.pointer_type(),
                builder.pointer_type(),
                builder.pointer_type()
            ],
            builder.pointer_type()
        ))
    );
    assert!(super::super::native_closure_signature("missing_provider", &builder).is_none());
    assert!(
        super::super::native_closure_signature("std_u002Emath_u002Ehistogram", &builder).is_none()
    );
}

#[test]
fn first_encode_values_use_the_explicit_boxed_value_abi() {
    let (_, builder) = test_builder();
    for (symbol, arity) in [
        ("reml_std_encode_json_array_v1", 1),
        ("reml_std_encode_json_bool_v1", 1),
        ("reml_std_encode_json_null_v1", 0),
        ("reml_std_encode_json_number_v1", 1),
        ("reml_std_encode_json_object_v1", 1),
        ("reml_std_encode_json_string_v1", 1),
        ("reml_std_encode_manifest_declared_effects_v1", 2),
        ("reml_std_encode_manifest_iter_dsl_v1", 1),
        ("reml_std_encode_manifest_load_manifest_v1", 1),
        ("reml_std_encode_manifest_update_dsl_signature_v1", 3),
        ("reml_std_encode_manifest_validate_manifest_v1", 1),
        ("reml_std_encode_schema_apply_patch_v1", 2),
        ("reml_std_encode_schema_as_metric_v1", 1),
        ("reml_std_encode_schema_auto_fix_quality_issues_v1", 2),
        ("reml_std_encode_schema_auto_version_schema_v2", 2),
        ("reml_std_encode_schema_check_compatibility_v2", 2),
        ("reml_std_encode_schema_combine_patches_v1", 2),
        ("reml_std_encode_schema_merge_patches_v1", 2),
        ("reml_std_encode_schema_diff_v1", 2),
        ("reml_std_encode_schema_identity_patch_v1", 0),
        ("reml_std_encode_schema_infer_schema_v1", 1),
        ("reml_std_encode_schema_intersect_schemas_v1", 1),
        ("reml_std_encode_schema_map_schema_v1", 3),
        ("reml_std_encode_schema_prepare_mapping_v1", 6),
        ("reml_std_encode_schema_apply_mapping_v1", 2),
        ("reml_std_encode_schema_merge_stats_v1", 2),
        ("reml_std_encode_schema_plan_v1", 2),
        ("reml_std_encode_schema_project_schema_v1", 2),
        ("reml_std_encode_schema_replace_field_type_v1", 2),
        ("reml_std_encode_schema_schema_v1", 2),
        ("reml_std_encode_schema_set_description_v1", 2),
        ("reml_std_encode_schema_set_required_v1", 2),
        ("reml_std_encode_schema_transform_data_v2", 3),
        ("reml_std_encode_schema_union_schemas_v1", 1),
        ("reml_std_encode_schema_update_stats_v1", 2),
    ] {
        assert_eq!(
            super::super::native_closure_signature(symbol, &builder),
            Some((vec![builder.pointer_type(); arity], builder.pointer_type())),
            "{symbol}"
        );
    }
}

#[test]
fn channel_send_passes_scalar_and_string_values_as_boxed_pointers() {
    for (ty, summary, box_symbol) in [
        (
            "i64",
            r#"{"kind":"int","raw":"41","value":41,"base":"base10"}"#,
            "reml_box_i64_shared",
        ),
        ("Bool", r#"{"kind":"bool","value":true}"#, "reml_box_bool"),
        (
            "Str",
            r#"{"kind":"string","string_kind":"normal","value":"hello"}"#,
            "reml_box_string",
        ),
    ] {
        let (_codegen, mut builder) = test_builder();
        builder.register_param("sender".into(), "ptr".into());
        let expressions = [
            MirExpr {
                id: 0,
                span: None,
                ty: "Unknown".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "reml_std_concurrency_channel_try_send".into(),
                },
            },
            MirExpr {
                id: 1,
                span: None,
                ty: format!("Sender<{ty}>").into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "sender".into(),
                },
            },
            MirExpr {
                id: 2,
                span: None,
                ty: ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: summary.into(),
                },
            },
            MirExpr {
                id: 3,
                span: None,
                ty: format!("Result<Unit,TrySendError<{ty}>>").into(),
                std_api_id: StdApiId::from_canonical_path("std.concurrency.channel.try_send")
                    .into(),
                runtime_call_id: None,
                kind: MirExprKind::Call {
                    callee: 0,
                    args: vec![1, 2],
                },
            },
        ];
        let expressions = expressions.iter().map(|value| (value.id, value)).collect();
        let emitted = emit_value_expr(3, &expressions, &mut builder);
        let instructions: Vec<_> = emitted
            .instrs
            .iter()
            .map(|instruction| match instruction {
                LlvmInstr::Located { instr, .. } => instr.as_ref(),
                instruction => instruction,
            })
            .collect();
        assert!(
            instructions.iter().any(|instr| matches!(instr,
            LlvmInstr::Call { callee, .. } if callee == &format!("@{box_symbol}"))),
            "{ty}: {:?}",
            emitted.instrs
        );
        assert!(
            instructions.iter().any(|instr| matches!(instr,
            LlvmInstr::Call { callee, args, .. }
                if callee == "@reml_std_concurrency_channel_try_send"
                    && args.len() == 2 && args.iter().all(|(ty, _)| ty == "ptr"))),
            "{ty}: {:?}",
            emitted.instrs
        );
    }
}

#[test]
fn direct_native_boundary_plan_checks_logical_signature_and_explicit_pointer_abi() {
    use super::super::RecordBoundaryConversion as Plan;
    let clipboard =
        super::super::native_record_boundary_plan("reml_profile_gui_clipboard_v1").unwrap();
    assert_eq!(clipboard.parameters, vec![None]);
    assert_eq!(
        clipboard.result,
        Some(Plan::Result {
            ok: None,
            err: Some(Box::new(Plan::Record("AvailabilityError".into()))),
        })
    );

    let metadata = super::super::native_record_boundary_plan("reml_std_io_metadata").unwrap();
    assert_eq!(metadata.parameters, vec![None]);
    assert_eq!(
        metadata.result,
        Some(Plan::Result {
            ok: Some(Box::new(Plan::Record("FileMetadata".into()))),
            err: Some(Box::new(Plan::Record("IoError".into()))),
        })
    );

    let decode = super::super::native_record_boundary_plan("reml_std_io_decode_stream").unwrap();
    assert_eq!(
        decode.parameters[1],
        Some(Plan::Record("TextDecodeOptions".into()))
    );
    assert!(matches!(
        decode.result,
        Some(Plan::Result {
            ok: None,
            err: Some(_)
        })
    ));

    let tcp = super::super::native_record_boundary_plan("reml_profile_net_tcp_connect_v2").unwrap();
    assert_eq!(
        tcp.parameters,
        vec![None, Some(Plan::Record("ConnectOptions".into()))]
    );
    assert_eq!(tcp.result, None);

    let send = super::super::native_record_boundary_plan("reml_official_net_http_send_v2").unwrap();
    assert_eq!(
        send.parameters,
        vec![
            None,
            Some(Plan::Record("Request".into())),
            Some(Plan::Record("RequestOptions".into()))
        ]
    );

    let official_parse =
        super::super::native_record_boundary_plan("reml_official_time_parse_rfc3339_v1").unwrap();
    assert_eq!(
        official_parse.result,
        Some(Plan::Result {
            ok: Some(Box::new(Plan::OfficialTimeRecord("OffsetDateTime".into()))),
            err: Some(Box::new(Plan::OfficialTimeRecord(
                "DateTimeParseError".into()
            ))),
        })
    );

    let official_local =
        super::super::native_record_boundary_plan("reml_official_time_local_datetime_v1").unwrap();
    assert_eq!(
        official_local.result,
        Some(Plan::Result {
            ok: Some(Box::new(Plan::OfficialTimeRecord("LocalDateTime".into()))),
            err: Some(Box::new(Plan::OfficialTimeRecord("LocalTimeError".into()))),
        })
    );
    let official_resolve =
        super::super::native_record_boundary_plan("reml_official_time_resolve_local_v1").unwrap();
    assert_eq!(
        official_resolve.parameters[0],
        Some(Plan::OfficialTimeRecord("LocalDateTime".into()))
    );

    let doctest =
        super::super::native_record_boundary_plan("reml_official_testing_doctest_run_v1").unwrap();
    assert_eq!(
        doctest.parameters,
        vec![
            Some(Plan::List(Box::new(Plan::Record("DocTest".into())))),
            Some(Plan::Record("official.testing.TestOptions".into())),
        ]
    );
    assert_eq!(
        doctest.result,
        Some(Plan::Record("official.testing.TestReport".into()))
    );

    let collect =
        super::super::native_record_boundary_plan("reml_std_collections_iter_collect_list")
            .unwrap();
    assert!(matches!(
        collect.result,
        Some(Plan::Result {
            ok: Some(_),
            err: Some(_)
        })
    ));
    assert_eq!(
        Plan::for_boundary_type(
            "{body: Bytes, headers: Map<Str, Str>, method: HttpMethod, url: Url}"
        ),
        Some(Plan::Record("Request".into()))
    );
    assert_eq!(
        Plan::for_boundary_type(
            "{body: Str, headers: Map<Str, Str>, method: HttpMethod, url: Url}"
        ),
        None,
        "同じfield名でも型が違う構造recordをnominal Requestと推測しない"
    );

    assert_eq!(
        Plan::for_boundary_type("UrlParts"),
        Some(Plan::Record("UrlParts".into())),
        "custom schemeのUrl.build引数はMIR実型から境界変換する"
    );
    assert_eq!(
        Plan::for_boundary_type("Result<Url, UrlError>"),
        Some(Plan::Result {
            ok: None,
            err: Some(Box::new(Plan::Record("UrlError".into())))
        }),
        "custom schemeの結果もMIR実型から変換し、foreign-owner Urlはrecordへ再解釈しない"
    );
    assert_eq!(
        Plan::for_boundary_type(
            "{default_headers: Map<Str, Str>, max_redirects: i64, timeout_ms: Option<i64>}"
        ),
        Some(Plan::Record("ClientConfig".into())),
        "MIR scalar語彙を公開primitiveへ正規化してClientConfig境界を解決する"
    );
    let contract = reml_contracts::stdlib::v3::authored_contract();
    let mut planned = contract
        .artifact_abis
        .iter()
        .flat_map(|abi| abi.providers.iter())
        .filter_map(|provider| {
            super::super::native_record_boundary_plan(&provider.symbol)
                .map(|_| provider.symbol.as_str())
        })
        .collect::<Vec<_>>();
    planned.sort_unstable();
    planned.dedup();
    assert!(planned.len() >= 23, "{planned:#?}");
    assert!(super::super::native_record_boundary_plan("missing_provider").is_none());
}

#[test]
fn official_text_compile_lowers_boxed_string_and_reorders_template_limits() {
    let (codegen, mut builder) = test_builder();
    builder.register_param("limits".into(), "ptr".into());
    let identifier = |summary: &str| MirExprKind::Identifier {
        summary: summary.into(),
    };
    let expr = |id, ty: &str, kind| MirExpr {
        id,
        span: None,
        ty: ty.into(),
        std_api_id: None,
        runtime_call_id: None,
        kind,
    };
    let expressions = [
        expr(
            0,
            "(Str, TemplateLimits) -> Result<Template, TemplateError>",
            identifier("official.text.template.compile"),
        ),
        expr(
            1,
            "Str",
            MirExprKind::Literal {
                summary: r#"{"kind":"string","string_kind":"normal","value":"hello"}"#.into(),
            },
        ),
        expr(2, "TemplateLimits", identifier("limits")),
        expr(
            3,
            "Result<Template, TemplateError>",
            MirExprKind::Call {
                callee: 0,
                args: vec![1, 2],
            },
        ),
    ];
    let expr_map = expressions.iter().map(|value| (value.id, value)).collect();
    let emitted = emit_value_expr(3, &expr_map, &mut builder);
    let instructions = format!("{:?}", emitted.instrs);
    assert!(instructions.contains("reml_box_string"), "{instructions}");
    assert!(
        instructions.contains("record ABI conversion TemplateLimits to_native=true"),
        "{instructions}"
    );
    assert!(
        emitted.instrs.iter().any(|instruction| {
            let instruction = match instruction {
                LlvmInstr::Located { instr, .. } => instr.as_ref(),
                instruction => instruction,
            };
            matches!(instruction, LlvmInstr::Call { callee, args, .. }
            if callee == "@reml_official_text_template_compile_v1"
                && args.len() == 2 && args.iter().all(|(ty, _)| ty == "ptr"))
        }),
        "{instructions}"
    );
    assert!(diagnostic_codes(codegen).is_empty());
}

#[test]
fn cloned_builders_emit_the_io_boundary_helper_only_once() {
    let (mut codegen, mut first) = test_builder();
    let mut second = first.clone();
    super::super::emit_native_callback_layout("%closure", None, Some("IoError"), false, &mut first);
    super::super::emit_native_callback_layout(
        "%closure",
        None,
        Some("IoError"),
        false,
        &mut second,
    );
    codegen.drain_inline_lambda_functions();
    let module = codegen.finish_module("io_boundary_unique");
    let names: std::collections::HashSet<_> =
        module.llvm_functions.iter().map(|f| &f.name).collect();
    assert_eq!(names.len(), module.llvm_functions.len());
    // Emit one fixed closure adapter for `std.errors.diagnostic.from_error` per module.
    assert_eq!(names.len(), 5);
    let layouts = super::super::collect_stdlib_record_layouts();
    assert_eq!(
        layouts["IoError"],
        [
            "capability",
            "kind",
            "message",
            "operation",
            "path",
            "read_exact_eof",
        ]
    );
    assert_eq!(layouts["Diagnostic"][0], "audit");
    assert_eq!(layouts["Diagnostic"][11], "message");
    assert_eq!(layouts["Diagnostic"].len(), 23);
}

#[test]
fn call_signatures_and_local_bindings_prefer_canonical_type_names_over_structural_types() {
    let (_codegen, mut builder) = test_builder();
    let callee = MirExpr {
        id: 1,
        span: None,
        ty: "(Str) -> Result<Url, UrlError>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "Url.parse".into(),
        },
    };
    let call = MirExpr {
        id: 2,
        span: None,
        ty: "Result<Record<Str, Str>, Record<Str, Str>>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 1,
            args: Vec::new(),
        },
    };
    let identifier = MirExpr {
        id: 3,
        span: None,
        ty: "Record<Str, Str>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "url".into(),
        },
    };
    let exprs = HashMap::from([(1, &callee), (2, &call), (3, &identifier)]);

    assert_eq!(
        infer_expr_source_type(2, &exprs, &builder).as_deref(),
        Some("Result<Url, UrlError>")
    );

    builder.bind_local(
        "url".into(),
        LocalBinding {
            ptr: "%url.addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Url".into()),
            is_parse_parser: false,
        },
    );
    assert_eq!(
        infer_expr_source_type(3, &exprs, &builder).as_deref(),
        Some("Url")
    );
}

#[test]
fn canonical_datagram_lowers_peer_access_to_record_index_one() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "datagram_field_test");
    builder.bind_local(
        "datagram".into(),
        LocalBinding {
            ptr: "%datagram.addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Datagram".into()),
            is_parse_parser: false,
        },
    );
    let identifier = MirExpr {
        id: 1,
        span: None,
        ty: "Record<Bytes, Record<Str, i64>>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "datagram".into(),
        },
    };
    let field = MirExpr {
        id: 2,
        span: None,
        ty: "Record<Str, i64>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 1,
            field: "peer".into(),
        },
    };
    let exprs = HashMap::from([(1, &identifier), (2, &field)]);

    let emitted = emit_value_expr(2, &exprs, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("record_field_access %load"));
    assert!(rendered.contains("i64 1"));
    assert!(!rendered.contains("@reml_field_access"));
}

#[test]
fn qualified_shutdown_mode_constructor_lowers_to_a_fixed_tag() {
    let (_codegen, mut builder) = test_builder();
    let owner = MirExpr {
        id: 1,
        span: None,
        ty: "Unknown".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "ShutdownMode".into(),
        },
    };
    let write = MirExpr {
        id: 2,
        span: None,
        ty: "ShutdownMode".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 1,
            field: "Write".into(),
        },
    };
    let exprs = HashMap::from([(1, &owner), (2, &write)]);

    let emitted = emit_value_expr(2, &exprs, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(
        rendered.contains("ShutdownMode::Write -> tag 1"),
        "{rendered}"
    );
    assert!(rendered.contains("callee: \"@reml_adt_new\""), "{rendered}");
    assert!(!rendered.contains("@reml_field_access"), "{rendered}");
    let cleanup = release_borrowed_call_temporary(2, &emitted.operand, &exprs, &mut builder);
    let cleanup_rendered = format!("{cleanup:?}");
    assert!(cleanup_rendered.contains("@dec_ref"), "{cleanup_rendered}");

    let dotted = MirExpr {
        id: 3,
        span: None,
        ty: "ShutdownMode".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "ShutdownMode.Write".into(),
        },
    };
    let dotted_exprs = HashMap::from([(3, &dotted)]);
    let dotted_emitted = emit_value_expr(3, &dotted_exprs, &mut builder);
    let dotted_rendered = format!("{:?}", dotted_emitted.instrs);
    assert!(
        dotted_rendered.contains("ShutdownMode::Write -> tag 1"),
        "{dotted_rendered}"
    );
    assert!(
        dotted_rendered.contains("callee: \"@reml_adt_new\""),
        "{dotted_rendered}"
    );
}

#[test]
fn borrowed_temporaries_of_immediate_standard_enums_release_their_heap_representation() {
    let (_codegen, mut builder) = test_builder();
    let owner = MirExpr {
        id: 1,
        span: None,
        ty: "Unknown".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "StandardStream".into(),
        },
    };
    let stdout = MirExpr {
        id: 2,
        span: None,
        ty: "StandardStream".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 1,
            field: "Stdout".into(),
        },
    };
    let exprs = HashMap::from([(1, &owner), (2, &stdout)]);

    let emitted = emit_value_expr(2, &exprs, &mut builder);
    assert!(
        format!("{:?}", emitted.instrs).contains("@reml_adt_new"),
        "{:?}",
        emitted.instrs
    );
    let cleanup = release_borrowed_call_temporary(2, &emitted.operand, &exprs, &mut builder);
    assert!(format!("{cleanup:?}").contains("@dec_ref"), "{cleanup:?}");
}

#[test]
fn typed_arc_bindings_move_fresh_values_retain_copies_and_release_both_owners() {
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
        Some("ParseLimits"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%fresh".into(),
        "ptr".into(),
        Some("ParseLimits"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("parse_limits_retain_v1"));
    assert_eq!(
        format!("{retained:?}")
            .matches("parse_limits_retain_v1")
            .count(),
        1
    );
    assert_eq!(
        format!("{released:?}")
            .matches("parse_limits_release_v1")
            .count(),
        2
    );
}

#[test]
fn encode_schema_patch_bindings_emit_dedicated_retain_and_release_calls() {
    for (source_ty, retain_symbol, release_symbol) in [
        (
            "Schema<Json>",
            "reml_std_encode_schema_retain_v1",
            "reml_std_encode_schema_release_v1",
        ),
        (
            "Patch<Json>",
            "reml_std_encode_patch_retain_v1",
            "reml_std_encode_patch_release_v1",
        ),
        (
            "SchemaRecord<Json>",
            "reml_std_encode_schema_retain_v1",
            "reml_std_encode_schema_release_v1",
        ),
        (
            "ColumnStats",
            "reml_std_encode_column_stats_retain_v1",
            "reml_std_encode_column_stats_release_v1",
        ),
    ] {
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
        assert!(!format!("{moved:?}").contains(retain_symbol), "{source_ty}");
        assert_eq!(format!("{retained:?}").matches(retain_symbol).count(), 1);
        assert_eq!(format!("{released:?}").matches(release_symbol).count(), 2);
    }
}

#[test]
fn rebinding_a_continuation_transfers_release_responsibility_without_retaining() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "continuation".into(),
        LocalBinding {
            ptr: "%continuation_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Continuation<Int>".into()),
            is_parse_parser: false,
        },
    );
    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "Continuation<Int>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "continuation".into(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    assert!(!prepare_binding_ownership(
        1,
        Some("Continuation<Int>"),
        &expr_map,
        &mut builder,
        &mut Vec::new(),
    ));
    assert!(builder.is_moved_unique_local("continuation"));

    let moved = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "next".into(),
        },
    };
    let binding = bind_pattern_operand(
        &moved,
        "%continuation".into(),
        "ptr".into(),
        Some("Continuation<Int>"),
        false,
        &mut builder,
    );
    assert!(!format!("{binding:?}").contains("retain"));
    let releases = emit_current_scope_managed_releases(None, &mut builder);
    assert_eq!(
        format!("{releases:?}")
            .matches("reml_std_parse_stream_continuation_drop_v1")
            .count(),
        1
    );

    let used_after_move = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(used_after_move.operand, "null");
    assert!(format!("{:?}", used_after_move.instrs).contains("use-after-move rejected"));
}

#[test]
fn rebinding_an_actor_system_transfers_versioned_drop_responsibility_without_retaining() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "system".into(),
        LocalBinding {
            ptr: "%system_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("ActorSystem".into()),
            is_parse_parser: false,
        },
    );
    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "ActorSystem".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "system".into(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    assert!(!prepare_binding_ownership(
        1,
        Some("ActorSystem"),
        &expr_map,
        &mut builder,
        &mut Vec::new(),
    ));
    assert!(builder.is_moved_unique_local("system"));

    let moved = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "next_system".into(),
        },
    };
    let binding = bind_pattern_operand(
        &moved,
        "%system".into(),
        "ptr".into(),
        Some("ActorSystem"),
        false,
        &mut builder,
    );
    assert!(!format!("{binding:?}").contains("retain"));
    let releases = emit_current_scope_managed_releases(None, &mut builder);
    assert_eq!(
        format!("{releases:?}")
            .matches("reml_std_concurrency_actor_system_drop_v1")
            .count(),
        1
    );

    let used_after_move = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(used_after_move.operand, "null");
    assert!(format!("{:?}", used_after_move.instrs).contains("use-after-move rejected"));
}

#[test]
fn rebinding_a_process_handle_transfers_scope_drop_responsibility_without_retaining() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "process".into(),
        LocalBinding {
            ptr: "%process_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("ProcessHandle".into()),
            is_parse_parser: false,
        },
    );
    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "ProcessHandle".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "process".into(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    assert!(!prepare_binding_ownership(
        1,
        Some("ProcessHandle"),
        &expr_map,
        &mut builder,
        &mut Vec::new(),
    ));
    assert!(builder.is_moved_unique_local("process"));

    let moved = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "next_process".into(),
        },
    };
    let binding = bind_pattern_operand(
        &moved,
        "%process".into(),
        "ptr".into(),
        Some("ProcessHandle"),
        false,
        &mut builder,
    );
    assert!(!format!("{binding:?}").contains("retain"));
    let releases = emit_current_scope_managed_releases(None, &mut builder);
    assert_eq!(
        format!("{releases:?}")
            .matches("reml_std_platform_process_handle_drop_v1")
            .count(),
        1
    );

    let used_after_move = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(used_after_move.operand, "null");
    assert!(format!("{:?}", used_after_move.instrs).contains("use-after-move rejected"));
}

#[test]
fn rebinding_a_file_handle_transfers_scope_drop_responsibility_without_retaining() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "file".into(),
        LocalBinding {
            ptr: "%file_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("File".into()),
            is_parse_parser: false,
        },
    );
    let mut borrowed = Vec::new();
    assert!(!builder.relinquish_unique_local("file", &mut borrowed));
    assert!(borrowed.is_empty());
    super::super::effect_defer::register_io_owner("%file_addr", &mut builder, &mut Vec::new());
    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "File".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "file".into(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let mut transfer = Vec::new();
    assert!(!prepare_binding_ownership(
        1,
        Some("File"),
        &expr_map,
        &mut builder,
        &mut transfer,
    ));
    assert!(matches!(
        transfer.as_slice(),
        [LlvmInstr::Store { ptr, value, .. }] if ptr == "%file_addr" && value == "null"
    ));

    let moved = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "next_file".into(),
        },
    };
    let binding = bind_pattern_operand(
        &moved,
        "%file".into(),
        "ptr".into(),
        Some("File"),
        false,
        &mut builder,
    );
    assert!(binding.iter().all(|instr| !matches!(
        instr,
        LlvmInstr::Call { callee, .. } if callee != "@reml_effect_defer_push"
    )));
    let next_slot = builder.resolve_local("next_file").unwrap().ptr;
    let releases = emit_current_scope_managed_releases(None, &mut builder);
    let released_slots: Vec<_> = releases
        .iter()
        .filter_map(|instr| match instr {
            LlvmInstr::Call { callee, args, .. }
                if callee == "@reml_effect_release_owner_slot_v1" =>
            {
                Some(args[0].1.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(released_slots, [next_slot.as_str(), "%file_addr"]);
}

#[test]
fn rebinding_channel_metrics_handles_transfers_subscription_drop_responsibility() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "metrics".into(),
        LocalBinding {
            ptr: "%metrics_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("ChannelMetricsHandle".into()),
            is_parse_parser: false,
        },
    );
    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "ChannelMetricsHandle".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "metrics".into(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    assert!(!prepare_binding_ownership(
        1,
        Some("ChannelMetricsHandle"),
        &expr_map,
        &mut builder,
        &mut Vec::new(),
    ));
    assert!(builder.is_moved_unique_local("metrics"));

    let moved = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "next_metrics".into(),
        },
    };
    let binding = bind_pattern_operand(
        &moved,
        "%metrics".into(),
        "ptr".into(),
        Some("ChannelMetricsHandle"),
        false,
        &mut builder,
    );
    assert!(!format!("{binding:?}").contains("retain"));
    let releases = emit_current_scope_managed_releases(None, &mut builder);
    assert_eq!(
        format!("{releases:?}")
            .matches("reml_std_concurrency_channel_metrics_drop_v1")
            .count(),
        1
    );

    let used_after_move = emit_value_expr(1, &expr_map, &mut builder);
    assert_eq!(used_after_move.operand, "null");
    assert!(format!("{:?}", used_after_move.instrs).contains("use-after-move rejected"));
}

#[test]
fn eight_managed_system_requirement_bridge_and_plugin_types_retain_and_release_by_contract() {
    let (_codegen, mut builder) = test_builder();
    let types = [
        ("CapabilityRequirementSet", "inc_ref", "dec_ref"),
        ("CapabilityRequirement", "inc_ref", "dec_ref"),
        (
            "PlatformInfo",
            "reml_std_platform_system_env_platform_info_retain_v1",
            "reml_std_platform_system_env_platform_info_release_v1",
        ),
        ("PluginInvokeError", "inc_ref", "dec_ref"),
        ("RuntimeBridgeDescriptor", "inc_ref", "dec_ref"),
        ("RuntimeBridgeError", "inc_ref", "dec_ref"),
        ("RuntimeBridgeHandle", "inc_ref", "dec_ref"),
        ("RuntimeBridgeAuditSpec", "inc_ref", "dec_ref"),
    ];
    for (index, (source_ty, retain_symbol, _)) in types.iter().enumerate() {
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("system_fifth_owner_{index}"),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("system_fifth_copy_{index}"),
            },
        };
        let operand = format!("%system_fifth_{index}");
        let moved = bind_pattern_operand(
            &original,
            operand.clone(),
            "ptr".into(),
            Some(source_ty),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            operand,
            "ptr".into(),
            Some(source_ty),
            true,
            &mut builder,
        );
        assert!(!format!("{moved:?}").contains(retain_symbol), "{source_ty}");
        assert!(
            format!("{retained:?}").contains(retain_symbol),
            "{source_ty}: {retained:?}"
        );
    }
    let released = format!(
        "{:?}",
        emit_current_scope_managed_releases(None, &mut builder)
    );
    for (source_ty, _, release_symbol) in types {
        assert!(released.contains(release_symbol), "{source_ty}: {released}");
    }
}

#[test]
fn constructor_temporary_boxes_are_released_after_retain_and_borrowed_pointers_survive() {
    for borrowed in [false, true] {
        let (_codegen, mut builder) = test_builder();
        builder.ctor_registry =
            std::rc::Rc::new(super::super::assign_ctor_tags(&BTreeSet::from([
                "Holder".to_string()
            ])));
        if borrowed {
            builder.bind_local(
                "input".into(),
                LocalBinding {
                    ptr: "%input_addr".into(),
                    value_operand: None,
                    ty: "ptr".into(),
                    source_ty: Some("TimeFormat".into()),
                    is_parse_parser: false,
                },
            );
        }
        let expressions = [
            MirExpr {
                id: 1,
                span: None,
                ty: "Unknown".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: "Holder".into(),
                },
            },
            MirExpr {
                id: 2,
                span: None,
                ty: if borrowed { "TimeFormat" } else { "Int" }.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: if borrowed {
                    MirExprKind::Identifier {
                        summary: "input".into(),
                    }
                } else {
                    MirExprKind::Literal {
                        summary: "42".into(),
                    }
                },
            },
            MirExpr {
                id: 3,
                span: None,
                ty: "Holder".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Call {
                    callee: 1,
                    args: vec![2],
                },
            },
        ];
        let expr_map = expressions.iter().map(|expr| (expr.id, expr)).collect();
        let emitted = emit_value_expr(3, &expr_map, &mut builder);
        let rendered = format!("{:?}", emitted.instrs);
        let construct = rendered.find("@Holder").expect("constructor call");
        if borrowed {
            assert!(!rendered.contains("@dec_ref"), "{rendered}");
        } else {
            let release = rendered.find("@dec_ref").expect("一時box ownerを解放する");
            assert!(construct < release, "{rendered}");
            assert!(rendered.contains("@reml_box_i64_shared"), "{rendered}");
        }
    }
}

#[test]
fn inline_time_constructors_resolve_only_canonical_qualified_names_to_contracts() {
    for (name, tag, arity) in [("Rfc3339", 0, 0), ("Unix", 1, 0), ("Custom", 2, 1)] {
        let bare = serde_json::json!({"kind":"identifier", "name":name});
        let qualified = serde_json::json!({"kind":"field_access", "target":{"kind":"identifier", "name":"TimeFormat"}, "field":name});
        assert_eq!(super::super::inline_time_constructor(&bare), None);
        assert_eq!(
            super::super::inline_time_constructor(&qualified),
            Some((tag, arity))
        );
    }
    let foreign = serde_json::json!({"kind":"field_access", "target":{"kind":"identifier", "name":"Other"}, "field":"Custom"});
    assert_eq!(super::super::inline_time_constructor(&foreign), None);
}

#[test]
fn time_constructor_tags_match_contracts_independently_of_user_adts() {
    use reml_contracts::stdlib::v3::{time_catalog_contract, SurfaceDeclaration};
    let contract = time_catalog_contract();
    let mut names = BTreeSet::from(["UserA".to_string(), "UserZ".to_string()]);
    for surface in &contract.surfaces {
        if matches!(surface.declaration, SurfaceDeclaration::Constructor(_)) {
            names.insert(surface.canonical_path.clone());
        }
    }
    let registry = super::super::assign_ctor_tags(&names);
    for surface in &contract.surfaces {
        if let SurfaceDeclaration::Constructor(declaration) = &surface.declaration {
            assert_eq!(
                registry.tag_for(&surface.canonical_path),
                declaration.explicit_tag.map(|tag| tag as i32),
                "{}",
                surface.canonical_path
            );
        }
    }
    assert_eq!(registry.tag_for("UserA"), Some(2));
    assert_eq!(registry.tag_for("UserZ"), Some(3));
    assert_eq!(
        super::super::standard_enum_ctor_tag("std.time.TimeFormat", "Custom"),
        Some(2)
    );
    assert_eq!(
        super::super::standard_enum_ctor_tag("TimeErrorKind", "Unknown"),
        None
    );
}

#[test]
fn path_constructor_tags_match_contracts_independently_of_user_adts() {
    use reml_contracts::stdlib::v3::{path_catalog_contract, SurfaceDeclaration};
    let contract = path_catalog_contract();
    let mut names = BTreeSet::from(["Aardvark".to_string(), "Zebra".to_string()]);
    for surface in &contract.surfaces {
        if surface.canonical_path.starts_with("PathErrorKind::")
            || surface.canonical_path.starts_with("PathStyle::")
        {
            names.insert(surface.canonical_path.clone());
        }
    }
    let registry = super::super::assign_ctor_tags(&names);
    for name in names.iter().filter(|name| name.contains("::")) {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| &surface.canonical_path == name)
            .unwrap();
        let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
            panic!("constructorが必要")
        };
        assert_eq!(
            registry.tag_for(name),
            declaration.explicit_tag.map(|tag| tag as i32),
            "{name}"
        );
    }
    assert_eq!(
        super::super::standard_enum_ctor_tag("PathStyle", "Windows"),
        Some(2)
    );
    assert_eq!(
        super::super::standard_enum_ctor_tag("std.path.PathErrorKind", "Empty"),
        Some(0)
    );
}

#[test]
fn normalization_form_constructor_tags_are_the_four_canonical_tags() {
    let names = BTreeSet::from([
        "Add".to_string(),
        "NormalizationForm::Nfc".to_string(),
        "NormalizationForm::Nfd".to_string(),
        "NormalizationForm::Nfkc".to_string(),
        "NormalizationForm::Nfkd".to_string(),
    ]);
    let registry = super::super::assign_ctor_tags(&names);
    assert_eq!(registry.tag_for("NormalizationForm::Nfc"), Some(0));
    assert_eq!(registry.tag_for("NormalizationForm::Nfd"), Some(1));
    assert_eq!(registry.tag_for("NormalizationForm::Nfkc"), Some(2));
    assert_eq!(registry.tag_for("NormalizationForm::Nfkd"), Some(3));
    assert_eq!(
        super::super::standard_enum_ctor_tag("NormalizationForm", "NFC"),
        Some(0)
    );
    assert_eq!(
        super::super::standard_enum_ctor_tag("std.text.NormalizationForm", "NFKD"),
        Some(3)
    );
}

#[test]
fn url_error_kind_constructor_tags_are_the_nine_canonical_tags() {
    for (constructor, tag) in [
        ("InvalidScheme", 0),
        ("InvalidHost", 1),
        ("InvalidPort", 2),
        ("InvalidPath", 3),
        ("InvalidQuery", 4),
        ("InvalidFragment", 5),
        ("MissingAuthority", 6),
        ("UnsupportedScheme", 7),
        ("InvalidEncoding", 8),
    ] {
        assert_eq!(
            super::super::standard_enum_ctor_tag("std.net.UrlErrorKind", constructor),
            Some(tag),
            "{constructor}"
        );
    }
}

#[test]
fn opaque_user_ctor_payload_does_not_reuse_same_name_from_other_arm() {
    let (_codegen, mut builder) = test_builder();
    let int_use = MirExpr {
        id: 1,
        span: None,
        ty: "Int".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "value".into(),
        },
    };
    let recursive_use = MirExpr {
        id: 2,
        span: None,
        ty: "Expr".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "value".into(),
        },
    };
    let expr_map = HashMap::from([(1, &int_use), (2, &recursive_use)]);
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "value".into(),
        },
    };

    let instrs = super::super::emit_pattern_bindings(
        &pattern,
        "%payload",
        "ptr",
        Some("__reml_opaque_user_ctor_payload"),
        "Unary.payload",
        &expr_map,
        &mut builder,
        &super::super::PatternChoices::default(),
    );
    let rendered = format!("{instrs:?}");
    assert!(!rendered.contains("reml_unbox_i64"), "{rendered}");
    assert!(rendered.contains("Store"), "{rendered}");
}

#[test]
fn half_open_range_lowers_to_owned_two_element_aggregate() {
    let (codegen, mut builder) = test_builder();
    let range = MirExpr {
        id: 1,
        span: None,
        ty: "Range<Int>".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Binary {
            operator: "..".to_string(),
            left: 2,
            right: 3,
        },
    };
    let lhs = MirExpr {
        id: 2,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "1".to_string(),
        },
    };
    let rhs = MirExpr {
        id: 3,
        span: None,
        ty: "Int".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: "4".to_string(),
        },
    };
    let expr_map = HashMap::from([(1, &range), (2, &lhs), (3, &rhs)]);
    let emitted = emit_value_expr(1, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert_eq!(emitted.ty, builder.pointer_type());
    assert!(rendered.contains("range value -> owned [start,end] aggregate"));
    assert!(rendered.contains("@reml_tuple_from"));
    assert_eq!(rendered.matches("@dec_ref").count(), 2);
    drop(builder);

    let codes = diagnostic_codes(codegen);
    assert!(
        !codes
            .iter()
            .any(|code| code == "backend.lowering.unsupported_binary_operator"),
        "Range lowering must not use recovery: {codes:?}"
    );
}

#[test]
fn function_wrappers_recover_fixed_width_scalars_from_boxed_carriers() {
    let mut function = MirFunction::new("fixed_width", "ccc");
    function.params = vec![RemlType::Pointer, RemlType::Pointer, RemlType::Pointer];
    function.param_type_tokens = vec!["Int8".into(), "UInt16".into(), "Float32".into()];
    function.ret = Some(RemlType::I8);
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());

    let wrapper = build_function_wrapper(&function, &codegen.llvm_shared_context());
    let wrapper_ir = wrapper.describe();

    assert_eq!(wrapper_ir.matches("@reml_unbox_i64").count(), 2);
    assert!(wrapper_ir.contains("trunc i64"));
    assert!(wrapper_ir.contains("to i8"));
    assert!(wrapper_ir.contains("to i16"));
    assert!(wrapper_ir.contains("@reml_unbox_float"));
    assert!(wrapper_ir.contains("fptrunc double"));
    assert!(wrapper_ir.contains("to float"));
}

/// 直和型の宣言は名前だけで登録されるので、型引数の有無で所有の扱いを変えない。
#[test]
fn declared_sums_use_the_shared_refcount_with_type_arguments() {
    let (_codegen, mut builder) = test_builder();
    assert!(!builder.uses_generic_refcount("Box<Str>"));
    assert!(super::super::is_unique_binding_type("Box<Str>", &builder));
    let sums = ["Crate", "Box"].map(|name| reml_mir::MirSumType {
        name: name.into(),
        type_parameters: vec!["'t0".into()],
        variants: Vec::new(),
    });
    builder.ctor_registry =
        std::rc::Rc::new(super::super::collect_declared_ctor_registry(&[], &sums));
    for ty in ["Crate", "Crate<i64>", "Crate<Crate<Str>>", "Box<Str>"] {
        assert!(builder.uses_generic_refcount(ty), "{ty}");
        assert!(!super::super::is_unique_binding_type(ty, &builder), "{ty}");
    }
    for name in ["Parser", "Buffer", "Permit", "File"] {
        std::rc::Rc::make_mut(&mut builder.ctor_registry)
            .sum_types
            .insert(name.into());
    }
    for ty in ["Parser<Str>", "Buffer<Str>", "Permit<i64>", "File"] {
        assert!(!builder.is_parse_parser(ty), "{ty}");
        assert!(!builder.ctor_registry.owns_language_parameter(ty), "{ty}");
        assert!(builder.uses_generic_refcount(ty), "{ty}");
    }
    let registry = &builder.ctor_registry;
    assert_eq!(registry.storage_borrow_mode("&write Buffer<Str>"), None);
    assert_eq!(
        registry.storage_borrow_mode("&write Queue<Str>"),
        Some(true)
    );
    assert!(registry.owns_storage("Table<Str, i64>"));
    for ty in ["&Crate<i64>", "&write Crate<i64>", "Other<Crate<i64>>"] {
        assert!(!builder.is_declared_sum(ty), "{ty}");
    }
}

#[test]
fn layout_bundles_describe_boxed_values_apart_from_pointers() {
    use crate::codegen::{emit_layout_bundle, LayoutBundleUse, INTRINSIC_RAW_LAYOUT_BUNDLE_SET};

    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "caller");
    let emitted = emit_layout_bundle(
        &[Some("Tuple<i64, i64>"), Some("CPtr<i64>"), Some("Ptr<i64>")],
        &[true, false, false],
        "callee",
        LayoutBundleUse::Forward,
        &mut builder,
    )
    .expect("レイアウトの表");
    let slots = emitted
        .instrs
        .iter()
        .filter_map(|instr| match instr {
            LlvmInstr::Call { callee, args, .. } if callee == INTRINSIC_RAW_LAYOUT_BUNDLE_SET => {
                Some(
                    args[2..]
                        .iter()
                        .map(|(_, value)| value.as_str())
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    // 大きさ、整列、Copy、区分。箱で渡すタプルには、メモリ上の配置がない。
    assert_eq!(
        slots,
        [
            ["0", "1", "0", "6"],
            ["8", "8", "0", "6"],
            ["8", "8", "0", "3"]
        ]
    );
}
