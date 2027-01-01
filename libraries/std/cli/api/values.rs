//! Contract for the typed command-line decoders in `std.cli`.

use super::*;
use crate::stdlib::*;

const FAMILY: &str = "cli";
const SPECIFICATION: &str = "libraries/std/cli/reference.md";

const VALUES: &[(&str, &str)] = &[
    ("std.cli.command", "reml_std_cli_command"),
    ("std.cli.flag", "reml_std_cli_flag"),
    ("std.cli.map", "reml_std_cli_map"),
    ("std.cli.option", "reml_std_cli_option"),
    ("std.cli.parse", "reml_std_cli_parse"),
    ("std.cli.positional", "reml_std_cli_positional"),
    ("std.cli.render_help", "reml_std_cli_render_help"),
    ("std.cli.subcommand", "reml_std_cli_subcommand"),
    ("std.cli.subcommands", "reml_std_cli_subcommands"),
    ("std.cli.zip", "reml_std_cli_zip"),
];

const TYPES: &[&str] = &[
    "ArgDecoder",
    "CliCommand",
    "CliError",
    "CliErrorKind",
    "ValueDecoder",
];

const ERROR_KINDS: &[&str] = &[
    "MissingArgument",
    "UnknownFlag",
    "UnknownCommand",
    "ValueParseFailed",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, _)| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| type_surface(path)));
    surfaces.extend(
        ERROR_KINDS
            .iter()
            .enumerate()
            .map(|(tag, variant)| error_kind_surface(variant, tag as u32)),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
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
    frontend.extend(ERROR_KINDS.iter().map(|variant| {
        type_frontend(
            error_kind_key(variant),
            RegistrationPhase::Constructor,
            vec![RegistrationDependency::Surface {
                key: SurfaceKey::from_category_path(StdlibCategory::Type, "CliErrorKind"),
            }],
        )
    }));
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|(path, _)| execution(path)).collect(),
        artifact_abis: VALUES
            .iter()
            .map(|(path, symbol)| abi(path, symbol))
            .collect(),
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}

fn function(parameters: Vec<TypeExpr>, result: TypeExpr) -> TypeExpr {
    TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    }
}

fn value_decoder(value: TypeExpr) -> TypeExpr {
    function(
        vec![named("Str", vec![])],
        named("Result", vec![value, named("CliError", vec![])]),
    )
}

fn error_kind_key(variant: &str) -> SurfaceKey {
    SurfaceKey::from_category_path(
        StdlibCategory::Constructor,
        &format!("CliErrorKind::{variant}"),
    )
}

fn surface(
    path: &str,
    category: StdlibCategory,
    namespace: &str,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Stable,
        namespace: namespace.into(),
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
        "std.cli",
        SurfaceDeclaration::ValueIdentity,
    )
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let declaration = match path {
        "CliError" => TypeDeclarationKind::Record {
            fields: [
                ("kind", named("CliErrorKind", vec![])),
                ("message", named("Str", vec![])),
                ("hint", named("Option", vec![named("Str", vec![])])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        },
        "CliErrorKind" => TypeDeclarationKind::Sum {
            constructors: ERROR_KINDS
                .iter()
                .map(|variant| error_kind_key(variant))
                .collect(),
        },
        "ValueDecoder" => TypeDeclarationKind::Alias {
            target: value_decoder(TypeExpr::variable("T")),
        },
        _ => TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime/src/cli/mod.rs::{path}"),
        },
    };
    let type_parameters = if matches!(path, "ArgDecoder" | "CliCommand" | "ValueDecoder") {
        vec![type_parameter("T")]
    } else {
        Vec::new()
    };
    surface(
        path,
        StdlibCategory::Type,
        "std.cli",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters,
            declaration,
        }),
    )
}

fn error_kind_surface(variant: &str, tag: u32) -> SurfaceCatalogEntry {
    surface(
        &format!("CliErrorKind::{variant}"),
        StdlibCategory::Constructor,
        "std.cli.CliErrorKind",
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "CliErrorKind"),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}

fn type_parameter(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

fn signature(path: &str) -> Signature {
    let text = || named("Str", vec![]);
    let decoder = |value| named("ArgDecoder", vec![value]);
    let command = |value| named("CliCommand", vec![value]);
    let t = || TypeExpr::variable("T");
    let u = || TypeExpr::variable("U");
    let (type_parameters, parameters, result): (&[&str], _, _) = match path {
        "std.cli.flag" => (
            &[],
            vec![("name", text()), ("help", text())],
            decoder(TypeExpr::primitive(PrimitiveType::Bool)),
        ),
        "std.cli.command" => (
            &["T"],
            vec![
                ("name", text()),
                ("about", text()),
                ("decoder", decoder(t())),
            ],
            command(t()),
        ),
        "std.cli.option" => (
            &["T"],
            vec![
                ("name", text()),
                ("help", text()),
                ("value", value_decoder(t())),
            ],
            decoder(named("Option", vec![t()])),
        ),
        "std.cli.positional" => (
            &["T"],
            vec![
                ("name", text()),
                ("help", text()),
                ("value", value_decoder(t())),
            ],
            decoder(t()),
        ),
        "std.cli.subcommand" => (
            &["T"],
            vec![("name", text()), ("command", command(t()))],
            decoder(t()),
        ),
        "std.cli.subcommands" => (
            &["T"],
            vec![("commands", named("List", vec![command(t())]))],
            decoder(t()),
        ),
        "std.cli.zip" => (
            &["T", "U"],
            vec![("left", decoder(t())), ("right", decoder(u()))],
            decoder(TypeExpr::Tuple {
                elements: vec![t(), u()],
            }),
        ),
        "std.cli.map" => (
            &["T", "U"],
            vec![
                ("decoder", decoder(t())),
                ("transform", function(vec![t()], u())),
            ],
            decoder(u()),
        ),
        "std.cli.parse" => (
            &["T"],
            vec![
                ("command", command(t())),
                ("args", named("List", vec![text()])),
            ],
            named("Result", vec![t(), named("CliError", vec![])]),
        ),
        "std.cli.render_help" => (
            &["T"],
            vec![("command", command(t())), ("width", named("UInt", vec![]))],
            text(),
        ),
        _ => unreachable!("fixed std.cli signature"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: type_parameters
            .iter()
            .map(|name| type_parameter(name))
            .collect(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; parameters.len()],
            result: Ownership::Owned,
        },
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet::default(),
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
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_cli".into(),
    }
}

fn type_frontend(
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

fn execution(path: &str) -> ExecutionContractV3 {
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: system_flags_catalog::availability(true),
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                "tests/examples/runtime_smoke/p50-system-process-cli-first-aot-smoke.reml".into(),
                "tests/examples/runtime_smoke/std-canonical-system-flags-validate-smoke.reml"
                    .into(),
            ],
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-flags-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/codegen/value/call.rs".into(),
    }
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let string = || AbiType::Struct {
        layout_id: "reml_string_t".into(),
    };
    let text = named("Str", vec![]);
    let signature = signature(path);
    let parameters = signature
        .parameters
        .iter()
        .map(|parameter| {
            let (ty, ownership) = if parameter.ty == text {
                (string(), Ownership::Copy)
            } else if parameter.ty == named("UInt", vec![]) {
                let scalar = AbiScalar::Usize;
                (AbiType::Scalar { scalar }, Ownership::Copy)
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
    let result = if signature.result == text {
        string()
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
            abi_variant: "std-cli-v1".into(),
            source_owner: "runtime/src/cli_abi.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/cli_abi.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_contract_is_pure_and_fully_signed() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 19);
        assert_eq!(contract.execution.len(), 10);
        assert_eq!(contract.artifact_abis.len(), 10);
        let signatures = contract
            .frontend
            .iter()
            .filter_map(|entry| entry.signature.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(signatures.len(), 10);
        assert!(signatures
            .iter()
            .all(|signature| signature.effects == EffectSet::default()));
    }
    #[test]
    fn typed_cli_borrows_inputs_and_returns_owned_values() {
        let contract = catalog_contract();
        for (path, arity, borrowed_index) in [
            ("std.cli.command", 3, 2),
            ("std.cli.parse", 2, 0),
            ("std.cli.render_help", 2, 0),
            ("std.cli.subcommand", 2, 1),
        ] {
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .expect("typed CLI ABI");
            let AbiShape::Explicit {
                parameters,
                result_ownership: actual,
                ..
            } = &abi.shape
            else {
                panic!("explicit CLI ABI")
            };
            assert_eq!(parameters.len(), arity, "{path}");
            assert_eq!(*actual, Ownership::Owned, "{path}");
            assert_eq!(
                parameters[borrowed_index].ownership,
                Ownership::Borrowed,
                "{path}"
            );
        }
    }
}
