//! Tests control flow output, rejected inputs, and boundaries.
use super::super::{emit_pattern_bindings, LoopTargets, PatternChoices};
use super::*;

/// 分岐の結果を一時的に使うとき、依存パッケージの型、クロージャ、`Iter` も自分の型と同じく解放する。
#[test]
fn branch_results_of_dependency_types_carry_an_owner() {
    let (_codegen, builder) = test_builder();
    for (ty, owned) in [
        ("pkg__0123456789abcdef__scene.Node", true),
        ("pkg__0123456789abcdef__scene.t0", false),
        ("pkg__scene.Node", false),
        ("Int", false),
        ("(Int) -> Int", true),
        ("Iter<Int>", true),
        // 所有者が一人の値は、分岐が変数から移して渡す。
        ("Table<Int, Int>", false),
    ] {
        assert_eq!(
            super::super::control_flow_result_is_owned(ty, &builder),
            owned,
            "{ty}"
        );
    }
}

#[test]
fn loop_pattern_bindings_use_a_single_stack_slot_per_function_call() {
    let (_codegen, mut builder) = test_builder();
    builder.loop_targets.push(LoopTargets {
        scope_depth: 0,
        pending_depth: 0,
        head: "repeat".into(),
        exit: "done".into(),
        result: None,
    });
    let binding = MirPattern {
        ty: Some("Int".into()),
        kind: MirPatternKind::Var {
            name: "item".into(),
        },
    };
    let local = bind_pattern_operand(
        &binding,
        "%current".into(),
        "i64".into(),
        Some("Int"),
        false,
        &mut builder,
    );
    let arm = emit_pattern_bindings(
        &binding,
        "%current",
        "i64",
        Some("Int"),
        "current",
        &HashMap::new(),
        &mut builder,
        &PatternChoices::default(),
    );
    for instructions in [local, arm] {
        assert!(matches!(
            instructions.first(),
            Some(LlvmInstr::EntryAlloca { ty, .. }) if ty == "i64"
        ));
        assert!(matches!(instructions.get(1), Some(LlvmInstr::Store { .. })));
    }
}

#[test]
fn iterator_bindings_retain_copies_and_release_reml_arcs_at_scope_exit() {
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "iter".into(),
        },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "iter_copy".into(),
        },
    };

    let moved = bind_pattern_operand(
        &original,
        "%iter".into(),
        "ptr".into(),
        Some("Iter<Int>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%iter".into(),
        "ptr".into(),
        Some("Iter<Int>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
}

#[test]
fn list_bindings_retain_copies_and_release_reml_arcs_at_scope_exit() {
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "list".into(),
        },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "list_copy".into(),
        },
    };

    let moved = bind_pattern_operand(
        &original,
        "%list".into(),
        "ptr".into(),
        Some("List<Int>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%list".into(),
        "ptr".into(),
        Some("List<Int>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
}

#[test]
fn io_text_options_bindings_retain_copies_and_release_reml_arcs_at_scope_exit() {
    for value_type in ["TextDecodeOptions", "TextEncodeOptions"] {
        let (_codegen, mut builder) = test_builder();
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "options".into(),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "options_copy".into(),
            },
        };

        let moved = bind_pattern_operand(
            &original,
            "%options".into(),
            "ptr".into(),
            Some(value_type),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            "%options".into(),
            "ptr".into(),
            Some(value_type),
            true,
            &mut builder,
        );
        let released = emit_current_scope_managed_releases(None, &mut builder);

        assert!(!format!("{moved:?}").contains("inc_ref"), "{value_type}");
        assert_eq!(
            format!("{retained:?}").matches("inc_ref").count(),
            1,
            "{value_type}"
        );
        assert_eq!(
            format!("{released:?}").matches("dec_ref").count(),
            2,
            "{value_type}"
        );
    }
}

#[test]
fn map_bindings_retain_copies_and_release_reml_arcs_at_scope_exit() {
    assert!(super::super::uses_collection_value_ptr_abi(
        "reml_std_collections_map_insert"
    ));
    assert!(super::super::uses_collection_value_ptr_abi(
        "reml_std_collections_map_contains_key"
    ));
    assert!(super::super::uses_collection_value_ptr_abi(
        "reml_std_collections_map_get"
    ));
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var { name: "map".into() },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "map_copy".into(),
        },
    };

    let moved = bind_pattern_operand(
        &original,
        "%map".into(),
        "ptr".into(),
        Some("Map<String, Int>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%map".into(),
        "ptr".into(),
        Some("Map<String, Int>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
}

#[test]
fn set_bindings_retain_copies_and_release_reml_arcs_at_scope_exit() {
    assert!(super::super::uses_collection_value_ptr_abi(
        "reml_std_collections_set_insert"
    ));
    assert!(super::super::uses_collection_value_ptr_abi(
        "reml_std_collections_set_contains"
    ));
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var { name: "set".into() },
    };
    let copied = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "set_copy".into(),
        },
    };

    let moved = bind_pattern_operand(
        &original,
        "%set".into(),
        "ptr".into(),
        Some("Set<Int>"),
        false,
        &mut builder,
    );
    let retained = bind_pattern_operand(
        &copied,
        "%set".into(),
        "ptr".into(),
        Some("Set<Int>"),
        true,
        &mut builder,
    );
    let released = emit_current_scope_managed_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"));
    assert_eq!(format!("{retained:?}").matches("inc_ref").count(), 1);
    assert_eq!(format!("{released:?}").matches("dec_ref").count(), 2);
}

#[test]
fn table_bindings_release_owned_handles_at_scope_exit() {
    let value_type = "Table<Str, Int>";
    let (_codegen, mut builder) = test_builder();
    let original = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "original".into(),
        },
    };
    let shared = MirPattern {
        ty: None,
        kind: MirPatternKind::Var {
            name: "shared".into(),
        },
    };
    let moved = bind_pattern_operand(
        &original,
        "%value".into(),
        "ptr".into(),
        Some(value_type),
        false,
        &mut builder,
    );
    let shared_binding = bind_pattern_operand(
        &shared,
        "%shared_value".into(),
        "ptr".into(),
        Some(value_type),
        false,
        &mut builder,
    );
    let released = emit_current_scope_unique_releases(None, &mut builder);

    assert!(!format!("{moved:?}").contains("inc_ref"), "{value_type}");
    assert!(!format!("{shared_binding:?}").contains("inc_ref"));
    assert_eq!(
        format!("{released:?}")
            .matches("reml_effect_release_owner_slot_v1")
            .count(),
        2,
        "{value_type}"
    );

    for symbol in [
        "reml_table_insert_checked_v2",
        "reml_table_remove_checked_v2",
    ] {
        assert!(
            super::super::uses_collection_value_ptr_abi(symbol),
            "{symbol}"
        );
    }
    assert!(super::super::uses_collection_void_result_abi(
        "reml_table_insert_checked_v2"
    ));
    assert!(super::super::uses_collection_void_result_abi(
        "reml_slot_set_checked_v1"
    ));
    assert!(super::super::uses_owned_boxed_closure_result_abi(
        "reml_slot_get_checked_v1"
    ));
    for symbol in [
        "Result_u002Ematch",
        "Result::match",
        "Result.match",
        "Result_u002Eunwrap_or_else",
        "Option.expect",
    ] {
        assert!(
            super::super::uses_owned_boxed_closure_result_abi(symbol),
            "{symbol}"
        );
    }
    // 返すのは箱に入った値そのものなので、中身を取り出さない。
    for symbol in ["Result.or_else", "Result.to_option"] {
        assert!(super::super::uses_collection_value_ptr_abi(symbol));
        assert!(
            !super::super::uses_owned_boxed_closure_result_abi(symbol),
            "{symbol}"
        );
    }
}

#[test]
fn path_pattern_payload_keeps_its_pointer_when_shadowing_a_string() {
    let (_codegen, mut builder) = test_builder();
    let outer = MirExpr {
        id: 1,
        span: None,
        ty: "Str".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "path".into(),
        },
    };
    let expr_map = HashMap::from([(outer.id, &outer)]);

    for path_type in ["Path", "PathBuf"] {
        let instructions = bind_pattern_value_with_source(
            "path",
            "%payload".into(),
            "ptr",
            "result.Ok",
            Some(path_type),
            &expr_map,
            &mut builder,
        );
        assert_eq!(builder.resolve_local("path").unwrap().ty, "ptr");
        assert!(!format!("{instructions:?}").contains("reml_unbox_string"));
    }
}

#[test]
fn process_child_lowers_to_a_dedicated_release_at_match_arm_exit() {
    let (_codegen, mut builder) = test_builder();
    let bound = bind_pattern_value_with_source(
        "child",
        "%child_payload".into(),
        "ptr",
        "result.Ok",
        Some("std.system.process.Child"),
        &HashMap::new(),
        &mut builder,
    );
    assert_eq!(format!("{bound:?}").matches("inc_ref").count(), 1);

    let released = format!(
        "{:?}",
        emit_current_scope_unique_releases(None, &mut builder)
    );
    assert_eq!(
        released
            .matches("reml_std_system_process_child_release_v1")
            .count(),
        1
    );

    let escaped = format!(
        "{:?}",
        emit_current_scope_unique_releases(Some("child"), &mut builder)
    );
    assert!(!escaped.contains("reml_std_system_process_child_release_v1"));
}

#[test]
fn managed_arguments_returned_from_match_arms_are_retained_before_the_merge() {
    let (_codegen, mut builder) = test_builder();
    builder.bind_local(
        "items".into(),
        LocalBinding {
            ptr: "%items_addr".into(),
            value_operand: None,
            ty: "ptr".into(),
            source_ty: Some("List<Token>".into()),
            is_parse_parser: false,
        },
    );
    let branch = MirExpr {
        id: 1,
        span: None,
        ty: "List<Token>".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "items".into(),
        },
    };
    let expr_map = HashMap::from([(1, &branch)]);

    let (_, _, instrs) = emit_body_value(7, 0, 1, &expr_map, "ptr", &mut builder);
    let rendered = format!("{instrs:?}");
    assert!(rendered.contains("Load"), "{rendered}");
    assert!(rendered.contains("inc_ref"), "{rendered}");
}

#[test]
fn entry_block_with_match_tail_uses_operand_block_lowering() {
    let codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
    let shared = codegen.llvm_shared_context();
    let exprs = vec![
        MirExpr {
            id: 1,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Block {
                statements: Vec::new(),
                tail: Some(2),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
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
                arms: vec![MirMatchArm {
                    pattern: MirPattern {
                        ty: None,
                        kind: MirPatternKind::Wildcard,
                    },
                    guard: None,
                    alias: None,
                    body: 4,
                }],
                lowering: None,
            },
        },
        MirExpr {
            id: 3,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "1".into(),
            },
        },
        MirExpr {
            id: 4,
            span: None,
            ty: "Int".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: "0".into(),
            },
        },
    ];
    let expr_map = exprs
        .iter()
        .map(|expr| (expr.id, expr))
        .collect::<HashMap<_, _>>();
    assert!(
        super::super::branch_value_needs_operand_blocks(1, &expr_map),
        "a branch block with a match tail requires operand block lowering"
    );

    let (_blocks, llvm_blocks) =
        super::super::lower_entry_expr_to_blocks("match_tail", &exprs, 1, &[], "i64", &shared);
    assert!(
        llvm_blocks
            .iter()
            .any(|block| block.label.contains("match")),
        "match tail should be lowered into control-flow blocks"
    );
    let diagnostics = codegen.finish_module("match_tail").lowering_diagnostics;
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != "backend.lowering.misplaced_match_expression"),
        "match tail must not reach value lowering: {diagnostics:?}"
    );
}

#[test]
fn nested_constructor_pattern_checks_child_constructor_tag() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Constructor {
            name: "Binary".into(),
            args: vec![
                MirPattern {
                    ty: None,
                    kind: MirPatternKind::Constructor {
                        name: "Add".into(),
                        args: Vec::new(),
                    },
                },
                MirPattern {
                    ty: None,
                    kind: MirPatternKind::Var {
                        name: "left".into(),
                    },
                },
                MirPattern {
                    ty: None,
                    kind: MirPatternKind::Var {
                        name: "right".into(),
                    },
                },
            ],
        },
    };

    let (_cond, instrs) = super::super::emit_nested_pattern_cond(
        &mut builder,
        &pattern,
        "%expr",
        "ptr",
        "expr",
        "miss",
        "nested",
        &mut super::super::PatternChoices::default(),
    );
    let rendered = format!("{instrs:?}");
    assert!(rendered.contains("reml_is_ctor_Binary"), "{rendered}");
    assert!(rendered.contains("reml_is_ctor_Add"), "{rendered}");
    assert!(rendered.contains("reml_tuple_get"), "{rendered}");
}

#[test]
fn top_level_tuple_pattern_checks_nested_constructor_tags() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Tuple {
            elements: vec![
                MirPattern {
                    ty: None,
                    kind: MirPatternKind::Constructor {
                        name: "TInt".into(),
                        args: Vec::new(),
                    },
                },
                MirPattern {
                    ty: None,
                    kind: MirPatternKind::Constructor {
                        name: "TBool".into(),
                        args: Vec::new(),
                    },
                },
            ],
        },
    };

    let (_cond, instrs) = super::super::emit_pattern_cond(
        &mut builder,
        &pattern,
        "%pair",
        "ptr",
        "pair",
        "miss",
        "tuple",
        &mut super::super::PatternChoices::default(),
    );
    let rendered = format!("{instrs:?}");
    assert!(rendered.contains("reml_is_ctor_TInt"), "{rendered}");
    assert!(rendered.contains("reml_is_ctor_TBool"), "{rendered}");
    assert!(rendered.contains("reml_tuple_get"), "{rendered}");
}

#[test]
fn char_literal_pattern_compares_the_scalar_value() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Literal {
            summary: r#"{"kind":"char","value":"q"}"#.into(),
        },
    };

    let (_cond, instrs) = super::super::emit_pattern_cond(
        &mut builder,
        &pattern,
        "%ch",
        "ptr",
        "ch",
        "miss",
        "char",
        &mut super::super::PatternChoices::default(),
    );
    let rendered = format!("{instrs:?}");
    assert!(rendered.contains("reml_unbox_char"), "{rendered}");
    assert!(rendered.contains("rhs: \"113\""), "{rendered}");
    assert!(!rendered.contains("reml_match_check"), "{rendered}");
}

#[test]
fn unit_literal_pattern_accepts_null_and_option_payload_representations() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Literal {
            summary: "unit".into(),
        },
    };

    for target in ["null", "%some_unit_payload"] {
        let (cond, instrs) = super::super::emit_pattern_cond(
            &mut builder,
            &pattern,
            target,
            "ptr",
            "unit",
            "miss",
            "unit",
            &mut super::super::PatternChoices::default(),
        );
        let rendered = format!("{instrs:?}");
        assert_eq!(cond, "true");
        assert!(
            rendered.contains("Unit has exactly one inhabitant"),
            "{rendered}"
        );
        assert!(!rendered.contains("reml_match_check"), "{rendered}");
    }
}

#[test]
fn integer_literal_pattern_unboxes_opaque_constructor_payload() {
    let (_codegen, mut builder) = test_builder();
    let pattern = MirPattern {
        ty: None,
        kind: MirPatternKind::Literal {
            summary: r#"{"kind":"int","value":42,"raw":"42","base":"base10"}"#.into(),
        },
    };

    let (_cond, instrs) = super::super::emit_pattern_cond(
        &mut builder,
        &pattern,
        "%some_payload",
        "ptr",
        "Some.0",
        "miss",
        "integer",
        &mut super::super::PatternChoices::default(),
    );
    let rendered = format!("{instrs:?}");
    assert!(rendered.contains("reml_unbox_i64"), "{rendered}");
    assert!(rendered.contains("rhs: \"42\""), "{rendered}");
    assert!(
        !rendered.contains("ty: \"i64\", lhs: \"%some_payload\""),
        "{rendered}"
    );
}

#[test]
fn text_pattern_constructor_tags_are_stable_across_user_adts() {
    let names = BTreeSet::from([
        "Add".to_string(),
        "TextPattern::GraphemeSeq".to_string(),
        "TextPattern::Literal".to_string(),
        "Token".to_string(),
    ]);
    let registry = super::super::assign_ctor_tags(&names);
    assert_eq!(registry.tag_for("TextPattern::Literal"), Some(0));
    assert_eq!(registry.tag_for("TextPattern::GraphemeSeq"), Some(1));
    assert_eq!(registry.tag_for("Add"), Some(2));
    assert_eq!(registry.tag_for("Token"), Some(3));
}

#[test]
fn unicode_error_kind_constructor_tags_match_the_runtime_contract() {
    let names = BTreeSet::from([
        "Add".to_string(),
        "UnicodeErrorKind::DecodeFailure".to_string(),
        "UnicodeErrorKind::EncodeFailure".to_string(),
        "UnicodeErrorKind::InvalidIdentifier".to_string(),
        "UnicodeErrorKind::InvalidRange".to_string(),
        "UnicodeErrorKind::InvalidUtf8".to_string(),
        "UnicodeErrorKind::UnsupportedLocale".to_string(),
        "UnicodeErrorKind::UnsupportedScalar".to_string(),
    ]);
    let registry = super::super::assign_ctor_tags(&names);
    for (name, tag) in [
        ("UnicodeErrorKind::InvalidUtf8", 0),
        ("UnicodeErrorKind::UnsupportedScalar", 1),
        ("UnicodeErrorKind::UnsupportedLocale", 2),
        ("UnicodeErrorKind::InvalidIdentifier", 3),
        ("UnicodeErrorKind::InvalidRange", 4),
        ("UnicodeErrorKind::DecodeFailure", 5),
        ("UnicodeErrorKind::EncodeFailure", 6),
    ] {
        assert_eq!(registry.tag_for(name), Some(tag), "{name}");
    }
}

#[test]
fn operand_phi_blocks_typed_result_preserves_branch_outcome_fields() {
    let result = OperandPhiBlocks {
        blocks: vec![BasicBlock {
            label: "merge".into(),
            instrs: vec![],
            terminator: "br end".into(),
        }],
        llvm_blocks: vec![LlvmBlock {
            label: "merge".into(),
            instrs: vec![],
            terminator: LlvmTerminator::Br {
                target: "end".into(),
            },
        }],
        phi_source: Some(("%value".into(), "merge".into())),
        terminated: false,
    };
    assert_eq!(result.blocks.len(), 1);
    assert_eq!(result.llvm_blocks.len(), 1);
    assert_eq!(result.phi_source, Some(("%value".into(), "merge".into())));
    assert!(!result.terminated);
}

#[test]
fn std_diagnostics_audit_canonical_names_are_matched() {
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.builder"),
        Some(BuiltinCallKind::DiagnosticBuilder)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.with_code"),
        Some(BuiltinCallKind::DiagnosticWithCode)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.add_hint"),
        Some(BuiltinCallKind::DiagnosticAddHint)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.attach_audit"),
        Some(BuiltinCallKind::DiagnosticAttachAudit)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.hint_text"),
        Some(BuiltinCallKind::DiagnosticHintText)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.finish"),
        Some(BuiltinCallKind::DiagnosticFinish)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.emit"),
        Some(BuiltinCallKind::DiagnosticEmit)
    ));
    assert!(matches!(
        resolve_canonical("std.errors.diagnostic.new_uuid"),
        Some(BuiltinCallKind::DiagnosticNewUuid)
    ));
    assert!(matches!(
        resolve_canonical("std.system.diagnostics.emit"),
        Some(BuiltinCallKind::DiagnosticsEmit)
    ));
    assert!(matches!(
        resolve_canonical("std.system.audit.emit"),
        Some(BuiltinCallKind::AuditEmit)
    ));
}

#[test]
fn std_runtime_inspect_canonical_names_are_matched() {
    assert!(matches!(
        resolve_canonical("std.system.runtime.platform_info"),
        Some(BuiltinCallKind::RuntimePlatformInfo)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.has_capability"),
        Some(BuiltinCallKind::RuntimeHasCapability)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.plugin.invoke"),
        Some(BuiltinCallKind::RuntimePluginInvoke)
    ));
    assert!(resolve_canonical("std.text.as_bytes").is_none());
    assert!(resolve_canonical("std.text.bytes.decode_utf8").is_none());
    assert!(matches!(
        resolve_canonical("std.system.runtime.execution_scope"),
        Some(BuiltinCallKind::RuntimeExecutionScope)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.verify_capability"),
        Some(BuiltinCallKind::RuntimeVerifyCapability)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.verify_capability_stage"),
        Some(BuiltinCallKind::RuntimeVerifyCapabilityStage)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.verify_requirement_set"),
        Some(BuiltinCallKind::RuntimeVerifyRequirementSet)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.register_bridge"),
        Some(BuiltinCallKind::RuntimeRegisterBridge)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.describe_bridge"),
        Some(BuiltinCallKind::RuntimeDescribeBridge)
    ));
    assert!(matches!(
        resolve_canonical("std.system.runtime.acquire_bridge"),
        Some(BuiltinCallKind::RuntimeAcquireBridge)
    ));
    assert!(matches!(
        resolve_canonical("std.platform.mac.cocoa.foundation.nsstring_utf16_len"),
        Some(BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len)
    ));
    assert!(matches!(
        resolve_canonical("std.platform.system.daemon.daemonize"),
        Some(BuiltinCallKind::PlatformSystemDaemonDaemonize)
    ));
    assert!(matches!(
        resolve_canonical("std.platform.posix.process.spawn"),
        Some(BuiltinCallKind::PlatformPosixProcessSpawn)
    ));
    assert!(matches!(
        resolve_canonical("std.platform.posix.process.spawn_handle"),
        Some(BuiltinCallKind::PlatformPosixProcessSpawnHandle)
    ));
    assert!(matches!(
        resolve_canonical("std.platform.posix.process.wait"),
        Some(BuiltinCallKind::PlatformPosixProcessWait)
    ));
    assert!(matches!(
        resolve_canonical("std.platform.posix.process.kill"),
        Some(BuiltinCallKind::PlatformPosixProcessKill)
    ));
    assert!(matches!(
        resolve_canonical("std.system.inspect.execution_metrics_scope.sub_scope"),
        Some(BuiltinCallKind::InspectSubScope)
    ));
    assert!(matches!(
        resolve_canonical("std.system.inspect.execution_metrics_scope.registry"),
        Some(BuiltinCallKind::InspectRegistry)
    ));
    assert!(matches!(
        resolve_canonical("std.system.inspect.execution_metrics_scope.resolved_limits"),
        Some(BuiltinCallKind::InspectResolvedLimits)
    ));
}

#[test]
fn destructuring_a_returned_tuple_releases_it_after_retaining_managed_elements() {
    let releases = |callee: &str, ty: &str| {
        let (_codegen, mut builder) = test_builder();
        let expression = |id, ty: &str, kind| MirExpr {
            id,
            span: None,
            ty: ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind,
        };
        let name = |name: &str| MirPattern {
            ty: None,
            kind: MirPatternKind::Var { name: name.into() },
        };
        let expressions = [
            expression(
                0,
                &format!("() -> {ty}"),
                MirExprKind::Identifier {
                    summary: callee.into(),
                },
            ),
            expression(
                1,
                ty,
                MirExprKind::Call {
                    callee: 0,
                    args: Vec::new(),
                },
            ),
        ];
        let map = expressions.iter().map(|expr| (expr.id, expr)).collect();
        let statement = MirStmt {
            kind: MirStmtKind::Let {
                pattern: MirPattern {
                    ty: Some(ty.into()),
                    kind: MirPatternKind::Tuple {
                        elements: vec![name("left"), name("right")],
                    },
                },
                value: 1,
                mutable: false,
            },
        };
        let (_, blocks, _) =
            lower_stmt_to_blocks("entry".into(), &statement, None, &map, &mut builder, "next");
        let ir = blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .map(LlvmInstr::describe)
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(ir.matches("@reml_tuple_get").count(), 2, "{ir}");
        let find = |name: &str| ir.rfind(name).map_or(0, |at| at + 1);
        // 要素の参照を増やす前に、タプルを手放してはならない。
        assert!(
            ir.matches("@inc_ref").count() == 0 || find("@inc_ref") < find("@dec_ref"),
            "{ir}"
        );
        (
            ir.matches("@inc_ref").count(),
            ir.matches("@dec_ref").count(),
        )
    };
    assert_eq!(releases("pair", "Tuple<Float, Int>"), (0, 1));
    assert_eq!(releases("pair", "Tuple<List<Int>, Int>"), (1, 1));
    // モジュールの束縛はキャッシュが所有する。
    assert_eq!(
        releases("__reml_module_binding__pair", "Tuple<Float, Int>"),
        (0, 0)
    );
}

/// C ヘッダーで `void` を返す標準関数は、値のない呼び出しとして出力する。
#[test]
fn native_functions_returning_void_have_no_result_value() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../runtime/native/include/reml/stdlib/v3");
    let mut checked = 0;
    for entry in std::fs::read_dir(directory).expect("生成済みのヘッダー") {
        let header = std::fs::read_to_string(entry.expect("ヘッダー").path()).expect("ヘッダーを読む");
        let mut lines = header.lines();
        while let Some(line) = lines.next() {
            if !line.starts_with("#define") || !line.contains("_ABI_VALUE_") {
                continue;
            }
            let symbol = line.split('"').nth(1).expect("記号の名前");
            let declaration = lines.next().expect("関数の宣言");
            let is_void = declaration.starts_with("void ");
            let listed = super::super::uses_collection_void_result_abi(symbol)
                || super::super::value::call::returns_native_void(symbol);
            assert!(!is_void || listed, "{declaration}");
            assert!(is_void || !listed, "{declaration}");
            checked += usize::from(is_void);
        }
    }
    assert!(checked >= 6, "{checked}");
}
