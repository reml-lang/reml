//! `reml-official-archive` package contract.
//!
//! This surface is separate from the checked core standard library.
//! The frontend and backend enable it only when the package artifact resolves.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration, ConstructorTagPolicy,
    ExecutionContractV3, ExecutionRouteV3, FailureEnvelope, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RecordField, RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry,
    SurfaceDeclaration, SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

pub const ARCHIVE_PACKAGE_ID: &str = "reml-official-archive";
pub const ARCHIVE_NAMESPACE: &str = "official.archive";
pub const ARCHIVE_ABI_VARIANT: &str = "reml-official-archive-0.1-v1";

const SPEC_OWNER: &str = "libraries/plugins/encoding/reference.md";
const ARCHIVE_VALUES: &[&str] = &[
    "official.archive.close",
    "official.archive.entries",
    "official.archive.extract",
    "official.archive.open",
];
const ARCHIVE_TYPES: &[&str] = &[
    "ArchiveError",
    "ArchiveErrorKind",
    "ArchiveFormat",
    "ArchiveLimits",
    "ArchiveReader",
    "ArchiveEntryInfo",
    "ExtractPolicy",
    "ExtractReport",
];

const ARCHIVE_KINDS: &[&str] = &[
    "InvalidPath",
    "DuplicatePath",
    "SymlinkDenied",
    "LimitExceeded",
    "UnsupportedFormat",
    "InvalidValue",
    "UnsafeDestination",
    "DestinationExists",
    "UnsupportedPlatform",
    "InvalidArchive",
    "ReaderTerminal",
    "IoFailure",
    "SpecialEntry",
    "PermissionDenied",
    "UnsupportedReader",
    "UnsupportedPolicy",
];

fn archive_constructors() -> impl Iterator<Item = (&'static str, &'static str, u32)> {
    std::iter::once(("ArchiveFormat", "Tar", 0)).chain(
        ARCHIVE_KINDS
            .iter()
            .enumerate()
            .map(|(tag, name)| ("ArchiveErrorKind", *name, tag as u32)),
    )
}

pub fn archive_contract() -> StdlibContractV3 {
    package_contract(
        ARCHIVE_PACKAGE_ID,
        ARCHIVE_NAMESPACE,
        ARCHIVE_ABI_VARIANT,
        ARCHIVE_TYPES,
        ARCHIVE_VALUES,
        "runtime/src/official_archive.rs",
    )
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    match path {
        "official.archive.close" => Some("reml_official_archive_close_v2"),
        "official.archive.entries" => Some("reml_official_archive_entries_v2"),
        "official.archive.extract" => Some("reml_official_archive_extract_v2"),
        "official.archive.open" => Some("reml_official_archive_open_v2"),
        _ => None,
    }
}

fn package_contract(
    package_id: &str,
    namespace: &str,
    abi_variant: &str,
    types: &[&str],
    values: &[&str],
    runtime_owner: &str,
) -> StdlibContractV3 {
    let mut surfaces = types
        .iter()
        .map(|name| type_surface(package_id, namespace, name))
        .chain(values.iter().map(|path| value_surface(namespace, path)))
        .collect::<Vec<_>>();
    if package_id == ARCHIVE_PACKAGE_ID {
        surfaces.extend(archive_constructors().map(|(owner, name, tag)| {
            let path = format!("{owner}::{name}");
            SurfaceCatalogEntry {
                key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
                canonical_path: path,
                category: StdlibCategory::Constructor,
                stability: Stability::Experimental,
                namespace: format!("{ARCHIVE_NAMESPACE}.{owner}"),
                catalog_family: "official-encoding".into(),
                subfamily: None,
                aliases: Vec::new(),
                declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag),
                }),
                specification_owner: SPEC_OWNER.into(),
            }
        }));
    }
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: matches!(surface.category, StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if matches!(surface.category, StdlibCategory::Value) {
                FrontendBinding::Generated
            } else {
                FrontendBinding::None
            },
            registration_phase: match surface.category {
                StdlibCategory::Value => RegistrationPhase::DependentValue,
                StdlibCategory::Type => RegistrationPhase::StdlibType,
                StdlibCategory::Constructor => RegistrationPhase::Constructor,
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver.rs::apply_official_encoding_package_contracts"
                    .into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = values
        .iter()
        .map(|path| value_execution(package_id, path, runtime_owner))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = values
        .iter()
        .map(|path| value_abi(package_id, abi_variant, path, runtime_owner))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn value_execution(package_id: &str, path: &str, runtime_owner: &str) -> ExecutionContractV3 {
    let scope = "N186";
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "解決済みarchive packageの非圧縮USTAR読み取り・展開を提供".into(),
            owner: package_id.into(),
            evidence: vec![evidence.into()],
            reopen_condition: "package ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このsliceでは未監査".into(),
            owner: scope.into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:package:{package_id}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, SPEC_OWNER),
                supported(Engine::DirectRuntime, runtime_owner),
                supported(Engine::LlvmAot, "compiler/backend/llvm/src/builtin_api_routes.rs"),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "macOS arm64のnative package ABIで検証したUSTARの提供範囲".into(),
                    owner: package_id.into(),
                    evidence: vec![runtime_owner.into()],
                    reopen_condition: "native providerが変化する".into(),
                },
            }],
            required_features: vec![package_id.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                "tools/reml/tests/fixtures/reliability/io/archive_atomic_extract.reml".into(),
                "tools/reml/tests/fixtures/reliability/io/archive_atomic_failures.reml".into(),
            ],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: scope.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol".into(),
    }
}

fn value_abi(
    package_id: &str,
    abi_variant: &str,
    path: &str,
    runtime_owner: &str,
) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let parameters = match path {
        "official.archive.close" => vec![pointer("reader", Ownership::Owned)],
        "official.archive.entries" => vec![pointer("reader", Ownership::BorrowedMut)],
        "official.archive.extract" => vec![
            pointer("reader", Ownership::BorrowedMut),
            pointer("destination", Ownership::Borrowed),
            pointer("policy", Ownership::Borrowed),
            AbiParameter {
                name: "launch_id".into(),
                ty: AbiType::Scalar {
                    scalar: super::AbiScalar::U64,
                },
                ownership: Ownership::Copy,
            },
        ],
        "official.archive.open" => vec![
            pointer("format", Ownership::Copy),
            pointer("reader", Ownership::Owned),
            pointer("limits", Ownership::Borrowed),
        ],
        _ => unreachable!("fixed official encoding path"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:package:{package_id}:value:{path}")),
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
            feature_condition: vec![package_id.into()],
            symbol: direct_symbol(path)
                .expect("fixed official encoding path")
                .into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: abi_variant.into(),
            source_owner: "runtime/src/official_archive/native.rs".into(),
            implementation_hook: Some(format!("{package_id}@0.1.0")),
        }],
        runtime_owner: runtime_owner.into(),
        native_owner: format!("package-artifact:{package_id}"),
    }
}

fn value_surface(namespace: &str, path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: path
            .rsplit_once('.')
            .map_or(namespace, |(head, _)| head)
            .into(),
        catalog_family: "official-encoding".into(),
        subfamily: path
            .strip_prefix(namespace)
            .and_then(|suffix| suffix.trim_start_matches('.').split_once('.'))
            .map(|(head, _)| head.to_string()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(package_id: &str, namespace: &str, name: &str) -> SurfaceCatalogEntry {
    let uint = || TypeExpr::named("UInt", Vec::new());
    let str_ty = || TypeExpr::primitive(PrimitiveType::String);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let option = |value| TypeExpr::named("Option", vec![value]);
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
        "ArchiveFormat" | "ArchiveErrorKind" => TypeDeclarationKind::Sum {
            constructors: archive_constructors()
                .filter(|(owner, _, _)| *owner == name)
                .map(|(owner, name, _)| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{owner}::{name}"),
                    )
                })
                .collect(),
        },
        "ArchiveLimits" => record(vec![
            ("max_entries", uint()),
            ("max_expansion_ratio", uint()),
            ("max_input_bytes", uint()),
            ("max_iterations", uint()),
            ("max_output_bytes", uint()),
            ("max_path_bytes", uint()),
        ]),
        "ArchiveEntryInfo" => record(vec![
            ("directory", boolean()),
            ("path", str_ty()),
            ("size", uint()),
        ]),
        "ExtractPolicy" => record(vec![("allow_symlinks", boolean())]),
        "ExtractReport" => record(vec![
            ("destination", TypeExpr::named("Path", Vec::new())),
            ("entries", uint()),
            ("input_bytes", uint()),
            ("output_bytes", uint()),
        ]),
        "ArchiveError" => record(vec![
            ("byte_offset", option(uint())),
            ("checked_entries", uint()),
            ("cleanup_error", option(str_ty())),
            ("code", str_ty()),
            ("entry_path", option(str_ty())),
            ("input_bytes", uint()),
            ("io_code", option(TypeExpr::primitive(PrimitiveType::Int))),
            ("kind", TypeExpr::named("ArchiveErrorKind", Vec::new())),
            ("limit", option(str_ty())),
            ("message", str_ty()),
            ("output_bytes", uint()),
            ("reader_reusable", boolean()),
            ("remaining_path", option(str_ty())),
        ]),
        _ => TypeDeclarationKind::Opaque {
            layout_owner: format!("packages/{package_id}:{name}"),
        },
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: namespace.into(),
        catalog_family: "official-encoding".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn signature(path: &str) -> Signature {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let result = |ok, err| TypeExpr::named("Result", vec![ok, err]);
    let unit = TypeExpr::primitive(PrimitiveType::Unit);
    let iter = |inner| TypeExpr::named("Iter", vec![inner]);
    let variable = |name: &str| TypeExpr::variable(name);
    let (type_parameters, parameters, output, ownership) = match path {
        "official.archive.close" => (
            Vec::new(),
            vec![parameter("reader", named("ArchiveReader"))],
            result(unit, named("ArchiveError")),
            vec![Ownership::Owned],
        ),
        "official.archive.entries" => (
            Vec::new(),
            vec![parameter("reader", named("ArchiveReader"))],
            iter(result(named("ArchiveEntryInfo"), named("ArchiveError"))),
            vec![Ownership::BorrowedMut],
        ),
        "official.archive.extract" => (
            Vec::new(),
            vec![
                parameter("reader", named("ArchiveReader")),
                parameter("destination", named("Path")),
                parameter("policy", named("ExtractPolicy")),
            ],
            result(named("ExtractReport"), named("ArchiveError")),
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.archive.open" => (
            vec![type_parameter("R", &["Reader"])],
            vec![
                parameter("format", named("ArchiveFormat")),
                parameter("reader", variable("R")),
                parameter("limits", named("ArchiveLimits")),
            ],
            result(named("ArchiveReader"), named("ArchiveError")),
            vec![Ownership::Copy, Ownership::Owned, Ownership::Borrowed],
        ),
        _ => unreachable!("fixed official encoding path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects: if matches!(path, "official.archive.open" | "official.archive.extract") {
                vec!["io".into(), "io.blocking".into()]
            } else {
                vec!["io".into()]
            },
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn type_parameter(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_encoding_packages_are_separate_and_not_core() {
        let archive = archive_contract();
        super::super::validate_contract_v3(&archive).expect("archive contract valid");
        assert_eq!((archive.surfaces.len(), archive.execution.len()), (29, 4));
        assert!(archive.artifact_abis.iter().all(|abi| abi
            .providers
            .iter()
            .all(|p| p.abi_variant == ARCHIVE_ABI_VARIANT)));
        let core = super::super::authored_contract();
        assert!(core
            .surfaces
            .iter()
            .all(|surface| !surface.canonical_path.starts_with("official.archive.")));
    }

    #[test]
    fn checked_in_package_artifacts_match_catalog_identity_and_routes() {
        for (source, package_id, namespace, abi_variant, contract) in [(
            include_str!("../reml-official-archive.json"),
            ARCHIVE_PACKAGE_ID,
            ARCHIVE_NAMESPACE,
            ARCHIVE_ABI_VARIANT,
            archive_contract(),
        )] {
            let artifact: serde_json::Value =
                serde_json::from_str(source).expect("official package artifact JSON");
            assert_eq!(artifact["package"]["id"], package_id);
            assert_eq!(artifact["package"]["namespace"], namespace);
            assert_eq!(artifact["abi"]["variant"], abi_variant);
            assert_eq!(artifact["activation"]["coreStdRegistrationAllowed"], false);
            let values = artifact["values"]
                .as_array()
                .expect("artifact values")
                .iter()
                .map(|value| value.as_str().expect("value path"))
                .collect::<std::collections::BTreeSet<_>>();
            let expected = contract
                .execution
                .iter()
                .map(|execution| {
                    contract
                        .surfaces
                        .iter()
                        .find(|surface| surface.key == execution.surface_key)
                        .expect("execution surface")
                        .canonical_path
                        .as_str()
                })
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(values, expected);
            for route in artifact["abi"]["routes"]
                .as_array()
                .expect("artifact routes")
            {
                let path = route["path"].as_str().expect("route path");
                assert_eq!(
                    route["symbol"],
                    direct_symbol(path).expect("catalog symbol")
                );
            }
        }
    }

    #[test]
    fn native_only_support_and_unaudited_engines_are_explicit() {
        for contract in [archive_contract()] {
            for execution in &contract.execution {
                assert_eq!(execution.availability.targets.len(), 1);
                assert_eq!(execution.availability.targets[0].target, "native");
                assert_eq!(
                    execution.availability.targets[0].availability.status,
                    Availability::Supported
                );
                for engine in [Engine::Jit, Engine::Interpreter, Engine::Wasm] {
                    assert_eq!(
                        execution
                            .availability
                            .engines
                            .iter()
                            .find(|entry| entry.engine == engine)
                            .expect("engine boundary")
                            .availability
                            .status,
                        Availability::NotAudited
                    );
                }
            }
        }
    }
}
