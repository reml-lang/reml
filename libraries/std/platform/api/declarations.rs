//! Shared type declarations for `std.platform`.

use super::*;
use crate::stdlib::*;

const OPAQUE: &[(&str, &str)] = &[
    ("ProcessId", "process"),
    ("ExitStatus", "process"),
    ("ProcessHandle", "process"),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = OPAQUE
        .iter()
        .map(|(path, lane)| {
            type_surface(
                path,
                lane,
                TypeDeclarationKind::Opaque {
                    layout_owner: "runtime/src/platform".into(),
                },
            )
        })
        .collect::<Vec<_>>();
    surfaces.extend(memory_declarations());
    surfaces.push(type_surface(
        "Signal",
        "signal",
        TypeDeclarationKind::Alias {
            target: named("Int"),
        },
    ));
    surfaces.push(type_surface(
        "SignalInfo",
        "signal",
        TypeDeclarationKind::Record {
            fields: vec![
                field("signal", named("Signal"), 0),
                field("sender", option(named("ProcessId")), 1),
            ],
        },
    ));
    surfaces.push(type_surface(
        "SignalDetail",
        "signal",
        TypeDeclarationKind::Record {
            fields: vec![
                field("info", named("SignalInfo"), 0),
                field("timestamp", option(named("Timestamp")), 1),
                field("payload", option(named("Json")), 2),
                field("source_pid", option(named("ProcessId")), 3),
                field("raw_code", option(named("Int")), 4),
            ],
        },
    ));
    let signal_error_kind_constructors = [
        "SignalErrorKind::Unsupported",
        "SignalErrorKind::PermissionDenied",
        "SignalErrorKind::TimedOut",
        "SignalErrorKind::InvalidSignal",
        "SignalErrorKind::RuntimeFailure",
    ];
    surfaces.push(type_surface(
        "SignalErrorKind",
        "signal",
        TypeDeclarationKind::Sum {
            constructors: signal_error_kind_constructors
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    ));
    surfaces.extend(
        signal_error_kind_constructors
            .iter()
            .enumerate()
            .map(|(tag, path)| constructor_surface(path, "SignalErrorKind", "signal", tag as u32)),
    );
    surfaces.push(type_surface(
        "SignalError",
        "signal",
        TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("SignalErrorKind"), 0),
                field("message", named("Str"), 1),
            ],
        },
    ));
    surfaces.push(type_surface(
        "Command",
        "process",
        TypeDeclarationKind::Record {
            fields: vec![
                field("program", named("Path"), 0),
                field("args", list(named("Str")), 1),
                field("cwd", option(named("Path")), 2),
                field("env", option(map(named("Str"), named("Str"))), 3),
                field("stdio", option(named("StdioOptions")), 4),
            ],
        },
    ));
    surfaces.push(type_surface(
        "SpawnOptions",
        "process",
        TypeDeclarationKind::Record {
            fields: vec![
                field("stdin", option(named("Path")), 0),
                field("stdout", option(named("Path")), 1),
                field("stderr", option(named("Path")), 2),
                field("detach", named("Bool"), 3),
            ],
        },
    ));
    surfaces.push(type_surface(
        "WaitOptions",
        "process",
        TypeDeclarationKind::Record {
            fields: vec![
                field("check_interval", named("Duration"), 0),
                field("collect_output", named("Bool"), 1),
                field("timeout", option(named("Duration")), 2),
            ],
        },
    ));
    let process_error_kind_constructors = [
        "ProcessErrorKind::SpawnFailed",
        "ProcessErrorKind::PermissionDenied",
        "ProcessErrorKind::TimedOut",
        "ProcessErrorKind::TerminatedBySignal",
        "ProcessErrorKind::Unsupported",
    ];
    surfaces.push(type_surface(
        "ProcessErrorKind",
        "process",
        TypeDeclarationKind::Sum {
            constructors: process_error_kind_constructors
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    ));
    surfaces.extend(
        process_error_kind_constructors
            .iter()
            .enumerate()
            .map(|(tag, path)| {
                constructor_surface(path, "ProcessErrorKind", "process", tag as u32)
            }),
    );
    surfaces.push(type_surface(
        "ProcessError",
        "process",
        TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("ProcessErrorKind"), 0),
                field("message", named("Str"), 1),
                field("context", option(named("Str")), 2),
            ],
        },
    ));
    surfaces.push(type_surface(
        "DaemonOptions",
        "daemon",
        TypeDeclarationKind::Record {
            fields: vec![
                field("name", named("Str"), 0),
                field("pid_file", option(named("Path")), 1),
                field("working_dir", option(named("Path")), 2),
            ],
        },
    ));
    let env_error_kind_constructors = [
        "EnvErrorKind::NotFound",
        "EnvErrorKind::PermissionDenied",
        "EnvErrorKind::InvalidEncoding",
        "EnvErrorKind::UnsupportedPlatform",
        "EnvErrorKind::IoFailure",
    ];
    surfaces.push(type_surface(
        "EnvErrorKind",
        "environment",
        TypeDeclarationKind::Sum {
            constructors: env_error_kind_constructors
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    ));
    surfaces.extend(
        env_error_kind_constructors
            .iter()
            .enumerate()
            .map(|(tag, path)| {
                constructor_surface(path, "EnvErrorKind", "environment", tag as u32)
            }),
    );
    surfaces.push(type_surface(
        "EnvError",
        "environment",
        TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("EnvErrorKind"), 0),
                field("message", named("Str"), 1),
                field("key", option(named("Str")), 2),
            ],
        },
    ));
    let daemon_error_kind_constructors = [
        "DaemonErrorKind::Unsupported",
        "DaemonErrorKind::PermissionDenied",
        "DaemonErrorKind::InvalidConfig",
        "DaemonErrorKind::IoFailure",
    ];
    surfaces.push(type_surface(
        "DaemonErrorKind",
        "daemon",
        TypeDeclarationKind::Sum {
            constructors: daemon_error_kind_constructors
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    ));
    surfaces.extend(
        daemon_error_kind_constructors
            .iter()
            .enumerate()
            .map(|(tag, path)| constructor_surface(path, "DaemonErrorKind", "daemon", tag as u32)),
    );
    surfaces.push(type_surface(
        "DaemonError",
        "daemon",
        TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("DaemonErrorKind"), 0),
                field("message", named("Str"), 1),
            ],
        },
    ));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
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
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: Vec::new(),
        artifact_abis: Vec::new(),
    }
}

fn memory_declarations() -> Vec<SurfaceCatalogEntry> {
    let mut surfaces = ["MappedMemory", "SharedMemory"]
        .into_iter()
        .map(|kind| {
            type_surface(
                kind,
                "memory",
                TypeDeclarationKind::Opaque {
                    layout_owner: "runtime/src/platform/memory.rs".into(),
                },
            )
        })
        .collect::<Vec<_>>();
    for (kind, variants) in [
        (
            "MemoryProtection",
            &["ReadOnly", "ReadWrite", "ReadExecute", "ReadWriteExecute"][..],
        ),
        (
            "MmapFlags",
            &[
                "Private",
                "Shared",
                "Anonymous",
                "Fixed",
                "HugePage",
                "Custom",
            ],
        ),
    ] {
        let constructors = variants
            .iter()
            .map(|variant| format!("{kind}::{variant}"))
            .collect::<Vec<_>>();
        surfaces.push(type_surface(
            kind,
            "memory",
            TypeDeclarationKind::Sum {
                constructors: constructors
                    .iter()
                    .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                    .collect(),
            },
        ));
        surfaces.extend(constructors.iter().enumerate().map(|(tag, path)| {
            let mut surface = constructor_surface(path, kind, "memory", tag as u32);
            if path == "MmapFlags::Custom" {
                let SurfaceDeclaration::Constructor(declaration) = &mut surface.declaration else {
                    unreachable!();
                };
                declaration.parameters.push(named("Str"));
            }
            surface
        }));
    }
    for (name, fields) in [
        (
            "MmapRequest",
            vec![
                field(
                    "addr",
                    option(TypeExpr::named("Ptr", vec![named("UInt8")])),
                    0,
                ),
                field("file", option(named("Path")), 1),
                field("flags", TypeExpr::named("Set", vec![named("MmapFlags")]), 2),
                field("len", named("Int"), 3),
                field("offset", option(named("Int64")), 4),
                field("protection", named("MemoryProtection"), 5),
            ],
        ),
        (
            "SharedMemoryRequest",
            vec![
                field("create", named("Bool"), 0),
                field("flags", TypeExpr::named("Set", vec![named("MmapFlags")]), 1),
                field("name", option(named("Str")), 2),
                field("protection", named("MemoryProtection"), 3),
                field("size", named("Int"), 4),
            ],
        ),
    ] {
        surfaces.push(type_surface(
            name,
            "memory",
            TypeDeclarationKind::Record { fields },
        ));
    }
    surfaces
}

fn type_surface(path: &str, lane: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.platform".into(),
        catalog_family: "platform".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: "libraries/std/platform/reference.md".into(),
    }
}
fn constructor_surface(
    path: &str,
    owner_type: &str,
    subfamily: &str,
    explicit_tag: u32,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: "std.platform".into(),
        catalog_family: "platform".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner_type),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(explicit_tag),
        }),
        specification_owner: "libraries/std/platform/reference.md".into(),
    }
}
fn named(path: &str) -> TypeExpr {
    TypeExpr::Named {
        path: path.into(),
        arguments: Vec::new(),
    }
}
fn option(ty: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "Option".into(),
        arguments: vec![ty],
    }
}
fn list(ty: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "List".into(),
        arguments: vec![ty],
    }
}
fn map(key: TypeExpr, value: TypeExpr) -> TypeExpr {
    TypeExpr::Named {
        path: "Map".into(),
        arguments: vec![key, value],
    }
}
fn field(name: &str, ty: TypeExpr, layout_index: usize) -> RecordField {
    RecordField {
        name: name.into(),
        ty,
        layout_index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_declarations_classify_24_types_and_29_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            24
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            29
        );
    }

    #[test]
    fn signal_alias_records_and_error_kinds_have_stable_public_shapes() {
        let contract = catalog_contract();
        let declaration = |path: &str| {
            &contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .unwrap_or_else(|| panic!("{path} type surface"))
                .declaration
        };
        assert!(matches!(
            declaration("Signal"),
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Alias {
                    target: TypeExpr::Named { path, arguments }
                },
                ..
            }) if path == "Int" && arguments.is_empty()
        ));
        for (path, names) in [
            ("SignalInfo", vec!["signal", "sender"]),
            (
                "SignalDetail",
                vec!["info", "timestamp", "payload", "source_pid", "raw_code"],
            ),
            ("SignalError", vec!["kind", "message"]),
        ] {
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = declaration(path)
            else {
                panic!("{path} must be a record")
            };
            assert_eq!(
                fields
                    .iter()
                    .map(|field| field.name.as_str())
                    .collect::<Vec<_>>(),
                names
            );
        }
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Sum { constructors },
            ..
        }) = declaration("SignalErrorKind")
        else {
            panic!("SignalErrorKind must be a sum")
        };
        assert_eq!(constructors.len(), 5);
    }

    #[test]
    fn process_identity_status_and_handle_are_unforgeable_opaque_types() {
        let contract = catalog_contract();
        for path in ["ProcessId", "ExitStatus", "ProcessHandle"] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .expect("process type surface");
            assert!(matches!(
                surface.declaration,
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Opaque { .. },
                    ..
                })
            ));
        }
    }

    #[test]
    fn process_command_options_and_errors_have_stable_public_shapes_and_error_kinds() {
        let contract = catalog_contract();
        let record_fields = |path: &str| {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .unwrap_or_else(|| panic!("{path} type surface"));
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = &surface.declaration
            else {
                panic!("{path} must be a record")
            };
            fields
        };
        assert_eq!(
            record_fields("Command")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["program", "args", "cwd", "env", "stdio"]
        );
        assert_eq!(
            record_fields("SpawnOptions")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["stdin", "stdout", "stderr", "detach"]
        );
        assert_eq!(
            record_fields("ProcessError")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["kind", "message", "context"]
        );

        let error_kind = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "ProcessErrorKind")
            .expect("ProcessErrorKind type surface");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Sum { constructors },
            ..
        }) = &error_kind.declaration
        else {
            panic!("ProcessErrorKind must be a sum")
        };
        assert_eq!(constructors.len(), 5);
    }

    #[test]
    fn daemon_environment_records_and_error_kinds_have_stable_public_shapes() {
        let contract = catalog_contract();
        let record_fields = |path: &str| {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .unwrap_or_else(|| panic!("{path} type surface"));
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = &surface.declaration
            else {
                panic!("{path} must be a record")
            };
            fields
        };
        assert_eq!(
            record_fields("DaemonOptions")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["name", "pid_file", "working_dir"]
        );
        assert_eq!(
            record_fields("DaemonError")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["kind", "message"]
        );
        assert_eq!(
            record_fields("EnvError")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["kind", "message", "key"]
        );
        for (path, expected) in [("DaemonErrorKind", 4), ("EnvErrorKind", 5)] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .unwrap_or_else(|| panic!("{path} type surface"));
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Sum { constructors },
                ..
            }) = &surface.declaration
            else {
                panic!("{path} must be a sum")
            };
            assert_eq!(constructors.len(), expected);
        }
    }
}
