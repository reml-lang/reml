//! Contract for the environment and terminal operations in `std.os`, and the parts its other catalogs share.

use super::*;
use crate::stdlib::*;

pub(super) const FAMILY: &str = "os";
const SPECIFICATION: &str = "libraries/std/os/reference.md";

const VALUES: &[(&str, &str)] = &[
    ("std.os.env.cache_dir", "reml_std_system_env_cache_dir"),
    ("std.os.env.config_dir", "reml_std_system_env_config_dir"),
    ("std.os.env.current_dir", "reml_std_system_env_current_dir"),
    ("std.os.env.current_exe", "reml_std_system_env_current_exe"),
    ("std.os.env.get", "reml_std_system_env_get"),
    ("std.os.env.home_dir", "reml_std_system_env_home_dir"),
    (
        "std.os.env.remove",
        "reml_std_platform_system_env_remove_env",
    ),
    ("std.os.env.set", "reml_std_platform_system_env_set_env_v1"),
    ("std.os.env.temp_dir", "reml_std_system_env_temp_dir"),
    (
        "std.os.terminal.is_terminal",
        "reml_std_system_terminal_is_terminal",
    ),
    (
        "std.os.terminal.read_secret",
        "reml_std_system_terminal_read_secret",
    ),
    ("std.os.terminal.size", "reml_std_system_terminal_size"),
];

const TYPES: &[&str] = &[
    "EnvError",
    "EnvErrorKind",
    "StandardStream",
    "TerminalError",
    "TerminalSize",
];

/// Sum types whose variants carry no values, in tag order.
const CONSTRUCTORS: &[(&str, &[&str])] = &[
    (
        "EnvErrorKind",
        &[
            "NotFound",
            "PermissionDenied",
            "InvalidEncoding",
            "UnsupportedPlatform",
            "IoFailure",
        ],
    ),
    ("StandardStream", &["Stdin", "Stdout", "Stderr"]),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let constructors = || {
        CONSTRUCTORS.iter().flat_map(|(owner, variants)| {
            variants
                .iter()
                .enumerate()
                .map(move |(tag, variant)| (*owner, *variant, tag as u32))
        })
    };
    let mut surfaces = VALUES
        .iter()
        .map(|(path, _)| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| type_surface(path)));
    surfaces.extend(
        constructors().map(|(owner, variant, tag)| constructor_surface(owner, variant, tag)),
    );
    let mut frontend = VALUES
        .iter()
        .map(|(path, _)| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|path| {
        type_frontend(
            SurfaceKey::from_category_path(StdlibCategory::Type, path),
            RegistrationPhase::StdlibType,
            Vec::new(),
        )
    }));
    frontend.extend(constructors().map(|(owner, variant, _)| {
        type_frontend(
            constructor_key(owner, variant),
            RegistrationPhase::Constructor,
            vec![RegistrationDependency::Surface {
                key: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            }],
        )
    }));
    let mut contract = StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|(path, _)| execution(path)).collect(),
        artifact_abis: VALUES
            .iter()
            .map(|(path, symbol)| abi(path, symbol))
            .collect(),
    };
    for part in [
        os_process_catalog::catalog_contract(),
        os_system_catalog::catalog_contract(),
        os_system_types_catalog::catalog_contract(),
    ] {
        contract.surfaces.extend(part.surfaces);
        contract.frontend.extend(part.frontend);
        contract.execution.extend(part.execution);
        contract.artifact_abis.extend(part.artifact_abis);
    }
    contract
        .surfaces
        .sort_by(|left, right| left.key.cmp(&right.key));
    contract
        .frontend
        .sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    contract
}

pub(super) fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}

pub(super) fn constructor_key(owner: &str, variant: &str) -> SurfaceKey {
    SurfaceKey::from_category_path(StdlibCategory::Constructor, &format!("{owner}::{variant}"))
}

/// Declares a record whose fields keep the given order.
pub(super) fn record(fields: Vec<(&str, TypeExpr)>) -> TypeDeclarationKind {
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
    }
}

/// Returns the module that declares `name`.
fn type_namespace(name: &str) -> &'static str {
    if name.starts_with("Env") {
        "std.os.env"
    } else {
        "std.os.terminal"
    }
}

pub(super) fn surface(
    path: &str,
    category: StdlibCategory,
    namespace: String,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace,
        catalog_family: FAMILY.into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPECIFICATION.into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    surface(
        path,
        StdlibCategory::Value,
        path.rsplit_once('.').expect("std.os path").0.into(),
        SurfaceDeclaration::ValueIdentity,
    )
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let text = || named("Str", vec![]);
    let count = || named("UInt", vec![]);
    let optional = |value| named("Option", vec![value]);
    let fields = match path {
        "EnvError" => vec![
            ("kind", named("EnvErrorKind", vec![])),
            ("message", text()),
            ("key", optional(text())),
        ],
        "TerminalError" => vec![
            ("operation", text()),
            ("message", text()),
            ("os_code", optional(named("Int", vec![]))),
        ],
        "TerminalSize" => vec![("rows", count()), ("columns", count())],
        _ => Vec::new(),
    };
    let declaration = match CONSTRUCTORS.iter().find(|(owner, _)| *owner == path) {
        Some((owner, variants)) => TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|variant| constructor_key(owner, variant))
                .collect(),
        },
        None => record(fields),
    };
    surface(
        path,
        StdlibCategory::Type,
        type_namespace(path).into(),
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
    )
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    surface(
        &format!("{owner}::{variant}"),
        StdlibCategory::Constructor,
        format!("{}.{owner}", type_namespace(owner)),
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}

fn signature(path: &str) -> Signature {
    let text = || named("Str", vec![]);
    let location = || named("Path", vec![]);
    let optional = |value| named("Option", vec![value]);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let environment = |value| named("Result", vec![value, named("EnvError", vec![])]);
    let terminal = |value| named("Result", vec![value, named("TerminalError", vec![])]);
    let stream = || named("StandardStream", vec![]);
    let (parameters, result, effects): (_, _, &[&str]) = match path {
        "std.os.env.cache_dir" | "std.os.env.config_dir" => {
            (vec![("app", text())], environment(location()), &["runtime"])
        }
        "std.os.env.current_dir" | "std.os.env.current_exe" | "std.os.env.temp_dir" => {
            (vec![], environment(location()), &["runtime"])
        }
        "std.os.env.home_dir" => (vec![], environment(optional(location())), &["runtime"]),
        "std.os.env.get" => (
            vec![("name", text())],
            environment(optional(text())),
            &["runtime"],
        ),
        "std.os.env.set" => (
            vec![("name", text()), ("value", text())],
            environment(unit()),
            &["io", "security"],
        ),
        "std.os.env.remove" => (
            vec![("name", text())],
            environment(unit()),
            &["io", "security"],
        ),
        "std.os.terminal.is_terminal" => (
            vec![("stream", stream())],
            TypeExpr::primitive(PrimitiveType::Bool),
            &["runtime"],
        ),
        "std.os.terminal.read_secret" => (
            vec![("prompt", text())],
            terminal(named("SecretText", vec![])),
            &["io", "security"],
        ),
        "std.os.terminal.size" => (
            vec![("stream", stream())],
            terminal(named("TerminalSize", vec![])),
            &["runtime"],
        ),
        _ => unreachable!("fixed std.os signature"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: if path == "std.os.terminal.is_terminal" {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        },
        parameters: parameters
            .into_iter()
            .map(|(name, ty): (&str, _)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet {
            effects: effects.iter().map(|effect| (*effect).into()).collect(),
            open_row: None,
        },
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_os".into(),
    }
}

pub(super) fn type_frontend(
    surface_key: SurfaceKey,
    registration_phase: RegistrationPhase,
    depends_on: Vec<RegistrationDependency>,
) -> FrontendSemantics {
    FrontendSemantics {
        surface_key,
        signature: None,
        binding: FrontendBinding::None,
        registration_phase,
        depends_on,
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn runtime_source(path: &str) -> &'static str {
    if path.starts_with("std.os.env.") {
        "runtime/src/system_env_abi.rs"
    } else {
        "runtime/src/system_terminal_abi.rs"
    }
}

/// Availability of a native operation. Only the operations that `public_mir` marks also run in the public MIR.
pub(super) fn availability(public_mir: bool) -> AvailabilityContract {
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current exact Rust providerを確認".into()
        } else {
            "engine/target未監査".into()
        },
        owner: "SIC2-W9-system-flags-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、ABI、engine evidenceが変化する".into(),
    };
    let row = |engine, status, source: &str| EngineAvailability {
        engine,
        availability: ev(status, source),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
            ),
            if public_mir {
                EngineAvailability {
                    engine: Engine::PublicMir,
                    availability: AvailabilityEvidence {
                        reason: "N99で公開MIRの引数解析と値を照合".into(),
                        ..ev(
                            Availability::Supported,
                            "compiler/interpreter/src/eval/named_operations/system.rs",
                        )
                    },
                }
            } else {
                row(Engine::PublicMir, Availability::NotAudited, "SIC2-W9")
            },
            row(Engine::DirectRuntime, Availability::Supported, "runtime"),
            row(Engine::FixedPipeline, Availability::NotAudited, "SIC2-W9"),
            row(
                Engine::LlvmAot,
                Availability::Supported,
                "compiler/backend/llvm",
            ),
            row(Engine::Jit, Availability::NotAudited, "SIC2-W9"),
            row(Engine::Interpreter, Availability::NotAudited, "SIC2-W9"),
            row(Engine::Wasm, Availability::NotAudited, "SIC2-W9"),
        ],
        targets: vec![TargetAvailability {
            target: "native".into(),
            availability: ev(Availability::Supported, "runtime"),
        }],
        required_features: Vec::new(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: availability(false),
        evidence_policy: EvidencePolicy {
            fixtures: vec![runtime_source(path).into()],
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-flags-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: runtime_source(path).into(),
    }
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let signature = signature(path);
    let parameters = signature
        .parameters
        .iter()
        .map(|parameter| {
            let (ty, ownership) = if parameter.ty == named("Str", vec![]) {
                let layout_id = "reml_string_t".into();
                (AbiType::Struct { layout_id }, Ownership::Copy)
            } else {
                (pointer(), Ownership::Borrowed)
            };
            AbiParameter {
                name: parameter.name.clone(),
                ty,
                ownership,
            }
        })
        .collect();
    let result = if path == "std.os.terminal.is_terminal" {
        AbiType::Scalar {
            scalar: AbiScalar::Bool,
        }
    } else {
        pointer()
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
            result_ownership: signature.ownership.result,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-os-v1".into(),
            source_owner: runtime_source(path).into(),
            implementation_hook: None,
        }],
        runtime_owner: runtime_source(path).into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_signature() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        // 12 operations of this file, 18 on processes, and 22 on signals, daemons, and memory.
        assert_eq!(contract.execution.len(), 12 + 18 + 22);
        for entry in &contract.execution {
            assert!(
                matches!(entry.route, ExecutionRouteV3::DirectNative { .. }),
                "{}",
                entry.surface_key.as_str()
            );
        }
        for entry in &contract.frontend {
            let path = entry.surface_key.as_str();
            assert_eq!(
                entry.signature.is_some(),
                path.starts_with("value:"),
                "{path}"
            );
        }
    }

    #[test]
    fn only_changes_and_secret_input_need_the_security_effect() {
        for (path, _) in VALUES {
            let guarded = matches!(
                *path,
                "std.os.env.remove" | "std.os.env.set" | "std.os.terminal.read_secret"
            );
            let expected: &[&str] = if guarded {
                &["io", "security"]
            } else {
                &["runtime"]
            };
            assert_eq!(signature(path).effects.effects, expected, "{path}");
        }
    }

    #[test]
    fn error_records_keep_their_public_field_order() {
        let contract = catalog_contract();
        for (name, expected) in [
            ("EnvError", &["kind", "message", "key"][..]),
            ("TerminalError", &["operation", "message", "os_code"]),
            ("TerminalSize", &["rows", "columns"]),
        ] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("std.os record");
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = &surface.declaration
            else {
                panic!("{name} must be a record")
            };
            let names = fields.iter().map(|field| field.name.as_str());
            assert_eq!(names.collect::<Vec<_>>(), expected, "{name}");
        }
    }
}
