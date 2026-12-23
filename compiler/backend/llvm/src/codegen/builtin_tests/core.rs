//! Tests core lowering output, rejected inputs, and boundaries.
use super::*;

#[test]
fn zero_arg_constructor_preserves_abi_and_rejection() {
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
        (BuiltinCallKind::MapEmpty, 0),
        (BuiltinCallKind::MapEmptyMap, 0),
        (BuiltinCallKind::SetEmpty, 0),
        (BuiltinCallKind::SetEmptySet, 0),
        (BuiltinCallKind::FfiDslInt, 0),
        (BuiltinCallKind::FfiDslDouble, 0),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "constructor_fixture");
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
        "../../../tests/fixtures/zero_arg_constructor_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn lsp_constructor_preserves_server_and_severity_intrinsics() {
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
        (BuiltinCallKind::LspServer, 0),
        (BuiltinCallKind::LspDiagnosticSeverityError, 0),
        (BuiltinCallKind::LspDiagnosticSeverityWarning, 0),
        (BuiltinCallKind::LspDiagnosticSeverityInformation, 0),
        (BuiltinCallKind::LspDiagnosticSeverityHint, 0),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "lsp_constructor_fixture");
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
        "../../../tests/fixtures/lsp_constructor_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn call_value_lowering_preserves_constructor_direct_and_indirect_ownership() {
    let mut outputs = Vec::new();
    for (name, types, result_ty, indirect, callee_ty) in [
        (
            "ordinary",
            vec!["Int64", "Bool"],
            "Int64",
            false,
            "(Int64, Bool) -> Int64",
        ),
        (
            "Some",
            vec!["Int64"],
            "Option<Int64>",
            false,
            "(Int64) -> Option<Int64>",
        ),
        (
            "Some",
            vec!["Str"],
            "Option<Str>",
            false,
            "(Str) -> Option<Str>",
        ),
        ("Demo", vec![], "Demo", false, "() -> Demo"),
        ("Demo", vec!["Int64"], "Demo", false, "(Int64) -> Demo"),
        ("Demo", vec!["Str"], "Demo", false, "(Str) -> Demo"),
        ("Demo", vec!["Pointer"], "Demo", false, "(Pointer) -> Demo"),
        (
            "Demo",
            vec!["Int64", "Pointer"],
            "Demo",
            false,
            "(Int64, Pointer) -> Demo",
        ),
        (
            "Ok",
            vec![],
            "Result<Unit, Str>",
            false,
            "() -> Result<Unit, Str>",
        ),
        (
            "Ok",
            vec!["Int64"],
            "Result<Int64, Str>",
            false,
            "(Int64) -> Result<Int64, Str>",
        ),
        (
            "Ok",
            vec!["Pointer"],
            "Result<Pointer, Str>",
            false,
            "(Pointer) -> Result<Pointer, Str>",
        ),
        (
            "Ok",
            vec!["Int64", "Bool"],
            "Result<Tuple, Str>",
            false,
            "(Int64, Bool) -> Result<Tuple, Str>",
        ),
        (
            "Err",
            vec!["Str"],
            "Result<Int64, Str>",
            false,
            "(Str) -> Result<Int64, Str>",
        ),
        (
            "reml_slot_set_checked_v1",
            vec!["Slot<Int64>", "Int64"],
            "Unit",
            false,
            "(&write Slot<Int64>, Int64) -> Unit",
        ),
        ("closure", vec!["Int64"], "Int64", true, "(Int64) -> Int64"),
        ("closure", vec!["Int64"], "Bool", true, "(Int64) -> Bool"),
        ("closure", vec!["Str"], "Str", true, "(Str) -> Str"),
        (
            "closure",
            vec!["Pointer"],
            "Pointer",
            true,
            "(Pointer) -> Pointer",
        ),
        ("closure", vec!["Int64"], "Pointer", true, "Int64"),
    ] {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "call_value_fixture");
        ssa.ctor_registry =
            std::rc::Rc::new(assign_ctor_tags(&std::collections::BTreeSet::from([
                "Demo".into(),
            ])));
        if indirect {
            let llvm_ty = if callee_ty == "Int64" {
                "i64".into()
            } else {
                ssa.pointer_type()
            };
            ssa.bind_local(
                name.into(),
                LocalBinding {
                    ptr: String::new(),
                    value_operand: Some("%closure".into()),
                    ty: llvm_ty,
                    source_ty: Some(callee_ty.into()),
                    is_parse_parser: false,
                },
            );
        }
        let mut exprs = vec![MirExpr {
            id: 0,
            span: None,
            ty: callee_ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Identifier {
                summary: name.into(),
            },
        }];
        for (index, ty) in types.iter().enumerate() {
            let id = index + 1;
            let local = format!("arg{id}");
            let llvm_ty = map_type_token_to_llvm(ty, &ssa).unwrap_or_else(|| ssa.pointer_type());
            ssa.bind_local(
                local.clone(),
                LocalBinding {
                    ptr: String::new(),
                    value_operand: Some(format!("%arg{id}")),
                    ty: llvm_ty,
                    source_ty: Some((*ty).into()),
                    is_parse_parser: false,
                },
            );
            exprs.push(MirExpr {
                id,
                span: None,
                ty: (*ty).into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier { summary: local },
            });
        }
        let args = (1..=types.len()).collect();
        exprs.push(MirExpr {
            id: 99,
            span: None,
            ty: result_ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind: MirExprKind::Call { callee: 0, args },
        });
        let map: HashMap<_, _> = exprs.iter().map(|expr| (expr.id, expr)).collect();
        let value = emit_value_expr(99, &map, &mut ssa);
        assert!(ssa.parse_arg_cleanup_scopes.is_empty());
        assert!(ssa.closure_arg_cleanup_scopes.is_empty());
        outputs.push(serde_json::json!({"callee":name,"types":types,"result_type":result_ty,"indirect":indirect,"callee_type":callee_ty,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow())}));
    }
    let actual = serde_json::Value::Array(outputs);
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/call_value_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn inline_builtin_matrix_preserves_arity_output_diagnostics_and_cleanup() {
    let literal = serde_json::json!({"kind":{"kind":"literal", "value":{"kind":"int","value":1,"raw":"1","base":"base10"}}, "ty":"Int"});
    let kinds = inline_builtin_kinds();
    let mut actual = Vec::new();
    for kind in kinds {
        for arity in 0..=8 {
            let context = inline_builtin_context(kind);
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "inline_matrix");
            let args = vec![literal.clone(); arity];
            let value = emit_inline_builtin_call(kind, &args, &mut ssa);
            actual.push(serde_json::json!({"kind":format!("{kind:?}"),"arity":arity,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow()),"parse_scopes":ssa.parse_arg_cleanup_scopes.len(),"closure_scopes":ssa.closure_arg_cleanup_scopes.len()}));
        }
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/inline_builtin_matrix.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

fn inline_builtin_context(kind: BuiltinCallKind) -> CodegenContext {
    use crate::target_machine::{TargetMachineBuilder, Triple};
    let triple = match kind {
        BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len => Triple::AppleDarwinArm64,
        _ => Triple::LinuxGNU,
    };
    CodegenContext::new(TargetMachineBuilder::for_triple(triple).build(), Vec::new())
}

fn inline_builtin_kinds() -> [BuiltinCallKind; 247] {
    [
        BuiltinCallKind::MathAbs,
        BuiltinCallKind::MathCheckedAdd,
        BuiltinCallKind::MathCheckedDiv,
        BuiltinCallKind::MathCheckedMul,
        BuiltinCallKind::MathCheckedSub,
        BuiltinCallKind::MathRoundInto,
        BuiltinCallKind::MathTryInto,
        BuiltinCallKind::MathCos,
        BuiltinCallKind::MathExp,
        BuiltinCallKind::MathLog,
        BuiltinCallKind::MathMax,
        BuiltinCallKind::MathMin,
        BuiltinCallKind::MathPow,
        BuiltinCallKind::MathSaturatingAdd,
        BuiltinCallKind::MathSaturatingSub,
        BuiltinCallKind::MathSign,
        BuiltinCallKind::MathSin,
        BuiltinCallKind::MathSqrt,
        BuiltinCallKind::MathTan,
        BuiltinCallKind::MathWrappingAdd,
        BuiltinCallKind::PrintStr,
        BuiltinCallKind::PrintlnStr,
        BuiltinCallKind::EprintlnStr,
        BuiltinCallKind::IoStreamFlush,
        BuiltinCallKind::IoStreamRead,
        BuiltinCallKind::IoStreamReadExact,
        BuiltinCallKind::IoStreamWrite,
        BuiltinCallKind::IoStreamWriteAll,
        BuiltinCallKind::IterCollect,
        BuiltinCallKind::IterTryCollect,
        BuiltinCallKind::IterFold,
        BuiltinCallKind::MapEmpty,
        BuiltinCallKind::MapEmptyMap,
        BuiltinCallKind::SetEmpty,
        BuiltinCallKind::SetEmptySet,
        BuiltinCallKind::RawAddrOf,
        BuiltinCallKind::RawDebugRepr,
        BuiltinCallKind::RawCheckAlignment,
        BuiltinCallKind::RawBoundsCheck,
        BuiltinCallKind::RawRead,
        BuiltinCallKind::RawReadUnaligned,
        BuiltinCallKind::RawRequireNonNull,
        BuiltinCallKind::RawWrite,
        BuiltinCallKind::RawWriteUnaligned,
        BuiltinCallKind::RawCopyTo,
        BuiltinCallKind::RawCopyNonoverlapping,
        BuiltinCallKind::RawFill,
        BuiltinCallKind::FfiDslInt,
        BuiltinCallKind::FfiDslDouble,
        BuiltinCallKind::RuntimePlatformInfo,
        BuiltinCallKind::RuntimeHasCapability,
        BuiltinCallKind::RuntimePluginInvoke,
        BuiltinCallKind::TextPrettyCstPrinter,
        BuiltinCallKind::TextPrettyCstDoc,
        BuiltinCallKind::TextPrettyRender,
        BuiltinCallKind::RuntimeExecutionScope,
        BuiltinCallKind::RuntimeVerifyCapability,
        BuiltinCallKind::RuntimeVerifyCapabilityStage,
        BuiltinCallKind::RuntimeVerifyRequirementSet,
        BuiltinCallKind::RuntimeRegisterBridge,
        BuiltinCallKind::RuntimeDescribeBridge,
        BuiltinCallKind::RuntimeAcquireBridge,
        BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len,
        BuiltinCallKind::PlatformSystemDaemonDaemonize,
        BuiltinCallKind::PlatformPosixProcessSpawn,
        BuiltinCallKind::PlatformPosixProcessSpawnHandle,
        BuiltinCallKind::PlatformPosixProcessWait,
        BuiltinCallKind::PlatformPosixProcessKill,
        BuiltinCallKind::InspectSubScope,
        BuiltinCallKind::InspectRegistry,
        BuiltinCallKind::InspectResolvedLimits,
        BuiltinCallKind::DiagnosticBuilder,
        BuiltinCallKind::DiagnosticWithCode,
        BuiltinCallKind::DiagnosticAddHint,
        BuiltinCallKind::DiagnosticAttachAudit,
        BuiltinCallKind::DiagnosticFromError,
        BuiltinCallKind::DiagnosticHintText,
        BuiltinCallKind::DiagnosticFinish,
        BuiltinCallKind::DiagnosticEmit,
        BuiltinCallKind::DiagnosticNewUuid,
        BuiltinCallKind::DiagnosticWithDomain,
        BuiltinCallKind::DiagnosticWithSeverity,
        BuiltinCallKind::DiagnosticWithSpan,
        BuiltinCallKind::ErrorsEnsure,
        BuiltinCallKind::ErrorsEnsureNotNull,
        BuiltinCallKind::ErrorsOptionMap,
        BuiltinCallKind::ErrorsOptionNone,
        BuiltinCallKind::ErrorsOptionOkOr,
        BuiltinCallKind::ErrorsOptionSome,
        BuiltinCallKind::ErrorsResultAndThen,
        BuiltinCallKind::ErrorsResultErr,
        BuiltinCallKind::ErrorsResultIsErr,
        BuiltinCallKind::ErrorsResultIsOk,
        BuiltinCallKind::ErrorsResultMap,
        BuiltinCallKind::ErrorsResultMapError,
        BuiltinCallKind::ErrorsResultOk,
        BuiltinCallKind::ErrorsResultUnwrapOr,
        BuiltinCallKind::DiagnosticsEmit,
        BuiltinCallKind::AuditEmit,
        BuiltinCallKind::ConfigCompare,
        BuiltinCallKind::ConfigApplyDiff,
        BuiltinCallKind::ConfigLoad,
        BuiltinCallKind::ConfigParseYamlStream,
        BuiltinCallKind::ConfigValidate,
        BuiltinCallKind::AsyncPayloadSleepMs,
        BuiltinCallKind::AsyncPayloadWaitIoMs,
        BuiltinCallKind::AsyncPayloadSleepMsCancelable,
        BuiltinCallKind::AsyncPayloadCancelAfterMs,
        BuiltinCallKind::AsyncPayloadTimeout,
        BuiltinCallKind::AsyncTimeout,
        BuiltinCallKind::AsyncCancelTokenNew,
        BuiltinCallKind::AsyncCancelTokenFree,
        BuiltinCallKind::AsyncCancelTokenCancel,
        BuiltinCallKind::AsyncWithTaskScope,
        BuiltinCallKind::AsyncWithTaskScopeOptions,
        BuiltinCallKind::ParsePrecedence,
        BuiltinCallKind::ParsePrecedenceLevel,
        BuiltinCallKind::ParsePrecedenceBuild,
        BuiltinCallKind::ParseOk,
        BuiltinCallKind::ParseChar,
        BuiltinCallKind::ParseDoNotation,
        BuiltinCallKind::ParseExpectKeyword,
        BuiltinCallKind::ParseExpectSymbol,
        BuiltinCallKind::ParseFailWithExpectations,
        BuiltinCallKind::ParseU64,
        BuiltinCallKind::ParseRequireNfc,
        BuiltinCallKind::ParseSpanEmpty,
        BuiltinCallKind::ParseStreamDemandHint,
        BuiltinCallKind::ParseStreamOutcome,
        BuiltinCallKind::ParseStringCaseInsensitive,
        BuiltinCallKind::ParseWarnConfusable,
        BuiltinCallKind::ParseSpace,
        BuiltinCallKind::ParseFail,
        BuiltinCallKind::ParseFailError,
        BuiltinCallKind::ParseEof,
        BuiltinCallKind::ParseRule,
        BuiltinCallKind::ParseLabel,
        BuiltinCallKind::ParseRuleWith,
        BuiltinCallKind::ParseLabelWith,
        BuiltinCallKind::ParseThen,
        BuiltinCallKind::ParseAndThen,
        BuiltinCallKind::ParseSkipL,
        BuiltinCallKind::ParseSkipR,
        BuiltinCallKind::ParseOr,
        BuiltinCallKind::ParseMap,
        BuiltinCallKind::ParseChoice,
        BuiltinCallKind::ParseCut,
        BuiltinCallKind::ParseCutHere,
        BuiltinCallKind::ParseAttempt,
        BuiltinCallKind::ParseTrace,
        BuiltinCallKind::ParseOpt,
        BuiltinCallKind::ParseMany,
        BuiltinCallKind::ParseMany1,
        BuiltinCallKind::ParseRepeat,
        BuiltinCallKind::ParseSepBy,
        BuiltinCallKind::ParseSepBy1,
        BuiltinCallKind::ParseManyTill,
        BuiltinCallKind::ParseBetween,
        BuiltinCallKind::ParsePreceded,
        BuiltinCallKind::ParseTerminated,
        BuiltinCallKind::ParseDelimited,
        BuiltinCallKind::ParseRecover,
        BuiltinCallKind::ParseRecoverWithDefault,
        BuiltinCallKind::ParseRecoverUntil,
        BuiltinCallKind::ParseRecoverWithInsert,
        BuiltinCallKind::ParseRecoverWithContext,
        BuiltinCallKind::ParseRecoverMissing,
        BuiltinCallKind::ParsePanicUntil,
        BuiltinCallKind::ParsePanicBlock,
        BuiltinCallKind::ParseSyncTo,
        BuiltinCallKind::ParseLexeme,
        BuiltinCallKind::ParseLexemeWith,
        BuiltinCallKind::ParsePadded,
        BuiltinCallKind::ParseLookahead,
        BuiltinCallKind::ParseNotFollowedBy,
        BuiltinCallKind::ParseChainl1,
        BuiltinCallKind::ParseChainr1,
        BuiltinCallKind::ParsePosition,
        BuiltinCallKind::ParseSpanned,
        BuiltinCallKind::ParseSpan,
        BuiltinCallKind::ParseSymbol,
        BuiltinCallKind::ParseKeyword,
        BuiltinCallKind::ParseSymbolWith,
        BuiltinCallKind::ParseKeywordWith,
        BuiltinCallKind::LexSatisfy,
        BuiltinCallKind::LexUnicodeCategory,
        BuiltinCallKind::LexUnicodeScript,
        BuiltinCallKind::LexUnicodeProperty,
        BuiltinCallKind::LexString,
        BuiltinCallKind::LexOneOf,
        BuiltinCallKind::LexNoneOf,
        BuiltinCallKind::LexTakeWhile,
        BuiltinCallKind::LexTakeWhile1,
        BuiltinCallKind::LexTill,
        BuiltinCallKind::LexTake,
        BuiltinCallKind::LexTakeCodepoints,
        BuiltinCallKind::LexGrapheme,
        BuiltinCallKind::LexLineEnding,
        BuiltinCallKind::LexBol,
        BuiltinCallKind::LexEol,
        BuiltinCallKind::LexIndentEq,
        BuiltinCallKind::LexIndentGt,
        BuiltinCallKind::LexColumn,
        BuiltinCallKind::LexPeek,
        BuiltinCallKind::LexWhitespace,
        BuiltinCallKind::LexSpaces0,
        BuiltinCallKind::LexHspace0,
        BuiltinCallKind::LexHspace1,
        BuiltinCallKind::LexVspace0,
        BuiltinCallKind::LexCommentLine,
        BuiltinCallKind::LexCommentBlock,
        BuiltinCallKind::LexConfigTrivia,
        BuiltinCallKind::LexConfigLexeme,
        BuiltinCallKind::LexConfigSymbol,
        BuiltinCallKind::LexSkipMany,
        BuiltinCallKind::LexTrim,
        BuiltinCallKind::LexTrimWith,
        BuiltinCallKind::LexToken,
        BuiltinCallKind::LexIdentifier,
        BuiltinCallKind::LexForbidBidiControls,
        BuiltinCallKind::LexNumericOverflowError,
        BuiltinCallKind::LexNumericParseError,
        BuiltinCallKind::LexInt10,
        BuiltinCallKind::LexIntAuto,
        BuiltinCallKind::LexInt,
        BuiltinCallKind::LexFloat,
        BuiltinCallKind::LexStringLit,
        BuiltinCallKind::LexStringRaw,
        BuiltinCallKind::LexStringRawHash,
        BuiltinCallKind::LexStringMultiline,
        BuiltinCallKind::LexCharLit,
        BuiltinCallKind::LexLayout,
        BuiltinCallKind::ParseLayoutToken,
        BuiltinCallKind::ParseRun,
        BuiltinCallKind::ParseRunPartial,
        BuiltinCallKind::ParseRunWithCst,
        BuiltinCallKind::ParseDiagnosticsFirstMessage,
        BuiltinCallKind::ParseRunConfigDefault,
        BuiltinCallKind::ParseRunConfigBuilder,
        BuiltinCallKind::LspServer,
        BuiltinCallKind::LspDiagnosticSeverityError,
        BuiltinCallKind::LspDiagnosticSeverityWarning,
        BuiltinCallKind::LspDiagnosticSeverityInformation,
        BuiltinCallKind::LspDiagnosticSeverityHint,
        BuiltinCallKind::ParseOpBuilderNew,
        BuiltinCallKind::ParseOpBuilderLevel,
        BuiltinCallKind::ParseOpBuilderBuild,
    ]
}

#[test]
fn inline_builtin_children_preserve_owned_parser_and_rejection() {
    let inputs = [
        (
            "文字列",
            serde_json::json!({"kind":"literal", "value":{"kind":"string","value":"あ\n\""}}),
        ),
        (
            "parser一時値",
            serde_json::json!({"kind":"call","callee":{"kind":"field_access","target":{"kind":"identifier","name":"Parse"},"field":"eof"},"args":[]}),
        ),
        (
            "unit",
            serde_json::json!({"kind":"literal", "value":{"kind":"unit"}}),
        ),
        (
            "lambda本体欠損",
            serde_json::json!({"kind":"lambda","params":[]}),
        ),
        (
            "CollectError辞書",
            serde_json::json!({"kind":"literal", "ty":"CollectError", "value":{"kind":"int","value":1,"raw":"1","base":"base10"}}),
        ),
    ];
    let mut actual = Vec::new();
    for (input_name, input) in inputs {
        for kind in inline_builtin_kinds() {
            for arity in 0..=6 {
                let context = inline_builtin_context(kind);
                let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "inline_children");
                let args = vec![input.clone(); arity];
                let value = emit_inline_builtin_call(kind, &args, &mut ssa);
                let mut parser_owners: Vec<_> =
                    ssa.owned_parse_temporaries.iter().cloned().collect();
                parser_owners.sort();
                let mut closure_owners: Vec<_> =
                    ssa.owned_closure_temporaries.iter().cloned().collect();
                closure_owners.sort();
                actual.push(serde_json::json!({"input":input_name,"kind":format!("{kind:?}"),"arity":arity,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow()),"parse_scopes":ssa.parse_arg_cleanup_scopes.len(),"closure_scopes":ssa.closure_arg_cleanup_scopes.len(),"parser_owners":parser_owners,"closure_owners":closure_owners}));
            }
        }
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/inline_builtin_children.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn inline_array_elements_preserve_output_state_and_recovery() {
    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/array_element_cases.json"
    ))
    .unwrap();
    let mut actual = Vec::new();
    for bound in [false, true] {
        for case in &cases {
            let mut context = CodegenContext::new(
                crate::target_machine::TargetMachineBuilder::new().build(),
                Vec::new(),
            );
            if bound {
                context.record_layouts = std::rc::Rc::new(HashMap::from([
                    ("Example".into(), vec!["x".into()]),
                    ("Record<unknown>".into(), vec!["x".into()]),
                ]));
                context.ctor_registry = std::rc::Rc::new(CtorRegistry {
                    tags: std::collections::BTreeMap::from([("MyCtor".into(), 9)]),
                    ..CtorRegistry::default()
                });
            }
            let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "array_element");
            if bound {
                for (name, ty, source) in [
                    ("n", "i64", "Int"),
                    ("s", ssa.string_type().as_str(), "Str"),
                    ("t", "ptr", "Tuple<Int,Str>"),
                    ("record", "ptr", "Example"),
                ] {
                    ssa.bind_local(
                        name.into(),
                        LocalBinding {
                            ptr: format!("%{name}_addr"),
                            value_operand: Some(format!("%{name}")),
                            ty: ty.into(),
                            source_ty: Some(source.into()),
                            is_parse_parser: false,
                        },
                    );
                }
                ssa.rec_binding_name = Some("recfn".into());
                ssa.rec_inline_override = Some("outer".into());
            }
            let value = emit_array_element_expr(&case["node"], &mut ssa);
            let mut parser_owners: Vec<_> = ssa.owned_parse_temporaries.iter().cloned().collect();
            parser_owners.sort();
            let mut closure_owners: Vec<_> =
                ssa.owned_closure_temporaries.iter().cloned().collect();
            closure_owners.sort();
            let row = serde_json::json!({"name":case["name"],"bound":bound,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow()),"strings":ssa.string_pool.borrow().render_globals(),"functions":format!("{:?}",ssa.inline_lambda_functions.borrow()),"parser_owners":parser_owners,"closure_owners":closure_owners,"parse_scopes":ssa.parse_arg_cleanup_scopes,"closure_scopes":ssa.closure_arg_cleanup_scopes,"rec_override":ssa.rec_inline_override,"rec_cell_used":ssa.rec_cell_in_use});
            // Normalize only the process-wide lambda numbering, then compare the full instruction, function body, SSA, and ownership output.
            let mut normalized = row.to_string();
            for (index, function) in ssa.inline_lambda_functions.borrow().iter().enumerate() {
                normalized = normalized.replace(&function.name, &format!("@inline_lambda_{index}"));
            }
            actual.push(serde_json::from_str::<serde_json::Value>(&normalized).unwrap());
        }
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/array_element_lowering.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn inline_field_special_preserves_aggregate_and_standard_constructor() {
    let ident = |name: &str| serde_json::json!({"kind":"identifier","name":name});
    let field = |target: serde_json::Value, name: &str| serde_json::json!({"kind":"field_access","target":target,"field":name});
    let eof = serde_json::json!({"kind":"call","callee":field(ident("Parse"),"eof"),"args":[]});
    let run = serde_json::json!({"kind":"call","callee":field(ident("Parse"),"run"),"args":[eof,{"kind":"literal","value":{"kind":"string","value":""}}]});
    let cases = [
        ("BomHandling.Auto", field(ident("BomHandling"), "Auto")),
        (
            "BomHandling.Require",
            field(ident("BomHandling"), "Require"),
        ),
        ("BomHandling.Ignore", field(ident("BomHandling"), "Ignore")),
        (
            "std.io.BomHandling.Auto",
            field(ident("std.io.BomHandling"), "Auto"),
        ),
        ("aggregate.value", field(run.clone(), "value")),
        ("aggregate.unknown", field(run, "unknown")),
    ];
    let mut actual = Vec::new();
    for (name, node) in cases {
        let context = CodegenContext::new(
            crate::target_machine::TargetMachineBuilder::new().build(),
            Vec::new(),
        );
        let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "field_special");
        let value = emit_array_element_expr(&node, &mut ssa);
        let instrs = format!("{:?}", value.instrs);
        if name == "aggregate.value" {
            assert!(
                instrs.contains("ExtractValue"),
                "aggregate payloadの経路を通る: {instrs}"
            );
        }
        if name.contains("BomHandling") {
            assert!(
                instrs.contains("inline_standard_ctor"),
                "標準constructor経路を通る: {instrs}"
            );
        }
        actual.push(serde_json::json!({"name":name,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow()),"strings":ssa.string_pool.borrow().render_globals()}));
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/inline_field_special.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn inline_time_constructor_preserves_payload_arity_and_owner() {
    let mut actual = Vec::new();
    let payloads = [
        serde_json::json!({"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}),
        serde_json::json!({"kind":"literal","value":{"kind":"string","value":"日本語"}}),
        serde_json::json!({"kind":"identifier","name":"n"}),
    ];
    for owner in ["TimeFormat", "std.time.TimeFormat"] {
        for field in ["Rfc3339", "Unix", "Custom"] {
            let callee = serde_json::json!({"kind":"field_access","target":{"kind":"identifier","name":owner},"field":field});
            let mut nodes = vec![
                ("field".to_string(), callee.clone()),
                (
                    "args欠損".into(),
                    serde_json::json!({"kind":"call","callee":callee}),
                ),
            ];
            for arity in 0..=2 {
                for (payload_index, payload) in payloads.iter().enumerate() {
                    nodes.push((format!("arity{arity}/payload{payload_index}"),serde_json::json!({"kind":"call","callee":callee,"args":vec![payload.clone();arity]})));
                }
            }
            for (case_name, node) in nodes {
                let context = CodegenContext::new(
                    crate::target_machine::TargetMachineBuilder::new().build(),
                    Vec::new(),
                );
                let mut ssa = LlvmBuilder::new(&context.llvm_shared_context(), "time_constructor");
                ssa.bind_local(
                    "n".into(),
                    LocalBinding {
                        ptr: "%n_addr".into(),
                        value_operand: Some("%n".into()),
                        ty: "ptr".into(),
                        source_ty: Some("Int".into()),
                        is_parse_parser: false,
                    },
                );
                let value = emit_array_element_expr(&node, &mut ssa);
                let instrs = format!("{:?}", value.instrs);
                let takes_constructor = if field == "Custom" {
                    case_name.starts_with("arity1")
                } else {
                    case_name == "field" || case_name.starts_with("arity0")
                };
                if takes_constructor {
                    assert!(
                        instrs.contains("time_ctor"),
                        "constructor前処理を通る: {instrs}"
                    );
                }
                actual.push(serde_json::json!({"owner":owner,"field":field,"case":case_name,"value":format!("{value:?}"),"counter":ssa.counter,"declarations":ssa.module_decls.borrow().entries,"diagnostics":format!("{:?}",ssa.lowering_diagnostics.borrow()),"strings":ssa.string_pool.borrow().render_globals()}));
            }
        }
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/inline_time_constructor.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
