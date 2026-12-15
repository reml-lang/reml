//! Tests collections output, rejected inputs, and boundaries.
use super::*;

#[test]
fn metadata_boundary_converts_both_ok_and_err_records() {
    let (_codegen, mut builder) = test_builder();
    let converted = super::super::emit_native_io_result_conversion(
        "%result",
        "reml_std_io_metadata",
        false,
        &mut builder,
    );
    assert!(converted.operand.contains("record_envelope"));
    let inline = builder
        .inline_lambda_functions
        .borrow()
        .iter()
        .map(super::super::LlvmFunction::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(inline.contains("record ABI conversion FileMetadata to_native=false"));
    assert!(inline.contains("record ABI conversion IoError to_native=false"));
    assert!(inline.contains(".created[1]"));
    assert!(inline.contains(".permissions[3]"));
    assert!(inline.contains(".size[0]"));
}

#[test]
fn record_boundary_plan_preserves_result_and_nullable_option_branches() {
    use super::super::RecordBoundaryConversion as Plan;
    assert_eq!(
        Plan::for_type("Result<Option<TextDecodeOptions>, Option<IoError>>"),
        Some(Plan::Result {
            ok: Some(Box::new(Plan::Option(Box::new(Plan::Record(
                "TextDecodeOptions".into()
            ))))),
            err: Some(Box::new(Plan::Option(Box::new(Plan::Record(
                "IoError".into()
            ))))),
        })
    );
    assert!(matches!(
        Plan::for_type("Result<UInt, IoError>"),
        Some(Plan::Result {
            ok: None,
            err: Some(_)
        })
    ));
    assert_eq!(
        Plan::for_type("List<IoError>"),
        Some(Plan::List(Box::new(Plan::Record("IoError".into()))))
    );
    assert_eq!(
        Plan::for_type("ExecutionPlanDigest"),
        Some(Plan::Record("ExecutionPlan".into()))
    );
    assert_eq!(
        Plan::for_type("CollectOutcome<List<IoError>>"),
        Some(Plan::Record("CollectOutcome".into()))
    );
    for ty in [
        "Reader",
        "Task",
        "Url",
        "Result<Int, Str>",
        "Option<Str>",
        "Result<IoError>",
    ] {
        assert!(Plan::for_type(ty).is_none(), "{ty}");
    }
}

#[test]
#[ignore = "llc/clangとdebug native runtimeを使う明示AOT検証"]
fn native_round_trip_checks_ownership_in_record_result_and_option_branches() {
    use std::{fs, path::PathBuf, process::Command};
    let native = PathBuf::from(
        std::env::var("REML_RECORD_BOUNDARY_NATIVE_LIB").expect("native library path"),
    );
    let work = PathBuf::from(
        std::env::var("REML_RECORD_BOUNDARY_AOT_DIR").expect("fresh evidence directory"),
    );
    fs::create_dir(&work).expect("新しい証跡ディレクトリ");
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    for (name, ty, to_native) in [
        (
            "envelope_forward",
            "Result<Option<TextDecodeOptions>, Option<IoError>>",
            false,
        ),
        (
            "envelope_backward",
            "Result<Option<TextDecodeOptions>, Option<IoError>>",
            true,
        ),
        ("mixed_forward", "Result<UInt, IoError>", false),
        ("mixed_backward", "Result<UInt, IoError>", true),
        ("list_forward", "List<IoError>", false),
        ("list_backward", "List<IoError>", true),
    ] {
        let mut builder = LlvmBuilder::new(&shared, name);
        let converted =
            super::super::emit_record_layout_conversion("%source", ty, to_native, &mut builder);
        builder.push_inline_lambda_function(super::super::LlvmFunction {
            name: name.into(),
            params: vec!["ptr %source".into()],
            ret: "ptr".into(),
            attributes: Vec::new(),
            blocks: vec![super::super::LlvmBlock {
                label: "entry".into(),
                instrs: converted.instrs,
                terminator: super::super::LlvmTerminator::Ret(Some(format!(
                    "ptr {}",
                    converted.operand
                ))),
            }],
        });
    }
    codegen.drain_inline_lambda_functions();
    let module = codegen.finish_module("record_envelope_probe");
    let ir = module
        .llvm_globals
        .iter()
        .chain(&module.llvm_decls)
        .cloned()
        .chain(
            module
                .llvm_functions
                .iter()
                .map(super::super::LlvmFunction::describe),
        )
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(work.join("probe.ll"), ir).unwrap();
    let fixture = include_str!("../../../tests/fixtures/record_boundary_envelope.c");
    fs::write(work.join("probe.c"), fixture).unwrap();
    let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../runtime/native/include");
    let output = Command::new("llc")
        .arg("-filetype=obj")
        .arg(work.join("probe.ll"))
        .arg("-o")
        .arg(work.join("probe.o"))
        .output()
        .unwrap();
    fs::write(work.join("llc.log"), &output.stderr).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let clang = if cfg!(target_os = "macos") {
        "/usr/bin/clang"
    } else {
        "clang"
    };
    let mut linker = Command::new(clang);
    if cfg!(target_os = "macos") {
        linker.args([
            "-framework",
            "CoreFoundation",
            "-framework",
            "CoreServices",
            "-framework",
            "Foundation",
            "-framework",
            "Metal",
            "-framework",
            "ImageIO",
            "-framework",
            "CoreGraphics",
            "-framework",
            "AppKit",
            "-framework",
            "UserNotifications",
            "-lobjc",
        ]);
    }
    let output = linker
        .arg(work.join("probe.c"))
        .arg(work.join("probe.o"))
        .arg(&native)
        .arg("-I")
        .arg(runtime)
        .args(["-L/opt/homebrew/lib", "-lpcre2-8"])
        .arg("-o")
        .arg(work.join("probe"))
        .output()
        .unwrap();
    fs::write(work.join("link.log"), &output.stderr).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(work.join("probe")).output().unwrap();
    fs::write(work.join("run.log"), &output.stderr).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "record envelope roundtrip PASS\n"
    );
    let log = String::from_utf8_lossy(&output.stderr);
    let allocations = log.matches("[DEBUG] mem_alloc:").count();
    let frees = log.matches("[DEBUG] mem_free:").count();
    assert!(allocations > 0);
    assert_eq!(allocations, frees);
    assert!(!log.contains("refcount=0 ->"));
    fs::write(
        work.join("summary.json"),
        serde_json::to_string_pretty(&serde_json::json!({
            "status": "PASS", "allocations": allocations, "frees": frees,
            "refcountUnderflow": false, "nativeLibrary": native,
            "scope": "Result両分岐/Option Some None/List要素/非変換Ok/双方向配置/借用元保持"
        }))
        .unwrap(),
    )
    .unwrap();
}

#[test]
fn labeled_records_resolve_field_indices_and_nested_types_without_literals() {
    let (_, builder) = test_builder();
    let ty = "{z: Result<{a: Str, b: Int}, IoError>, a: (Int, Str) -> Bool}";
    let fields = super::super::labeled_record_fields(ty).unwrap();
    assert_eq!(fields[0], ("a".into(), "(Int, Str) -> Bool".into()));
    assert_eq!(
        fields[1],
        ("z".into(), "Result<{a: Str, b: Int}, IoError>".into())
    );
    assert_eq!(builder.record_field_index(ty, "a"), Some(0));
    assert_eq!(builder.record_field_index(ty, "z"), Some(1));
    assert_eq!(builder.record_field_index(ty, "unknown"), None);
    assert_eq!(super::super::record_type_arity(ty), Some(2));
    assert!(super::super::labeled_record_fields("{a: Int, a: Str}").is_none());
    assert!(super::super::labeled_record_fields("{a: [Int)}").is_none());
    assert_eq!(
        super::super::extract_generic_args_from("Result<{a: Int, z: Str}, IoError>", "Result")
            .unwrap(),
        vec!["{a: Int, z: Str}", "IoError"]
    );
}

#[test]
fn canonical_response_lowers_status_access_to_structural_field_index_two() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "response_field_test");
    builder.bind_local(
        "response".into(),
        LocalBinding {
            ptr: "%response.addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Response".into()),
            is_parse_parser: false,
        },
    );
    let identifier = MirExpr {
        id: 1,
        span: None,
        ty: "Record<i64, Map<Str, Str>, Bytes>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "response".into(),
        },
    };
    let field = MirExpr {
        id: 2,
        span: None,
        ty: "i64".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::FieldAccess {
            target: 1,
            field: "status".into(),
        },
    };
    let exprs = HashMap::from([(1, &identifier), (2, &field)]);

    let emitted = emit_value_expr(2, &exprs, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("record_field_access %load"));
    // The internal Reml layout uses Unicode field order: body, headers, status.
    assert!(rendered.contains("i64 2"));
    assert!(!rendered.contains("@reml_field_access"));
}

#[test]
fn structural_records_are_released_as_reml_arc_aggregates() {
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "{a: Str, z: Str}"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "{nested: {a: Str}, z: Int}"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "Record<HttpMethod, Url, Map<Str, Str>, Bytes>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token("Bytes"));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "Located<Str>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "std.parse.Located<Str>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ParseResultWithRest<Str>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ParserProfile"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token("FfiLibrary"));
    assert!(super::super::is_reml_rc_aggregate_type_token("FfiFnSig"));
    assert!(super::super::is_reml_rc_aggregate_type_token("FfiRawFn"));
    assert!(super::super::is_reml_rc_aggregate_type_token("FfiType"));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "LibraryHandle"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token("FfiWrapSpec"));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "FfiWrappedFn"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ForeignFunction"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token("[FfiType]"));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "MigrationPlan<Json>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "MigrationCost"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "BackupHandle"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "TestMatcher<Int>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token("TestAt"));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ParserErrorExpectation"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ParserGoldenCase"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ParserExpectation<Int>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ParserCase<Int>"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "HistogramBucket"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "std.math.histogram_bucket_state"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token("LinearModel"));
    assert!(super::super::is_reml_rc_aggregate_type_token("Path"));
    assert!(super::super::is_reml_rc_aggregate_type_token("PathBuf"));
    assert!(super::super::is_reml_rc_aggregate_type_token("PathStyle"));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "PathErrorKind"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "std.path.path_security_error"
    ));
    assert!(!super::super::is_reml_rc_aggregate_type_token("CliValues"));
    assert!(super::super::is_reml_rc_aggregate_type_token("Timestamp"));
    assert!(super::super::is_reml_rc_aggregate_type_token("TimeError"));
}

#[test]
fn anonymous_record_literals_do_not_reuse_nominal_layouts_with_matching_fields() {
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&[]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "histogram_bucket_literal_test");
    let int_value = serde_json::json!({
        "kind": {"kind": "literal", "value": {"kind": "int", "value": 1}}
    });
    let fields = vec![
        RecordLiteralField {
            key: "label".into(),
            value: int_value.clone(),
        },
        RecordLiteralField {
            key: "min".into(),
            value: int_value.clone(),
        },
        RecordLiteralField {
            key: "max".into(),
            value: int_value,
        },
    ];

    let emitted = emit_record_literal_value_from_fields(&fields, None, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(!rendered.contains("record literal layout -> v3 authoring contract"));
    assert!(rendered.contains("record slot 0 = label"));
    assert!(rendered.contains("record slot 1 = max"));
    assert!(rendered.contains("record slot 2 = min"));
}

#[test]
fn io_writer_bindings_share_resource_ownership() {
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "writer".into(),
        },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "writer_copy".into(),
        },
    };
    let moved = bind_pattern_operand(
        &original,
        "%writer".into(),
        "ptr".into(),
        Some("Writer"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%writer".into(),
        "ptr".into(),
        Some("Writer"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
}

#[test]
fn list_pop_front_releases_its_nullable_tuple_result_as_a_reml_arc() {
    let (_codegen, mut builder) = test_builder();
    let discarded =
        builder.release_discarded_owned_value("%popped", Some("Option<Tuple<Int, List<Int>>>"));
    assert_eq!(format!("{discarded:?}").matches("dec_ref").count(), 1);
}

#[test]
fn list_pop_front_keeps_the_head_and_tail_in_source_layout() {
    let (_codegen, mut builder) = test_builder();
    let input = "List<AsyncErrorLink>";
    let output = "Option<Tuple<AsyncErrorLink,List<AsyncErrorLink>>>";
    let path = "std.collections.list.pop_front";
    let api = Some(StdApiId::from_canonical_path(path));
    builder.bind_local(
        "items".into(),
        LocalBinding {
            ptr: String::new(),
            value_operand: Some("%items".into()),
            ty: "ptr".into(),
            source_ty: Some(input.into()),
            is_parse_parser: false,
        },
    );
    let expressions = [
        MirExpr {
            id: 0,
            span: None,
            ty: format!("({input}) -> {output}"),
            std_api_id: api,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: path.into(),
            },
        },
        MirExpr {
            id: 1,
            span: None,
            ty: input.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "items".into(),
            },
        },
        MirExpr {
            id: 2,
            span: None,
            ty: output.into(),
            std_api_id: api,
            runtime_call_id: None,
            kind: MirExprKind::Call {
                callee: 0,
                args: vec![1],
            },
        },
    ];
    let map = expressions.iter().map(|expr| (expr.id, expr)).collect();
    let lowered = emit_value_expr(2, &map, &mut builder);
    let ir = lowered
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        ir.contains("@std_u002Ecollections_u002Elist_u002Epop_front(ptr %items)"),
        "{ir}"
    );
    assert!(builder.inline_lambda_functions.borrow().is_empty(), "{ir}");
}

#[test]
fn unused_iterators_and_borrowed_argument_temporaries_are_released() {
    let (_codegen, mut builder) = test_builder();
    let discarded = builder.release_discarded_owned_value("%unused_iter", Some("Iter<Int>"));
    assert_eq!(format!("{discarded:?}").matches("dec_ref").count(), 1);

    let expressions = [MirExpr {
        id: 1,
        span: None,
        ty: "Iter<Int>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Call {
            callee: 2,
            args: Vec::new(),
        },
    }];
    let expr_map = expressions
        .iter()
        .map(|expression| (expression.id, expression))
        .collect();
    let released = release_borrowed_call_temporary(1, "%temporary_iter", &expr_map, &mut builder);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 1);
}

#[test]
fn nominal_record_parameters_and_return_values_keep_independent_owners() {
    let mut function = MirFunction::new("echo_record", "ccc");
    function.params.push(RemlType::Pointer);
    function.param_names.push(Some("value".into()));
    function.param_type_tokens.push("Point".into());
    function.ret = Some(RemlType::Pointer);
    function.body = Some(1);
    function.exprs = vec![
        MirExpr {
            id: 0,
            span: None,
            ty: "Point".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "value".into(),
            },
        },
        MirExpr {
            id: 1,
            span: None,
            ty: "Point".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Block {
                statements: Vec::new(),
                tail: Some(0),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        },
    ];

    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let generated = codegen.emit_function(&function);

    assert!(
        generated.llvm_ir.contains("call void @inc_ref(ptr value)"),
        "{}",
        generated.llvm_ir
    );
    assert!(super::super::is_user_nominal_arc_type_token("Point"));
    assert!(!super::super::is_user_nominal_arc_type_token("Ptr<Int>"));
    assert!(!super::super::is_reml_rc_aggregate_type_token("Float"));
    assert!(!super::super::is_reml_rc_aggregate_type_token("Int64"));
    assert!(!super::super::is_reml_rc_aggregate_type_token("f64"));
    assert!(!super::super::is_reml_rc_aggregate_type_token("i64"));
}

#[test]
fn iter_collect_lowers_to_the_static_witness_callback_abi() {
    let (_codegen, mut builder) = test_builder();
    let values = [
        (1, "Iter<Int>", "iter"),
        (2, "LocalCollector", "builder"),
        (3, "Int", "limit"),
        (
            4,
            "(LocalCollector, Int) -> Result<Unit, CollectError>",
            "push",
        ),
        (5, "(LocalCollector) -> CollectOutcome<List<Int>>", "finish"),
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
    let emitted = emit_builtin_call(
        BuiltinCallKind::IterCollect,
        &[1, 2, 3, 4, 5],
        &expr_map,
        &mut builder,
    )
    .expect("Iter.collect custom lowering");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(
        rendered.contains("@reml_std_collections_iter_collect_callbacks"),
        "{rendered}"
    );
    assert!(rendered.contains("callee: \"@reml_std_collections_iter_collect_callbacks\""));
}

#[test]
fn iter_try_collect_lowers_to_the_static_witness_callback_abi() {
    let (_codegen, mut builder) = test_builder();
    let values = [
        (1, "Iter<Result<Int, Str>>", "iter"),
        (2, "LocalCollector", "builder"),
        (
            3,
            "(LocalCollector, Int) -> Result<Unit, CollectError>",
            "push",
        ),
        (4, "(LocalCollector) -> CollectOutcome<List<Int>>", "finish"),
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
    let emitted = emit_builtin_call_with_result(
        BuiltinCallKind::IterTryCollect,
        &[1, 2, 3, 4],
        &expr_map,
        &mut builder,
        Some(
            "Result<CollectOutcome<List<Int>>, CollectFailure<TryCollectError<Str, CollectError>>>",
        ),
    )
    .expect("Iter.try_collect custom lowering");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(
        rendered.contains("@reml_std_collections_iter_try_collect_callbacks"),
        "{rendered}"
    );
    assert!(rendered.contains("__reml_record_envelope_"), "{rendered}");
}
