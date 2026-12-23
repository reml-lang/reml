//! `std.time` FG1 surface/declaration authoring source.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceAlias, SurfaceCatalogEntry, SurfaceDeclaration,
    SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

const SPEC_OWNER: &str = "libraries/std/time/reference.md";
const PORTABLE_TIME_EVIDENCE: &str = "docs/plans/reml-stdlib-api-implementation-master-20260903/documents/p50-time-portable-std-multi-layer-gap-001-architecture-decision.md";
const PORTABLE_TIME_SECOND_EVIDENCE: &str = "docs/plans/reml-stdlib-api-implementation-master-20260903/documents/p50-time-portable-std-multi-layer-gap-002-architecture-decision.md";
const CLOCK_EVIDENCE: &str = "tests/examples/runtime_smoke/std-canonical-time-clock-types.reml";
const WAIT_EVIDENCE: &str = "tests/examples/runtime_smoke/std-canonical-time-cancellable-wait.reml";
const VALUES: &[(&str, &str)] = &[
    ("std.time.add", "arithmetic"),
    ("std.time.add_timestamp", "arithmetic"),
    ("std.time.compare", "arithmetic"),
    ("std.time.deadline.after", "deadline"),
    ("std.time.deadline.has_expired", "deadline"),
    ("std.time.deadline.remaining", "deadline"),
    ("std.time.duration", "duration"),
    ("std.time.elapsed", "arithmetic"),
    ("std.time.instant_now", "clock"),
    ("std.time.now", "clock"),
    ("std.time.sleep", "timer"),
    ("std.time.sleep_until", "timer"),
    ("std.time.testing.advance", "testing"),
    ("std.time.testing.fake_clock", "testing"),
    ("std.time.timer", "timer"),
    ("std.time.duration.seconds", "duration"),
    ("std.time.duration.from_millis", "duration"),
    ("std.time.format", "format"),
    ("std.time.parse", "format"),
    ("std.time.local", "timezone"),
    ("std.time.timezone", "timezone"),
    ("std.time.convert_timezone", "timezone"),
];
const CONSTRUCTORS: &[(&str, u32)] = &[
    ("TimeFormat::Rfc3339", 0),
    ("TimeFormat::Unix", 1),
    ("TimeFormat::Custom", 2),
];
const ERROR_CONSTRUCTORS: &[(&str, u32)] = &[
    ("TimeErrorKind::SystemClockUnavailable", 0),
    ("TimeErrorKind::InvalidTimezone", 1),
    ("TimeErrorKind::TimeOverflow", 2),
    ("TimeErrorKind::InvalidFormat", 3),
];
const TIME_UNIT_CONSTRUCTORS: &[(&str, u32)] = &[
    ("TimeUnit::Seconds", 0),
    ("TimeUnit::Milliseconds", 1),
    ("TimeUnit::Microseconds", 2),
    ("TimeUnit::Nanoseconds", 3),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, subfamily)| value_surface(path, subfamily))
        .collect::<Vec<_>>();
    surfaces.extend([
        record_type("Duration", "duration"),
        opaque_type("Timestamp", "clock", "libraries/std/time/src/mod.rs::Timestamp"),
        opaque_type("Instant", "arithmetic", "libraries/std/time/src/mod.rs::Instant"),
        opaque_type("Timer", "timer", "runtime/src/stdlib/time/portable.rs::TimerOwner"),
        record_type("TimeError", "errors"),
        record_type("Timezone", "timezone"),
        sum_type("TimeErrorKind", "errors", ERROR_CONSTRUCTORS),
        time_format_type(),
        sum_type("TimeUnit", "duration", TIME_UNIT_CONSTRUCTORS),
    ]);
    surfaces.extend(
        CONSTRUCTORS
            .iter()
            .map(|(path, tag)| constructor_surface(path, *tag, "TimeFormat")),
    );
    surfaces.extend(
        ERROR_CONSTRUCTORS
            .iter()
            .map(|(path, tag)| constructor_surface(path, *tag, "TimeErrorKind")),
    );
    surfaces.extend(
        TIME_UNIT_CONSTRUCTORS
            .iter()
            .map(|(path, tag)| constructor_surface(path, *tag, "TimeUnit")),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = surfaces
        .iter()
        .map(|surface| match surface.category {
            StdlibCategory::Value => value_frontend(&surface.canonical_path),
            StdlibCategory::Type | StdlibCategory::Constructor => declaration_frontend(surface),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUES
        .iter()
        .map(|(path, _)| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|(path, _)| direct_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let direct = direct_abi(path).is_some();
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: if direct {
            ExecutionRouteV3::DirectNative {
                abi_key: AbiKey::new(format!("abi:value:{path}")),
            }
        } else {
            ExecutionRouteV3::Unsupported {
                reason: "current LLVM backendから到達可能なcanonical native providerがない".into(),
                owner: "libraries/std/time/src".into(),
                reopen_condition: "canonical LLVM/native providerとfamily fixtureを追加する".into(),
            }
        },
        availability: time_availability(path, direct),
        evidence_policy: EvidencePolicy {
            fixtures: vec![if matches!(path, "std.time.timezone" | "std.time.local") {
                "tests/examples/runtime_smoke/authoring-time-zone-lifecycle-smoke.reml".into()
            } else if path.starts_with("std.time.duration.") || path == "std.time.duration" {
                "tests/examples/runtime_smoke/authoring-time-duration-lifecycle-smoke.reml".into()
            } else if matches!(path, "std.time.sleep" | "std.time.sleep_until") {
                WAIT_EVIDENCE.into()
            } else if has_public_mir(path) {
                CLOCK_EVIDENCE.into()
            } else if direct {
                "runtime/native/src/std_time_exports.c".into()
            } else {
                "libraries/std/time/src".into()
            }],
            required_engines: if has_public_mir(path) {
                vec![Engine::PublicMir, Engine::DirectRuntime, Engine::LlvmAot]
            } else if direct {
                vec![Engine::DirectRuntime, Engine::LlvmAot]
            } else {
                Vec::new()
            },
            owner: "SIC2-W4-time-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if direct {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            "libraries/std/time/src".into()
        },
    }
}

fn has_public_mir(path: &str) -> bool {
    matches!(
        path,
        "std.time.now"
            | "std.time.instant_now"
            | "std.time.elapsed"
            | "std.time.sleep"
            | "std.time.sleep_until"
    )
}

fn time_availability(path: &str, direct: bool) -> AvailabilityContract {
    let rust_portable = matches!(
        path,
        "std.time.add"
            | "std.time.add_timestamp"
            | "std.time.compare"
            | "std.time.deadline.after"
            | "std.time.deadline.has_expired"
            | "std.time.deadline.remaining"
            | "std.time.duration"
            | "std.time.elapsed"
            | "std.time.instant_now"
            | "std.time.sleep"
            | "std.time.sleep_until"
            | "std.time.testing.advance"
            | "std.time.testing.fake_clock"
            | "std.time.timer"
            | "std.time.now"
    );
    let second_slice = matches!(
        path,
        "std.time.instant_now"
            | "std.time.sleep"
            | "std.time.sleep_until"
            | "std.time.testing.advance"
            | "std.time.testing.fake_clock"
            | "std.time.timer"
            | "std.time.now"
    );
    let portable_owner = if second_slice {
        "P50-time-portable-std-multi-layer-gap-002"
    } else {
        "P50-time-portable-std-multi-layer-gap-001"
    };
    let portable_evidence = if second_slice {
        PORTABLE_TIME_SECOND_EVIDENCE
    } else {
        PORTABLE_TIME_EVIDENCE
    };
    let provider = if matches!(path, "std.time.timezone" | "std.time.local") {
        "runtime/src/stdlib/time/carrier.rs"
    } else if rust_portable {
        "runtime/src/stdlib/time/portable.rs"
    } else {
        "runtime/native/src/std_time_exports.c"
    };
    let supported_public_mir = has_public_mir(path);
    let row = |engine, status, owner: &str, evidence: &str| EngineAvailability {
        engine,
        availability: availability(status, owner, evidence),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs",
            ),
            row(
                Engine::PublicMir,
                if supported_public_mir {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "compiler/interpreter",
                "compiler/interpreter/src/lib.rs",
            ),
            row(
                Engine::DirectRuntime,
                Availability::Supported,
                "runtime",
                if direct { provider } else { "libraries/std/time/src" },
            ),
            row(
                Engine::FixedPipeline,
                if supported_public_mir {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "compiler/interpreter",
                "compiler/interpreter/src/lib.rs",
            ),
            row(
                Engine::LlvmAot,
                if direct {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "compiler/backend/llvm",
                if direct {
                    provider
                } else {
                    "compiler/contracts/data/stdlib_implementation_inventory.json"
                },
            ),
            row(
                Engine::Jit,
                Availability::NotAudited,
                "SIC2-W4-time-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            row(
                Engine::Interpreter,
                Availability::NotAudited,
                "SIC2-W4-time-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            row(
                Engine::Wasm,
                if rust_portable {
                    Availability::Unsupported
                } else {
                    Availability::NotAudited
                },
                if rust_portable {
                    portable_owner
                } else {
                    "SIC2-W4-time-FG5"
                },
                if rust_portable {
                    portable_evidence
                } else {
                    "compiler/contracts/data/stdlib_implementation_inventory.json"
                },
            ),
        ],
        targets: vec![
            TargetAvailability {
                target: "native".into(),
                availability: availability(
                    if direct {
                        Availability::Supported
                    } else {
                        Availability::NotAudited
                    },
                    "runtime",
                    if direct { provider } else { "libraries/std/time/src" },
                ),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: availability(
                    if rust_portable {
                        Availability::Unsupported
                    } else {
                        Availability::NotAudited
                    },
                    if rust_portable {
                        portable_owner
                    } else {
                        "SIC2-W4-time-FG5"
                    },
                    if rust_portable {
                        portable_evidence
                    } else {
                        "compiler/contracts/data/stdlib_implementation_inventory.json"
                    },
                ),
            },
        ],
        required_features: if matches!(path, "std.time.timezone" | "std.time.local") {
            vec!["time".into()]
        } else {
            Vec::new()
        },
    }
}

fn availability(status: Availability, owner: &str, evidence: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current family evidenceで実装を確認".into(),
            Availability::Unsupported => "current engine route/providerがない".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "optional profileは未監査として明示".into(),
        },
        owner: owner.into(),
        evidence: (status == Availability::Supported)
            .then(|| evidence.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、engine、target evidenceが変化する".into(),
    }
}

fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = match path {
        "std.time.add" => "reml_std_time_add_v1",
        "std.time.add_timestamp" => "reml_std_time_add_timestamp_v1",
        "std.time.compare" => "reml_std_time_compare_v1",
        "std.time.deadline.after" => "reml_std_time_deadline_after_v1",
        "std.time.deadline.has_expired" => "reml_std_time_deadline_has_expired_v1",
        "std.time.deadline.remaining" => "reml_std_time_deadline_remaining_v1",
        "std.time.duration" => "reml_std_time_duration_v1",
        "std.time.elapsed" => "reml_std_time_elapsed_v1",
        "std.time.instant_now" => "reml_std_time_instant_now_v1",
        "std.time.sleep" => "reml_std_time_sleep_v1",
        "std.time.sleep_until" => "reml_std_time_sleep_until_v1",
        "std.time.testing.advance" => "reml_std_time_testing_advance_v1",
        "std.time.testing.fake_clock" => "reml_std_time_testing_fake_clock_v1",
        "std.time.timer" => "reml_std_time_timer_v1",
        "std.time.now" => "reml_std_time_now",
        "std.time.duration.seconds" => "reml_std_time_duration_seconds",
        "std.time.duration.from_millis" => "reml_std_time_duration_from_millis",
        "std.time.timezone" => "reml_std_time_timezone",
        "std.time.local" => "reml_std_time_local",
        "std.time.format" => "reml_std_time_format_v1",
        "std.time.parse" => "reml_std_time_parse_v1",
        "std.time.convert_timezone" => "reml_std_time_convert_timezone_v1",
        _ => return None,
    };
    let rust_provider = matches!(
        path,
        "std.time.timezone"
            | "std.time.local"
            | "std.time.add"
            | "std.time.add_timestamp"
            | "std.time.compare"
            | "std.time.deadline.after"
            | "std.time.deadline.has_expired"
            | "std.time.deadline.remaining"
            | "std.time.duration"
            | "std.time.elapsed"
            | "std.time.instant_now"
            | "std.time.sleep"
            | "std.time.sleep_until"
            | "std.time.testing.advance"
            | "std.time.testing.fake_clock"
            | "std.time.timer"
            | "std.time.now"
            | "std.time.duration.seconds"
            | "std.time.duration.from_millis"
            | "std.time.format"
            | "std.time.parse"
            | "std.time.convert_timezone"
    );
    let ptr = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    Some(ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: if matches!(path, "std.time.timezone" | "std.time.parse") {
                vec![AbiParameter {
                    name: if path == "std.time.timezone" {
                        "name"
                    } else {
                        "text"
                    }
                    .into(),
                    ty: AbiType::Struct {
                        layout_id: "reml_string_t".into(),
                    },
                    ownership: Ownership::Borrowed,
                }]
                .into_iter()
                .chain((path == "std.time.parse").then(|| ptr("format")))
                .collect()
            } else if path.starts_with("std.time.duration.") {
                vec![AbiParameter {
                    name: "value".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                }]
            } else {
                match path {
                    "std.time.add" => vec![ptr("instant"), ptr("duration")],
                    "std.time.add_timestamp" => vec![ptr("timestamp"), ptr("duration")],
                    "std.time.compare" => vec![ptr("left"), ptr("right")],
                    "std.time.deadline.after" => vec![ptr("duration")],
                    "std.time.deadline.has_expired" | "std.time.deadline.remaining" => {
                        vec![ptr("deadline")]
                    }
                    "std.time.duration" => vec![
                        AbiParameter {
                            name: "value".into(),
                            ty: AbiType::Scalar {
                                scalar: AbiScalar::I64,
                            },
                            ownership: Ownership::Copy,
                        },
                        AbiParameter {
                            name: "unit_tag".into(),
                            ty: AbiType::Scalar {
                                scalar: AbiScalar::I32,
                            },
                            ownership: Ownership::Copy,
                        },
                    ],
                    "std.time.elapsed" => vec![ptr("since")],
                    "std.time.instant_now" | "std.time.now" => Vec::new(),
                    "std.time.sleep" => vec![ptr("duration"), ptr("cancellation")],
                    "std.time.sleep_until" => vec![ptr("deadline"), ptr("cancellation")],
                    "std.time.testing.advance" => vec![ptr("clock"), ptr("duration")],
                    "std.time.testing.fake_clock" => vec![ptr("start")],
                    "std.time.timer" => vec![ptr("interval")],
                    "std.time.format" => vec![ptr("timestamp"), ptr("format")],
                    "std.time.convert_timezone" => {
                        vec![ptr("timestamp"), ptr("from"), ptr("to")]
                    }
                    _ => Vec::new(),
                }
            },
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: if rust_provider {
                ArtifactKind::RustStaticlib
            } else {
                ArtifactKind::NativeArchive
            },
            target: "native".into(),
            feature_condition: if matches!(path, "std.time.timezone" | "std.time.local") {
                vec!["time".into()]
            } else {
                Vec::new()
            },
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: if rust_provider {
                ArtifactProviderStrength::StrongRust
            } else {
                ArtifactProviderStrength::WeakC
            },
            abi_variant: "std-time-v1".into(),
            source_owner: if rust_provider {
                if matches!(path, "std.time.timezone" | "std.time.local") {
                    "runtime/src/stdlib/time/carrier.rs"
                } else {
                    "runtime/src/stdlib/time/portable.rs"
                }
            } else {
                "runtime/native/src/std_time_exports.c"
            }
            .into(),
            implementation_hook: None,
        }],
        runtime_owner: if rust_provider {
            if matches!(path, "std.time.timezone" | "std.time.local") {
                "runtime/src/stdlib/time/carrier.rs"
            } else {
                "runtime/src/stdlib/time/portable.rs"
            }
        } else {
            "not-applicable"
        }
        .into(),
        native_owner: if rust_provider {
            "not-applicable"
        } else {
            "runtime/native/src/std_time_exports.c"
        }
        .into(),
    })
}

fn declaration_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let depends_on = match &surface.declaration {
        SurfaceDeclaration::Constructor(constructor) => vec![RegistrationDependency::Surface {
            key: constructor.owner_type.clone(),
        }],
        _ => Vec::new(),
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: if surface.category == StdlibCategory::Constructor {
            RegistrationPhase::Constructor
        } else {
            RegistrationPhase::StdlibType
        },
        depends_on,
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(time_signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: time_dependencies(path),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_time"
            .into(),
    }
}

fn time_dependencies(path: &str) -> Vec<RegistrationDependency> {
    let names: &[&str] = match path {
        "std.time.add" | "std.time.compare" | "std.time.elapsed" => {
            &["Instant", "Duration", "TimeError"]
        }
        "std.time.add_timestamp" => &["Timestamp", "Duration", "TimeError"],
        "std.time.deadline.after" => &["Duration", "TimeError"],
        "std.time.deadline.has_expired" => &["TimeError"],
        "std.time.deadline.remaining" => &["Duration", "TimeError"],
        "std.time.duration" => &["Duration", "TimeUnit", "TimeError"],
        "std.time.instant_now" => &["Instant", "TimeError"],
        "std.time.sleep" => &["Duration"],
        "std.time.sleep_until" => &[],
        "std.time.testing.advance" => &["Duration", "TimeError"],
        "std.time.testing.fake_clock" => &["Instant", "TimeError"],
        "std.time.timer" => &["Duration", "Timer", "TimeError"],
        "std.time.now" => &["Timestamp", "TimeError"],
        "std.time.duration.seconds" | "std.time.duration.from_millis" => &["Duration"],
        "std.time.format" | "std.time.parse" => &["Timestamp", "TimeFormat"],
        "std.time.local" | "std.time.timezone" => &["Timezone", "TimeError"],
        "std.time.convert_timezone" => &["Timestamp", "Timezone", "TimeError"],
        _ => unreachable!("fixed std.time path"),
    };
    names
        .iter()
        .map(|name| RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        })
        .collect()
}

fn time_signature(path: &str) -> Signature {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (parameters, output) = match path {
        "std.time.add" => (
            vec![named("Instant"), named("Duration")],
            result(named("Instant"), named("TimeError")),
        ),
        "std.time.add_timestamp" => (
            vec![named("Timestamp"), named("Duration")],
            result(named("Timestamp"), named("TimeError")),
        ),
        "std.time.compare" => (vec![named("Instant"), named("Instant")], named("Ordering")),
        "std.time.deadline.after" => (
            vec![named("Duration")],
            result(named("Deadline"), named("TimeError")),
        ),
        "std.time.deadline.has_expired" => (
            vec![named("Deadline")],
            result(TypeExpr::primitive(PrimitiveType::Bool), named("TimeError")),
        ),
        "std.time.deadline.remaining" => (
            vec![named("Deadline")],
            result(named("Duration"), named("TimeError")),
        ),
        "std.time.duration" => (
            vec![int(), named("TimeUnit")],
            result(named("Duration"), named("TimeError")),
        ),
        "std.time.elapsed" => (
            vec![named("Instant")],
            result(named("Duration"), named("TimeError")),
        ),
        "std.time.instant_now" => (vec![], result(named("Instant"), named("TimeError"))),
        "std.time.sleep" => (
            vec![named("Duration"), named("Cancellation")],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("AsyncError"),
            ),
        ),
        "std.time.sleep_until" => (
            vec![named("Deadline"), named("Cancellation")],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("AsyncError"),
            ),
        ),
        "std.time.testing.advance" => (
            vec![named("FakeClock"), named("Duration")],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("TimeError")),
        ),
        "std.time.testing.fake_clock" => (
            vec![named("Instant")],
            result(named("FakeClock"), named("TimeError")),
        ),
        "std.time.timer" => (
            vec![named("Duration")],
            result(named("Timer"), named("TimeError")),
        ),
        "std.time.now" => (vec![], result(named("Timestamp"), named("TimeError"))),
        "std.time.duration.seconds" | "std.time.duration.from_millis" => {
            (vec![int()], named("Duration"))
        }
        "std.time.format" => (
            vec![named("Timestamp"), named("TimeFormat")],
            result(string(), named("Diagnostic")),
        ),
        "std.time.parse" => (
            vec![string(), named("TimeFormat")],
            result(named("Timestamp"), named("Diagnostic")),
        ),
        "std.time.local" => (vec![], result(named("Timezone"), named("TimeError"))),
        "std.time.timezone" => (
            vec![string()],
            result(named("Timezone"), named("TimeError")),
        ),
        "std.time.convert_timezone" => (
            vec![named("Timestamp"), named("Timezone"), named("Timezone")],
            result(named("Timestamp"), named("TimeError")),
        ),
        _ => unreachable!("fixed std.time path"),
    };
    let parameter_count = parameters.len();
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result: output,
        effects: if path == "std.time.now"
            || path == "std.time.instant_now"
            || path == "std.time.timer"
            || path == "std.time.elapsed"
            || path.starts_with("std.time.deadline.")
        {
            EffectSet {
                effects: vec!["time".into()],
                open_row: None,
            }
        } else if matches!(path, "std.time.sleep" | "std.time.sleep_until") {
            EffectSet {
                effects: vec!["time".into(), "io.async".into()],
                open_row: None,
            }
        } else if path == "std.time.testing.advance" {
            EffectSet {
                effects: vec!["write".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: vec![Ownership::Owned; parameter_count],
            result: Ownership::Owned,
        },
    }
}

fn value_surface(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("std.time path").0.into(),
        catalog_family: "time".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn record_type(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let option = |ty| TypeExpr::named("Option", vec![ty]);
    let fields = match path {
        "Duration" => vec![
            ("seconds", TypeExpr::primitive(PrimitiveType::Int)),
            ("nanos", TypeExpr::primitive(PrimitiveType::Int)),
        ],
        "TimeError" => vec![
            ("kind", named("TimeErrorKind")),
            ("message", string()),
            ("timestamp", option(named("Timestamp"))),
            ("timezone", option(string())),
            ("format_pattern", option(string())),
            ("locale", option(string())),
        ],
        "Timezone" => vec![("name", string()), ("offset", named("Duration"))],
        _ => unreachable!("fixed time record"),
    };
    type_surface(
        path,
        subfamily,
        TypeDeclarationKind::Record {
            fields: fields
                .into_iter()
                .enumerate()
                .map(|(layout_index, (name, ty))| RecordField {
                    name: name.into(),
                    ty,
                    layout_index,
                })
                .collect(),
        },
    )
}

fn opaque_type(path: &str, subfamily: &str, owner: &str) -> SurfaceCatalogEntry {
    type_surface(
        path,
        subfamily,
        TypeDeclarationKind::Opaque {
            layout_owner: owner.into(),
        },
    )
}

fn time_format_type() -> SurfaceCatalogEntry {
    sum_type("TimeFormat", "format", CONSTRUCTORS)
}

fn sum_type(path: &str, subfamily: &str, constructors: &[(&str, u32)]) -> SurfaceCatalogEntry {
    type_surface(
        path,
        subfamily,
        TypeDeclarationKind::Sum {
            constructors: constructors
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    )
}

fn type_surface(
    path: &str,
    subfamily: &str,
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.time".into(),
        catalog_family: "time".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn constructor_surface(path: &str, tag: u32, owner: &str) -> SurfaceCatalogEntry {
    let aliases = path
        .strip_prefix("TimeFormat::")
        .map(|variant| {
            vec![SurfaceAlias {
                path: variant.into(),
                owner: "P20b-025".into(),
                removal_gate: Some("M4-major-review".into()),
            }]
        })
        .unwrap_or_default();
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: format!("std.time.{owner}"),
        catalog_family: "time".into(),
        subfamily: Some(
            if owner == "TimeFormat" {
                "format"
            } else if owner == "TimeUnit" {
                "duration"
            } else {
                "errors"
            }
            .into(),
        ),
        aliases,
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: if owner == "TimeFormat" && tag == 2 {
                vec![TypeExpr::primitive(PrimitiveType::String)]
            } else {
                Vec::new()
            },
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;

    #[test]
    fn time_catalog_has_24_values_nine_types_and_11_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("time full contract valid");
        assert_eq!(contract.surfaces.len(), 42);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Value)
                .count(),
            22
        );
        assert_eq!(contract.frontend.len(), 42);
        assert_eq!(contract.execution.len(), 22);
        assert_eq!(contract.artifact_abis.len(), 22);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            9
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            11
        );
    }
    #[test]
    fn time_public_records_and_constructors_preserve_semantics() {
        let contract = catalog_contract();
        for (name, expected) in [
            ("Duration", vec!["seconds", "nanos"]),
            ("Timezone", vec!["name", "offset"]),
            (
                "TimeError",
                vec![
                    "kind",
                    "message",
                    "timestamp",
                    "timezone",
                    "format_pattern",
                    "locale",
                ],
            ),
        ] {
            let surface = contract
                .surfaces
                .iter()
                .find(|s| s.canonical_path == name)
                .unwrap();
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = &surface.declaration
            else {
                panic!("公開recordであること");
            };
            assert_eq!(
                fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(
                fields.iter().map(|f| f.layout_index).collect::<Vec<_>>(),
                (0..fields.len()).collect::<Vec<_>>()
            );
        }
        for (path, tag) in CONSTRUCTORS
            .iter()
            .chain(ERROR_CONSTRUCTORS)
            .chain(TIME_UNIT_CONSTRUCTORS)
        {
            let surface = contract
                .surfaces
                .iter()
                .find(|s| s.canonical_path == *path)
                .unwrap();
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("constructorであること");
            };
            assert_eq!(declaration.explicit_tag, Some(*tag));
            let format = path.starts_with("TimeFormat::");
            assert_eq!(
                declaration.parameters.len(),
                usize::from(format && *tag == 2)
            );
            if let Some(variant) = path.strip_prefix("TimeFormat::") {
                assert_eq!(
                    surface
                        .aliases
                        .iter()
                        .map(|alias| alias.path.clone())
                        .collect::<Vec<_>>(),
                    [variant]
                );
                assert_eq!(surface.source_path(), format!("TimeFormat.{variant}"));
                assert!(surface.aliases.iter().all(|alias| {
                    alias.owner == "P20b-025"
                        && alias.removal_gate.as_deref() == Some("M4-major-review")
                }));
            } else {
                assert!(surface.aliases.is_empty());
            }
        }
    }

    #[test]
    fn instant_now_preserves_time_effect_and_owned_result_abi() {
        let contract = catalog_contract();
        let key = SurfaceKey::from_category_path(StdlibCategory::Value, "std.time.instant_now");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key == key)
            .expect("instant_now frontend contract");
        let signature = frontend.signature.as_ref().expect("signature");
        assert_eq!(signature.effects.effects, vec!["time"]);
        assert_eq!(signature.effects.open_row, None);
        assert_eq!(
            signature.result,
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("Instant", vec![]),
                    TypeExpr::named("TimeError", vec![])
                ],
            )
        );
        assert_eq!(signature.ownership.result, Ownership::Owned);

        let execution = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key == key)
            .expect("instant_now execution contract");
        assert!(matches!(
            execution.route,
            ExecutionRouteV3::DirectNative { .. }
        ));
        assert!(execution.availability.required_features.is_empty());

        let abi = contract
            .artifact_abis
            .iter()
            .find(|entry| entry.logical_operation == "std.time.instant_now")
            .expect("instant_now artifact ABI");
        let AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure,
        } = &abi.shape
        else {
            panic!("instant_now explicit ABI");
        };
        assert!(parameters.is_empty());
        assert_eq!(
            result,
            &AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            }
        );
        assert_eq!(*result_ownership, Ownership::Owned);
        assert_eq!(*failure, FailureEnvelope::None);
        assert!(abi.providers.iter().any(|provider| {
            provider.symbol == "reml_std_time_instant_now_v1"
                && provider.strength == ArtifactProviderStrength::StrongRust
        }));
    }

    #[test]
    fn timezone_has_full_signatures_strong_rust_abi_and_time_feature() {
        let contract = catalog_contract();
        let key = SurfaceKey::from_category_path(StdlibCategory::Value, "std.time.timezone");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key == key)
            .expect("timezone frontend contract");
        let signature = frontend.signature.as_ref().expect("timezone signature");
        assert_eq!(signature.parameters.len(), 1);
        assert_eq!(
            signature.parameters[0].ty,
            TypeExpr::primitive(PrimitiveType::String)
        );
        assert_eq!(signature.ownership.parameters, vec![Ownership::Owned]);
        assert_eq!(signature.ownership.result, Ownership::Owned);

        let execution = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key == key)
            .expect("timezone execution contract");
        assert!(matches!(
            execution.route,
            ExecutionRouteV3::DirectNative { .. }
        ));
        assert_eq!(execution.availability.required_features, vec!["time"]);

        let abi = contract
            .artifact_abis
            .iter()
            .find(|entry| entry.logical_operation == "std.time.timezone")
            .expect("timezone artifact ABI");
        let AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure,
        } = &abi.shape
        else {
            panic!("timezone explicit ABI");
        };
        assert_eq!(parameters.len(), 1);
        assert_eq!(parameters[0].name, "name");
        assert_eq!(parameters[0].ownership, Ownership::Borrowed);
        assert_eq!(
            parameters[0].ty,
            AbiType::Struct {
                layout_id: "reml_string_t".into()
            }
        );
        assert_eq!(
            result,
            &AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into()
            }
        );
        assert_eq!(*result_ownership, Ownership::Owned);
        assert_eq!(*failure, FailureEnvelope::None);
        assert!(abi.providers.iter().any(|provider| {
            provider.symbol == "reml_std_time_timezone"
                && provider.strength == ArtifactProviderStrength::StrongRust
                && provider.feature_condition == vec!["time"]
                && provider.source_owner == "runtime/src/stdlib/time/carrier.rs"
        }));
    }

    #[test]
    fn eight_portable_time_apis_reject_wasm32_wasip2() {
        let contract = catalog_contract();
        for path in [
            "std.time.add",
            "std.time.add_timestamp",
            "std.time.compare",
            "std.time.deadline.after",
            "std.time.deadline.has_expired",
            "std.time.deadline.remaining",
            "std.time.duration",
            "std.time.elapsed",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("{path} execution contract"));
            let wasm = execution
                .availability
                .engines
                .iter()
                .find(|entry| entry.engine == Engine::Wasm)
                .expect("wasm engine row");
            assert_eq!(wasm.availability.status, Availability::Unsupported);
            assert_eq!(
                wasm.availability.owner,
                "P50-time-portable-std-multi-layer-gap-001"
            );
            let target = execution
                .availability
                .targets
                .iter()
                .find(|entry| entry.target == "wasm32-wasip2")
                .expect("wasm32-wasip2 target row");
            assert_eq!(target.availability.status, Availability::Unsupported);
        }
    }
}
