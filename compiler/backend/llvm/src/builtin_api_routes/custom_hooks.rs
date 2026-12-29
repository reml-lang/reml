//! Classifies custom hooks by family. The parent module owns the generated lookup and its precedence.
use super::BuiltinCallKind;

pub(super) fn resolve_math_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std.math.abs.portable-lowering-v1" => Some(BuiltinCallKind::MathAbs),
        "std.math.checked.clamp.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedClamp),
        "std.math.checked.add.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedAdd),
        "std.math.checked.pow.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedPow),
        "std.math.checked.shl.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedShl),
        "std.math.checked.shr.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedShr),
        "std.math.bits.count_ones.portable-lowering-v1" => Some(BuiltinCallKind::MathCountOnes),
        "std.math.bits.trailing_zeros.portable-lowering-v1" => Some(BuiltinCallKind::MathTrailingZeros),
        "std.math.bits.is_set.portable-lowering-v1" => Some(BuiltinCallKind::MathIsSet),
        "std.math.bits.lowest_one_mask.portable-lowering-v1" => Some(BuiltinCallKind::MathLowestOneMask),
        "std.math.bits.logical_shift_right.portable-lowering-v1" => {
            Some(BuiltinCallKind::MathLogicalShiftRight)
        }
        "std.math.checked.div.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedDiv),
        "std.math.checked.mul.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedMul),
        "std.math.checked.sub.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedSub),
        "std.math.convert.round_into.portable-lowering-v1" => Some(BuiltinCallKind::MathRoundInto),
        "std.math.convert.try_into.portable-lowering-v1" => Some(BuiltinCallKind::MathTryInto),
        "std.math.cos.portable-lowering-v1" => Some(BuiltinCallKind::MathCos),
        "std.math.exp.portable-lowering-v1" => Some(BuiltinCallKind::MathExp),
        "std.math.log.portable-lowering-v1" => Some(BuiltinCallKind::MathLog),
        "std.math.max.portable-lowering-v1" => Some(BuiltinCallKind::MathMax),
        "std.math.min.portable-lowering-v1" => Some(BuiltinCallKind::MathMin),
        "std.math.modular.mul.portable-lowering-v1" => Some(BuiltinCallKind::MathModularMul),
        "std.math.modular.pow.portable-lowering-v1" => Some(BuiltinCallKind::MathModularPow),
        "std.math.div_ceil.portable-lowering-v1" => Some(BuiltinCallKind::MathDivCeil),
        "std.math.pow.portable-lowering-v1" => Some(BuiltinCallKind::MathPow),
        "std.math.saturating.add.portable-lowering-v1" => Some(BuiltinCallKind::MathSaturatingAdd),
        "std.math.saturating.sub.portable-lowering-v1" => Some(BuiltinCallKind::MathSaturatingSub),
        "std.math.sign.portable-lowering-v1" => Some(BuiltinCallKind::MathSign),
        "std.math.sin.portable-lowering-v1" => Some(BuiltinCallKind::MathSin),
        "std.math.sqrt.portable-lowering-v1" => Some(BuiltinCallKind::MathSqrt),
        "std.math.tan.portable-lowering-v1" => Some(BuiltinCallKind::MathTan),
        "std.math.wrapping.add.portable-lowering-v1" => Some(BuiltinCallKind::MathWrappingAdd),
        _ => None,
    }
}

pub(super) fn resolve_concurrency_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "atomic.new" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::NewAtomic)),
        "atomic.load" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Load))),
        "atomic.store" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Store))),
        "atomic.exchange" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("xchg")))),
        "atomic.compare-exchange" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::CompareExchange))),
        "atomic.fetch-add" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("add")))),
        "atomic.fetch-sub" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("sub")))),
        "std-concurrency-task-with-task-scope.lowering-v1" => {
            Some(BuiltinCallKind::AsyncWithTaskScope)
        }
        "std-concurrency-task-with-task-scope-options.lowering-v1" => {
            Some(BuiltinCallKind::AsyncWithTaskScopeOptions)
        }
        _ => None,
    }
}

pub(super) fn resolve_platform_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-platform-mac-foundation-nsstring-utf16-len.lowering-v1" => {
            Some(BuiltinCallKind::PlatformMacFoundationNsStringUtf16Len)
        }
        "std-platform-posix-process-kill.lowering-v1" => {
            Some(BuiltinCallKind::PlatformPosixProcessKill)
        }
        "std-platform-posix-process-spawn.lowering-v1" => {
            Some(BuiltinCallKind::PlatformPosixProcessSpawn)
        }
        "std-platform-posix-process-spawn-handle.lowering-v1" => {
            Some(BuiltinCallKind::PlatformPosixProcessSpawnHandle)
        }
        "std-platform-posix-process-wait.lowering-v1" => {
            Some(BuiltinCallKind::PlatformPosixProcessWait)
        }
        "std-platform-system-daemon-daemonize.lowering-v1" => {
            Some(BuiltinCallKind::PlatformSystemDaemonDaemonize)
        }
        _ => None,
    }
}

pub(super) fn resolve_interop_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-interop-c-dsl-int.lowering-v1" => Some(BuiltinCallKind::FfiDslInt),
        "std-interop-c-dsl-double.lowering-v1" => Some(BuiltinCallKind::FfiDslDouble),
        "std-interop-c-raw-addr-of.lowering-v2" => Some(BuiltinCallKind::RawAddrOf),
        "c-pointer.null" | "c-pointer.null-mut" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Null)),
        "c-pointer.as-const" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::AsConst)),
        "c-pointer.cast" | "c-pointer.cast-mut" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Cast)),
        "c-pointer.offset" | "c-pointer.offset-mut" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Offset)),
        "c-pointer.is-null" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::IsNull)),
        "c-pointer.load" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Load)),
        "c-pointer.store" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Store)),
        "c-pointer.load-field" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::LoadField)),
        "c-pointer.store-field" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::StoreField)),
        "c-pointer.hold" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Hold)),
        "c-pointer.read-held" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::ReadHeld)),
        "c-pointer.take-held" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::TakeHeld)),
        "c-pointer.atomic-load" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Load))),
        "c-pointer.atomic-store" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Store))),
        "c-pointer.atomic-exchange" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("xchg")))),
        "c-pointer.atomic-compare-exchange" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::CompareExchange))),
        "c-pointer.atomic-fetch-add" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("add")))),
        "c-pointer.atomic-fetch-sub" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("sub")))),
        "c-pointer.atomic-fetch-and" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("and")))),
        "c-pointer.atomic-fetch-or" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("or")))),
        "c-pointer.atomic-fetch-xor" => Some(BuiltinCallKind::CPointer(crate::codegen::c_structs::PointerOperation::Atomic(crate::codegen::c_structs::AtomicOperation::Update("xor")))),
        "std-interop-c-raw-bounds-check.lowering-v2" => Some(BuiltinCallKind::RawBoundsCheck),
        "std-interop-c-raw-check-alignment.lowering-v2" => Some(BuiltinCallKind::RawCheckAlignment),
        "std-interop-c-raw-copy-nonoverlapping.lowering-v2" => {
            Some(BuiltinCallKind::RawCopyNonoverlapping)
        }
        "std-interop-c-raw-copy-to.lowering-v2" => Some(BuiltinCallKind::RawCopyTo),
        "std-interop-c-raw-debug-repr.lowering-v2" => Some(BuiltinCallKind::RawDebugRepr),
        "std-interop-c-raw-fill.lowering-v2" => Some(BuiltinCallKind::RawFill),
        "std-interop-c-raw-read.lowering-v2" => Some(BuiltinCallKind::RawRead),
        "std-interop-c-raw-read-unaligned.lowering-v2" => Some(BuiltinCallKind::RawReadUnaligned),
        "std-interop-c-raw-require-non-null.lowering-v2" => {
            Some(BuiltinCallKind::RawRequireNonNull)
        }
        "std-interop-c-raw-write.lowering-v2" => Some(BuiltinCallKind::RawWrite),
        "std-interop-c-raw-write-unaligned.lowering-v2" => Some(BuiltinCallKind::RawWriteUnaligned),
        _ => None,
    }
}

pub(super) fn resolve_tools_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-tools-lsp-server.lowering-v1" => Some(BuiltinCallKind::LspServer),
        "std-tools-lsp-DiagnosticSeverity-Error.lowering-v1" => {
            Some(BuiltinCallKind::LspDiagnosticSeverityError)
        }
        "std-tools-lsp-DiagnosticSeverity-Warning.lowering-v1" => {
            Some(BuiltinCallKind::LspDiagnosticSeverityWarning)
        }
        "std-tools-lsp-DiagnosticSeverity-Information.lowering-v1" => {
            Some(BuiltinCallKind::LspDiagnosticSeverityInformation)
        }
        "std-tools-lsp-DiagnosticSeverity-Hint.lowering-v1" => {
            Some(BuiltinCallKind::LspDiagnosticSeverityHint)
        }
        _ => None,
    }
}

pub(super) fn resolve_system_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-system-audit-emit.lowering-v2" => Some(BuiltinCallKind::AuditEmit),
        "std-system-config-compare.witness-lowering-v1" => Some(BuiltinCallKind::ConfigCompare),
        "std-system-config-apply-diff.witness-lowering-v1" => {
            Some(BuiltinCallKind::ConfigApplyDiff)
        }
        "std-system-config-load.witness-lowering-v1" => Some(BuiltinCallKind::ConfigLoad),
        "std-system-config-decode-patch.witness-lowering-v1" => {
            Some(BuiltinCallKind::ConfigDecodePatch)
        }
        "std-system-config-parse-yaml-stream.type-lowering-v1" => {
            Some(BuiltinCallKind::ConfigParseYamlStream)
        }
        "std-system-config-validate.witness-lowering-v1" => Some(BuiltinCallKind::ConfigValidate),
        "std-system-diagnostics-emit.lowering-v1" => Some(BuiltinCallKind::DiagnosticsEmit),
        "std-system-runtime-platform-info.lowering-v1" => {
            Some(BuiltinCallKind::RuntimePlatformInfo)
        }
        "std-system-runtime-has-capability.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeHasCapability)
        }
        "std-system-runtime-plugin-invoke.lowering-v1" => {
            Some(BuiltinCallKind::RuntimePluginInvoke)
        }
        "std-system-runtime-execution-scope.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeExecutionScope)
        }
        "std-system-runtime-verify-capability.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeVerifyCapability)
        }
        "std-system-runtime-verify-capability-stage.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeVerifyCapabilityStage)
        }
        "std-system-runtime-verify-requirement-set.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeVerifyRequirementSet)
        }
        "std-system-runtime-register-bridge.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeRegisterBridge)
        }
        "std-system-runtime-describe-bridge.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeDescribeBridge)
        }
        "std-system-runtime-acquire-bridge.lowering-v1" => {
            Some(BuiltinCallKind::RuntimeAcquireBridge)
        }
        "std-system-inspect-sub-scope.lowering-v1" => Some(BuiltinCallKind::InspectSubScope),
        "std-system-inspect-registry.lowering-v1" => Some(BuiltinCallKind::InspectRegistry),
        "std-system-inspect-resolved-limits.lowering-v1" => {
            Some(BuiltinCallKind::InspectResolvedLimits)
        }
        _ => None,
    }
}

pub(super) fn resolve_errors_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-errors-diagnostic-add-hint.lowering-v1" => Some(BuiltinCallKind::DiagnosticAddHint),
        "std-errors-diagnostic-attach-audit.lowering-v1" => {
            Some(BuiltinCallKind::DiagnosticAttachAudit)
        }
        "std-errors-diagnostic-builder.lowering-v1" => Some(BuiltinCallKind::DiagnosticBuilder),
        "std-errors-diagnostic-emit.lowering-v1" => Some(BuiltinCallKind::DiagnosticEmit),
        "std-errors-diagnostic-finish.lowering-v1" => Some(BuiltinCallKind::DiagnosticFinish),
        "std-errors-diagnostic-from-error.lowering-v1" => {
            Some(BuiltinCallKind::DiagnosticFromError)
        }
        "std-errors-diagnostic-hint-text.lowering-v1" => Some(BuiltinCallKind::DiagnosticHintText),
        "std-errors-diagnostic-new-uuid.lowering-v1" => Some(BuiltinCallKind::DiagnosticNewUuid),
        "std-errors-diagnostic-with-code.lowering-v1" => Some(BuiltinCallKind::DiagnosticWithCode),
        "std-errors-diagnostic-with-domain.lowering-v1" => {
            Some(BuiltinCallKind::DiagnosticWithDomain)
        }
        "std-errors-diagnostic-with-severity.lowering-v1" => {
            Some(BuiltinCallKind::DiagnosticWithSeverity)
        }
        "std-errors-diagnostic-with-span.lowering-v1" => Some(BuiltinCallKind::DiagnosticWithSpan),
        "std-errors-ensure.lowering-v1" => Some(BuiltinCallKind::ErrorsEnsure),
        "std-errors-ensure-not-null.lowering-v1" => Some(BuiltinCallKind::ErrorsEnsureNotNull),
        "std-errors-option-and-then.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionAndThen),
        "std-errors-option-map.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionMap),
        "std-errors-option-none.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionNone),
        "std-errors-option-ok-or.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionOkOr),
        "std-errors-option-some.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionSome),
        "std-errors-result-and-then.lowering-v1" => Some(BuiltinCallKind::ErrorsResultAndThen),
        "std-errors-result-err.lowering-v1" => Some(BuiltinCallKind::ErrorsResultErr),
        "std-errors-result-is-err.lowering-v1" => Some(BuiltinCallKind::ErrorsResultIsErr),
        "std-errors-result-is-ok.lowering-v1" => Some(BuiltinCallKind::ErrorsResultIsOk),
        "std-errors-result-map.lowering-v1" => Some(BuiltinCallKind::ErrorsResultMap),
        "std-errors-result-map-error.lowering-v1" => Some(BuiltinCallKind::ErrorsResultMapError),
        "std-errors-result-ok.lowering-v1" => Some(BuiltinCallKind::ErrorsResultOk),
        "std-errors-result-unwrap-or.lowering-v1" => Some(BuiltinCallKind::ErrorsResultUnwrapOr),
        _ => None,
    }
}

pub(super) fn resolve_collections_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std.collections.iter.collect.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IterCollect)
        }
        "std.collections.iter.try_collect.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IterTryCollect)
        }
        "std.collections.iter.fold.lowering-v1" => Some(BuiltinCallKind::IterFold),
        "std.collections.map.empty.lowering-v1" => Some(BuiltinCallKind::MapEmpty),
        "std.collections.map.empty_map.lowering-v1" => Some(BuiltinCallKind::MapEmptyMap),
        "std.collections.set.empty.lowering-v1" => Some(BuiltinCallKind::SetEmpty),
        "std.collections.set.empty_set.lowering-v1" => Some(BuiltinCallKind::SetEmptySet),
        _ => None,
    }
}

pub(super) fn resolve_io_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std.io.print.lowering-v1" => Some(BuiltinCallKind::PrintStr),
        "std.io.println.lowering-v1" => Some(BuiltinCallKind::PrintlnStr),
        "std.io.eprintln.lowering-v1" => Some(BuiltinCallKind::EprintlnStr),
        "std.io.stream.flush.static-witness-lowering-v1" => Some(BuiltinCallKind::IoStreamFlush),
        "std.io.stream.read.static-witness-lowering-v1" => Some(BuiltinCallKind::IoStreamRead),
        "std.io.stream.read_exact.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IoStreamReadExact)
        }
        "std.io.stream.write.static-witness-lowering-v1" => Some(BuiltinCallKind::IoStreamWrite),
        "std.io.stream.write_all.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IoStreamWriteAll)
        }
        _ => None,
    }
}

pub(super) fn resolve_text_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-text-pretty-cst_printer.lowering-v1" => Some(BuiltinCallKind::TextPrettyCstPrinter),
        "std-text-pretty-cst_doc.lowering-v1" => Some(BuiltinCallKind::TextPrettyCstDoc),
        "std-text-pretty-render.lowering-v1" => Some(BuiltinCallKind::TextPrettyRender),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrecognized_hooks_remain_rejected_in_every_family() {
        assert!(resolve_math_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_concurrency_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_platform_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_interop_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_tools_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_system_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_errors_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_collections_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_io_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_text_custom_hook("unknown.future-hook-v2").is_none());
    }
}
