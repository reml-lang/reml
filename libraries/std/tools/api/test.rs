//! `std.tools.test` migration unit.
use super::*;
use crate::stdlib::*;

const VALUES: &[(&str, &str)] = &[
    ("std.tools.test.assert_eq", "Test_u002Eassert_eq"),
    ("std.tools.test.assert_eq_case", "Test_u002Eassert_eq_case"),
    (
        "std.tools.test.assert_round_trip_case",
        "Test_u002Eassert_round_trip_case",
    ),
    (
        "std.tools.test.assert_snapshot",
        "Test_u002Eassert_snapshot",
    ),
    ("std.tools.test.at.offset", "Test_u002Eat_u002Eoffset_v2"),
    ("std.tools.test.case", "Test_u002Ecase"),
    ("std.tools.test.check", "Test_u002Echeck"),
    (
        "std.tools.test.error_expectation",
        "Test_u002Eerror_expectation",
    ),
    (
        "std.tools.test.expectation.ast",
        "Test_u002Eexpectation_u002East",
    ),
    (
        "std.tools.test.expectation.ast_rest",
        "Test_u002Eexpectation_u002East_rest",
    ),
    (
        "std.tools.test.expectation.ast_span",
        "Test_u002Eexpectation_u002East_span_v2",
    ),
    (
        "std.tools.test.expectation.error",
        "Test_u002Eexpectation_u002Eerror",
    ),
    (
        "std.tools.test.expectation.golden",
        "Test_u002Eexpectation_u002Egolden",
    ),
    (
        "std.tools.test.expectation.metrics",
        "Test_u002Eexpectation_u002Emetrics_v2",
    ),
    (
        "std.tools.test.expectation.recovered",
        "Test_u002Eexpectation_u002Erecovered",
    ),
    ("std.tools.test.fail", "Test_u002Efail"),
    ("std.tools.test.fuzz_bytes", "Test_u002Efuzz_bytes"),
    ("std.tools.test.golden_case", "Test_u002Egolden_case"),
    ("std.tools.test.matcher.any", "Test_u002Ematcher_u002Eany"),
    (
        "std.tools.test.matcher.exact",
        "Test_u002Ematcher_u002Eexact",
    ),
    ("std.tools.test.matcher.list", "Test_u002Ematcher_u002Elist"),
    (
        "std.tools.test.matcher.pattern",
        "Test_u002Ematcher_u002Epattern",
    ),
    (
        "std.tools.test.matcher.record",
        "Test_u002Ematcher_u002Erecord",
    ),
    ("std.tools.test.table_test", "Test_u002Etable_test"),
    ("std.tools.test.test_parser", "Test_u002Etest_parser"),
];
const TYPES: &[(&str, &[&str])] = &[
    ("TestMatcher", &["T"]),
    ("ParserExpectation", &["T"]),
    ("ParserCase", &["T"]),
    ("ParserErrorExpectation", &[]),
    ("ParserGoldenCase", &[]),
    ("TestAt", &[]),
];
pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(p, _)| surface(StdlibCategory::Value, p, &[]))
        .collect::<Vec<_>>();
    surfaces.extend(
        TYPES
            .iter()
            .map(|(p, g)| surface(StdlibCategory::Type, p, g)),
    );
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    let mut frontend = surfaces.iter().map(frontend).collect::<Vec<_>>();
    frontend.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|(p, _)| execution(p)).collect(),
        artifact_abis: VALUES.iter().map(|(p, s)| abi(p, s)).collect(),
    }
}
fn surface(category: StdlibCategory, path: &str, generics: &[&str]) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: "std.tools.test".into(),
        catalog_family: "tools".into(),
        subfamily: Some("test".into()),
        aliases: Vec::new(),
        declaration: if category == StdlibCategory::Value {
            SurfaceDeclaration::ValueIdentity
        } else {
            SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: generics
                    .iter()
                    .map(|name| TypeParameter {
                        name: (*name).into(),
                        constraints: Vec::new(),
                    })
                    .collect(),
                declaration: TypeDeclarationKind::Opaque {
                    layout_owner: "runtime/src/test".into(),
                },
            })
        },
        specification_owner: "libraries/std/tools/reference.md".into(),
    }
}
fn frontend(s: &SurfaceCatalogEntry) -> FrontendSemantics {
    let authored = matches!(
        s.canonical_path.as_str(),
        "std.tools.test.assert_eq_case"
            | "std.tools.test.assert_round_trip_case"
            | "std.tools.test.assert_snapshot"
            | "std.tools.test.at.offset"
            | "std.tools.test.case"
            | "std.tools.test.check"
            | "std.tools.test.error_expectation"
            | "std.tools.test.expectation.ast"
            | "std.tools.test.expectation.ast_rest"
            | "std.tools.test.expectation.ast_span"
            | "std.tools.test.expectation.error"
            | "std.tools.test.expectation.golden"
            | "std.tools.test.expectation.metrics"
            | "std.tools.test.expectation.recovered"
            | "std.tools.test.fail"
            | "std.tools.test.fuzz_bytes"
            | "std.tools.test.golden_case"
            | "std.tools.test.matcher.any"
            | "std.tools.test.matcher.exact"
            | "std.tools.test.matcher.list"
            | "std.tools.test.matcher.pattern"
            | "std.tools.test.matcher.record"
            | "std.tools.test.table_test"
            | "std.tools.test.test_parser"
    );
    FrontendSemantics {
        surface_key: s.key.clone(),
        signature: authored.then(|| test_signature(&s.canonical_path)),
        binding: if s.category == StdlibCategory::Value {
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("std.tools.family-schemes-v1:{}", s.canonical_path)),
            }
        } else {
            FrontendBinding::None
        },
        registration_phase: if s.category == StdlibCategory::Value {
            RegistrationPhase::DependentValue
        } else {
            RegistrationPhase::StdlibType
        },
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if s.category == StdlibCategory::Value {
            FingerprintPolicy::CustomScheme
        } else {
            FingerprintPolicy::Exact
        },
        source_owner: if s.category == StdlibCategory::Value {
            "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_tools".into()
        } else {
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into()
        },
    }
}
fn test_signature(path: &str) -> Signature {
    let t = || TypeExpr::variable("T");
    let named = |name: &str, args| TypeExpr::named(name, args);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let checked = |output| named("Result", vec![output, named("Diagnostic", Vec::new())]);
    let result = || checked(TypeExpr::primitive(PrimitiveType::Unit));
    let (type_parameters, parameters, output, ownership) = match path {
        "std.tools.test.assert_eq_case" | "std.tools.test.assert_round_trip_case" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("case", string()), ("actual", t()), ("expected", t())],
            result(),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.tools.test.assert_snapshot" => (
            Vec::new(),
            vec![("name", string()), ("value", string())],
            result(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.tools.test.at.offset" => (
            Vec::new(),
            vec![("offset", TypeExpr::primitive(PrimitiveType::Int))],
            checked(named("TestAt", Vec::new())),
            vec![Ownership::Copy],
        ),
        "std.tools.test.case" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("name", string()),
                ("source", string()),
                ("expectation", named("ParserExpectation", vec![t()])),
            ],
            named("ParserCase", vec![t()]),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.tools.test.check" => (
            Vec::new(),
            vec![
                ("condition", TypeExpr::primitive(PrimitiveType::Bool)),
                ("message", string()),
            ],
            TypeExpr::primitive(PrimitiveType::Bool),
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.tools.test.error_expectation" => (
            Vec::new(),
            vec![
                ("code", string()),
                ("at", named("Option", vec![named("TestAt", Vec::new())])),
                ("message", named("Option", vec![string()])),
            ],
            named("ParserErrorExpectation", Vec::new()),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.tools.test.expectation.ast" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("matcher", named("TestMatcher", vec![t()]))],
            named("ParserExpectation", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.expectation.ast_rest" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("matcher", named("TestMatcher", vec![t()])),
                ("rest", string()),
            ],
            named("ParserExpectation", vec![t()]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.tools.test.expectation.ast_span" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("matcher", named("TestMatcher", vec![t()])),
                ("start", TypeExpr::primitive(PrimitiveType::Int)),
                ("end", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            checked(named("ParserExpectation", vec![t()])),
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Copy],
        ),
        "std.tools.test.expectation.error" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("expectation", named("ParserErrorExpectation", Vec::new()))],
            named("ParserExpectation", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.expectation.golden" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("case", named("ParserGoldenCase", Vec::new()))],
            named("ParserExpectation", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.expectation.metrics" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("matcher", named("TestMatcher", vec![t()])),
                ("min_recoveries", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            checked(named("ParserExpectation", vec![t()])),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.tools.test.expectation.recovered" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("matcher", named("TestMatcher", vec![t()])),
                ("recovered", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            named("ParserExpectation", vec![t()]),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.tools.test.fail" => (
            Vec::new(),
            vec![("case", string())],
            TypeExpr::primitive(PrimitiveType::Int),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.fuzz_bytes" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("seed", t()),
                (
                    "property",
                    TypeExpr::Function {
                        parameters: vec![TypeExpr::primitive(PrimitiveType::Bytes)],
                        result: Box::new(result()),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            result(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.tools.test.golden_case" => (
            Vec::new(),
            vec![
                ("case_id", string()),
                ("input_path", string()),
                ("expected_ast_path", string()),
                ("expected_error_path", string()),
            ],
            named("ParserGoldenCase", Vec::new()),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.tools.test.matcher.any" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            Vec::new(),
            named("TestMatcher", vec![t()]),
            Vec::new(),
        ),
        "std.tools.test.matcher.exact" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("value", t())],
            named("TestMatcher", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.matcher.list" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![(
                "matchers",
                named("List", vec![named("TestMatcher", vec![t()])]),
            )],
            named("TestMatcher", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.matcher.pattern" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![("pattern", string())],
            named("TestMatcher", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.matcher.record" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![(
                "fields",
                named(
                    "List",
                    vec![TypeExpr::Tuple {
                        elements: vec![string(), named("TestMatcher", vec![t()])],
                    }],
                ),
            )],
            named("TestMatcher", vec![t()]),
            vec![Ownership::Borrowed],
        ),
        "std.tools.test.table_test" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["Shareable".into()],
            }],
            vec![
                (
                    "cases",
                    named(
                        "List",
                        vec![TypeExpr::record(vec![
                            StructuralRecordField {
                                name: "expected".into(),
                                ty: string(),
                            },
                            StructuralRecordField {
                                name: "input".into(),
                                ty: t(),
                            },
                        ])],
                    ),
                ),
                (
                    "render",
                    TypeExpr::Function {
                        parameters: vec![t()],
                        result: Box::new(string()),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            result(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.tools.test.test_parser" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![
                ("parser", named("Parser", vec![t()])),
                ("cases", named("List", vec![named("ParserCase", vec![t()])])),
            ],
            result(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed P50 tools test-only authored path"),
    };
    Signature {
        id: format!(
            "{}:{path}",
            if matches!(
                path,
                "std.tools.test.assert_eq_case"
                    | "std.tools.test.assert_round_trip_case"
                    | "std.tools.test.assert_snapshot"
                    | "std.tools.test.at.offset"
                    | "std.tools.test.case"
            ) {
                "p50-tools-test-only-002-v1"
            } else {
                if matches!(
                    path,
                    "std.tools.test.check"
                        | "std.tools.test.error_expectation"
                        | "std.tools.test.expectation.ast"
                        | "std.tools.test.expectation.ast_rest"
                        | "std.tools.test.expectation.ast_span"
                        | "std.tools.test.expectation.error"
                        | "std.tools.test.expectation.golden"
                        | "std.tools.test.expectation.metrics"
                ) {
                    "p50-tools-test-only-003-v1"
                } else if matches!(
                    path,
                    "std.tools.test.expectation.recovered"
                        | "std.tools.test.fail"
                        | "std.tools.test.fuzz_bytes"
                        | "std.tools.test.golden_case"
                        | "std.tools.test.matcher.any"
                        | "std.tools.test.matcher.exact"
                        | "std.tools.test.matcher.list"
                        | "std.tools.test.matcher.pattern"
                ) {
                    "p50-tools-test-only-006-v1"
                } else {
                    "p50-tools-test-only-004-v1"
                }
            }
        ),
        type_parameters,
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: ownership,
            result: if matches!(path, "std.tools.test.check" | "std.tools.test.fail") {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        },
    }
}
fn evidence() -> AvailabilityEvidence {
    AvailabilityEvidence {
        status: Availability::Supported,
        reason: "current exact Rust providerを確認".into(),
        owner: "SIC2-W10-tools-test-FG5".into(),
        evidence: vec!["runtime/src/lib.rs".into()],
        reopen_condition: "provider変更".into(),
    }
}
fn mir_evidence() -> AvailabilityEvidence {
    AvailabilityEvidence {
        status: Availability::Supported,
        reason: "public MIRのrecursive equalityとowned Diagnostic結果をfresh確認".into(),
        owner: "P30-027-ordinary-public-tools".into(),
        evidence: vec![
            "compiler/interpreter/src/lib.rs".into(),
            "tests/examples/runtime_smoke/p30-027-ordinary-tools-assert-eq.reml".into(),
            "tests/examples/runtime_smoke/p30-027-ordinary-tools-assert-eq-mismatch.reml".into(),
        ],
        reopen_condition: "MIR equalityまたはDiagnostic projection変更".into(),
    }
}
fn execution(path: &str) -> ExecutionContractV3 {
    let mut engines = vec![
        EngineAvailability {
            engine: Engine::Frontend,
            availability: evidence(),
        },
        EngineAvailability {
            engine: Engine::LlvmAot,
            availability: evidence(),
        },
        EngineAvailability {
            engine: Engine::DirectRuntime,
            availability: evidence(),
        },
    ];
    if path == "std.tools.test.assert_eq" {
        engines.extend([
            EngineAvailability {
                engine: Engine::PublicMir,
                availability: mir_evidence(),
            },
            EngineAvailability {
                engine: Engine::Interpreter,
                availability: mir_evidence(),
            },
        ]);
    }
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: AvailabilityContract {
            engines,
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/src/test".into()],
            required_engines: if path == "std.tools.test.assert_eq" {
                vec![Engine::PublicMir, Engine::DirectRuntime, Engine::LlvmAot]
            } else {
                Vec::new()
            },
            owner: "SIC2-W10-tools-test-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "runtime/src/lib.rs".into(),
    }
}
#[derive(Clone, Copy)]
enum P {
    Ptr,
    Str,
    I64,
    Bool,
    Parser,
}
fn params(path: &str) -> Vec<P> {
    match path {
        "std.tools.test.matcher.any" => vec![],
        "std.tools.test.assert_snapshot" => vec![P::Str, P::Str],
        "std.tools.test.assert_eq" => vec![P::Ptr, P::Ptr],
        "std.tools.test.fail" => vec![P::Str],
        "std.tools.test.check" => vec![P::Bool, P::Str],
        "std.tools.test.assert_eq_case" | "std.tools.test.assert_round_trip_case" => {
            vec![P::Str, P::Ptr, P::Ptr]
        }
        "std.tools.test.matcher.exact"
        | "std.tools.test.matcher.list"
        | "std.tools.test.matcher.record"
        | "std.tools.test.expectation.ast"
        | "std.tools.test.expectation.error"
        | "std.tools.test.expectation.golden" => vec![P::Ptr],
        "std.tools.test.matcher.pattern" => vec![P::Str],
        "std.tools.test.at.offset" => vec![P::I64],
        "std.tools.test.error_expectation" => vec![P::Str, P::Ptr, P::Ptr],
        "std.tools.test.golden_case" => vec![P::Str, P::Str, P::Str, P::Str],
        "std.tools.test.expectation.ast_rest" => vec![P::Ptr, P::Str],
        "std.tools.test.expectation.ast_span" => vec![P::Ptr, P::I64, P::I64],
        "std.tools.test.expectation.recovered" => vec![P::Ptr, P::Bool],
        "std.tools.test.expectation.metrics" => vec![P::Ptr, P::I64],
        "std.tools.test.case" => vec![P::Str, P::Str, P::Ptr],
        "std.tools.test.fuzz_bytes" | "std.tools.test.table_test" => vec![P::Ptr, P::Ptr],
        "std.tools.test.test_parser" => vec![P::Parser, P::Ptr],
        _ => unreachable!(),
    }
}
fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let parameters = params(path)
        .into_iter()
        .enumerate()
        .map(|(i, p)| AbiParameter {
            name: format!("arg{i}"),
            ty: match p {
                P::Ptr => AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                },
                P::Str => AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
                P::I64 => AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
                P::Bool => AbiType::Scalar {
                    scalar: AbiScalar::Bool,
                },
                P::Parser => AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_parse_parser_t".into(),
                },
            },
            ownership: if matches!(p, P::Ptr | P::Parser) {
                Ownership::Borrowed
            } else {
                Ownership::Copy
            },
        })
        .collect();
    let (result, result_ownership) = match path {
        "std.tools.test.fail" => (
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.tools.test.check" => (
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        _ => (
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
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
            result,
            result_ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-tools-test-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/test".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tools_test_contract_classifies_25_values_and_six_types() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 31);
        assert_eq!(c.artifact_abis.len(), 25);
    }

    #[test]
    fn assert_eq_source_compatibility_borrows_inputs_and_returns_owned_result() {
        let contract = catalog_contract();
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "std.tools.test.assert_eq")
            .expect("assert_eq surface");
        assert_eq!(surface.stability, Stability::Stable);
        assert!(surface.aliases.is_empty());

        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key == surface.key)
            .expect("assert_eq frontend");
        assert!(matches!(frontend.binding, FrontendBinding::Custom { .. }));
        assert!(frontend.aliases.is_empty());

        let execution = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key == surface.key)
            .expect("assert_eq execution");
        assert!(matches!(
            execution.route,
            ExecutionRouteV3::DirectNative { .. }
        ));
        for engine in [
            Engine::Frontend,
            Engine::PublicMir,
            Engine::Interpreter,
            Engine::LlvmAot,
            Engine::DirectRuntime,
        ] {
            assert_eq!(
                execution
                    .availability
                    .engines
                    .iter()
                    .find(|entry| entry.engine == engine)
                    .map(|entry| entry.availability.status),
                Some(Availability::Supported)
            );
        }
        assert_eq!(
            execution.evidence_policy.required_engines,
            vec![Engine::PublicMir, Engine::DirectRuntime, Engine::LlvmAot]
        );

        let abi = contract
            .artifact_abis
            .iter()
            .find(|entry| entry.logical_operation == "std.tools.test.assert_eq")
            .expect("assert_eq ABI");
        let AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure,
        } = &abi.shape
        else {
            panic!("assert_eq must use an explicit ABI");
        };
        assert_eq!(parameters.len(), 2);
        assert!(parameters.iter().all(|parameter| {
            matches!(
                (&parameter.ty, parameter.ownership),
                (
                    AbiType::Pointer {
                        mutable: true,
                        pointee
                    },
                    Ownership::Borrowed
                ) if pointee == "reml_value"
            )
        }));
        assert!(matches!(
            result,
            AbiType::Pointer {
                mutable: true,
                pointee
            } if pointee == "reml_value"
        ));
        assert_eq!(*result_ownership, Ownership::Owned);
        assert_eq!(*failure, FailureEnvelope::None);
        assert_eq!(abi.providers.len(), 1);
        assert_eq!(abi.providers[0].symbol, "Test_u002Eassert_eq");
        assert_eq!(
            abi.providers[0].strength,
            ArtifactProviderStrength::StrongRust
        );
    }

    #[test]
    fn p50_second_tools_group_has_five_full_test_signatures_and_owned_results() {
        let contract = catalog_contract();
        for path in [
            "std.tools.test.assert_eq_case",
            "std.tools.test.assert_round_trip_case",
            "std.tools.test.assert_snapshot",
            "std.tools.test.at.offset",
            "std.tools.test.case",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap();
            assert!(frontend.signature.as_ref().is_some_and(|signature| {
                signature.id.starts_with("p50-tools-test-only-002-v1:")
                    && signature.ownership.result == Ownership::Owned
                    && signature.parameters.len() == signature.ownership.parameters.len()
            }));
            let abi = contract
                .artifact_abis
                .iter()
                .find(|entry| entry.logical_operation == path)
                .unwrap();
            assert!(matches!(
                &abi.shape,
                AbiShape::Explicit {
                    result_ownership: Ownership::Owned,
                    ..
                }
            ));
            assert!(abi
                .providers
                .iter()
                .all(|provider| provider.strength == ArtifactProviderStrength::StrongRust));
        }
    }

    #[test]
    fn p50_third_tools_group_has_eight_full_test_signatures_and_abi_compatible_ownership() {
        let contract = catalog_contract();
        for path in [
            "std.tools.test.check",
            "std.tools.test.error_expectation",
            "std.tools.test.expectation.ast",
            "std.tools.test.expectation.ast_rest",
            "std.tools.test.expectation.ast_span",
            "std.tools.test.expectation.error",
            "std.tools.test.expectation.golden",
            "std.tools.test.expectation.metrics",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap();
            let signature = frontend.signature.as_ref().unwrap();
            assert!(
                signature.id.starts_with("p50-tools-test-only-003-v1:"),
                "{path}"
            );
            assert_eq!(
                signature.parameters.len(),
                signature.ownership.parameters.len(),
                "{path}"
            );
            let expected_result_ownership = if path == "std.tools.test.check" {
                Ownership::Copy
            } else {
                Ownership::Owned
            };
            assert_eq!(
                signature.ownership.result, expected_result_ownership,
                "{path}"
            );
            let abi = contract
                .artifact_abis
                .iter()
                .find(|entry| entry.logical_operation == path)
                .unwrap();
            assert!(matches!(
                &abi.shape,
                AbiShape::Explicit {
                    result_ownership,
                    ..
                } if *result_ownership == expected_result_ownership
            ));
            assert!(abi
                .providers
                .iter()
                .all(|provider| provider.strength == ArtifactProviderStrength::StrongRust));
        }
    }

    #[test]
    fn p50_sixth_tools_group_has_eight_full_test_signatures_and_abi_compatible_ownership() {
        let contract = catalog_contract();
        for path in [
            "std.tools.test.expectation.recovered",
            "std.tools.test.fail",
            "std.tools.test.fuzz_bytes",
            "std.tools.test.golden_case",
            "std.tools.test.matcher.any",
            "std.tools.test.matcher.exact",
            "std.tools.test.matcher.list",
            "std.tools.test.matcher.pattern",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap();
            let signature = frontend.signature.as_ref().unwrap();
            assert!(
                signature.id.starts_with("p50-tools-test-only-006-v1:"),
                "{path}"
            );
            assert_eq!(
                signature.parameters.len(),
                signature.ownership.parameters.len(),
                "{path}"
            );
            let expected_result_ownership = if path == "std.tools.test.fail" {
                Ownership::Copy
            } else {
                Ownership::Owned
            };
            assert_eq!(
                signature.ownership.result, expected_result_ownership,
                "{path}"
            );
            let abi = contract
                .artifact_abis
                .iter()
                .find(|entry| entry.logical_operation == path)
                .unwrap();
            assert!(matches!(
                &abi.shape,
                AbiShape::Explicit {
                    result_ownership,
                    ..
                } if *result_ownership == expected_result_ownership
            ));
        }
    }

    #[test]
    fn p50_fourth_tools_group_has_three_full_test_signatures_with_structural_records() {
        let contract = catalog_contract();
        for path in [
            "std.tools.test.matcher.record",
            "std.tools.test.table_test",
            "std.tools.test.test_parser",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap();
            let signature = frontend.signature.as_ref().unwrap();
            assert!(
                signature.id.starts_with("p50-tools-test-only-004-v1:"),
                "{path}"
            );
            assert_eq!(
                signature.parameters.len(),
                signature.ownership.parameters.len(),
                "{path}"
            );
            assert_eq!(signature.ownership.result, Ownership::Owned, "{path}");
        }

        let table = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.tools.test.table_test")
            .and_then(|entry| entry.signature.as_ref())
            .unwrap();
        assert!(matches!(
            &table.parameters[0].ty,
            TypeExpr::Named { path, arguments }
                if path == "List"
                    && matches!(
                        arguments.as_slice(),
                        [TypeExpr::Record { fields }]
                            if fields.iter().map(|field| field.name.as_str()).collect::<Vec<_>>()
                                == vec!["expected", "input"]
                    )
        ));
    }
}
