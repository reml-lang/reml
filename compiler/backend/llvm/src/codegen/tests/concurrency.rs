//! Tests concurrency output, rejected inputs, and boundaries.
use super::*;

#[test]
fn concurrency_constructor_tags_and_dot_aliases_are_contract_stable() {
    for (owner, constructors) in [
        (
            "AsyncErrorOrigin",
            vec![
                ("Task", 0),
                ("Channel", 1),
                ("Actor", 2),
                ("Scheduler", 3),
                ("Timer", 4),
                ("Capability", 5),
                ("Ffi", 6),
                ("Config", 7),
                ("External", 8),
            ],
        ),
        (
            "BackoffStrategy",
            vec![("Linear", 0), ("Exponential", 1), ("Custom", 2)],
        ),
        (
            "ErrorPropagationPolicy",
            vec![("FailFast", 0), ("Isolate", 1), ("Retry", 2)],
        ),
        (
            "BackpressurePolicy",
            vec![("Drop", 0), ("DropOldest", 1), ("Block", 2)],
        ),
        (
            "ExecutionStrategy",
            vec![("Serial", 0), ("Parallel", 1), ("Streaming", 2)],
        ),
        (
            "ResourceLimitError",
            vec![
                ("ZeroOrNegative", 0),
                ("PercentageOutOfRange", 1),
                ("MissingBaseline", 2),
                ("ExceedsPhysicalMemory", 3),
                ("SchedulingOverflow", 4),
            ],
        ),
    ] {
        for (constructor, tag) in constructors {
            assert_eq!(
                super::super::standard_enum_ctor_tag(owner, constructor),
                Some(tag),
                "{owner}::{constructor}"
            );
            assert_eq!(
                super::super::canonical_standard_enum_ctor_name(&format!("{owner}.{constructor}")),
                Some(format!("{owner}::{constructor}"))
            );
        }
    }

    let (_codegen, builder) = test_builder();
    assert_eq!(
        super::super::resolve_dot_call_name("ErrorPropagationPolicy.Isolate", &builder),
        Some("ErrorPropagationPolicy::Isolate".into())
    );

    let names = BTreeSet::from([
        "BackoffStrategy::Custom".to_string(),
        "BackoffStrategy::Exponential".to_string(),
        "BackoffStrategy::Linear".to_string(),
    ]);
    let registry = super::super::assign_ctor_tags(&names);
    assert_eq!(registry.tag_for("BackoffStrategy::Linear"), Some(0));
    assert_eq!(registry.tag_for("BackoffStrategy::Exponential"), Some(1));
    assert_eq!(registry.tag_for("BackoffStrategy::Custom"), Some(2));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "ResourceLimitError"
    ));
    assert!(super::super::is_reml_rc_aggregate_type_token(
        "std.concurrency.ExecutionStrategy"
    ));
}

#[test]
fn concurrency_resolves_internal_runtime_ids_and_public_api_ids() {
    assert!(matches!(
        resolve_internal("internal.async.sleep_ms_payload"),
        Some(BuiltinCallKind::AsyncPayloadSleepMs)
    ));
    assert!(matches!(
        resolve_internal("internal.async.wait_io_ms_payload"),
        Some(BuiltinCallKind::AsyncPayloadWaitIoMs)
    ));
    assert!(matches!(
        resolve_internal("internal.async.timeout_payload"),
        Some(BuiltinCallKind::AsyncPayloadTimeout)
    ));
    assert!(matches!(
        resolve_internal("internal.async.timeout"),
        Some(BuiltinCallKind::AsyncTimeout)
    ));
    assert!(matches!(
        resolve_canonical("std.concurrency.task.with_task_scope_options"),
        Some(BuiltinCallKind::AsyncWithTaskScopeOptions)
    ));
}

#[test]
fn with_task_scope_options_delegates_validation_callbacks_and_cleanup_to_one_native_frame() {
    let (_codegen, mut builder) = test_builder();
    let body = MirExpr {
        id: 0,
        span: None,
        ty: "(TaskScope) -> Result<Int, AsyncError>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "scope_body".into(),
        },
    };
    let options = MirExpr {
        id: 1,
        span: None,
        ty: "TaskScopeOptions".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "options".into(),
        },
    };
    let expr_map = HashMap::from([(0, &body), (1, &options)]);
    let emitted = super::super::builtin::concurrency::emit_async_with_task_scope_call(
        0,
        1,
        &expr_map,
        &mut builder,
    )
    .expect("with_task_scope_options must use its custom LLVM lowering");
    let rendered = format!("{:?}", emitted.instrs);

    assert!(
        rendered.contains("@reml_std_concurrency_task_scope_run_structural"),
        "{rendered}"
    );
    for low_level in [
        "@reml_std_concurrency_task_scope_begin_with_options",
        "@reml_std_concurrency_task_scope_enter",
        "callee: \"@reml_call\"",
        "@reml_std_concurrency_task_scope_leave",
        "@reml_std_concurrency_task_scope_end",
    ] {
        assert!(!rendered.contains(low_level), "{low_level}: {rendered}");
    }
}

#[test]
fn typed_ids_distinguish_internal_and_public_async_operations() {
    assert!(matches!(
        resolve_internal("internal.async.timeout"),
        Some(BuiltinCallKind::AsyncTimeout)
    ));
    assert!(matches!(
        resolve_canonical("std.concurrency.task.with_task_scope_options"),
        Some(BuiltinCallKind::AsyncWithTaskScopeOptions)
    ));
}

#[test]
fn sync_constructors_box_scalar_initial_values() {
    for (path, owner, symbol) in [
        (
            "std.concurrency.sync.mutex",
            "Mutex",
            "reml_std_concurrency_sync_mutex",
        ),
        (
            "std.concurrency.sync.rw_lock",
            "RwLock",
            "reml_std_concurrency_sync_rw_lock",
        ),
    ] {
        let (_codegen, mut builder) = test_builder();
        let api = Some(StdApiId::from_canonical_path(path));
        let expressions = [
            MirExpr {
                id: 0,
                span: None,
                ty: format!("(Int) -> {owner}<Int>"),
                std_api_id: api,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: path.into(),
                },
            },
            MirExpr {
                id: 1,
                span: None,
                ty: "Int".into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Literal {
                    summary: "7".into(),
                },
            },
            MirExpr {
                id: 2,
                span: None,
                ty: format!("{owner}<Int>"),
                std_api_id: api,
                runtime_call_id: None,
                kind: MirExprKind::Call {
                    callee: 0,
                    args: vec![1],
                },
            },
        ];
        let expressions = expressions.iter().map(|expr| (expr.id, expr)).collect();
        let emitted = super::super::emit_value_expr(2, &expressions, &mut builder);
        let rendered = emitted
            .instrs
            .iter()
            .map(LlvmInstr::describe)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("@reml_box_i64_shared(i64 7)"), "{rendered}");
        assert!(rendered.contains(&format!("@{symbol}(ptr %")), "{rendered}");
    }
}

#[test]
fn sync_owner_move_clears_the_slot_on_the_executed_path() {
    for ty in [
        "MutexGuard<Int>",
        "ReadGuard<Int>",
        "WriteGuard<Int>",
        "Permit",
        "GuardRecord",
    ] {
        let (_codegen, mut builder) = test_builder();
        std::rc::Rc::make_mut(&mut builder.ctor_registry)
            .sync_owner_types
            .insert("GuardRecord".into());
        builder.bind_local(
            "owner".into(),
            LocalBinding {
                ptr: "%owner_slot".into(),
                value_operand: None,
                ty: "ptr".into(),
                source_ty: Some(ty.into()),
                is_parse_parser: false,
            },
        );
        let mut transfer = Vec::new();
        assert!(
            builder.relinquish_unique_local("owner", &mut transfer),
            "{ty}"
        );
        assert!(
            matches!(transfer.as_slice(), [LlvmInstr::Store { ptr, value, .. }]
            if ptr == "%owner_slot" && value == "null")
        );
        let cleanup = emit_current_scope_unique_releases(None, &mut builder);
        assert!(matches!(cleanup.first(), Some(LlvmInstr::Load { ptr, .. })
            if ptr == "%owner_slot"));
        assert!(
            matches!(cleanup.get(1), Some(LlvmInstr::Call { callee, .. })
            if callee == "@dec_ref")
        );
    }
}

#[test]
fn sync_record_value_projection_transfers_the_selected_owner() {
    let (_codegen, mut builder) = test_builder();
    std::rc::Rc::make_mut(&mut builder.ctor_registry)
        .sync_owner_types
        .insert("Holder".into());
    for layouts in [
        &mut builder.record_layouts,
        &mut builder.record_source_layouts,
    ] {
        std::rc::Rc::make_mut(layouts).insert("Holder".into(), vec!["value".into()]);
    }
    builder.bind_local(
        "holder".into(),
        LocalBinding {
            ptr: "%holder_slot".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("Holder".into()),
            is_parse_parser: false,
        },
    );
    let expressions = [
        MirExpr {
            id: 0,
            span: None,
            ty: "Holder".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: "holder".into(),
            },
        },
        MirExpr {
            id: 1,
            span: None,
            ty: "MutexGuard<i64>".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::FieldAccess {
                target: 0,
                field: "value".into(),
            },
        },
    ];
    let expressions = expressions.iter().map(|expr| (expr.id, expr)).collect();
    let value = super::super::emit_value_expr_unlocated(1, &expressions, &mut builder);
    assert_eq!(
        infer_expr_source_type(1, &expressions, &builder).as_deref(),
        Some("MutexGuard<i64>"),
    );
    assert!(matches!(value.instrs.as_slice(), [..,
        LlvmInstr::Call { callee: retain, args, .. },
        LlvmInstr::Store { ptr, value: cleared, .. },
        LlvmInstr::Call { callee: release, .. },
    ] if retain == "@inc_ref" && args[0].1 == value.operand
        && ptr == "%holder_slot" && cleared == "null" && release == "@dec_ref"));
}
