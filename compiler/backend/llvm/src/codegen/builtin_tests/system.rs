//! Tests system output, rejected inputs, and boundaries.
use super::*;

#[test]
fn runtime_inspect_lowering_preserves_output_rejection_and_cleanup() {
    let values: Vec<_> = (0..5)
        .map(|id| MirExpr {
            id,
            span: None,
            ty: "Int64".into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Literal {
                summary: format!(
                    r#"{{"kind":"int","value":{},"raw":"{}","base":"base10"}}"#,
                    id + 1,
                    id + 1
                ),
            },
        })
        .collect();
    let expr_map: HashMap<_, _> = values.iter().map(|v| (v.id, v)).collect();
    let mut output = Vec::new();
    for (kind, arity) in [
        (BuiltinCallKind::RuntimePlatformInfo, 0),
        (BuiltinCallKind::RuntimeHasCapability, 1),
        (BuiltinCallKind::RuntimePluginInvoke, 3),
        (BuiltinCallKind::RuntimeExecutionScope, 5),
        (BuiltinCallKind::RuntimeVerifyCapability, 1),
        (BuiltinCallKind::RuntimeVerifyCapabilityStage, 2),
        (BuiltinCallKind::RuntimeVerifyRequirementSet, 1),
        (BuiltinCallKind::RuntimeRegisterBridge, 1),
        (BuiltinCallKind::RuntimeDescribeBridge, 1),
        (BuiltinCallKind::RuntimeAcquireBridge, 1),
        (BuiltinCallKind::InspectSubScope, 2),
        (BuiltinCallKind::InspectRegistry, 1),
        (BuiltinCallKind::InspectResolvedLimits, 1),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "runtime_fixture");
        let args: Vec<_> = (0..arity).collect();
        let value =
            emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, Some("Result<Int64>"))
                .unwrap_or_else(|| panic!("{kind:?}"));
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        let counter = ssa.counter;
        let declarations = ssa.module_decls.borrow().entries.clone();
        let invalid = vec![usize::MAX; arity + 1];
        assert!(
            emit_builtin_call_with_result(kind, &invalid, &expr_map, &mut ssa, None).is_none(),
            "{kind:?}"
        );
        assert_eq!(ssa.counter, counter, "拒否時に子式を評価しない: {kind:?}");
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert_eq!(ssa.module_decls.borrow().entries.clone(), declarations);
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        output.push(serde_json::json!({"kind":format!("{kind:?}"),"type":value.ty,"operand":value.operand,"instructions":format!("{:?}",value.instrs),"counter":counter,"declarations":declarations}));
    }
    let actual = serde_json::Value::Array(output);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/runtime_inspect_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn diagnostic_dictionary_hint_and_borrowed_emit_preserve_outputs_and_rejection() {
    let mut output = Vec::new();
    for (kind, types) in [
        (BuiltinCallKind::DiagnosticFromError, vec!["Str"]),
        (BuiltinCallKind::DiagnosticFromError, vec!["CollectError"]),
        (BuiltinCallKind::DiagnosticFromError, vec!["Str", "Int64"]),
        (BuiltinCallKind::DiagnosticHintText, vec!["Str"]),
        (BuiltinCallKind::DiagnosticsEmit, vec!["Diagnostic"]),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "diagnostic_fixture");
        let values: Vec<_> = types
            .iter()
            .enumerate()
            .map(|(id, ty)| {
                let name = format!("arg{id}");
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
        let args: Vec<_> = (0..types.len()).collect();
        let emitted =
            emit_builtin_call_with_result(kind, &args, &expr_map, &mut ssa, None).unwrap();
        assert!(ssa.lowering_diagnostics.borrow().is_empty(), "{kind:?}");
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        output.push(serde_json::json!({"kind":format!("{kind:?}"),"types":types,"type":emitted.ty,"operand":emitted.operand,"instructions":format!("{:?}",emitted.instrs),"declarations":ssa.module_decls.borrow().entries,"counter":ssa.counter}));
    }
    for kind in [
        BuiltinCallKind::DiagnosticBuilder,
        BuiltinCallKind::DiagnosticWithCode,
        BuiltinCallKind::DiagnosticAddHint,
        BuiltinCallKind::DiagnosticAttachAudit,
        BuiltinCallKind::DiagnosticFromError,
        BuiltinCallKind::DiagnosticHintText,
        BuiltinCallKind::DiagnosticFinish,
        BuiltinCallKind::DiagnosticEmit,
        BuiltinCallKind::DiagnosticNewUuid,
        BuiltinCallKind::DiagnosticsEmit,
        BuiltinCallKind::AuditEmit,
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "diagnostic_rejection");
        assert!(emit_builtin_call_with_result(
            kind,
            &[usize::MAX; 5],
            &HashMap::new(),
            &mut ssa,
            None
        )
        .is_none());
        assert_eq!(ssa.counter, 0, "{kind:?}");
        assert!(ssa.module_decls.borrow().entries.is_empty());
        assert!(ssa.lowering_diagnostics.borrow().is_empty());
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    }
    let context = CodegenContext::new(
        crate::target_machine::TargetMachineBuilder::new().build(),
        Vec::new(),
    );
    let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "unsupported_dictionary");
    let error = MirExpr {
        id: 0,
        span: None,
        ty: "Int64".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: r#"{"kind":"int","value":7,"raw":"7","base":"base10"}"#.into(),
        },
    };
    assert!(emit_builtin_call_with_result(
        BuiltinCallKind::DiagnosticFromError,
        &[0],
        &HashMap::from([(0, &error)]),
        &mut ssa,
        None
    )
    .is_none());
    assert!(ssa.counter > 0, "元の拒否は引数評価/boxingの後で行う");
    assert!(ssa.parse_arg_cleanup_scopes.is_empty());
    assert!(ssa.closure_arg_cleanup_scopes.is_empty());
    output.push(serde_json::json!({"unsupported_dictionary_counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    let actual = serde_json::Value::Array(output);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/diagnostic_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn config_rejects_missing_identity_before_evaluating_arguments() {
    let kinds = [
        BuiltinCallKind::ConfigCompare,
        BuiltinCallKind::ConfigApplyDiff,
        BuiltinCallKind::ConfigDecodePatch,
        BuiltinCallKind::ConfigLoad,
        BuiltinCallKind::ConfigParseYamlStream,
        BuiltinCallKind::ConfigValidate,
    ];
    for kind in kinds {
        let arity = match kind {
            BuiltinCallKind::ConfigCompare | BuiltinCallKind::ConfigApplyDiff => 3,
            BuiltinCallKind::ConfigDecodePatch => 4,
            _ => 2,
        };
        for (args, hint) in [
            (vec![usize::MAX; 5], None),
            (vec![usize::MAX; arity], None),
            (vec![usize::MAX; arity], Some("Unit")),
        ] {
            let context = CodegenContext::new(
                crate::target_machine::TargetMachineBuilder::new().build(),
                Vec::new(),
            );
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "config_rejection");
            assert!(
                emit_builtin_call_with_result(kind, &args, &HashMap::new(), &mut ssa, hint)
                    .is_none(),
                "{kind:?}"
            );
            assert_eq!(ssa.counter, 0, "identity拒否前に子式を評価しない: {kind:?}");
            assert!(ssa.module_decls.borrow().entries.is_empty());
            assert!(ssa.lowering_diagnostics.borrow().is_empty());
            assert!(ssa.parse_arg_cleanup_scopes.is_empty());
            assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        }
    }
}

#[test]
fn platform_lowering_preserves_abi_outputs_and_arity_rejection() {
    let mut outputs = Vec::new();
    for (kind, source_types) in [
        (
            BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len,
            vec!["Str"],
        ),
        (
            BuiltinCallKind::PlatformSystemDaemonDaemonize,
            vec!["DaemonOptions"],
        ),
        (BuiltinCallKind::PlatformPosixProcessSpawn, vec!["Str"]),
        (
            BuiltinCallKind::PlatformPosixProcessSpawnHandle,
            vec!["Str", "List<Str>"],
        ),
        (
            BuiltinCallKind::PlatformPosixProcessWait,
            vec!["ProcessHandle"],
        ),
        (
            BuiltinCallKind::PlatformPosixProcessKill,
            vec!["ProcessHandle"],
        ),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::for_triple(
                crate::target_machine::Triple::AppleDarwinArm64,
            )
            .build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "platform_fixture");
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
        "../../../tests/fixtures/platform_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn platform_lowering_rejects_unavailable_targets_before_evaluating_arguments() {
    use crate::target_machine::{TargetMachineBuilder, Triple};
    for (kind, target, arity) in [
        (
            BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len,
            Triple::LinuxGNU,
            1,
        ),
        (
            BuiltinCallKind::PlatformPosixProcessSpawnHandle,
            Triple::WindowsMSVC,
            2,
        ),
        (
            BuiltinCallKind::PlatformPosixProcessKill,
            Triple::Wasm32WasiP2,
            1,
        ),
    ] {
        let context =
            CodegenContext::new(TargetMachineBuilder::for_triple(target).build(), Vec::new());
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "platform_fixture");
        let value = emit_builtin_call_with_result(
            kind,
            &vec![usize::MAX; arity],
            &HashMap::new(),
            &mut ssa,
            None,
        )
        .unwrap();
        assert!(value.instrs.is_empty());
        assert!(ssa.module_decls.borrow().entries.is_empty());
        let diagnostics = ssa.lowering_diagnostics.borrow();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            diagnostics[0].code,
            "backend.lowering.platform_target_unsupported"
        );
    }
}
