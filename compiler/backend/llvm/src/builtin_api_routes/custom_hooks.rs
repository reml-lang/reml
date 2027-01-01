//! Classifies custom hooks by family. The parent module owns the generated lookup and its precedence.
use super::BuiltinCallKind;

pub(super) fn resolve_math_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std.math.abs.portable-lowering-v1" => Some(BuiltinCallKind::MathAbs),
        "std.math.checked_clamp.portable-lowering-v1" => Some(BuiltinCallKind::MathCheckedClamp),
        "std.math.cos.portable-lowering-v1" => Some(BuiltinCallKind::MathCos),
        "std.math.exp.portable-lowering-v1" => Some(BuiltinCallKind::MathExp),
        "std.math.log.portable-lowering-v1" => Some(BuiltinCallKind::MathLog),
        "std.math.max.portable-lowering-v1" => Some(BuiltinCallKind::MathMax),
        "std.math.min.portable-lowering-v1" => Some(BuiltinCallKind::MathMin),
        "std.math.modular.mul.portable-lowering-v1" => Some(BuiltinCallKind::MathModularMul),
        "std.math.modular.pow.portable-lowering-v1" => Some(BuiltinCallKind::MathModularPow),
        "std.math.div_ceil.portable-lowering-v1" => Some(BuiltinCallKind::MathDivCeil),
        "std.math.pow.portable-lowering-v1" => Some(BuiltinCallKind::MathPow),
        "std.math.sign.portable-lowering-v1" => Some(BuiltinCallKind::MathSign),
        "std.math.sin.portable-lowering-v1" => Some(BuiltinCallKind::MathSin),
        "std.math.sqrt.portable-lowering-v1" => Some(BuiltinCallKind::MathSqrt),
        "std.math.tan.portable-lowering-v1" => Some(BuiltinCallKind::MathTan),
        _ => None,
    }
}

pub(super) fn resolve_concurrency_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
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

pub(super) fn resolve_intrinsics_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    use crate::codegen::c_structs::{AtomicOperation, PointerOperation};

    if let Some(kind) = numeric_intrinsic(hook) {
        return Some(kind);
    }
    let operation = match hook {
        "atomic.new" => PointerOperation::NewAtomic,
        "c-pointer.null" | "c-pointer.null-mut" => PointerOperation::Null,
        "c-pointer.as-const" => PointerOperation::AsConst,
        "c-pointer.cast" | "c-pointer.cast-mut" => PointerOperation::Cast,
        "c-pointer.offset" | "c-pointer.offset-mut" => PointerOperation::Offset,
        "c-pointer.is-null" => PointerOperation::IsNull,
        "c-pointer.load" => PointerOperation::Load,
        "c-pointer.store" => PointerOperation::Store,
        "c-pointer.load-field" => PointerOperation::LoadField,
        "c-pointer.store-field" => PointerOperation::StoreField,
        "c-pointer.hold" => PointerOperation::Hold,
        "c-pointer.read-held" => PointerOperation::ReadHeld,
        "c-pointer.take-held" => PointerOperation::TakeHeld,
        "c-pointer.atomic-load" | "atomic.load" => PointerOperation::Atomic(AtomicOperation::Load),
        "c-pointer.atomic-store" | "atomic.store" => PointerOperation::Atomic(AtomicOperation::Store),
        "c-pointer.atomic-exchange" | "atomic.exchange" => PointerOperation::Atomic(AtomicOperation::Update("xchg")),
        "c-pointer.atomic-compare-exchange" | "atomic.compare-exchange" => PointerOperation::Atomic(AtomicOperation::CompareExchange),
        "c-pointer.atomic-fetch-add" | "atomic.fetch-add" => PointerOperation::Atomic(AtomicOperation::Update("add")),
        "c-pointer.atomic-fetch-sub" | "atomic.fetch-sub" => PointerOperation::Atomic(AtomicOperation::Update("sub")),
        "c-pointer.atomic-fetch-and" => PointerOperation::Atomic(AtomicOperation::Update("and")),
        "c-pointer.atomic-fetch-or" => PointerOperation::Atomic(AtomicOperation::Update("or")),
        "c-pointer.atomic-fetch-xor" => PointerOperation::Atomic(AtomicOperation::Update("xor")),
        _ => return None,
    };
    Some(BuiltinCallKind::CPointer(operation))
}

fn numeric_intrinsic(hook: &str) -> Option<BuiltinCallKind> {
    Some(match hook {
        "base.intrinsics.checked.add.portable-lowering-v1" => BuiltinCallKind::MathCheckedAdd,
        "base.intrinsics.checked.pow.portable-lowering-v1" => BuiltinCallKind::MathCheckedPow,
        "base.intrinsics.checked.shl.portable-lowering-v1" => BuiltinCallKind::MathCheckedShl,
        "base.intrinsics.checked.shr.portable-lowering-v1" => BuiltinCallKind::MathCheckedShr,
        "base.intrinsics.bits.count_ones.portable-lowering-v1" => BuiltinCallKind::MathCountOnes,
        "base.intrinsics.bits.trailing_zeros.portable-lowering-v1" => BuiltinCallKind::MathTrailingZeros,
        "base.intrinsics.bits.is_set.portable-lowering-v1" => BuiltinCallKind::MathIsSet,
        "base.intrinsics.bits.lowest_one_mask.portable-lowering-v1" => BuiltinCallKind::MathLowestOneMask,
        "base.intrinsics.bits.logical_shift_right.portable-lowering-v1" => BuiltinCallKind::MathLogicalShiftRight,
        "base.intrinsics.checked.div.portable-lowering-v1" => BuiltinCallKind::MathCheckedDiv,
        "base.intrinsics.checked.mul.portable-lowering-v1" => BuiltinCallKind::MathCheckedMul,
        "base.intrinsics.checked.sub.portable-lowering-v1" => BuiltinCallKind::MathCheckedSub,
        "base.intrinsics.convert.round_into.portable-lowering-v1" => BuiltinCallKind::MathRoundInto,
        "base.intrinsics.convert.try_into.portable-lowering-v1" => BuiltinCallKind::MathTryInto,
        "base.intrinsics.saturating.add.portable-lowering-v1" => BuiltinCallKind::MathSaturatingAdd,
        "base.intrinsics.saturating.sub.portable-lowering-v1" => BuiltinCallKind::MathSaturatingSub,
        "base.intrinsics.wrapping.add.portable-lowering-v1" => BuiltinCallKind::MathWrappingAdd,
        _ => return None,
    })
}

pub(super) fn resolve_system_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        _ => None,
    }
}

pub(super) fn resolve_errors_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "std-errors-diagnostic-add-hint.lowering-v1" => Some(BuiltinCallKind::DiagnosticAddHint),
        "std-errors-diagnostic-builder.lowering-v1" => Some(BuiltinCallKind::DiagnosticBuilder),
        "std-errors-diagnostic-finish.lowering-v1" => Some(BuiltinCallKind::DiagnosticFinish),
        "std-errors-diagnostic-from-error.lowering-v1" => {
            Some(BuiltinCallKind::DiagnosticFromError)
        }
        "std-errors-diagnostic-hint-text.lowering-v1" => Some(BuiltinCallKind::DiagnosticHintText),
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
        _ => None,
    }
}

pub(super) fn resolve_builtin_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
        "base.builtin.iter.collect.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IterCollect)
        }
        "base.builtin.iter.try_collect.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IterTryCollect)
        }
        "base.builtin.iter.fold.lowering-v1" => Some(BuiltinCallKind::IterFold),
        "base.builtin.map.empty.lowering-v1" => Some(BuiltinCallKind::MapEmpty),
        "base.builtin.map.empty_map.lowering-v1" => Some(BuiltinCallKind::MapEmptyMap),
        "base-builtin-option-and-then.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionAndThen),
        "base-builtin-option-map.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionMap),
        "base-builtin-option-none.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionNone),
        "base-builtin-option-ok-or.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionOkOr),
        "base-builtin-option-some.lowering-v1" => Some(BuiltinCallKind::ErrorsOptionSome),
        "base-builtin-result-and-then.lowering-v1" => Some(BuiltinCallKind::ErrorsResultAndThen),
        "base-builtin-result-err.lowering-v1" => Some(BuiltinCallKind::ErrorsResultErr),
        "base-builtin-result-is-err.lowering-v1" => Some(BuiltinCallKind::ErrorsResultIsErr),
        "base-builtin-result-is-ok.lowering-v1" => Some(BuiltinCallKind::ErrorsResultIsOk),
        "base-builtin-result-map.lowering-v1" => Some(BuiltinCallKind::ErrorsResultMap),
        "base-builtin-result-map-error.lowering-v1" => Some(BuiltinCallKind::ErrorsResultMapError),
        "base-builtin-result-ok.lowering-v1" => Some(BuiltinCallKind::ErrorsResultOk),
        "base-builtin-result-unwrap-or.lowering-v1" => Some(BuiltinCallKind::ErrorsResultUnwrapOr),
        _ => None,
    }
}

pub(super) fn resolve_collections_custom_hook(hook: &str) -> Option<BuiltinCallKind> {
    match hook {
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
        "std.io.csv.write_record.static-witness-lowering-v1" => {
            Some(BuiltinCallKind::IoCsvWriteRecord)
        }
        "std.io.json.read.static-witness-lowering-v1" => Some(BuiltinCallKind::IoJsonRead),
        "std.io.json.write.static-witness-lowering-v1" => Some(BuiltinCallKind::IoJsonWrite),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrecognized_hooks_remain_rejected_in_every_family() {
        assert!(resolve_math_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_concurrency_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_platform_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_interop_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_system_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_errors_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_collections_custom_hook("unknown.future-hook-v2").is_none());
        assert!(resolve_io_custom_hook("unknown.future-hook-v2").is_none());
    }
}
