//! Generated mapping from canonical API and runtime IDs to backend builtin lowering.

#[path = "builtin_api_routes/custom_hooks.rs"]
mod custom_hooks;
#[path = "builtin_api_routes/direct_symbols.rs"]
mod direct_symbols;
#[path = "builtin_api_routes/lifecycle.rs"]
mod lifecycle;
/// Preserves canonical owner paths and the existing precedence of generated routes, official packages, and profiles.
pub(super) fn resolve_direct_symbol(id: StdApiId) -> Option<&'static str> {
    direct_symbols::resolve_generated_direct_symbol(id)
        .or_else(|| resolve_official_package_direct_symbol(id))
        .or_else(|| resolve_runtime_profile_direct_symbol(id))
}

/// Adapter for official packages that preserves the owner in the authored contract.
fn resolve_official_package_direct_symbol(id: StdApiId) -> Option<&'static str> {
    direct_symbols::resolve_official_package_direct_symbol(id)
}

/// Adapter for profiles that preserves the owner in the authored contract.
fn resolve_runtime_profile_direct_symbol(id: StdApiId) -> Option<&'static str> {
    direct_symbols::resolve_runtime_profile_direct_symbol(id)
}
pub(super) use lifecycle::{resolve_type_lifecycle, TypeLifecycleAbi};

use super::BuiltinCallKind;
use reml_api_ids::{RuntimeCallId, StdApiId};
use reml_contracts::execution::runtime_operation;

#[path = "generated/stdlib_v3/builtin.rs"]
mod generated_v3_builtin;
#[path = "generated/stdlib_v3/collections.rs"]
mod generated_v3_collections;
#[path = "generated/stdlib_v3/concurrency.rs"]
mod generated_v3_concurrency;
#[path = "generated/stdlib_v3/encode.rs"]
mod generated_v3_encode;
#[path = "generated/stdlib_v3/errors.rs"]
mod generated_v3_errors;
#[path = "generated/stdlib_v3/interop.rs"]
mod generated_v3_interop;
#[path = "generated/stdlib_v3/interop-platform.rs"]
mod generated_v3_interop_platform;
#[path = "generated/stdlib_v3/intrinsics.rs"]
mod generated_v3_intrinsics;
#[path = "generated/stdlib_v3/io.rs"]
mod generated_v3_io;
#[path = "generated/stdlib_v3/math.rs"]
mod generated_v3_math;
#[path = "generated/stdlib_v3/net.rs"]
mod generated_v3_net;
#[path = "generated/stdlib_v3/observability.rs"]
mod generated_v3_observability;
#[path = "generated/stdlib_v3/parse.rs"]
mod generated_v3_parse;
#[path = "generated/stdlib_v3/path.rs"]
mod generated_v3_path;
#[path = "generated/stdlib_v3/platform.rs"]
mod generated_v3_platform;
#[path = "generated/stdlib_v3/random-crypto-identity.rs"]
mod generated_v3_random_crypto_identity;
#[path = "generated/stdlib_v3/system.rs"]
mod generated_v3_system;
#[path = "generated/stdlib_v3/testing-tooling.rs"]
mod generated_v3_testing_tooling;
#[path = "generated/stdlib_v3/text.rs"]
mod generated_v3_text;
#[path = "generated/stdlib_v3/time.rs"]
mod generated_v3_time;

/// Contract lookup for diagnosing unimplemented collections routes before generic closure fallback.
pub(super) fn unsupported_collections_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_builtin::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
        .or_else(|| {
            generated_v3_collections::ROUTES
                .iter()
                .find(|route| route.id == id.0 && route.route == "unsupported")
                .map(|route| route.canonical_path)
        })
}

/// Contract lookup for diagnosing unimplemented time routes before generic closure fallback.
pub(super) fn unsupported_time_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_time::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Uses the physical path because relocated official text functions share some legacy API IDs.
pub(super) fn unsupported_text_path(path: &str) -> Option<&'static str> {
    generated_v3_text::ROUTES
        .iter()
        .find(|route| route.canonical_path == path && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Contract lookup for diagnosing unimplemented concurrency routes before generic closure fallback.
pub(super) fn unsupported_concurrency_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_concurrency::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Contract lookup for diagnosing unimplemented encoding routes before generic closure fallback.
pub(super) fn unsupported_encode_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_encode::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Rejects unsupported logical-only error targets by canonical ID.
pub(super) fn unsupported_errors_api(id: StdApiId) -> Option<&'static str> {
    if id == StdApiId::from_canonical_path("std.errors.diagnostic.from_str") {
        return None;
    }
    generated_v3_errors::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Reports unimplemented I/O routes by canonical name before generic closure fallback.
pub(super) fn unsupported_io_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_io::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Contract lookup for diagnosing unimplemented interop routes before generic closure fallback.
pub(super) fn unsupported_interop_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_interop::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
        .or_else(|| {
            generated_v3_interop_platform::ROUTES
                .iter()
                .find(|route| route.id == id.0 && route.route == "unsupported")
                .map(|route| route.canonical_path)
        })
}

/// Contract lookup for diagnosing unimplemented platform routes before generic closure fallback.
pub(super) fn unsupported_platform_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_platform::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

/// Contract lookup for diagnosing unimplemented system routes before generic closure fallback.
pub(super) fn unsupported_system_api(id: StdApiId) -> Option<&'static str> {
    generated_v3_system::ROUTES
        .iter()
        .find(|route| route.id == id.0 && route.route == "unsupported")
        .map(|route| route.canonical_path)
}

#[cfg(test)]
fn generated_v3_routes(
) -> impl Iterator<Item = (u64, &'static str, &'static str, Option<&'static str>)> {
    generated_v3_builtin::ROUTES
        .iter()
        .map(|route| (route.id, route.canonical_path, route.route, route.symbol))
        .chain(
            generated_v3_collections::ROUTES
                .iter()
                .map(|route| (route.id, route.canonical_path, route.route, route.symbol)),
        )
        .chain(
            generated_v3_math::ROUTES
                .iter()
                .map(|route| (route.id, route.canonical_path, route.route, route.symbol)),
        )
        .chain(
            generated_v3_text::ROUTES
                .iter()
                .map(|route| (route.id, route.canonical_path, route.route, route.symbol)),
        )
}

/// Typed handlers ordered to match the `custom_llvm` rows in the generated parse `ROUTES`.
/// The generated contract defines the IDs and route classifications. This array only maps lowering variants.
const PARSE_CUSTOM_HANDLERS: &[BuiltinCallKind] = &[
    BuiltinCallKind::ParseAndThen,
    BuiltinCallKind::ParseAttempt,
    BuiltinCallKind::ParseBetween,
    BuiltinCallKind::LexBol,
    BuiltinCallKind::ParseChainl1,
    BuiltinCallKind::ParseChainr1,
    BuiltinCallKind::LexCharLit,
    BuiltinCallKind::LexSatisfy,
    BuiltinCallKind::ParseChoice,
    BuiltinCallKind::LexColumn,
    BuiltinCallKind::LexCommentBlock,
    BuiltinCallKind::LexCommentLine,
    BuiltinCallKind::LexConfigLexeme,
    BuiltinCallKind::LexConfigSymbol,
    BuiltinCallKind::LexConfigTrivia,
    BuiltinCallKind::ParseCut,
    BuiltinCallKind::ParseCutHere,
    BuiltinCallKind::ParseDelimited,
    BuiltinCallKind::ParseDiagnosticsFirstMessage,
    BuiltinCallKind::ParseEof,
    BuiltinCallKind::LexEol,
    BuiltinCallKind::ParseFail,
    BuiltinCallKind::ParseFailError,
    BuiltinCallKind::LexFloat,
    BuiltinCallKind::LexForbidBidiControls,
    BuiltinCallKind::LexGrapheme,
    BuiltinCallKind::LexHspace0,
    BuiltinCallKind::LexHspace1,
    BuiltinCallKind::LexIdentifier,
    BuiltinCallKind::LexIndentEq,
    BuiltinCallKind::LexIndentGt,
    BuiltinCallKind::LexInt,
    BuiltinCallKind::LexInt10,
    BuiltinCallKind::LexIntAuto,
    BuiltinCallKind::ParseKeyword,
    BuiltinCallKind::ParseKeywordWith,
    BuiltinCallKind::ParseLabel,
    BuiltinCallKind::ParseLabelWith,
    BuiltinCallKind::LexLayout,
    BuiltinCallKind::ParseLayoutToken,
    BuiltinCallKind::ParseSkipL,
    BuiltinCallKind::ParseLexeme,
    BuiltinCallKind::ParseLexemeWith,
    BuiltinCallKind::LexLineEnding,
    BuiltinCallKind::ParseLookahead,
    BuiltinCallKind::ParseMany,
    BuiltinCallKind::ParseMany1,
    BuiltinCallKind::ParseManyTill,
    BuiltinCallKind::ParseMap,
    BuiltinCallKind::ParseMap,
    BuiltinCallKind::LexNoneOf,
    BuiltinCallKind::ParseNotFollowedBy,
    BuiltinCallKind::LexNumericOverflowError,
    BuiltinCallKind::LexNumericParseError,
    BuiltinCallKind::ParseOk,
    BuiltinCallKind::LexOneOf,
    BuiltinCallKind::ParseOpBuilderNew,
    BuiltinCallKind::ParsePrecedence,
    BuiltinCallKind::ParseOpt,
    BuiltinCallKind::ParseOr,
    BuiltinCallKind::ParseOr,
    BuiltinCallKind::ParsePadded,
    BuiltinCallKind::LexPeek,
    BuiltinCallKind::ParsePosition,
    BuiltinCallKind::ParsePreceded,
    BuiltinCallKind::ParseRecover,
    BuiltinCallKind::ParseRecoverUntil,
    BuiltinCallKind::ParseRecoverWithContext,
    BuiltinCallKind::ParseRecoverWithDefault,
    BuiltinCallKind::ParseRecoverWithInsert,
    BuiltinCallKind::ParsePanicBlock,
    BuiltinCallKind::ParsePanicUntil,
    BuiltinCallKind::ParseRecoverMissing,
    BuiltinCallKind::ParseSyncTo,
    BuiltinCallKind::ParseRepeat,
    BuiltinCallKind::ParseRule,
    BuiltinCallKind::ParseRuleWith,
    BuiltinCallKind::ParseRun,
    BuiltinCallKind::ParseRunConfigBuilder,
    BuiltinCallKind::ParseRunConfigDefault,
    BuiltinCallKind::ParseRunPartial,
    BuiltinCallKind::LexSatisfy,
    BuiltinCallKind::ParseSepBy,
    BuiltinCallKind::ParseSepBy1,
    BuiltinCallKind::ParseSkipL,
    BuiltinCallKind::ParseSkipL,
    BuiltinCallKind::LexSkipMany,
    BuiltinCallKind::ParseSkipR,
    BuiltinCallKind::ParseSkipR,
    BuiltinCallKind::ParseSpace,
    BuiltinCallKind::LexSpaces0,
    BuiltinCallKind::ParseSpan,
    BuiltinCallKind::ParseSpanned,
    BuiltinCallKind::LexString,
    BuiltinCallKind::LexStringLit,
    BuiltinCallKind::LexStringMultiline,
    BuiltinCallKind::LexStringRaw,
    BuiltinCallKind::LexStringRawHash,
    BuiltinCallKind::ParseSymbol,
    BuiltinCallKind::ParseSymbolWith,
    BuiltinCallKind::LexTake,
    BuiltinCallKind::LexTakeCodepoints,
    BuiltinCallKind::LexTakeWhile,
    BuiltinCallKind::LexTakeWhile1,
    BuiltinCallKind::ParseTerminated,
    BuiltinCallKind::ParseThen,
    BuiltinCallKind::ParseThen,
    BuiltinCallKind::LexTill,
    BuiltinCallKind::LexToken,
    BuiltinCallKind::ParseTrace,
    BuiltinCallKind::LexTrim,
    BuiltinCallKind::LexTrimWith,
    BuiltinCallKind::LexUnicodeCategory,
    BuiltinCallKind::LexUnicodeProperty,
    BuiltinCallKind::LexUnicodeScript,
    BuiltinCallKind::LexVspace0,
    BuiltinCallKind::LexWhitespace,
];

/// Custom parse routes resolved by hook key independently of table position.
///
/// Binds the lowering added in S1.3 directly to canonical hook IDs, preserving the generated
/// order of the 119 existing handlers. Every entry must resolve to a handler through `resolve`.
const PARSE_CUSTOM_EXPLICIT_HANDLERS: &[(&str, BuiltinCallKind)] = &[
    ("std-parse-char.lowering-v1", BuiltinCallKind::ParseChar),
    (
        "std-parse-do_notation.lowering-v1",
        BuiltinCallKind::ParseDoNotation,
    ),
    (
        "std-parse-expect_keyword.lowering-v1",
        BuiltinCallKind::ParseExpectKeyword,
    ),
    (
        "std-parse-expect_symbol.lowering-v1",
        BuiltinCallKind::ParseExpectSymbol,
    ),
    (
        "std-parse-fail_with_expectations.lowering-v1",
        BuiltinCallKind::ParseFailWithExpectations,
    ),
    ("std-parse-parse_u64.lowering-v1", BuiltinCallKind::ParseU64),
    (
        "std-parse-require_nfc.lowering-v1",
        BuiltinCallKind::ParseRequireNfc,
    ),
    (
        "std-parse-span-empty.lowering-v1",
        BuiltinCallKind::ParseSpanEmpty,
    ),
    (
        "std-parse-stream-DemandHint.lowering-v1",
        BuiltinCallKind::ParseStreamDemandHint,
    ),
    (
        "std-parse-stream-StreamOutcome.lowering-v1",
        BuiltinCallKind::ParseStreamOutcome,
    ),
    (
        "std-parse-string_case_insensitive.lowering-v1",
        BuiltinCallKind::ParseStringCaseInsensitive,
    ),
    (
        "std-parse-warn_confusable.lowering-v1",
        BuiltinCallKind::ParseWarnConfusable,
    ),
];

const PARSE_CUSTOM_EXPLICIT_PATHS: &[&str] = &[
    "std.parse.char",
    "std.parse.do_notation",
    "std.parse.expect_keyword",
    "std.parse.expect_symbol",
    "std.parse.fail_with_expectations",
    "std.parse.parse_u64",
    "std.parse.require_nfc",
    "std.parse.span.empty",
    "std.parse.stream.DemandHint",
    "std.parse.stream.StreamOutcome",
    "std.parse.string_case_insensitive",
    "std.parse.warn_confusable",
];

pub(super) fn resolve(id: StdApiId) -> Option<BuiltinCallKind> {
    let id = if id == StdApiId::from_canonical_path("std.errors.diagnostic.from_str") {
        StdApiId::from_canonical_path("std.errors.diagnostic.from_error")
    } else {
        id
    };
    if let Some(hook) = generated_v3_math::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_math_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_concurrency::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_concurrency_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_platform::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_platform_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_interop::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_interop_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_intrinsics::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_intrinsics_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_system::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_system_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_builtin::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_builtin_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_errors::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_errors_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_collections::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_collections_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_io::resolve_custom_hook(id.0) {
        return custom_hooks::resolve_io_custom_hook(hook);
    }
    if let Some(hook) = generated_v3_parse::resolve_custom_hook(id.0) {
        if let Some((_, handler)) = PARSE_CUSTOM_EXPLICIT_HANDLERS
            .iter()
            .find(|(candidate, _)| *candidate == hook)
        {
            return Some(*handler);
        }
    }
    let handler_index = generated_v3_parse::ROUTES
        .iter()
        .filter(|route| route.route == "custom_llvm")
        .filter(|route| !PARSE_CUSTOM_EXPLICIT_PATHS.contains(&route.canonical_path))
        .position(|route| route.id == id.0)?;
    PARSE_CUSTOM_HANDLERS.get(handler_index).copied()
}

pub(super) fn resolve_runtime(id: RuntimeCallId) -> Option<BuiltinCallKind> {
    match runtime_operation(id)?.key {
        "base.runtime.async.sleep_ms_payload" => Some(BuiltinCallKind::AsyncPayloadSleepMs),
        "base.runtime.async.wait_io_ms_payload" => Some(BuiltinCallKind::AsyncPayloadWaitIoMs),
        "base.runtime.async.sleep_ms_cancelable_payload" => {
            Some(BuiltinCallKind::AsyncPayloadSleepMsCancelable)
        }
        "base.runtime.async.cancel_after_ms_payload" => {
            Some(BuiltinCallKind::AsyncPayloadCancelAfterMs)
        }
        "base.runtime.async.timeout_payload" => Some(BuiltinCallKind::AsyncPayloadTimeout),
        "base.runtime.async.timeout" => Some(BuiltinCallKind::AsyncTimeout),
        "base.runtime.async.cancel_token_new" => Some(BuiltinCallKind::AsyncCancelTokenNew),
        "base.runtime.async.cancel_token_free" => Some(BuiltinCallKind::AsyncCancelTokenFree),
        "base.runtime.async.cancel_token_cancel" => Some(BuiltinCallKind::AsyncCancelTokenCancel),
        _ => None,
    }
}

#[cfg(test)]
#[path = "builtin_api_routes/tests.rs"]
mod tests;
