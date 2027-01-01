//! Contract for the child process operations in `std.os.process`.

use super::os_catalog::{
    availability, constructor_key, named, record, surface, type_frontend, FAMILY,
};
use super::*;
use crate::stdlib::*;

const MODULE: &str = "std.os.process";
const WITH_CHILD: &str = "std.os.process.with_child";

const VALUES: &[(&str, &str)] = &[
    ("std.os.process.arg", "reml_std_system_process_arg"),
    ("std.os.process.args", "reml_std_system_process_args"),
    ("std.os.process.command", "reml_std_system_process_command"),
    ("std.os.process.cwd", "reml_std_system_process_cwd"),
    ("std.os.process.detach", "reml_std_system_process_detach_v1"),
    ("std.os.process.env", "reml_std_system_process_env"),
    (
        "std.os.process.exit_code",
        "reml_std_system_process_exit_code_v1",
    ),
    (
        "std.os.process.exit_signal",
        "reml_std_system_process_exit_signal_v1",
    ),
    ("std.os.process.kill", "reml_std_system_process_kill_v1"),
    ("std.os.process.output", "reml_std_system_process_output_v2"),
    ("std.os.process.spawn", "reml_std_system_process_spawn_v2"),
    (
        "std.os.process.spawn_piped",
        "reml_std_system_process_spawn_piped_v1",
    ),
    ("std.os.process.stdio", "reml_std_system_process_stdio"),
    (
        "std.os.process.terminate",
        "reml_std_system_process_terminate_v3",
    ),
    (
        "std.os.process.try_wait",
        "reml_std_system_process_try_wait_v3",
    ),
    ("std.os.process.wait", "reml_std_system_process_wait_v3"),
    (
        "std.os.process.wait_output",
        "reml_std_system_process_wait_output_v1",
    ),
    (WITH_CHILD, "reml_std_system_process_with_child_v1"),
];

/// Operations that receive the launch capabilities and require `process` and `memory` among them.
pub const LAUNCH_GUARDED_SYMBOLS: &[&str] = &[
    "reml_std_system_process_spawn_piped_v1",
    "reml_std_system_process_wait_output_v1",
];

const TYPES: &[&str] = &[
    "Child",
    "ChildScopeError",
    "Command",
    "ExitStatus",
    "OutputOptions",
    "ProcessError",
    "ProcessErrorKind",
    "ProcessId",
    "ProcessOutput",
    "StdioOptions",
];

const CONSTRUCTORS: &[(&str, &[&str])] = &[
    ("ChildScopeError", &["Start", "Body", "Wait"]),
    (
        "ProcessErrorKind",
        &[
            "SpawnFailed",
            "PermissionDenied",
            "TimedOut",
            "TerminatedBySignal",
            "Unsupported",
        ],
    ),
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
        .map(|(path, _)| {
            surface(
                path,
                StdlibCategory::Value,
                MODULE.into(),
                SurfaceDeclaration::ValueIdentity,
            )
        })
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

fn plain(name: &str) -> TypeExpr {
    named(name, vec![])
}

fn optional(value: TypeExpr) -> TypeExpr {
    named("Option", vec![value])
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let redirect = || optional(plain("Path"));
    let declaration = match path {
        "Child" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/system_process_abi.rs::RuntimeSystemChildHandle".into(),
        },
        "ExitStatus" | "ProcessId" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/platform".into(),
        },
        "Command" => record(vec![
            ("program", plain("Path")),
            ("args", named("List", vec![plain("Str")])),
            ("cwd", optional(plain("Path"))),
            (
                "env",
                optional(named("Map", vec![plain("Str"), plain("Str")])),
            ),
            ("stdio", optional(plain("StdioOptions"))),
            ("detach", plain("Bool")),
        ]),
        "OutputOptions" => record(vec![
            ("max_stdout_bytes", plain("UInt")),
            ("max_stderr_bytes", plain("UInt")),
            ("timeout", optional(plain("Duration"))),
        ]),
        "ProcessError" => record(vec![
            ("kind", plain("ProcessErrorKind")),
            ("message", plain("Str")),
            ("context", optional(plain("Str"))),
        ]),
        "ProcessOutput" => record(vec![
            ("status", plain("ExitStatus")),
            ("stdout", plain("Bytes")),
            ("stderr", plain("Bytes")),
        ]),
        "StdioOptions" => record(vec![
            ("stdin", redirect()),
            ("stdout", redirect()),
            ("stderr", redirect()),
        ]),
        _ => {
            let (owner, variants) = CONSTRUCTORS
                .iter()
                .find(|(owner, _)| *owner == path)
                .expect("std.os.process sum type");
            TypeDeclarationKind::Sum {
                constructors: variants
                    .iter()
                    .map(|variant| constructor_key(owner, variant))
                    .collect(),
            }
        }
    };
    surface(
        path,
        StdlibCategory::Type,
        MODULE.into(),
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: if path == "ChildScopeError" {
                vec![TypeParameter {
                    name: "E".into(),
                    constraints: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            declaration,
        }),
    )
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let failure = || plain("ProcessError");
    surface(
        &format!("{owner}::{variant}"),
        StdlibCategory::Constructor,
        format!("{MODULE}.{owner}"),
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: match (owner, variant) {
                ("ChildScopeError", "Start") => vec![failure()],
                ("ChildScopeError", "Body") => vec![TypeExpr::variable("E"), optional(failure())],
                ("ChildScopeError", "Wait") => vec![failure(), optional(failure())],
                _ => Vec::new(),
            },
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}

fn signature(path: &str) -> Signature {
    use Ownership::{Borrowed, BorrowedMut, Copy, Owned};
    let command = || ("command", plain("Command"), Borrowed);
    let child = || ("child", plain("Child"), BorrowedMut);
    let status = || ("status", plain("ExitStatus"), Borrowed);
    let fallible = |value| named("Result", vec![value, plain("ProcessError")]);
    let (parameters, result, effects): (Vec<(&str, TypeExpr, Ownership)>, _, &[&str]) =
        match path.strip_prefix("std.os.process.").expect("process path") {
            "command" => (
                vec![("program", plain("Path"), Borrowed)],
                plain("Command"),
                &[],
            ),
            "arg" => (
                vec![command(), ("value", plain("Str"), Borrowed)],
                plain("Command"),
                &[],
            ),
            "args" => (
                vec![
                    command(),
                    ("values", named("Iter", vec![plain("Str")]), Borrowed),
                ],
                plain("Command"),
                &[],
            ),
            "cwd" => (
                vec![command(), ("path", plain("Path"), Borrowed)],
                plain("Command"),
                &[],
            ),
            "detach" => (vec![command()], plain("Command"), &[]),
            "env" => (
                vec![
                    command(),
                    ("key", plain("Str"), Borrowed),
                    ("value", plain("Str"), Borrowed),
                ],
                plain("Command"),
                &[],
            ),
            "stdio" => (
                vec![command(), ("options", plain("StdioOptions"), Borrowed)],
                plain("Command"),
                &[],
            ),
            "exit_code" => (vec![status()], optional(plain("UInt")), &[]),
            "exit_signal" => (vec![status()], optional(plain("Signal")), &[]),
            "output" => (
                vec![command(), ("options", plain("OutputOptions"), Borrowed)],
                fallible(plain("ProcessOutput")),
                &["process", "io.blocking"],
            ),
            "spawn" => (vec![command()], fallible(plain("Child")), &["process"]),
            "spawn_piped" => (
                vec![command()],
                fallible(plain("Child")),
                &["process", "memory"],
            ),
            "kill" => (
                vec![child(), ("signal", plain("Signal"), Copy)],
                fallible(TypeExpr::primitive(PrimitiveType::Unit)),
                &["process", "signal"],
            ),
            "terminate" => (
                vec![child(), ("grace", plain("Duration"), Borrowed)],
                fallible(plain("ExitStatus")),
                &["process"],
            ),
            "try_wait" => (
                vec![child()],
                fallible(optional(plain("ExitStatus"))),
                &["process"],
            ),
            "wait" => (
                vec![child(), ("deadline", optional(plain("Deadline")), Borrowed)],
                fallible(plain("ExitStatus")),
                &["process", "io.blocking"],
            ),
            "wait_output" => (
                vec![child(), ("deadline", optional(plain("Deadline")), Borrowed)],
                fallible(plain("ProcessOutput")),
                &["process", "io.blocking", "memory"],
            ),
            "with_child" => return with_child_signature(),
            _ => unreachable!("fixed std.os.process signature"),
        };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        ownership: OwnershipContract {
            parameters: parameters.iter().map(|(_, _, mode)| *mode).collect(),
            result: Owned,
        },
        parameters: parameters
            .into_iter()
            .map(|(name, ty, _)| Parameter {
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

fn with_child_signature() -> Signature {
    let success = TypeExpr::variable("T");
    let failure = TypeExpr::variable("E");
    let openness = || Some("body_effects".into());
    let parameters = [
        ("command", plain("Command")),
        ("wait_timeout", plain("Duration")),
        ("cleanup_timeout", plain("Duration")),
        (
            "body",
            TypeExpr::Function {
                parameters: vec![plain("Child")],
                result: Box::new(named("Result", vec![success.clone(), failure.clone()])),
                effects: EffectSet {
                    effects: Vec::new(),
                    open_row: openness(),
                },
            },
        ),
    ];
    Signature {
        id: "std-os-process-with-child-v1".into(),
        type_parameters: ["T", "E"]
            .into_iter()
            .map(|name| TypeParameter {
                name: name.into(),
                constraints: Vec::new(),
            })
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
        result: named(
            "Result",
            vec![success, named("ChildScopeError", vec![failure])],
        ),
        effects: EffectSet {
            effects: vec!["process".into(), "io.blocking".into()],
            open_row: openness(),
        },
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    // The effects of the body pass through, which the generated registration cannot express.
    let scoped = path == WITH_CHILD;
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: if scoped {
            FrontendBinding::Custom {
                id: CustomSchemeId("std.os.process.with-child-v1".into()),
            }
        } else {
            FrontendBinding::Generated
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if scoped {
            FingerprintPolicy::CustomScheme
        } else {
            FingerprintPolicy::Exact
        },
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_os".into(),
    }
}

fn runtime_source(path: &str) -> &'static str {
    match path {
        WITH_CHILD => "runtime/src/system_process_abi/child_scope.rs",
        "std.os.process.kill" | "std.os.process.spawn_piped" | "std.os.process.wait_output" => {
            "runtime/src/system_process_abi/control.rs"
        }
        _ => "runtime/src/system_process_abi.rs",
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
            fixtures: vec![if path == WITH_CHILD {
                "tools/reml/tests/fixtures/reliability/io/verify_system_child_scope.sh"
            } else {
                runtime_source(path)
            }
            .into()],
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
    let mut parameters = signature
        .parameters
        .iter()
        .zip(signature.ownership.parameters)
        .map(|(parameter, ownership)| {
            let (ty, ownership) = if parameter.ty == plain("Str") {
                let layout_id = "reml_string_t".into();
                (AbiType::Struct { layout_id }, Ownership::Copy)
            } else if parameter.ty == plain("Signal") {
                let scalar = AbiScalar::I64;
                (AbiType::Scalar { scalar }, Ownership::Copy)
            } else {
                (pointer(), ownership)
            };
            AbiParameter {
                name: parameter.name.clone(),
                ty,
                ownership,
            }
        })
        .collect::<Vec<_>>();
    if LAUNCH_GUARDED_SYMBOLS.contains(&symbol) {
        parameters.push(AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        });
    }
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: pointer(),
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
            abi_variant: format!("std-{FAMILY}-v1"),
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
    fn every_operation_has_a_signature_and_a_direct_route() {
        let contract = catalog_contract();
        assert_eq!(contract.surfaces.len(), 18 + 10 + 8);
        assert_eq!(contract.execution.len(), 18);
        for (path, _) in VALUES {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("process frontend");
            assert!(frontend.signature.is_some(), "{path}");
            assert_eq!(
                matches!(frontend.binding, FrontendBinding::Generated),
                *path != WITH_CHILD,
                "{path}"
            );
        }
        assert!(contract
            .execution
            .iter()
            .all(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. })));
    }

    #[test]
    fn operations_on_a_child_borrow_it_mutably() {
        for name in ["kill", "terminate", "try_wait", "wait", "wait_output"] {
            let signature = signature(&format!("{MODULE}.{name}"));
            assert_eq!(signature.parameters[0].ty, plain("Child"), "{name}");
            assert_eq!(
                signature.ownership.parameters[0],
                Ownership::BorrowedMut,
                "{name}"
            );
        }
    }

    #[test]
    fn only_operations_that_collect_output_receive_the_launch_capabilities() {
        for entry in catalog_contract().artifact_abis {
            let AbiShape::Explicit { parameters, .. } = &entry.shape else {
                panic!("explicit process ABI")
            };
            let guarded = parameters.iter().any(|value| value.name == "launch_id");
            let collects = matches!(
                entry.logical_operation.as_str(),
                "std.os.process.spawn_piped" | "std.os.process.wait_output"
            );
            assert_eq!(guarded, collects, "{}", entry.logical_operation);
        }
    }

    #[test]
    fn a_child_an_identifier_and_a_status_cannot_be_forged() {
        for name in ["Child", "ExitStatus", "ProcessId"] {
            let SurfaceDeclaration::Type(declaration) = type_surface(name).declaration else {
                panic!("{name} must be a type")
            };
            assert!(
                matches!(declaration.declaration, TypeDeclarationKind::Opaque { .. }),
                "{name}"
            );
        }
    }

    #[test]
    fn records_keep_their_public_field_order() {
        for (name, expected) in [
            (
                "Command",
                &["program", "args", "cwd", "env", "stdio", "detach"][..],
            ),
            ("ProcessError", &["kind", "message", "context"]),
            ("ProcessOutput", &["status", "stdout", "stderr"]),
            ("StdioOptions", &["stdin", "stdout", "stderr"]),
        ] {
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = type_surface(name).declaration
            else {
                panic!("{name} must be a record")
            };
            let names = fields.iter().map(|field| field.name.as_str());
            assert_eq!(names.collect::<Vec<_>>(), expected, "{name}");
        }
    }
}
