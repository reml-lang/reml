//! `std.path` FG1 surface/declaration authoring source.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, CustomSchemeId,
    EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2,
    Ownership, OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};

const SPEC_OWNER: &str = "libraries/std/path/reference.md";
const NATIVE_PATH_SOURCE: &str = "runtime/native/src/std_path_exports.c";
const RUST_PATH_SOURCE: &str = "runtime/src/stdlib/path/abi.rs";
pub const PATH_RELATIVE_TO_PARAMETER_NAMES: [&str; 2] = ["base", "target"];

const PATH_SECURITY_ERROR_KIND_CONSTRUCTORS: &[&str] = &[
    "PathSecurityErrorKind::InvalidInput",
    "PathSecurityErrorKind::SandboxViolation",
    "PathSecurityErrorKind::SymlinkViolation",
    "PathSecurityErrorKind::CapabilityDenied",
    "PathSecurityErrorKind::Io",
];

const PATH_ERROR_KIND_CONSTRUCTORS: &[&str] = &[
    "PathErrorKind::Empty",
    "PathErrorKind::NullByte",
    "PathErrorKind::InvalidEncoding",
    "PathErrorKind::InvalidPattern",
    "PathErrorKind::UnsupportedPlatform",
    "PathErrorKind::Io",
    "PathErrorKind::StyleMismatch",
    "PathErrorKind::RootMismatch",
    "PathErrorKind::MixedAbsoluteRelative",
    "PathErrorKind::MissingBaseContext",
];
const PATH_STYLE_CONSTRUCTORS: &[&str] = &[
    "PathStyle::Native",
    "PathStyle::Posix",
    "PathStyle::Windows",
];

const VALUES: &[(&str, &str)] = &[
    ("std.path.NATIVE", "pure_string"),
    ("std.path.POSIX", "pure_string"),
    ("std.path.WINDOWS", "pure_string"),
    ("std.path.normalize_path_str", "pure_string"),
    ("std.path.join_paths_str", "pure_string"),
    ("std.path.is_absolute_str", "pure_string"),
    ("std.path.components", "facade"),
    ("std.path.extension", "facade"),
    ("std.path.filename", "facade"),
    ("std.path.is_absolute", "facade"),
    ("std.path.join", "facade"),
    ("std.path.normalize_lexically", "facade"),
    ("std.path.parent", "facade"),
    ("std.path.parse", "facade"),
    ("std.path.parse_with_style", "facade"),
    ("std.path.relative_to", "facade"),
    ("std.path.resolve_under", "security"),
    ("std.path.resolve_under_lexically", "security"),
    ("std.path.path", "facade"),
    ("std.path.path_with_style", "facade"),
    ("std.path.from_string", "facade"),
    ("std.path.to_string", "facade"),
    ("std.path.normalize", "facade"),
    ("std.path.exists", "host_fs"),
    ("std.path.validate_path", "security"),
    ("std.path.sandbox_path", "security"),
    ("std.path.is_safe_symlink", "security"),
];

const OPAQUE_TYPES: &[(&str, &str, &str)] = &[
    ("Path", "facade", "libraries/std/path/src/mod.rs"),
    ("PathBuf", "facade", "libraries/std/path/src/mod.rs"),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, subfamily)| value_surface(path, subfamily))
        .collect::<Vec<_>>();
    surfaces.extend(
        OPAQUE_TYPES
            .iter()
            .map(|(path, subfamily, owner)| opaque_type(path, subfamily, owner)),
    );
    surfaces.push(path_error_type());
    surfaces.push(closed_enum_type(
        "PathErrorKind",
        "errors",
        PATH_ERROR_KIND_CONSTRUCTORS,
    ));
    surfaces.push(closed_enum_type(
        "PathStyle",
        "pure_string",
        PATH_STYLE_CONSTRUCTORS,
    ));
    for constructors in [PATH_ERROR_KIND_CONSTRUCTORS, PATH_STYLE_CONSTRUCTORS] {
        surfaces.extend(
            constructors
                .iter()
                .enumerate()
                .map(|(tag, path)| constructor_surface(path, tag as u32)),
        );
    }
    surfaces.push(security_policy_type());
    surfaces.push(path_security_error_type());
    surfaces.push(path_security_error_kind_type());
    surfaces.extend(
        PATH_SECURITY_ERROR_KIND_CONSTRUCTORS
            .iter()
            .map(|path| constructor_surface(path, path_security_error_kind_tag(path))),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = OPAQUE_TYPES
        .iter()
        .map(|(path, _, _)| declaration_frontend(path))
        .collect::<Vec<_>>();
    for name in ["PathError", "PathErrorKind", "PathStyle"] {
        frontend.push(declaration_frontend(name));
    }
    frontend.extend(
        PATH_ERROR_KIND_CONSTRUCTORS
            .iter()
            .chain(PATH_STYLE_CONSTRUCTORS)
            .map(|path| constructor_frontend(path)),
    );
    frontend.push(declaration_frontend("SecurityPolicy"));
    frontend.push(declaration_frontend("PathSecurityError"));
    frontend.push(declaration_frontend("PathSecurityErrorKind"));
    frontend.extend(
        PATH_SECURITY_ERROR_KIND_CONSTRUCTORS
            .iter()
            .map(|path| constructor_frontend(path)),
    );
    frontend.extend(VALUES.iter().map(|(path, _)| value_frontend(path)));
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

fn direct_provider_source(path: &str) -> &'static str {
    if matches!(path, "std.path.relative_to" | "std.path.exists") {
        RUST_PATH_SOURCE
    } else {
        NATIVE_PATH_SOURCE
    }
}

fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = match path {
        "std.path.NATIVE" => "reml_std_path_native",
        "std.path.POSIX" => "reml_std_path_posix",
        "std.path.WINDOWS" => "reml_std_path_windows",
        "std.path.exists" => "reml_std_path_exists_v2",
        "std.path.path" => "reml_std_path_path",
        "std.path.from_string" => "reml_std_path_from_string",
        "std.path.to_string" => "reml_std_path_to_string",
        "std.path.validate_path" => "reml_std_path_validate_path",
        "std.path.is_safe_symlink" => "reml_std_path_is_safe_symlink",
        "std.path.normalize_path_str" => "reml_std_path_normalize_path_str",
        "std.path.join_paths_str" => "reml_std_path_join_paths_str",
        "std.path.is_absolute_str" => "reml_std_path_is_absolute_str",
        "std.path.components" => "reml_std_path_components",
        "std.path.extension" => "reml_std_path_extension",
        "std.path.filename" => "reml_std_path_filename",
        "std.path.is_absolute" => "reml_std_path_is_absolute",
        "std.path.join" => "reml_std_path_join",
        "std.path.normalize_lexically" => "reml_std_path_normalize_lexically",
        "std.path.parent" => "reml_std_path_parent",
        "std.path.parse" => "reml_std_path_parse",
        "std.path.parse_with_style" => "reml_std_path_parse_with_style",
        "std.path.path_with_style" => "reml_std_path_path_with_style",
        "std.path.relative_to" => "reml_std_path_relative_to",
        "std.path.resolve_under" => "reml_std_path_resolve_under",
        "std.path.resolve_under_lexically" => "reml_std_path_resolve_under_lexically",
        "std.path.sandbox_path" => "reml_std_path_sandbox_path",
        _ => return None,
    };
    let rust_provider = matches!(path, "std.path.relative_to" | "std.path.exists");
    Some(ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: path_abi_shape(path),
        providers: vec![ArtifactProvider {
            artifact: if rust_provider {
                ArtifactKind::RustStaticlib
            } else {
                ArtifactKind::NativeArchive
            },
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: if rust_provider {
                ArtifactProviderStrength::StrongRust
            } else {
                ArtifactProviderStrength::WeakC
            },
            abi_variant: if path == "std.path.exists" {
                "std-path-v2"
            } else {
                "std-path-v1"
            }
            .into(),
            source_owner: direct_provider_source(path).into(),
            implementation_hook: None,
        }],
        runtime_owner: if rust_provider {
            RUST_PATH_SOURCE
        } else {
            "not-applicable"
        }
        .into(),
        native_owner: if rust_provider {
            "not-applicable"
        } else {
            NATIVE_PATH_SOURCE
        }
        .into(),
    })
}

fn path_abi_shape(path: &str) -> AbiShape {
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let (parameters, result, result_ownership) = match path {
        "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS" => (
            Vec::new(),
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.exists" | "std.path.is_safe_symlink" => (
            vec![pointer("path")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.to_string" => (
            vec![pointer("path")],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Owned,
        ),
        "std.path.validate_path" => (
            vec![pointer("path"), pointer("policy")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.path" | "std.path.from_string" | "std.path.parse" => (
            vec![string("text")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.normalize_path_str"
        | "std.path.parse_with_style"
        | "std.path.path_with_style" => (
            vec![string("text"), pointer("style")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.join_paths_str" => (
            vec![pointer("parts"), pointer("style")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.is_absolute_str" => (
            vec![string("text"), pointer("style")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.path.sandbox_path" => (
            vec![pointer("path_value"), pointer("root")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.resolve_under" | "std.path.resolve_under_lexically" => (
            vec![pointer("root"), pointer("child")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.relative_to" => (
            PATH_RELATIVE_TO_PARAMETER_NAMES
                .iter()
                .map(|name| pointer(name))
                .collect(),
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.path.components"
        | "std.path.extension"
        | "std.path.filename"
        | "std.path.is_absolute"
        | "std.path.normalize_lexically"
        | "std.path.parent" => (
            vec![pointer("path")],
            if path == "std.path.is_absolute" {
                AbiType::Scalar {
                    scalar: AbiScalar::Bool,
                }
            } else {
                AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                }
            },
            if path == "std.path.is_absolute" {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        ),
        "std.path.join" => (
            vec![pointer("base"), string("segment")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        _ => unreachable!("direct std.path ABI"),
    };
    AbiShape::Explicit {
        parameters,
        result,
        result_ownership,
        failure: FailureEnvelope::None,
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let direct = matches!(
        path,
        "std.path.NATIVE"
            | "std.path.POSIX"
            | "std.path.WINDOWS"
            | "std.path.exists"
            | "std.path.is_safe_symlink"
            | "std.path.path"
            | "std.path.from_string"
            | "std.path.to_string"
            | "std.path.validate_path"
            | "std.path.normalize_path_str"
            | "std.path.join_paths_str"
            | "std.path.is_absolute_str"
            | "std.path.sandbox_path"
            | "std.path.components"
            | "std.path.extension"
            | "std.path.filename"
            | "std.path.is_absolute"
            | "std.path.join"
            | "std.path.normalize_lexically"
            | "std.path.parent"
            | "std.path.parse"
            | "std.path.parse_with_style"
            | "std.path.path_with_style"
            | "std.path.resolve_under"
            | "std.path.resolve_under_lexically"
            | "std.path.relative_to"
    );
    let route = if direct {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: if matches!(
                path,
                "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS"
            ) {
                "PathStyle constantのbackend runtime materialization routeがない".into()
            } else {
                "current LLVM backendから到達可能なcanonical native providerがない".into()
            },
            owner: if path == "std.path.normalize" {
                "compiler/driver/routes/data/public_execution_routes.json".into()
            } else {
                "libraries/std/path/src".into()
            },
            reopen_condition: "canonical LLVM/native providerとfamily fixtureを追加する".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: path_availability(path, direct),
        evidence_policy: EvidencePolicy {
            fixtures: vec![if path == "std.path.exists" {
                "tools/reml/tests/fixtures/reliability/io/path_exists.reml".into()
            } else if path == "std.path.resolve_under_lexically" {
                "tools/reml/tests/fixtures/reliability/io/io_rooted.reml".into()
            } else if public_mir_supported(path) {
                "compiler/driver/routes/data/public_execution_routes.json".into()
            } else if direct {
                direct_provider_source(path).into()
            } else {
                "libraries/std/path/src".into()
            }],
            required_engines: if matches!(
                path,
                "std.path.relative_to" | "std.path.resolve_under_lexically" | "std.path.exists"
            ) {
                vec![Engine::DirectRuntime, Engine::LlvmAot, Engine::PublicMir]
            } else if direct {
                vec![Engine::DirectRuntime, Engine::LlvmAot]
            } else if public_mir_supported(path) {
                vec![Engine::PublicMir]
            } else {
                Vec::new()
            },
            owner: "SIC2-W4-path-FG3".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if direct {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            "libraries/std/path/src".into()
        },
    }
}

fn public_mir_supported(path: &str) -> bool {
    matches!(
        path,
        "std.path.NATIVE"
            | "std.path.POSIX"
            | "std.path.WINDOWS"
            | "std.path.from_string"
            | "std.path.path"
            | "std.path.path_with_style"
            | "std.path.parse"
            | "std.path.parse_with_style"
            | "std.path.is_absolute"
            | "std.path.is_absolute_str"
            | "std.path.normalize"
            | "std.path.normalize_lexically"
            | "std.path.normalize_path_str"
            | "std.path.to_string"
            | "std.path.components"
            | "std.path.extension"
            | "std.path.filename"
            | "std.path.parent"
            | "std.path.join"
            | "std.path.resolve_under"
            | "std.path.resolve_under_lexically"
            | "std.path.relative_to"
            | "std.path.sandbox_path"
            | "std.path.exists"
    )
}

fn direct_runtime_supported(path: &str) -> bool {
    matches!(
        path,
        "std.path.path"
            | "std.path.normalize"
            | "std.path.normalize_path_str"
            | "std.path.join_paths_str"
            | "std.path.is_absolute_str"
            | "std.path.validate_path"
            | "std.path.sandbox_path"
            | "std.path.is_safe_symlink"
    )
}

fn path_availability(path: &str, direct: bool) -> AvailabilityContract {
    let engine = |engine, status, owner: &str, evidence: &str| EngineAvailability {
        engine,
        availability: availability(status, owner, evidence),
    };
    AvailabilityContract {
        engines: vec![
            engine(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs",
            ),
            engine(
                Engine::PublicMir,
                if public_mir_supported(path) {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "RFCPEH",
                if path == "std.path.exists" {
                    "tools/reml/tests/fixtures/reliability/io/path_exists.reml"
                } else {
                    "compiler/driver/routes/data/public_execution_routes.json"
                },
            ),
            engine(
                Engine::DirectRuntime,
                if direct || direct_runtime_supported(path) {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                if direct && direct_provider_source(path) == NATIVE_PATH_SOURCE {
                    "runtime/native"
                } else {
                    "runtime"
                },
                if direct {
                    direct_provider_source(path)
                } else {
                    "libraries/std/path/src"
                },
            ),
            engine(
                Engine::FixedPipeline,
                Availability::NotAudited,
                "SIC2-W4-path-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            engine(
                Engine::LlvmAot,
                if direct {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "compiler/backend/llvm",
                if direct {
                    direct_provider_source(path)
                } else {
                    "compiler/contracts/data/stdlib_implementation_inventory.json"
                },
            ),
            engine(
                Engine::Jit,
                Availability::NotAudited,
                "SIC2-W4-path-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            engine(
                Engine::Interpreter,
                Availability::NotAudited,
                "SIC2-W4-path-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            engine(
                Engine::Wasm,
                Availability::NotAudited,
                "SIC2-W4-path-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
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
                    if path == "std.path.relative_to" {
                        "runtime"
                    } else {
                        "runtime/native"
                    },
                    direct_provider_source(path),
                ),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: availability(
                    Availability::NotAudited,
                    "SIC2-W4-path-FG5",
                    "compiler/driver/routes/data/public_execution_routes.json",
                ),
            },
        ],
        required_features: Vec::new(),
    }
}

fn availability(status: Availability, owner: &str, evidence: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current family evidenceで実装を確認".into(),
            Availability::Unsupported => "current engine route/providerがない".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "FG5でprofileを閉じる".into(),
        },
        owner: owner.into(),
        evidence: (status == Availability::Supported)
            .then(|| evidence.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、engine、target evidenceが変化する".into(),
    }
}

fn declaration_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    let constant = matches!(
        path,
        "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS"
    );
    let public_boundary = matches!(
        path,
        "std.path.is_absolute"
            | "std.path.is_absolute_str"
            | "std.path.normalize"
            | "std.path.normalize_lexically"
            | "std.path.normalize_path_str"
    );
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(path_signature(path)),
        binding: if public_boundary {
            FrontendBinding::Custom {
                id: CustomSchemeId::new(format!("{path}.boundary-forwarder-scheme-v1")),
            }
        } else if constant {
            FrontendBinding::Custom {
                id: CustomSchemeId::new(format!("{path}.constant-scheme-v1")),
            }
        } else {
            FrontendBinding::Generated
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: path_dependencies(path),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if constant || public_boundary {
            FingerprintPolicy::CustomScheme
        } else {
            FingerprintPolicy::Exact
        },
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
            .into(),
    }
}

fn path_dependencies(path: &str) -> Vec<RegistrationDependency> {
    let names: &[&str] = match path {
        "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS" => &["PathStyle"],
        "std.path.normalize_path_str" | "std.path.join_paths_str" | "std.path.is_absolute_str" => {
            &["PathStyle", "PathError"]
        }
        "std.path.path" => &["PathBuf", "PathError"],
        "std.path.path_with_style" => &["PathBuf", "PathError", "PathStyle"],
        "std.path.parse" => &["Path", "PathError"],
        "std.path.parse_with_style" => &["Path", "PathError", "PathStyle"],
        "std.path.from_string" | "std.path.to_string" | "std.path.exists" => &["Path"],
        "std.path.normalize" => &["PathBuf"],
        "std.path.components" | "std.path.extension" | "std.path.filename" | "std.path.parent" => {
            &["PathBuf"]
        }
        "std.path.is_absolute" => &["Path"],
        "std.path.join" => &["PathBuf", "PathError"],
        "std.path.normalize_lexically" => &["Path", "PathError"],
        "std.path.validate_path" => &["PathBuf", "SecurityPolicy", "PathSecurityError"],
        "std.path.sandbox_path" | "std.path.is_safe_symlink" => &["PathBuf", "PathSecurityError"],
        "std.path.resolve_under" | "std.path.resolve_under_lexically" => {
            &["Path", "PathSecurityError"]
        }
        "std.path.relative_to" => &["Path", "PathError"],
        _ => unreachable!("fixed std.path surface"),
    };
    names
        .iter()
        .map(|name| RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        })
        .collect()
}

fn path_signature(path: &str) -> Signature {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let bool_ty = || TypeExpr::primitive(PrimitiveType::Bool);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (parameters, output) = match path {
        "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS" => (vec![], named("PathStyle")),
        "std.path.normalize_path_str" => (
            vec![string(), named("PathStyle")],
            result(string(), named("PathError")),
        ),
        "std.path.join_paths_str" => (
            vec![TypeExpr::named("List", vec![string()]), named("PathStyle")],
            result(string(), named("PathError")),
        ),
        "std.path.is_absolute_str" => (vec![string(), named("PathStyle")], bool_ty()),
        "std.path.path" => (vec![string()], result(named("PathBuf"), named("PathError"))),
        "std.path.parse" => (vec![string()], result(named("Path"), named("PathError"))),
        "std.path.parse_with_style" => (
            vec![string(), named("PathStyle")],
            result(named("Path"), named("PathError")),
        ),
        "std.path.path_with_style" => (
            vec![string(), named("PathStyle")],
            result(named("PathBuf"), named("PathError")),
        ),
        "std.path.from_string" => (vec![string()], named("Path")),
        "std.path.to_string" => (vec![named("Path")], string()),
        "std.path.normalize" => (vec![named("PathBuf")], named("PathBuf")),
        "std.path.components" => (
            vec![named("PathBuf")],
            TypeExpr::named("List", vec![string()]),
        ),
        "std.path.extension" | "std.path.filename" => (
            vec![named("PathBuf")],
            TypeExpr::named("Option", vec![string()]),
        ),
        "std.path.is_absolute" => (vec![named("Path")], bool_ty()),
        "std.path.join" => (
            vec![named("PathBuf"), string()],
            result(named("PathBuf"), named("PathError")),
        ),
        "std.path.normalize_lexically" => (
            vec![named("Path")],
            result(named("Path"), named("PathError")),
        ),
        "std.path.parent" => (
            vec![named("PathBuf")],
            TypeExpr::named("Option", vec![named("PathBuf")]),
        ),
        "std.path.exists" => (vec![named("Path")], result(bool_ty(), named("IoError"))),
        "std.path.validate_path" => (
            vec![named("PathBuf"), named("SecurityPolicy")],
            result(named("PathBuf"), named("PathSecurityError")),
        ),
        "std.path.sandbox_path" => (
            vec![named("PathBuf"), named("PathBuf")],
            result(named("PathBuf"), named("PathSecurityError")),
        ),
        "std.path.resolve_under" | "std.path.resolve_under_lexically" => (
            vec![named("Path"), named("Path")],
            result(named("Path"), named("PathSecurityError")),
        ),
        "std.path.relative_to" => (
            vec![named("Path"), named("Path")],
            result(named("Path"), named("PathError")),
        ),
        "std.path.is_safe_symlink" => (
            vec![named("PathBuf")],
            result(bool_ty(), named("PathSecurityError")),
        ),
        _ => unreachable!("fixed std.path surface"),
    };
    let (parameter_ownership, result_ownership) = match path {
        "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS" => (vec![], Ownership::Owned),
        "std.path.normalize_path_str"
        | "std.path.join_paths_str"
        | "std.path.parse_with_style"
        | "std.path.path_with_style" => {
            (vec![Ownership::Borrowed, Ownership::Copy], Ownership::Owned)
        }
        "std.path.is_absolute_str" => (vec![Ownership::Borrowed, Ownership::Copy], Ownership::Copy),
        "std.path.path" | "std.path.from_string" | "std.path.parse" => {
            (vec![Ownership::Borrowed], Ownership::Owned)
        }
        "std.path.to_string" | "std.path.normalize" => {
            (vec![Ownership::Borrowed], Ownership::Owned)
        }
        "std.path.components"
        | "std.path.extension"
        | "std.path.filename"
        | "std.path.normalize_lexically"
        | "std.path.parent" => (vec![Ownership::Borrowed], Ownership::Owned),
        "std.path.is_absolute" => (vec![Ownership::Borrowed], Ownership::Copy),
        "std.path.join" => (
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.path.exists" => (vec![Ownership::Borrowed], Ownership::Owned),
        "std.path.validate_path" => (
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.path.sandbox_path" => (
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.path.resolve_under" | "std.path.resolve_under_lexically" | "std.path.relative_to" => (
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
        ),
        "std.path.is_safe_symlink" => (vec![Ownership::Borrowed], Ownership::Owned),
        _ => unreachable!("fixed std.path surface"),
    };
    Signature {
        id: if path == "std.path.exists" {
            "std-path-exists-v2".into()
        } else {
            format!("{}-v1", path.replace('.', "-"))
        },
        type_parameters: Vec::new(),
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: if path == "std.path.relative_to" {
                    PATH_RELATIVE_TO_PARAMETER_NAMES[index].into()
                } else if path == "std.path.resolve_under_lexically" {
                    ["root", "child"][index].into()
                } else if path == "std.path.exists" {
                    "path".into()
                } else {
                    format!("arg{index}")
                },
                ty,
            })
            .collect(),
        result: output,
        effects: match path {
            "std.path.exists" => EffectSet {
                effects: vec!["io".into(), "io.blocking".into()],
                open_row: None,
            },
            "std.path.is_safe_symlink" => EffectSet {
                effects: vec!["io".into(), "io.blocking".into(), "security".into()],
                open_row: None,
            },
            "std.path.validate_path" => EffectSet {
                effects: vec!["security".into()],
                open_row: None,
            },
            _ => EffectSet::default(),
        },
        ownership: OwnershipContract {
            parameters: parameter_ownership,
            result: result_ownership,
        },
    }
}

fn value_surface(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.path".into(),
        catalog_family: "path".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn opaque_type(path: &str, subfamily: &str, owner: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.path".into(),
        catalog_family: "path".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: owner.into(),
            },
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn path_error_type() -> SurfaceCatalogEntry {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let mut surface = opaque_type("PathError", "errors", "libraries/std/path/src/mod.rs");
    surface.declaration = SurfaceDeclaration::Type(TypeDeclaration {
        type_parameters: Vec::new(),
        declaration: TypeDeclarationKind::Record {
            fields: vec![
                RecordField {
                    name: "kind".into(),
                    ty: named("PathErrorKind"),
                    layout_index: 0,
                },
                RecordField {
                    name: "message".into(),
                    ty: named("Str"),
                    layout_index: 1,
                },
                RecordField {
                    name: "path".into(),
                    ty: TypeExpr::named("Option", vec![named("Str")]),
                    layout_index: 2,
                },
            ],
        },
    });
    surface
}

fn closed_enum_type(name: &str, subfamily: &str, constructors: &[&str]) -> SurfaceCatalogEntry {
    let mut surface = opaque_type(name, subfamily, "libraries/std/path/src/mod.rs");
    surface.declaration = SurfaceDeclaration::Type(TypeDeclaration {
        type_parameters: Vec::new(),
        declaration: TypeDeclarationKind::Sum {
            constructors: constructors
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    });
    surface
}

fn security_policy_type() -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, "SecurityPolicy"),
        canonical_path: "SecurityPolicy".into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.path".into(),
        catalog_family: "path".into(),
        subfamily: Some("security".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::<TypeParameter>::new(),
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    RecordField {
                        name: "allowed_roots".into(),
                        ty: TypeExpr::named("List", vec![TypeExpr::named("PathBuf", Vec::new())]),
                        layout_index: 0,
                    },
                    RecordField {
                        name: "allow_relative".into(),
                        ty: TypeExpr::primitive(PrimitiveType::Bool),
                        layout_index: 1,
                    },
                    RecordField {
                        name: "allow_symlinks".into(),
                        ty: TypeExpr::primitive(PrimitiveType::Bool),
                        layout_index: 2,
                    },
                ],
            },
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn path_security_error_type() -> SurfaceCatalogEntry {
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, "PathSecurityError"),
        canonical_path: "PathSecurityError".into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.path".into(),
        catalog_family: "path".into(),
        subfamily: Some("security".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    RecordField {
                        name: "kind".into(),
                        ty: named("PathSecurityErrorKind"),
                        layout_index: 0,
                    },
                    RecordField {
                        name: "message".into(),
                        ty: named("Str"),
                        layout_index: 1,
                    },
                    RecordField {
                        name: "path".into(),
                        ty: TypeExpr::named("Option", vec![named("PathBuf")]),
                        layout_index: 2,
                    },
                    RecordField {
                        name: "reason".into(),
                        ty: named("Str"),
                        layout_index: 3,
                    },
                ],
            },
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn path_security_error_kind_type() -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, "PathSecurityErrorKind"),
        canonical_path: "PathSecurityErrorKind".into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.path".into(),
        catalog_family: "path".into(),
        subfamily: Some("security".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Sum {
                constructors: PATH_SECURITY_ERROR_KIND_CONSTRUCTORS
                    .iter()
                    .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                    .collect(),
            },
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn constructor_surface(path: &str, explicit_tag: u32) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: "std.path".into(),
        catalog_family: "path".into(),
        subfamily: Some(
            if path.starts_with("PathSecurityErrorKind::") {
                "security"
            } else if path.starts_with("PathStyle::") {
                "pure_string"
            } else {
                "errors"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(
                StdlibCategory::Type,
                path.split_once("::").expect("path constructor owner").0,
            ),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(explicit_tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn path_security_error_kind_tag(path: &str) -> u32 {
    match path
        .rsplit_once("::")
        .expect("PathSecurityErrorKind constructor")
        .1
    {
        "InvalidInput" => 0,
        "SandboxViolation" => 1,
        "SymlinkViolation" => 2,
        "CapabilityDenied" => 3,
        "Io" => 4,
        other => unreachable!("unknown PathSecurityErrorKind constructor: {other}"),
    }
}

fn constructor_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(
                StdlibCategory::Type,
                path.split_once("::").expect("path constructor owner").0,
            ),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::{
        validate_contract_v3, validate_execution_contract_v3, validate_frontend_contract_v3,
    };

    #[test]
    fn path_public_records_and_enums_have_stable_field_types_and_tags() {
        let contract = catalog_contract();
        let error = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "PathError")
            .unwrap();
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &error.declaration
        else {
            panic!("PathError record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["kind", "message", "path"]
        );
        assert_eq!(fields[0].ty, TypeExpr::named("PathErrorKind", vec![]));
        assert_eq!(fields[1].ty, TypeExpr::named("Str", vec![]));
        assert_eq!(
            fields[2].ty,
            TypeExpr::named("Option", vec![TypeExpr::named("Str", vec![])])
        );
        for variants in [PATH_ERROR_KIND_CONSTRUCTORS, PATH_STYLE_CONSTRUCTORS] {
            for (tag, name) in variants.iter().enumerate() {
                let surface = contract
                    .surfaces
                    .iter()
                    .find(|surface| surface.canonical_path == *name)
                    .unwrap();
                let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                    panic!("path constructor");
                };
                assert!(declaration.parameters.is_empty());
                assert_eq!(declaration.explicit_tag, Some(tag as u32));
                assert_eq!(
                    declaration.owner_type,
                    SurfaceKey::from_category_path(
                        StdlibCategory::Type,
                        name.split_once("::").unwrap().0
                    )
                );
            }
        }
    }

    #[test]
    fn path_contract_has_unique_entries_for_27_values_eight_types_and_18_constructors() {
        let contract = catalog_contract();
        validate_frontend_contract_v3(&contract).expect("path frontend contract valid");
        validate_execution_contract_v3(&contract).expect("path execution contract valid");
        validate_contract_v3(&contract).expect("path full contract valid");
        assert_eq!(contract.surfaces.len(), 53);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Value)
                .count(),
            27
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            8
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            18
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            1
        );
        assert_eq!(contract.artifact_abis.len(), 26);
        assert_eq!(contract.frontend.len(), 53);
        assert_eq!(
            contract
                .frontend
                .iter()
                .filter(|entry| matches!(entry.binding, FrontendBinding::Custom { .. }))
                .count(),
            8
        );
        assert_eq!(contract.execution.len(), 27);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            26
        );
    }

    #[test]
    fn p50_second_path_group_preserves_sandbox_and_additional_providers() {
        let contract = catalog_contract();
        for path in [
            "std.path.sandbox_path",
            "std.path.to_string",
            "std.path.validate_path",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} frontend"));
            let signature = frontend.signature.as_ref().expect("path signature");
            assert!(signature
                .ownership
                .parameters
                .iter()
                .all(|item| *item == Ownership::Borrowed));
            assert_eq!(signature.ownership.result, Ownership::Owned);
            assert_eq!(
                signature.effects.effects,
                if path == "std.path.validate_path" {
                    vec!["security"]
                } else {
                    Vec::<&str>::new()
                }
            );
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
    }

    #[test]
    fn p50_third_path_group_preserves_direct_native_routes_and_filesystem_effects() {
        let contract = catalog_contract();
        for path in [
            "std.path.NATIVE",
            "std.path.POSIX",
            "std.path.WINDOWS",
            "std.path.exists",
            "std.path.from_string",
            "std.path.is_safe_symlink",
            "std.path.join_paths_str",
            "std.path.path",
        ] {
            let surface = contract
                .surfaces
                .iter()
                .find(|entry| entry.canonical_path == path)
                .expect("p50 path slice surface");
            let signature = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == surface.key)
                .and_then(|entry| entry.signature.as_ref())
                .expect("p50 path slice signature");
            assert_eq!(
                signature.effects.effects,
                match path {
                    "std.path.exists" => vec!["io", "io.blocking"],
                    "std.path.is_safe_symlink" => vec!["io", "io.blocking", "security"],
                    _ => Vec::new(),
                }
            );
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == surface.key)
                .expect("p50 path slice execution");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert!(contract.artifact_abis.iter().any(|abi| {
                abi.owner
                    == AbiOwnerKey::Surface {
                        key: surface.key.clone(),
                    }
                    && abi.providers.len() == 1
                    && abi.providers[0].symbol.starts_with("reml_std_path_")
            }));
        }
    }

    #[test]
    fn p50_fourth_path_group_borrows_inputs_and_preserves_direct_native_routes() {
        let contract = catalog_contract();
        for path in [
            "std.path.components",
            "std.path.extension",
            "std.path.filename",
            "std.path.is_absolute",
            "std.path.join",
            "std.path.normalize_lexically",
            "std.path.parent",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} frontend"));
            let signature = frontend.signature.as_ref().expect("path signature");
            assert!(signature
                .ownership
                .parameters
                .iter()
                .all(|item| *item == Ownership::Borrowed));
            assert_eq!(signature.effects, EffectSet::default());
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
    }

    #[test]
    fn p50_fifth_path_group_preserves_existing_carriers_and_direct_native_routes() {
        let contract = catalog_contract();
        for path in ["std.path.parse", "std.path.resolve_under"] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} frontend"));
            let signature = frontend.signature.as_ref().expect("path signature");
            assert!(signature
                .ownership
                .parameters
                .iter()
                .all(|item| *item == Ownership::Borrowed));
            assert_eq!(signature.ownership.result, Ownership::Owned);
            assert_eq!(signature.effects, EffectSet::default());
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
    }

    #[test]
    fn path_security_records_and_closed_sums_match_the_public_contract() {
        let contract = catalog_contract();
        let policy = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "SecurityPolicy")
            .expect("SecurityPolicy");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &policy.declaration
        else {
            panic!("SecurityPolicy must be a record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            vec!["allowed_roots", "allow_relative", "allow_symlinks"]
        );

        let error = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "PathSecurityError")
            .expect("PathSecurityError");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &error.declaration
        else {
            panic!("PathSecurityError must be a record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            vec!["kind", "message", "path", "reason"]
        );
    }

    #[test]
    fn three_public_path_compatibility_entries_declare_conversion_hooks() {
        let contract = catalog_contract();
        for path in [
            "std.path.is_absolute_str",
            "std.path.normalize",
            "std.path.normalize_path_str",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect("path public boundary frontend");
            assert!(matches!(frontend.binding, FrontendBinding::Custom { .. }));
            assert_eq!(frontend.fingerprint_policy, FingerprintPolicy::CustomScheme);
        }

        let normalize = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.path.normalize")
            .and_then(|entry| entry.signature.as_ref())
            .expect("normalize signature");
        assert_eq!(normalize.ownership.parameters, [Ownership::Borrowed]);
        assert_eq!(normalize.ownership.result, Ownership::Owned);

        let normalize_str = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.path.normalize_path_str")
            .and_then(|entry| entry.signature.as_ref())
            .expect("normalize_path_str signature");
        assert_eq!(
            normalize_str.ownership.parameters,
            [Ownership::Borrowed, Ownership::Copy]
        );
        assert_eq!(normalize_str.ownership.result, Ownership::Owned);
    }

    #[test]
    fn path_values_distinguish_borrowed_inputs_from_owned_copies() {
        let contract = catalog_contract();
        let signature = |path: &str| {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .and_then(|entry| entry.signature.as_ref())
                .expect("path signature")
        };
        assert_eq!(
            signature("std.path.normalize_path_str").ownership,
            OwnershipContract {
                parameters: vec![Ownership::Borrowed, Ownership::Copy],
                result: Ownership::Owned,
            }
        );
        assert_eq!(
            signature("std.path.is_absolute_str").ownership,
            OwnershipContract {
                parameters: vec![Ownership::Borrowed, Ownership::Copy],
                result: Ownership::Copy,
            }
        );
        assert_eq!(
            signature("std.path.sandbox_path").ownership.parameters,
            vec![Ownership::Borrowed, Ownership::Borrowed]
        );
    }
}
