//! Tests closure output, rejected inputs, and boundaries.
use super::*;
use crate::codegen::{
    build_lambda_function, emit_generic_layout_bundle_for_type_tokens, infer_type_variable_binding,
    MirLambdaParam, INTRINSIC_INC_REF, INTRINSIC_RAW_LAYOUT_BUNDLE_NEW,
    INTRINSIC_RAW_LAYOUT_BUNDLE_SET,
};

#[test]
fn gui_record_updates_keep_the_abi_order() {
    use crate::codegen::{collect_record_layouts, collect_stdlib_record_layouts, MirRecordField};
    let layouts = collect_stdlib_record_layouts();
    let mut function = MirFunction::new("copy_message", "ccc");
    for name in ["GuiMessage", "GameFrame", "GameTick"] {
        let fields = layouts[name].iter().rev().map(|field| MirRecordField {
            name: field.clone(),
            value: 0,
        }).collect();
        function.exprs.push(MirExpr {
            id: function.exprs.len(),
            span: None,
            ty: name.to_string(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Record { fields, type_name: None },
        });
    }
    let actual = collect_record_layouts(&[function]);
    assert_eq!(actual["GuiMessage"][0], "kind");
    assert_eq!(actual["GuiMessage"][10], "code");
    assert_eq!(actual["GameFrame"][0], "event");
    assert_eq!(actual["GameTick"][0], "number");
}

#[test]
fn closure_factory_resolves_generic_layout_from_the_returned_function_type() {
    assert_eq!(
        infer_type_variable_binding("('t0) -> 't0", "(i64) -> i64", "'t0"),
        Some("i64".into())
    );
    assert_eq!(
        infer_type_variable_binding("(Bool) -> 't0", "(Bool) -> i8", "'t0"),
        Some("i8".into())
    );
}

#[test]
fn closure_factory_specializes_for_an_authored_profile_record() {
    let mut factory = MirFunction::new("callback_factory", "ccc");
    factory.specializable_result = Some("(Request) -> Result<Response, 't0>".into());
    factory
        .generic_layout_params
        .push(reml_mir::MirGenericLayoutParam {
            schema_version: "reml.generic-layout-param/1".into(),
            type_variable: "'t0".into(),
            copy_witness_param: None,
            copy_witness_trait: None,
            dictionary_params: Vec::new(),
        });
    let functions = [factory];
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_record_layouts(&functions);
    codegen.register_generic_templates(&functions);
    let shared = codegen.llvm_shared_context();
    let builder = LlvmBuilder::new(&shared, "caller");
    let instance = builder
        .select_direct_generic_instance(
            "callback_factory",
            "() -> (Request) -> Result<Response, ServiceError>",
            0,
        )
        .expect("ServiceErrorの具体型で単相化できる");
    assert!(instance.params.is_empty());
    assert_eq!(instance.result, builder.pointer_type());
}

#[test]
fn closure_returns_an_owner_for_a_borrowed_generic_parameter() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let parameter = MirLambdaParam {
        name: "value".into(),
        ty: "'t0".into(),
    };
    let body = MirExpr {
        id: 0,
        span: None,
        ty: parameter.ty.clone(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: parameter.name.clone(),
        },
    };
    let function = build_lambda_function(
        "owner_test",
        1,
        &[parameter],
        body.id,
        &[],
        &HashMap::from([(body.id, &body)]),
        &codegen.llvm_shared_context(),
    );
    assert!(function.blocks.iter().any(|block| {
        let LlvmTerminator::Ret(Some(returned)) = &block.terminator else { return false; };
        let Some(value) = returned.strip_prefix("ptr ") else { return false; };
        block.instrs.iter().any(|instruction| matches!(instruction,
            LlvmInstr::Call { callee, args, .. }
                if callee == INTRINSIC_INC_REF && args.as_slice() == [("ptr".to_owned(), value.to_owned())]
        ))
    }), "{}", function.describe());
}

#[test]
fn aggregates_with_function_fields_do_not_acquire_duplicate_closure_ownership() {
    for ty in [
        "{decoder: (Reader, TextDecodeOptions) -> Result<Str, Diagnostic>}",
        "Option<(Int) -> Int>",
        "Tuple<(Int) -> Int, Str>",
        "[(Int) -> Int]",
    ] {
        assert!(!super::super::is_closure_type_token(ty), "{ty}");
    }
    assert!(super::super::is_closure_type_token("() -> {a: Int}"));
    assert!(super::super::is_closure_type_token("((Int) -> Int) -> Int"));
}

#[test]
fn platform_profile_generic_abi_keeps_logical_arguments_separate_from_descriptors() {
    let (_, mut builder) = test_builder();
    assert_eq!(
        super::super::native_closure_signature("reml_profile_platform_adapter_v1", &builder)
            .map(|(parameters, _)| parameters.len()),
        Some(1)
    );
    assert_eq!(
        super::super::native_closure_signature("reml_profile_platform_invoke_v1", &builder)
            .map(|(parameters, _)| parameters.len()),
        Some(2)
    );
    let descriptor = super::super::emit_profile_platform_descriptor_bundle(&mut builder);
    assert!(matches!(
        descriptor.instrs.as_slice(),
        [LlvmInstr::Call { callee, args, .. }]
            if callee == "@reml_profile_platform_descriptor_bundle_v1" && args.is_empty()
    ));
}

#[test]
fn binding_encode_type_ref_emits_generic_refcount_operations() {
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
        Some("TypeRef<Json>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%fresh".into(),
        "ptr".into(),
        Some("TypeRef<Json>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);
    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
}

#[test]
fn db_migration_releases_its_residual_return_value_as_a_generic_reml_arc() {
    for value_type in [
        "Table<Str, Json>",
        "Result<Unit, ValidationError>",
        "Result<Str, MigrationError>",
    ] {
        let (_codegen, mut builder) = test_builder();
        let released = builder.release_discarded_owned_value("%migration_result", Some(value_type));
        assert_eq!(
            format!("{released:?}").matches("dec_ref").count(),
            1,
            "{value_type} must use the generic Reml ARC drop path"
        );
    }
}

#[test]
fn closure_bindings_move_fresh_values_retain_copies_and_release_both_owners() {
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "callback".into(),
        },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "callback_copy".into(),
        },
    };
    builder.owned_closure_temporaries.insert("%closure".into());
    let moved = bind_pattern_operand(
        &original,
        "%closure".into(),
        "ptr".into(),
        Some("(Str) -> Parser<Str>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%closure".into(),
        "ptr".into(),
        Some("(Str) -> Parser<Str>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
    assert!(builder.owned_closure_temporaries.is_empty());
}

#[test]
fn managed_cli_inspect_graphics_and_capability_types_keep_typed_record_ownership() {
    let (_codegen, mut builder) = test_builder();
    let types = [
        (
            "CliCommand<Str>",
            "reml_std_system_cli_command_retain_v1",
            "reml_std_system_cli_command_release_v1",
        ),
        ("CliError", "inc_ref", "dec_ref"),
        ("GuiError", "inc_ref", "dec_ref"),
        ("GpuError", "inc_ref", "dec_ref"),
        ("MediaError", "inc_ref", "dec_ref"),
        ("ExecutionMetricsScope", "inc_ref", "dec_ref"),
        (
            "MetricsRegistry",
            "reml_std_system_inspect_metrics_registry_retain_v1",
            "reml_std_system_inspect_metrics_registry_release_v1",
        ),
        ("ResourceLimitDigest", "inc_ref", "dec_ref"),
        ("CapabilityError", "inc_ref", "dec_ref"),
        ("CapabilityHandle", "inc_ref", "dec_ref"),
        ("CapabilityDescriptor", "inc_ref", "dec_ref"),
        ("CapabilityProvider", "inc_ref", "dec_ref"),
    ];
    for (index, (source_ty, retain_symbol, _)) in types.iter().enumerate() {
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("system_owner_{index}"),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: format!("system_copy_{index}"),
            },
        };
        let operand = format!("%system_fourth_{index}");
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
fn generic_config_lowers_static_type_identity_as_a_hidden_argument() {
    let (_codegen, mut builder) = test_builder();
    let values = [
        (1, "AppConfig", "old"),
        (2, "AppConfig", "new"),
        (3, "Schema<AppConfig>", "schema"),
        (4, "ChangeSet", "diff"),
        (5, "Int", "old_int"),
        (6, "Int", "new_int"),
        (7, "Schema<Int>", "int_schema"),
        (8, "Path", "path"),
        (9, "BufferedReader<Reader>", "reader"),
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
    let compare = emit_builtin_call(
        BuiltinCallKind::ConfigCompare,
        &[1, 2, 3],
        &expr_map,
        &mut builder,
    )
    .expect("config compare witness lowering");
    let apply = emit_builtin_call(
        BuiltinCallKind::ConfigApplyDiff,
        &[1, 4, 3],
        &expr_map,
        &mut builder,
    )
    .expect("config apply witness lowering");
    let type_id = stable_runtime_type_id("AppConfig").to_string();
    let compare = compare
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    let apply = apply
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(compare.contains("@reml_std_system_config_compare"));
    assert!(apply.contains("@reml_std_system_config_apply_diff"));
    assert!(compare.contains(&format!("i64 {type_id}")), "{compare}");
    assert!(apply.contains(&format!("i64 {type_id}")), "{apply}");

    let scalar_compare = emit_builtin_call(
        BuiltinCallKind::ConfigCompare,
        &[5, 6, 7],
        &expr_map,
        &mut builder,
    )
    .expect("scalar config compare witness lowering");
    let scalar_compare = scalar_compare
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    let call = scalar_compare
        .find("@reml_std_system_config_compare")
        .expect("compare call");
    let cleanup = &scalar_compare[call..];
    assert_eq!(
        cleanup.matches("call void @dec_ref").count(),
        3,
        "{cleanup}"
    );

    for (kind, args, symbol) in [
        (
            BuiltinCallKind::ConfigLoad,
            &[8, 3][..],
            "reml_std_system_config_load",
        ),
        (
            BuiltinCallKind::ConfigParseYamlStream,
            &[9, 3][..],
            "reml_std_system_config_parse_yaml_stream",
        ),
        (
            BuiltinCallKind::ConfigValidate,
            &[1, 3][..],
            "reml_std_system_config_validate",
        ),
    ] {
        let emitted = emit_builtin_call_with_result(
            kind,
            args,
            &expr_map,
            &mut builder,
            Some("Result<AppConfig, Diagnostic>"),
        )
        .expect("config load/parse/validate witness lowering");
        let rendered = emitted
            .instrs
            .iter()
            .map(LlvmInstr::describe)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains(&format!("@{symbol}")), "{rendered}");
        assert!(rendered.contains(&format!("i64 {type_id}")), "{rendered}");
    }
}

#[test]
fn generic_layout_bundle_contains_the_target_layout_for_concrete_types() {
    let mut function = MirFunction::new("aligned", "ccc");
    function.params.push(RemlType::Pointer);
    function.param_type_tokens.push("Ptr<'t7>".into());
    function
        .generic_layout_params
        .push(reml_mir::MirGenericLayoutParam {
            schema_version: "reml.generic-layout-param/1".into(),
            type_variable: "'t7".into(),
            copy_witness_param: None,
            copy_witness_trait: Some("language.prelude::Copy".into()),
            dictionary_params: Vec::new(),
        });
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_function_signatures(&[function]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "caller");
    let arg = MirExpr {
        id: 0,
        span: None,
        ty: "Ptr<Int>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "ptr".into(),
        },
    };
    let expr_map = HashMap::from([(0usize, &arg)]);
    let emitted =
        emit_generic_layout_bundle("aligned", None, &[0], None, &[], &expr_map, &mut builder)
            .expect("generic layout bundle");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("@reml_raw_layout_bundle_new_v2"));
    assert!(rendered.contains("@reml_raw_layout_bundle_set_v2"));
    assert!(rendered.contains("(\"i64\", \"8\")"));
    assert!(rendered.contains("(\"i1\", \"1\")"));
}

#[test]
fn wasm_generic_layout_can_use_a_type_variable_that_only_appears_in_the_result() {
    let mut function = MirFunction::new("factory", "ccc");
    function.return_type_token = Some("('t7) -> 't7".into());
    function.generic_layout_params = vec![reml_mir::MirGenericLayoutParam {
        schema_version: "reml.generic-layout-param/1".into(),
        type_variable: "'t7".into(),
        copy_witness_param: None,
        copy_witness_trait: None,
        dictionary_params: Vec::new(),
    }];
    let target = TargetMachineBuilder::for_triple(Triple::Wasm32UnknownUnknown).build();
    let mut codegen = CodegenContext::new(target, Vec::new());
    codegen.preload_function_signatures(std::slice::from_ref(&function));
    codegen.register_generic_templates(&[function]);
    let mut builder = LlvmBuilder::new(&codegen.llvm_shared_context(), "main");
    let emitted = emit_generic_layout_bundle_for_type_tokens(
        "factory",
        &[],
        Some("(i64) -> i64"),
        &[],
        &mut builder,
    )
    .expect("result type layout bundle");
    let rendered = emitted
        .instrs
        .iter()
        .map(LlvmInstr::describe)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        rendered.contains(", i64 0, i64 8, i64 8, i1 0, i8 1)"),
        "{rendered}"
    );
}

#[test]
fn direct_calls_and_closures_share_one_hidden_bundle_for_the_generic_abi() {
    let mut function = MirFunction::new("aligned", "ccc");
    function.params.push(RemlType::Pointer);
    function.param_names.push(Some("ptr".into()));
    function.param_type_tokens.push("Ptr<'t7>".into());
    function.ret = Some(RemlType::Bool);
    function
        .generic_layout_params
        .push(reml_mir::MirGenericLayoutParam {
            schema_version: "reml.generic-layout-param/1".into(),
            type_variable: "'t7".into(),
            copy_witness_param: None,
            copy_witness_trait: Some("language.prelude::Copy".into()),
            dictionary_params: Vec::new(),
        });
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let generated = codegen.emit_function(&function);
    assert!(generated.llvm_ir.contains("ptr %__reml_layouts"));
    let wrapper = build_function_wrapper(&function, &codegen.llvm_shared_context());
    let wrapper_ir = wrapper.describe();
    assert!(wrapper_ir.contains("ptr %env"));
    assert!(wrapper_ir.contains("@aligned(ptr %"));
    assert!(wrapper_ir.contains(", ptr %env)"));
}

#[test]
fn generic_layout_uses_instantiated_record_alias_for_iteration_item() {
    let mut function = MirFunction::new("item", "ccc");
    function.params.push(RemlType::Pointer);
    function.param_type_tokens.push("Row<'t1>".into());
    function
        .generic_layout_params
        .push(reml_mir::MirGenericLayoutParam {
            schema_version: "reml.generic-layout-param/1".into(),
            type_variable: "'t1".into(),
            copy_witness_param: None,
            copy_witness_trait: None,
            dictionary_params: Vec::new(),
        });
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_function_signatures(&[function]);
    let arg = MirExpr {
        id: 0,
        span: None,
        ty: "{action: Option<i64>}".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "row".into(),
        },
    };
    let expr_map = HashMap::from([(0usize, &arg)]);
    for (signature, valid) in [
        ("(Row<i64>) -> Bool", true),
        ("(Other<i64>) -> Bool", false),
    ] {
        let mut builder = LlvmBuilder::new(&codegen.llvm_shared_context(), "main");
        let bundle = emit_generic_layout_bundle(
            "item",
            Some(signature),
            &[0],
            None,
            &[],
            &expr_map,
            &mut builder,
        )
        .expect("型引数の配置");
        assert_eq!(bundle.operand != "null", valid);
    }
}

#[test]
fn generic_calls_retain_and_forward_the_current_bundle() {
    let layout = reml_mir::MirGenericLayoutParam {
        schema_version: "reml.generic-layout-param/1".into(),
        type_variable: "'t7".into(),
        copy_witness_param: None,
        copy_witness_trait: Some("language.prelude::Copy".into()),
        dictionary_params: Vec::new(),
    };
    let mut callee = MirFunction::new("callee", "ccc");
    callee.params.push(RemlType::Pointer);
    callee.param_type_tokens.push("Ptr<'t7>".into());
    callee.generic_layout_params.push(layout.clone());
    let mut caller = MirFunction::new("caller", "ccc");
    caller.params.push(RemlType::Pointer);
    caller.param_type_tokens.push("Ptr<'t7>".into());
    caller.generic_layout_params.push(layout);
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_function_signatures(&[callee, caller]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "caller");
    let arg = MirExpr {
        id: 0,
        span: None,
        ty: "Ptr<'t7>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "ptr".into(),
        },
    };
    let expr_map = HashMap::from([(0usize, &arg)]);
    let emitted =
        emit_generic_layout_bundle("callee", None, &[0], None, &[], &expr_map, &mut builder)
            .expect("forwarded generic layout bundle");
    assert_eq!(emitted.operand, "%__reml_layouts");
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("@inc_ref"));
    assert!(!rendered.contains("reml_raw_layout_bundle_new_v2"));
}

#[test]
fn generic_calls_project_caller_layouts_and_add_concrete_entries() {
    let layout = |type_variable: &str| reml_mir::MirGenericLayoutParam {
        schema_version: "reml.generic-layout-param/1".into(),
        type_variable: type_variable.into(),
        copy_witness_param: None,
        copy_witness_trait: None,
        dictionary_params: Vec::new(),
    };
    let mut callee = MirFunction::new("callee", "ccc");
    callee.param_type_tokens = vec!["Ptr<'t1>".into(), "'t2".into(), "Ptr<'t3>".into()];
    callee.generic_layout_params = vec![layout("'t1"), layout("'t2"), layout("'t3")];
    let mut caller = MirFunction::new("caller", "ccc");
    caller.generic_layout_params = vec![layout("'t4"), layout("'t5")];
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_function_signatures(&[callee, caller]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "caller");
    let emitted = emit_generic_layout_bundle_for_type_tokens(
        "callee",
        &["Ptr<'t5>".into(), "Int64".into(), "Ptr<'t4>".into()],
        None,
        &[],
        &mut builder,
    )
    .expect("呼び出し先の順序で構成したレイアウト表");
    let calls = emitted
        .instrs
        .iter()
        .filter_map(|instruction| match instruction {
            LlvmInstr::Call { callee, args, .. } => Some((callee.as_str(), args)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls.len(), 4);
    assert_eq!(calls[0].0, INTRINSIC_RAW_LAYOUT_BUNDLE_NEW);
    assert_eq!(calls[0].1[0].1, "3");
    assert_eq!(calls[1].0, "@reml_raw_layout_bundle_copy_v2");
    assert_eq!(calls[1].1[1].1, "0");
    assert_eq!(calls[1].1[2].1, "%__reml_layouts");
    assert_eq!(calls[1].1[3].1, "1");
    assert_eq!(calls[2].0, INTRINSIC_RAW_LAYOUT_BUNDLE_SET);
    assert_eq!(calls[2].1[1].1, "1");
    assert_eq!(calls[2].1[2].1, "8");
    assert_eq!(calls[3].0, "@reml_raw_layout_bundle_copy_v2");
    assert_eq!(calls[3].1[1].1, "2");
    assert_eq!(calls[3].1[3].1, "0");
}

#[test]
fn first_class_generic_functions_keep_instantiated_layout_in_the_closure_environment() {
    let mut function = MirFunction::new("identity", "ccc");
    function.params.push(RemlType::Pointer);
    function.param_type_tokens.push("'t7".into());
    function
        .generic_layout_params
        .push(reml_mir::MirGenericLayoutParam {
            schema_version: "reml.generic-layout-param/1".into(),
            type_variable: "'t7".into(),
            copy_witness_param: None,
            copy_witness_trait: Some("language.prelude::Copy".into()),
            dictionary_params: Vec::new(),
        });
    let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    codegen.preload_function_names(&[function.clone()]);
    codegen.preload_function_signatures(&[function]);
    let shared = codegen.llvm_shared_context();
    let mut builder = LlvmBuilder::new(&shared, "consumer");
    let expr = MirExpr {
        id: 0,
        span: None,
        ty: "(i64) -> i64".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "identity".into(),
        },
    };
    let expr_map = HashMap::from([(0usize, &expr)]);
    let emitted = emit_value_expr(0, &expr_map, &mut builder);
    let rendered = format!("{:?}", emitted.instrs);
    assert!(rendered.contains("reml_raw_layout_bundle_new_v2"));
    assert!(rendered.contains("reml_raw_layout_bundle_set_v2"));
    assert!(rendered.contains("@reml_closure_new"));
    assert!(rendered.contains("@dec_ref"));
    assert!(!rendered.contains("@reml_closure_new\", args: [(\"ptr\", \"null\")"));
}
