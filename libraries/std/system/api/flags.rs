//! Typed CLI, environment, process, and terminal contracts.

use super::*;
use crate::stdlib::*;

const VALUES: &[(&str, &str)] = &[
    ("std.system.cli.command", "reml_std_system_cli_command"),
    ("std.system.cli.dispatch", "reml_std_system_cli_dispatch"),
    ("std.system.cli.flag", "reml_std_system_cli_flag"),
    ("std.system.cli.map", "reml_std_system_cli_map"),
    ("std.system.cli.option", "reml_std_system_cli_option"),
    ("std.system.cli.parse", "reml_std_system_cli_parse"),
    (
        "std.system.cli.positional",
        "reml_std_system_cli_positional",
    ),
    (
        "std.system.cli.render_help",
        "reml_std_system_cli_render_help",
    ),
    (
        "std.system.cli.subcommand",
        "reml_std_system_cli_subcommand",
    ),
    (
        "std.system.cli.subcommands",
        "reml_std_system_cli_subcommands",
    ),
    ("std.system.cli.zip", "reml_std_system_cli_zip"),
    ("std.system.env.cache_dir", "reml_std_system_env_cache_dir"),
    (
        "std.system.env.config_dir",
        "reml_std_system_env_config_dir",
    ),
    (
        "std.system.env.current_dir",
        "reml_std_system_env_current_dir",
    ),
    (
        "std.system.env.current_exe",
        "reml_std_system_env_current_exe",
    ),
    ("std.system.env.get", "reml_std_system_env_get"),
    ("std.system.env.home_dir", "reml_std_system_env_home_dir"),
    ("std.system.env.temp_dir", "reml_std_system_env_temp_dir"),
    ("std.system.process.arg", "reml_std_system_process_arg"),
    ("std.system.process.args", "reml_std_system_process_args"),
    (
        "std.system.process.command",
        "reml_std_system_process_command",
    ),
    ("std.system.process.cwd", "reml_std_system_process_cwd"),
    ("std.system.process.env", "reml_std_system_process_env"),
    (
        "std.system.process.exit_code",
        "reml_std_system_process_exit_code_v1",
    ),
    (
        "std.system.process.exit_signal",
        "reml_std_system_process_exit_signal_v1",
    ),
    (
        "std.system.process.output",
        "reml_std_system_process_output_v2",
    ),
    ("std.system.process.spawn", "reml_std_system_process_spawn"),
    ("std.system.process.stdio", "reml_std_system_process_stdio"),
    (
        "std.system.process.terminate",
        "reml_std_system_process_terminate_v3",
    ),
    (
        "std.system.process.try_wait",
        "reml_std_system_process_try_wait_v3",
    ),
    ("std.system.process.wait", "reml_std_system_process_wait_v3"),
    (
        "std.system.process.with_child",
        "reml_std_system_process_with_child_v1",
    ),
    (
        "std.system.terminal.is_terminal",
        "reml_std_system_terminal_is_terminal",
    ),
    (
        "std.system.terminal.read_secret",
        "reml_std_system_terminal_read_secret",
    ),
    ("std.system.terminal.size", "reml_std_system_terminal_size"),
];

const TYPES: &[&str] = &[
    "ArgDecoder",
    "CliCommand",
    "CliError",
    "CliErrorKind",
    "Child",
    "ChildScopeError",
    "ExitCode",
    "OutputOptions",
    "ProcessOutput",
    "StandardStream",
    "StdioOptions",
    "TerminalError",
    "TerminalSize",
    "ValueDecoder",
];

const CHILD_SCOPE_ERRORS: &[&str] = &["Start", "Body", "Wait"];

const CONSTRUCTORS: &[(&str, &[&str])] = &[
    (
        "CliErrorKind",
        &[
            "MissingArgument",
            "UnknownFlag",
            "UnknownCommand",
            "ValueParseFailed",
        ],
    ),
    ("StandardStream", &["Stdin", "Stdout", "Stderr"]),
    ("ChildScopeError", CHILD_SCOPE_ERRORS),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, _)| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| type_surface(path)));
    surfaces.extend(CONSTRUCTORS.iter().flat_map(|(owner, variants)| {
        variants
            .iter()
            .enumerate()
            .map(move |(tag, variant)| constructor_surface(owner, variant, tag as u32))
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES
        .iter()
        .map(|(path, _)| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|path| type_frontend(path)));
    frontend.extend(CONSTRUCTORS.iter().flat_map(|(owner, variants)| {
        variants
            .iter()
            .map(move |variant| constructor_frontend(owner, variant))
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

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("flags path").0.into(),
        catalog_family: "system".into(),
        subfamily: Some("cli".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let named = |path: &str, arguments| TypeExpr::named(path, arguments);
    let declaration = if path == "CliError" {
        TypeDeclarationKind::Record {
            fields: vec![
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
        }
    } else if path == "CliErrorKind" {
        TypeDeclarationKind::Sum {
            constructors: CONSTRUCTORS[0]
                .1
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("CliErrorKind::{variant}"),
                    )
                })
                .collect(),
        }
    } else if path == "OutputOptions" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("max_stdout_bytes", named("UInt", vec![])),
                ("max_stderr_bytes", named("UInt", vec![])),
                ("timeout", named("Option", vec![named("Duration", vec![])])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "ProcessOutput" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("status", named("ExitStatus", vec![])),
                ("stdout", named("Bytes", vec![])),
                ("stderr", named("Bytes", vec![])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "StandardStream" {
        TypeDeclarationKind::Sum {
            constructors: CONSTRUCTORS[1]
                .1
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("StandardStream::{variant}"),
                    )
                })
                .collect(),
        }
    } else if path == "StdioOptions" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("stdin", named("Option", vec![named("Path", vec![])])),
                ("stdout", named("Option", vec![named("Path", vec![])])),
                ("stderr", named("Option", vec![named("Path", vec![])])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "TerminalError" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("operation", named("Str", vec![])),
                ("message", named("Str", vec![])),
                ("os_code", named("Option", vec![named("Int", vec![])])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "TerminalSize" {
        TypeDeclarationKind::Record {
            fields: vec![
                ("rows", named("UInt", vec![])),
                ("columns", named("UInt", vec![])),
            ]
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
        }
    } else if path == "ExitCode" {
        TypeDeclarationKind::Alias {
            target: TypeExpr::named("Int", vec![]),
        }
    } else if path == "ValueDecoder" {
        TypeDeclarationKind::Alias {
            target: TypeExpr::Function {
                parameters: vec![named("Str", vec![])],
                result: Box::new(named(
                    "Result",
                    vec![TypeExpr::variable("T"), named("CliError", vec![])],
                )),
                effects: EffectSet::default(),
            },
        }
    } else if path == "Child" {
        TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/lib.rs::RuntimeSystemChildHandle".into(),
        }
    } else if path == "ChildScopeError" {
        TypeDeclarationKind::Sum {
            constructors: CHILD_SCOPE_ERRORS
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("ChildScopeError::{variant}"),
                    )
                })
                .collect(),
        }
    } else if matches!(path, "ArgDecoder" | "CliCommand") {
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime/src/cli/mod.rs::{path}"),
        }
    } else {
        TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/cli".into(),
        }
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: if matches!(
            path,
            "ArgDecoder" | "CliCommand" | "CliError" | "CliErrorKind" | "ExitCode" | "ValueDecoder"
        ) {
            "std.system.cli"
        } else if matches!(
            path,
            "Child" | "ChildScopeError" | "OutputOptions" | "ProcessOutput" | "StdioOptions"
        ) {
            "std.system.process"
        } else {
            "std.system.terminal"
        }
        .into(),
        catalog_family: "system".into(),
        subfamily: Some("cli".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: if matches!(path, "ArgDecoder" | "CliCommand" | "ValueDecoder") {
                vec![TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                }]
            } else if path == "ChildScopeError" {
                vec![TypeParameter {
                    name: "E".into(),
                    constraints: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            declaration,
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: match owner {
            "StandardStream" => "std.system.terminal.StandardStream".into(),
            "ChildScopeError" => "std.system.process.ChildScopeError".into(),
            _ => format!("std.system.cli.{owner}"),
        },
        catalog_family: "system".into(),
        subfamily: Some("cli".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: if owner == "ChildScopeError" {
                let process_error = TypeExpr::named("ProcessError", vec![]);
                let cleanup = TypeExpr::named("Option", vec![process_error.clone()]);
                match variant {
                    "Start" => vec![process_error],
                    "Body" => vec![TypeExpr::variable("E"), cleanup],
                    "Wait" => vec![process_error, cleanup],
                    _ => unreachable!("ChildScopeError constructor"),
                }
            } else {
                Vec::new()
            },
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/system/reference.md".into(),
    }
}

fn combinator_signature(path: &str) -> Option<Signature> {
    let decoder = |ty| TypeExpr::named("ArgDecoder", vec![ty]);
    let t = || TypeExpr::variable("T");
    let u = || TypeExpr::variable("U");
    let (type_parameters, parameters, result) = match path {
        "std.system.cli.zip" => (
            vec!["T", "U"],
            vec![("left", decoder(t())), ("right", decoder(u()))],
            decoder(TypeExpr::Tuple {
                elements: vec![t(), u()],
            }),
        ),
        "std.system.cli.map" => (
            vec!["T", "U"],
            vec![
                ("decoder", decoder(t())),
                (
                    "transform",
                    TypeExpr::Function {
                        parameters: vec![t()],
                        result: Box::new(u()),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            decoder(u()),
        ),
        "std.system.cli.subcommands" => (
            vec!["T"],
            vec![(
                "commands",
                TypeExpr::named("List", vec![TypeExpr::named("CliCommand", vec![t()])]),
            )],
            decoder(t()),
        ),
        _ => return None,
    };
    let ownership = OwnershipContract {
        parameters: vec![Ownership::Borrowed; parameters.len()],
        result: Ownership::Owned,
    };
    Some(Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: type_parameters
            .into_iter()
            .map(|name| TypeParameter {
                name: name.into(),
                constraints: Vec::new(),
            })
            .collect(),
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result,
        effects: EffectSet::default(),
        ownership,
    })
}

fn value_frontend(path: &str) -> FrontendSemantics {
    if path == "std.system.process.with_child" {
        let t = TypeExpr::variable("T");
        let e = TypeExpr::variable("E");
        let openness = || Some("body_effects".into());
        let named = |name| TypeExpr::named(name, vec![]);
        return FrontendSemantics {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            signature: Some(Signature {
                id: "std-system-process-with-child-v1".into(),
                type_parameters: ["T", "E"].into_iter().map(|name| TypeParameter {
                    name: name.into(), constraints: Vec::new(),
                }).collect(),
                parameters: [
                    ("command", named("Command")),
                    ("wait_timeout", named("Duration")),
                    ("cleanup_timeout", named("Duration")),
                    ("body", TypeExpr::Function {
                        parameters: vec![named("Child")],
                        result: Box::new(TypeExpr::named("Result", vec![t.clone(), e.clone()])),
                        effects: EffectSet { effects: vec![], open_row: openness() },
                    }),
                ].into_iter().map(|(name, ty)| Parameter { name: name.into(), ty }).collect(),
                result: TypeExpr::named("Result", vec![t, TypeExpr::named("ChildScopeError", vec![e])]),
                effects: EffectSet { effects: vec!["process".into(), "io.blocking".into()], open_row: openness() },
                ownership: OwnershipContract { parameters: vec![Ownership::Borrowed; 4], result: Ownership::Owned },
            }),
            binding: FrontendBinding::Custom { id: CustomSchemeId("std.system.process.with-child-v1".into()) },
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::CustomScheme,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/system_config.rs::apply_std_system_environment".into(),
        };
    }
    if let Some(signature) = combinator_signature(path) {
        return FrontendSemantics {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            signature: Some(signature),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_system_cli".into(),
        };
    }
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path), signature: process_status_signature(path),
        binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.system.cli-family-schemes-v1:{path}")) },
        registration_phase: RegistrationPhase::DependentValue, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_system_cli".into(),
    }
}

fn process_status_signature(path: &str) -> Option<Signature> {
    let named = |name| TypeExpr::named(name, vec![]);
    let (parameters, result, effects) = match path {
        "std.system.process.exit_code" | "std.system.process.exit_signal" => {
            let ty = if path.ends_with(".exit_code") {
                "UInt"
            } else {
                "Signal"
            };
            (
                vec![("status", named("ExitStatus"))],
                TypeExpr::named("Option", vec![named(ty)]),
                vec![],
            )
        }
        "std.system.process.output" => (
            vec![
                ("command", named("Command")),
                ("options", named("OutputOptions")),
            ],
            TypeExpr::named(
                "Result",
                vec![named("ProcessOutput"), named("ProcessError")],
            ),
            vec!["process".into(), "io.blocking".into()],
        ),
        _ => return None,
    };
    Some(Signature {
        id: format!("{}-status-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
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
        effects: EffectSet {
            effects,
            open_row: None,
        },
    })
}

fn type_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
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

fn constructor_frontend(owner: &str, variant: &str) -> FrontendSemantics {
    let path = format!("{owner}::{variant}");
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let cli = path.starts_with("std.system.cli.");
    let child_scope = path == "std.system.process.with_child";
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: availability(cli && path != "std.system.cli.dispatch"),
        evidence_policy: EvidencePolicy {
            fixtures: if cli {
                vec![
                    "tests/examples/runtime_smoke/p50-system-process-cli-first-aot-smoke.reml"
                        .into(),
                    "tests/examples/runtime_smoke/std-canonical-system-flags-validate-smoke.reml"
                        .into(),
                ]
            } else if child_scope {
                vec![
                    "tools/reml/tests/fixtures/reliability/io/verify_system_child_scope.sh"
                        .into(),
                ]
            } else {
                vec!["runtime/src/lib.rs".into()]
            },
            required_engines: Vec::new(),
            owner: "SIC2-W9-system-flags-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if cli {
            "compiler/backend/llvm/src/codegen/value/call.rs"
        } else if child_scope {
            "runtime/src/system_process_abi/child_scope.rs"
        } else {
            "runtime/src/lib.rs"
        }
        .into(),
    }
}

fn availability(public_mir: bool) -> AvailabilityContract {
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

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let ptr = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let (parameters, result, ownership) = match path {
        "std.system.cli.flag" => (
            vec![string("name"), string("help")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.command" => (
            vec![
                string("name"),
                string("about"),
                ptr("decoder", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.option" | "std.system.cli.positional" => (
            vec![
                string("name"),
                string("help"),
                ptr("value", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.subcommand" => (
            vec![string("name"), ptr("command", Ownership::Borrowed)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.zip" | "std.system.cli.map" | "std.system.cli.subcommands" => (
            combinator_signature(path)
                .expect("CLI combinator signature")
                .parameters
                .iter()
                .map(|parameter| ptr(&parameter.name, Ownership::Borrowed))
                .collect(),
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.parse" => (
            vec![
                ptr("command", Ownership::Borrowed),
                ptr("args", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.render_help" => (
            vec![
                ptr("command", Ownership::Borrowed),
                AbiParameter {
                    name: "width".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::Usize,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Owned,
        ),
        "std.system.cli.dispatch" => (
            vec![
                ptr("command", Ownership::Borrowed),
                ptr("run", Ownership::Borrowed),
            ],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.system.env.cache_dir" | "std.system.env.config_dir" => (
            vec![string("app")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.env.get" => (
            vec![string("name")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.env.current_dir"
        | "std.system.env.current_exe"
        | "std.system.env.home_dir"
        | "std.system.env.temp_dir" => (
            vec![],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.arg" => (
            vec![ptr("command", Ownership::Borrowed), string("value")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.args" => (
            vec![
                ptr("command", Ownership::Borrowed),
                ptr("values", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.command" => (
            vec![ptr("program", Ownership::Borrowed)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.cwd" => (
            vec![
                ptr("command", Ownership::Borrowed),
                ptr("path", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.env" => (
            vec![
                ptr("command", Ownership::Borrowed),
                string("key"),
                string("value"),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.output" => (
            vec![
                ptr("command", Ownership::Borrowed),
                ptr("options", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.spawn" => (
            vec![ptr("command", Ownership::Borrowed)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.stdio" => (
            vec![
                ptr("command", Ownership::Borrowed),
                ptr("options", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.terminate" => (
            vec![
                ptr("child", Ownership::BorrowedMut),
                ptr("grace", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.try_wait" => (
            vec![ptr("child", Ownership::BorrowedMut)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.wait" => (
            vec![
                ptr("child", Ownership::BorrowedMut),
                ptr("deadline", Ownership::Borrowed),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.exit_code" | "std.system.process.exit_signal" => (
            vec![ptr("status", Ownership::Borrowed)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.process.with_child" => (
            ["command", "wait_timeout", "cleanup_timeout", "body"]
                .into_iter()
                .map(|name| ptr(name, Ownership::Borrowed))
                .collect(),
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.terminal.is_terminal" => (
            vec![ptr("stream", Ownership::Borrowed)],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.system.terminal.read_secret" => (
            vec![string("prompt")],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.system.terminal.size" => (
            vec![ptr("stream", Ownership::Borrowed)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        _ => unreachable!("fixed system ABI"),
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
            result_ownership: ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-system-flags-v1".into(),
            source_owner: if path.starts_with("std.system.cli.") {
                "runtime/src/system_cli_abi.rs"
            } else if path == "std.system.process.with_child" {
                "runtime/src/system_process_abi/child_scope.rs"
            } else {
                "runtime/src/lib.rs"
            }
            .into(),
            implementation_hook: None,
        }],
        runtime_owner: if path.starts_with("std.system.cli.") {
            "runtime/src/system_cli_abi.rs"
        } else if path == "std.system.process.with_child" {
            "runtime/src/system_process_abi/child_scope.rs"
        } else {
            "runtime/src/cli"
        }
        .into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_flags_contract_classifies_values_types_and_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 59);
        assert_eq!(contract.frontend.len(), 59);
        assert_eq!(contract.execution.len(), 35);
        assert_eq!(contract.artifact_abis.len(), 35);
        assert!(contract
            .execution
            .iter()
            .all(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. })));
        for name in ["ArgDecoder", "CliCommand"] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.key.as_str() == format!("type:{name}"))
                .expect("generic CLI type");
            let SurfaceDeclaration::Type(declaration) = &surface.declaration else {
                panic!("{name} must be a type");
            };
            assert_eq!(declaration.type_parameters.len(), 1);
            assert!(matches!(
                declaration.declaration,
                TypeDeclarationKind::Opaque { .. }
            ));
            assert_eq!(surface.namespace, "std.system.cli");
        }
        let value_decoder = contract
            .surfaces
            .iter()
            .find(|surface| surface.key.as_str() == "type:ValueDecoder")
            .expect("ValueDecoder type");
        let SurfaceDeclaration::Type(value_decoder) = &value_decoder.declaration else {
            panic!("ValueDecoder must be a type");
        };
        assert_eq!(value_decoder.type_parameters.len(), 1);
        assert!(matches!(
            &value_decoder.declaration,
            TypeDeclarationKind::Alias {
                target: TypeExpr::Function { .. }
            }
        ));
        let exit_code = contract
            .surfaces
            .iter()
            .find(|surface| surface.key.as_str() == "type:ExitCode")
            .expect("ExitCode type");
        assert!(matches!(
            &exit_code.declaration,
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Alias { .. },
                ..
            })
        ));
    }

    #[test]
    fn p50_third_process_group_preserves_four_types_and_eight_owned_result_abis() {
        let contract = catalog_contract();
        for name in ["OutputOptions", "ProcessOutput", "StdioOptions"] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("process record type");
            assert_eq!(surface.namespace, "std.system.process");
            assert!(matches!(
                surface.declaration,
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Record { .. },
                    ..
                })
            ));
        }
        let child = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "Child")
            .expect("Child type");
        assert!(matches!(
            child.declaration,
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Opaque { .. },
                ..
            })
        ));
        for path in [
            "args",
            "command",
            "cwd",
            "env",
            "output",
            "spawn",
            "stdio",
            "terminate",
        ] {
            let path = format!("std.system.process.{path}");
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .expect("process ABI");
            let AbiShape::Explicit {
                result_ownership, ..
            } = abi.shape
            else {
                panic!("explicit process ABI")
            };
            assert_eq!(result_ownership, Ownership::Owned);
        }
    }

    #[test]
    fn p50_fourth_process_group_preserves_three_types_and_five_abis() {
        let contract = catalog_contract();
        for name in ["TerminalError", "TerminalSize"] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("terminal record type");
            assert_eq!(surface.namespace, "std.system.terminal");
            assert!(matches!(
                surface.declaration,
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Record { .. },
                    ..
                })
            ));
        }
        let stream = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "StandardStream")
            .expect("standard stream type");
        assert!(matches!(
            stream.declaration,
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Sum { .. },
                ..
            })
        ));
        for path in ["try_wait", "wait"] {
            let path = format!("std.system.process.{path}");
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .expect("wait ABI");
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("explicit wait ABI")
            };
            assert_eq!(parameters[0].ownership, Ownership::BorrowedMut);
        }
        let is_terminal = contract
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.system.terminal.is_terminal")
            .expect("is_terminal ABI");
        let AbiShape::Explicit {
            result_ownership, ..
        } = is_terminal.shape
        else {
            panic!("explicit terminal ABI")
        };
        assert_eq!(result_ownership, Ownership::Copy);
    }

    #[test]
    fn typed_cli_borrows_inputs_and_returns_owned_values() {
        let contract = catalog_contract();
        for (path, arity, borrowed_index) in [
            ("std.system.cli.command", 3, 2),
            ("std.system.cli.parse", 2, 0),
            ("std.system.cli.render_help", 2, 0),
            ("std.system.cli.subcommand", 2, 1),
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
