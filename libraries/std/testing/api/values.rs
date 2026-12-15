//! Canonical public contract for `std.testing` assertions and fixtures.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, CustomSchemeId,
    EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2,
    Ownership, OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};
use crate::testing::value_runner::CaseStatus;

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};

const SPEC_OWNER: &str = "libraries/std/testing/reference.md";
const FIRST_SCOPE: &str = "P50-testing-tooling-portable-std-multi-layer-gap-001";
const SECOND_SCOPE: &str = "P50-testing-tooling-portable-std-multi-layer-gap-002";
const VALUES: &[&str] = &[
    "std.testing.assert",
    "std.testing.assert_equal",
    "std.testing.assert_error",
    "std.testing.assert_match",
    "std.testing.fixture.capture_stdio",
    "std.testing.fixture.cleanup",
    "std.testing.fixture.fake_clock",
    "std.testing.fixture.fake_network",
    "std.testing.fixture.seeded_random",
    "std.testing.fixture.temp_dir",
    "std.testing.fixture.use",
    "std.testing.group",
    "std.testing.render",
    "std.testing.run",
    "std.testing.run_with",
    "std.testing.skip",
    "std.testing.test",
    "std.testing.test_with_id",
];
const TYPES: &[&str] = &[
    "TestFailure",
    "Pattern",
    "TestContext",
    "CaptureLimits",
    "Fixture",
    "CapturedStdio",
    "FakeClock",
    "FakeNetwork",
    "TestCase",
    "TestCaseResult",
    "TestCaseStatus",
    "TestAttempt",
    "TestGroup",
    "TestReport",
    "ReportFormat",
    "TestOptions",
    "TestSkip",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|name| type_surface(name)));
    surfaces.extend(runner_constructors());
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| match surface.category {
            StdlibCategory::Value => value_frontend(&surface.canonical_path),
            StdlibCategory::Type => type_frontend(surface),
            StdlibCategory::Constructor => constructor_frontend(surface),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: VALUES.iter().map(|path| abi(path)).collect(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path
            .rsplit_once('.')
            .expect("qualified testing path")
            .0
            .into(),
        catalog_family: "testing-tooling".into(),
        subfamily: Some(
            if path.contains(".fixture.") {
                "fixture"
            } else {
                "assertion"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(name: &str) -> SurfaceCatalogEntry {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let optional = |name: &str| TypeExpr::named("Option", vec![named(name)]);
    let list = |name: &str| TypeExpr::named("List", vec![named(name)]);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let record = |fields: Vec<(&str, TypeExpr)>| TypeDeclarationKind::Record {
        fields: fields
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
    };
    let declaration = match name {
        "TestFailure" => record(vec![
            ("code", TypeExpr::primitive(PrimitiveType::String)),
            ("message", TypeExpr::primitive(PrimitiveType::String)),
            (
                "diagnostic",
                TypeExpr::named("Option", vec![named("Diagnostic")]),
            ),
        ]),
        "Pattern" => TypeDeclarationKind::Alias {
            target: TypeExpr::Function {
                parameters: vec![TypeExpr::variable("T")],
                result: Box::new(TypeExpr::primitive(PrimitiveType::Bool)),
                effects: EffectSet::default(),
            },
        },
        "TestContext" => record(vec![
            ("seed", named("UInt")),
            ("output_byte_limit", named("USize")),
            ("deadline", named("Deadline")),
        ]),
        "CaptureLimits" => record(vec![
            ("stdout_bytes", named("USize")),
            ("stderr_bytes", named("USize")),
        ]),
        "Fixture" | "FakeClock" | "FakeNetwork" | "TestCase" | "TestGroup" => {
            TypeDeclarationKind::Opaque {
                layout_owner: format!("runtime/src/testing.rs::{name}"),
            }
        }
        "CapturedStdio" => record(vec![
            ("stdout", TypeExpr::primitive(PrimitiveType::Bytes)),
            ("stderr", TypeExpr::primitive(PrimitiveType::Bytes)),
            ("stdout_truncated", TypeExpr::primitive(PrimitiveType::Bool)),
            ("stderr_truncated", TypeExpr::primitive(PrimitiveType::Bool)),
        ]),
        "TestReport" => record(vec![
            ("discovered", named("USize")),
            ("passed", named("USize")),
            ("failed", named("USize")),
            ("skipped", named("USize")),
            ("failures", list("TestFailure")),
            ("skips", list("TestSkip")),
            ("not_run", named("USize")),
            ("excluded", named("USize")),
            ("error", optional("TestFailure")),
            ("cases", list("TestCaseResult")),
        ]),
        "TestCaseResult" => record(vec![
            ("id", string()),
            ("name", string()),
            ("status", named("TestCaseStatus")),
            ("reason", TypeExpr::named("Option", vec![string()])),
            ("attempts", list("TestAttempt")),
        ]),
        "TestAttempt" => record(vec![
            ("attempt", named("USize")),
            ("status", named("TestCaseStatus")),
            ("seed", named("UInt")),
            ("failure", optional("TestFailure")),
            ("reason", TypeExpr::named("Option", vec![string()])),
        ]),
        "ReportFormat" | "TestCaseStatus" => TypeDeclarationKind::Sum {
            constructors: runner_variants(name)
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{name}::{variant}"),
                    )
                })
                .collect(),
        },
        "TestOptions" => record(vec![
            ("seed", named("UInt")),
            ("case_limit", named("USize")),
            ("output_byte_limit", named("USize")),
            ("deadline", named("Deadline")),
        ]),
        "TestSkip" => record(vec![("reason", TypeExpr::primitive(PrimitiveType::String))]),
        _ => unreachable!("fixed testing type"),
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: match name {
            "TestFailure" | "Pattern" | "TestCase" | "TestGroup" | "TestReport"
            | "ReportFormat" | "TestOptions" | "TestSkip" | "TestCaseResult" | "TestCaseStatus"
            | "TestAttempt" => "std.testing",
            _ => "std.testing.fixture",
        }
        .into(),
        catalog_family: "testing-tooling".into(),
        subfamily: Some(
            match name {
                "TestFailure" | "Pattern" => "assertion",
                "TestCase" | "TestGroup" | "TestReport" | "ReportFormat" | "TestOptions"
                | "TestSkip" | "TestCaseResult" | "TestCaseStatus" | "TestAttempt" => "runner",
                _ => "fixture",
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: if matches!(name, "Pattern" | "Fixture") {
                vec![TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn runner_variants(name: &str) -> Vec<&'static str> {
    match name {
        "ReportFormat" => vec!["Human", "Json"],
        "TestCaseStatus" => CaseStatus::ALL
            .into_iter()
            .map(CaseStatus::variant)
            .collect(),
        _ => unreachable!("runner sum type"),
    }
}

fn runner_constructors() -> Vec<SurfaceCatalogEntry> {
    ["ReportFormat", "TestCaseStatus"]
        .into_iter()
        .flat_map(|owner| {
            runner_variants(owner)
                .into_iter()
                .enumerate()
                .map(move |(tag, variant)| SurfaceCatalogEntry {
                    key: SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{owner}::{variant}"),
                    ),
                    canonical_path: format!("{owner}::{variant}"),
                    category: StdlibCategory::Constructor,
                    stability: Stability::Stable,
                    namespace: format!("std.testing.{owner}"),
                    catalog_family: "testing-tooling".into(),
                    subfamily: Some("runner".into()),
                    aliases: Vec::new(),
                    declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                        owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                        parameters: Vec::new(),
                        tag_policy: ConstructorTagPolicy::Explicit,
                        explicit_tag: Some(tag as u32),
                    }),
                    specification_owner: SPEC_OWNER.into(),
                })
        })
        .collect()
}

fn constructor_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let SurfaceDeclaration::Constructor(constructor) = &surface.declaration else {
        unreachable!("constructor surface")
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: constructor.owner_type.clone(),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn type_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    let custom = matches!(
        path,
        "std.testing.assert_equal" | "std.testing.assert_error" | "std.testing.assert_match"
    );
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: if custom {
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("{path}.constraint-scheme-v1")),
            }
        } else {
            FrontendBinding::Generated
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: dependencies(path),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if custom {
            FingerprintPolicy::CustomScheme
        } else {
            FingerprintPolicy::Exact
        },
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
            .into(),
    }
}

fn dependencies(path: &str) -> Vec<RegistrationDependency> {
    let names: &[&str] = match path {
        "std.testing.assert" | "std.testing.assert_equal" | "std.testing.assert_error" => {
            &["TestFailure"]
        }
        "std.testing.assert_match" => &["Pattern", "TestFailure"],
        "std.testing.fixture.capture_stdio" => &[
            "TestContext",
            "CaptureLimits",
            "Fixture",
            "CapturedStdio",
            "TestFailure",
        ],
        "std.testing.fixture.cleanup" => &["Fixture", "TestFailure"],
        "std.testing.fixture.fake_clock" => &["TestContext", "Fixture", "FakeClock"],
        "std.testing.fixture.fake_network" => &["TestContext", "Fixture", "FakeNetwork"],
        "std.testing.fixture.seeded_random" => &["TestContext", "Fixture"],
        "std.testing.fixture.temp_dir" => &["TestContext", "Fixture", "TestFailure"],
        "std.testing.fixture.use" => &["Fixture", "TestFailure"],
        "std.testing.group" => &["TestCase", "TestGroup"],
        "std.testing.render" => &["TestReport", "ReportFormat"],
        "std.testing.run" | "std.testing.run_with" => &["TestCase", "TestOptions", "TestReport"],
        "std.testing.skip" => &["TestSkip"],
        "std.testing.test" => &["TestContext", "TestFailure", "TestCase"],
        "std.testing.test_with_id" => &["TestContext", "TestFailure", "TestCase", "TestSkip"],
        _ => unreachable!("fixed testing path"),
    };
    names
        .iter()
        .map(|name| RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        })
        .collect()
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}
fn result(ok: TypeExpr) -> TypeExpr {
    TypeExpr::named("Result", vec![ok, named("TestFailure")])
}

fn signature(path: &str) -> Signature {
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let t = || TypeExpr::variable("T");
    let e = || TypeExpr::variable("E");
    let (parameters, output, ownership, effects, type_parameters) = match path {
        "std.testing.assert" => (
            vec![
                ("condition", TypeExpr::primitive(PrimitiveType::Bool)),
                ("message", string()),
            ],
            result(unit()),
            vec![Ownership::Copy, Ownership::Borrowed],
            vec!["test".into()],
            Vec::new(),
        ),
        "std.testing.assert_equal" => (
            vec![("actual", t()), ("expected", t())],
            result(unit()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec!["test".into()],
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["Eq".into(), "Debug".into()],
            }],
        ),
        "std.testing.assert_error" => (
            vec![("result", TypeExpr::named("Result", vec![t(), e()]))],
            result(e()),
            vec![Ownership::Owned],
            vec!["test".into()],
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                },
                TypeParameter {
                    name: "E".into(),
                    constraints: vec!["Debug".into()],
                },
            ],
        ),
        "std.testing.assert_match" => (
            vec![
                ("value", t()),
                ("pattern", TypeExpr::named("Pattern", vec![t()])),
            ],
            result(unit()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec!["test".into()],
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["Debug".into()],
            }],
        ),
        "std.testing.fixture.capture_stdio" => (
            vec![
                ("context", named("TestContext")),
                ("limits", named("CaptureLimits")),
            ],
            result(TypeExpr::named("Fixture", vec![named("CapturedStdio")])),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec!["io".into(), "test".into()],
            Vec::new(),
        ),
        "std.testing.fixture.cleanup" => (
            vec![("fixture", TypeExpr::named("Fixture", vec![t()]))],
            result(unit()),
            vec![Ownership::Owned],
            vec!["test".into()],
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
        ),
        "std.testing.fixture.fake_clock" => (
            vec![
                ("context", named("TestContext")),
                ("start", named("Instant")),
            ],
            TypeExpr::named("Fixture", vec![named("FakeClock")]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec!["test".into(), "time".into()],
            Vec::new(),
        ),
        "std.testing.fixture.fake_network" => (
            vec![("context", named("TestContext"))],
            TypeExpr::named("Fixture", vec![named("FakeNetwork")]),
            vec![Ownership::Borrowed],
            vec!["net".into(), "test".into()],
            Vec::new(),
        ),
        "std.testing.fixture.seeded_random" => (
            vec![("context", named("TestContext")), ("seed", named("UInt"))],
            TypeExpr::named("Fixture", vec![named("Rng")]),
            vec![Ownership::Borrowed, Ownership::Copy],
            vec!["random".into(), "test".into()],
            Vec::new(),
        ),
        "std.testing.fixture.temp_dir" => (
            vec![("context", named("TestContext"))],
            result(TypeExpr::named("Fixture", vec![named("TempDir")])),
            vec![Ownership::Borrowed],
            vec!["io".into(), "test".into()],
            Vec::new(),
        ),
        "std.testing.fixture.use" => (
            vec![
                ("fixture", TypeExpr::named("Fixture", vec![t()])),
                (
                    "run",
                    TypeExpr::Function {
                        parameters: vec![t()],
                        result: Box::new(result(TypeExpr::variable("U"))),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            result(TypeExpr::variable("U")),
            vec![Ownership::Owned, Ownership::Borrowed],
            vec!["test".into()],
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                },
                TypeParameter {
                    name: "U".into(),
                    constraints: Vec::new(),
                },
            ],
        ),
        "std.testing.group" => (
            vec![
                ("name", string()),
                ("tests", TypeExpr::named("List", vec![named("TestCase")])),
            ],
            named("TestGroup"),
            vec![Ownership::Borrowed, Ownership::Owned],
            Vec::new(),
            Vec::new(),
        ),
        "std.testing.render" => (
            vec![
                ("report", named("TestReport")),
                ("format", named("ReportFormat")),
            ],
            string(),
            vec![Ownership::Borrowed, Ownership::Copy],
            Vec::new(),
            Vec::new(),
        ),
        "std.testing.run" => (
            vec![
                ("tests", TypeExpr::named("List", vec![named("TestCase")])),
                ("options", named("TestOptions")),
            ],
            named("TestReport"),
            vec![Ownership::Owned, Ownership::Borrowed],
            vec!["test".into()],
            Vec::new(),
        ),
        "std.testing.run_with" => (
            vec![
                ("tests", TypeExpr::named("List", vec![named("TestCase")])),
                ("options", named("TestOptions")),
                (
                    "selected_ids",
                    TypeExpr::named("Option", vec![TypeExpr::named("List", vec![string()])]),
                ),
                ("retries", named("UInt")),
            ],
            named("TestReport"),
            vec![
                Ownership::Owned,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Copy,
            ],
            vec!["test".into()],
            Vec::new(),
        ),
        "std.testing.skip" => (
            vec![("reason", string())],
            TypeExpr::named("Result", vec![unit(), named("TestSkip")]),
            vec![Ownership::Borrowed],
            Vec::new(),
            Vec::new(),
        ),
        "std.testing.test" => (
            vec![
                ("name", string()),
                (
                    "body",
                    TypeExpr::Function {
                        parameters: vec![named("TestContext")],
                        result: Box::new(result(unit())),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            named("TestCase"),
            vec![Ownership::Borrowed, Ownership::Owned],
            Vec::new(),
            Vec::new(),
        ),
        "std.testing.test_with_id" => (
            vec![
                ("id", string()),
                ("name", string()),
                (
                    "body",
                    TypeExpr::Function {
                        parameters: vec![named("TestContext")],
                        result: Box::new(result(TypeExpr::named(
                            "Option",
                            vec![named("TestSkip")],
                        ))),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            named("TestCase"),
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Owned],
            Vec::new(),
            Vec::new(),
        ),
        _ => unreachable!("fixed testing path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet {
            effects,
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: availability(path),
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/src/testing.rs".into()],
            required_engines: vec![Engine::Frontend],
            owner: scope(path).into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}

fn availability(path: &str) -> AvailabilityContract {
    let evidence = |status, reason: &str| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: scope(path).into(),
        evidence: (status == Availability::Supported)
            .then(|| "libraries/std/testing/api/values.rs".into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、engine、target evidenceが変化する".into(),
    };
    AvailabilityContract {
        engines: vec![
            EngineAvailability {
                engine: Engine::Frontend,
                availability: evidence(Availability::Supported, "exact v3 signature"),
            },
            EngineAvailability {
                engine: Engine::PublicMir,
                availability: evidence(Availability::NotAudited, "C2 public MIR evidence"),
            },
            EngineAvailability {
                engine: Engine::DirectRuntime,
                availability: evidence(Availability::NotAudited, "C1 provider implementation"),
            },
            EngineAvailability {
                engine: Engine::FixedPipeline,
                availability: evidence(Availability::NotAudited, "C2 fixed-pipeline evidence"),
            },
            EngineAvailability {
                engine: Engine::LlvmAot,
                availability: evidence(Availability::NotAudited, "C2 native AOT"),
            },
            EngineAvailability {
                engine: Engine::Jit,
                availability: evidence(Availability::NotAudited, "C2 JIT evidence"),
            },
            EngineAvailability {
                engine: Engine::Interpreter,
                availability: evidence(Availability::NotAudited, "C2 interpreter evidence"),
            },
            EngineAvailability {
                engine: Engine::Wasm,
                availability: evidence(Availability::Unsupported, "portable provider is absent"),
            },
        ],
        targets: vec![
            TargetAvailability {
                target: "native".into(),
                availability: evidence(Availability::NotAudited, "C1 provider implementation"),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: evidence(Availability::Unsupported, "C2 fail-close"),
            },
        ],
        required_features: Vec::new(),
    }
}

fn scope(path: &str) -> &'static str {
    if matches!(
        path,
        "std.testing.assert"
            | "std.testing.assert_equal"
            | "std.testing.assert_error"
            | "std.testing.assert_match"
            | "std.testing.fixture.capture_stdio"
            | "std.testing.fixture.cleanup"
            | "std.testing.fixture.fake_clock"
            | "std.testing.fixture.fake_network"
    ) {
        FIRST_SCOPE
    } else {
        SECOND_SCOPE
    }
}

fn abi(path: &str) -> ArtifactAbiContractV3 {
    let ptr = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let (symbol, parameters) = match path {
        "std.testing.assert" => (
            "reml_std_testing_assert_v1",
            vec![
                AbiParameter {
                    name: "condition".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::Bool,
                    },
                    ownership: Ownership::Copy,
                },
                AbiParameter {
                    name: "message".into(),
                    ty: AbiType::Struct {
                        layout_id: "reml_string_t".into(),
                    },
                    ownership: Ownership::Borrowed,
                },
            ],
        ),
        "std.testing.assert_equal" => (
            "reml_std_testing_assert_equal_v1",
            vec![
                ptr("actual", Ownership::Borrowed),
                ptr("expected", Ownership::Borrowed),
            ],
        ),
        "std.testing.assert_error" => (
            "reml_std_testing_assert_error_v1",
            vec![ptr("result", Ownership::Owned)],
        ),
        "std.testing.assert_match" => (
            "reml_std_testing_assert_match_v1",
            vec![
                ptr("value", Ownership::Borrowed),
                ptr("pattern", Ownership::Borrowed),
            ],
        ),
        "std.testing.fixture.capture_stdio" => (
            "reml_std_testing_fixture_capture_stdio_v1",
            vec![
                ptr("context", Ownership::Borrowed),
                ptr("limits", Ownership::Borrowed),
            ],
        ),
        "std.testing.fixture.cleanup" => (
            "reml_std_testing_fixture_cleanup_v1",
            vec![ptr("fixture", Ownership::Owned)],
        ),
        "std.testing.fixture.fake_clock" => (
            "reml_std_testing_fixture_fake_clock_v1",
            vec![
                ptr("context", Ownership::Borrowed),
                ptr("start", Ownership::Borrowed),
            ],
        ),
        "std.testing.fixture.fake_network" => (
            "reml_std_testing_fixture_fake_network_v1",
            vec![ptr("context", Ownership::Borrowed)],
        ),
        "std.testing.fixture.seeded_random" => (
            "reml_std_testing_fixture_seeded_random_v1",
            vec![
                ptr("context", Ownership::Borrowed),
                AbiParameter {
                    name: "seed".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
        ),
        "std.testing.fixture.temp_dir" => (
            "reml_std_testing_fixture_temp_dir_v1",
            vec![ptr("context", Ownership::Borrowed)],
        ),
        "std.testing.fixture.use" => (
            "reml_std_testing_fixture_use_v1",
            vec![
                ptr("fixture", Ownership::Owned),
                ptr("run", Ownership::Borrowed),
            ],
        ),
        "std.testing.group" => (
            "reml_std_testing_group_v1",
            vec![
                AbiParameter {
                    name: "name".into(),
                    ty: AbiType::Struct {
                        layout_id: "reml_string_t".into(),
                    },
                    ownership: Ownership::Borrowed,
                },
                ptr("tests", Ownership::Owned),
            ],
        ),
        "std.testing.render" => (
            "reml_std_testing_render_v2",
            vec![
                ptr("report", Ownership::Borrowed),
                AbiParameter {
                    name: "format".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U32,
                    },
                    ownership: Ownership::Copy,
                },
            ],
        ),
        "std.testing.run" => (
            "reml_std_testing_run_v2",
            vec![
                ptr("tests", Ownership::Owned),
                ptr("options", Ownership::Borrowed),
            ],
        ),
        "std.testing.run_with" => (
            "reml_std_testing_run_with_v1",
            vec![
                ptr("tests", Ownership::Owned),
                ptr("options", Ownership::Borrowed),
                ptr("selected_ids", Ownership::Borrowed),
                AbiParameter {
                    name: "retries".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
        ),
        "std.testing.skip" => (
            "reml_std_testing_skip_v1",
            vec![AbiParameter {
                name: "reason".into(),
                ty: AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                ownership: Ownership::Borrowed,
            }],
        ),
        "std.testing.test" => (
            "reml_std_testing_test_v1",
            vec![
                AbiParameter {
                    name: "name".into(),
                    ty: AbiType::Struct {
                        layout_id: "reml_string_t".into(),
                    },
                    ownership: Ownership::Borrowed,
                },
                ptr("body", Ownership::Owned),
            ],
        ),
        "std.testing.test_with_id" => (
            "reml_std_testing_test_with_id_v1",
            vec![
                AbiParameter {
                    name: "id".into(),
                    ty: AbiType::Struct {
                        layout_id: "reml_string_t".into(),
                    },
                    ownership: Ownership::Borrowed,
                },
                AbiParameter {
                    name: "name".into(),
                    ty: AbiType::Struct {
                        layout_id: "reml_string_t".into(),
                    },
                    ownership: Ownership::Borrowed,
                },
                ptr("body", Ownership::Owned),
            ],
        ),
        _ => unreachable!("fixed testing path"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if symbol.ends_with("_v2") {
                "std-testing-v2"
            } else {
                "std-testing-v1"
            }
            .into(),
            source_owner: "runtime/src/testing.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/testing.rs".into(),
        native_owner: "not-applicable".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;

    #[test]
    fn testing_catalog_includes_case_results_and_explicit_identity() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("testing contract valid");
        assert_eq!(contract.execution.len(), 18);
        assert_eq!(contract.artifact_abis.len(), 18);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Value)
                .count(),
            18
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            17
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            7
        );
        assert_eq!(signature("std.testing.assert").parameters.len(), 2);
        assert_eq!(
            signature("std.testing.fixture.cleanup")
                .type_parameters
                .len(),
            1
        );
        assert_eq!(
            signature("std.testing.fixture.use").type_parameters.len(),
            2
        );
        assert_eq!(signature("std.testing.run").parameters.len(), 2);
        assert_eq!(signature("std.testing.run_with").parameters.len(), 4);
        assert_eq!(signature("std.testing.test_with_id").parameters.len(), 3);
    }
}
