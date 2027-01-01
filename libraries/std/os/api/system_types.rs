//! Types of `std.os.signal`, `std.os.daemon`, and `std.os.memory`.

use super::os_catalog::{constructor_key, named as generic, record, surface, type_frontend};
use super::*;
use crate::stdlib::*;

const CONSTRUCTORS: &[(&str, &[&str])] = &[
    (
        "DaemonErrorKind",
        &[
            "Unsupported",
            "PermissionDenied",
            "InvalidConfig",
            "IoFailure",
        ],
    ),
    (
        "MemoryProtection",
        &["ReadOnly", "ReadWrite", "ReadExecute", "ReadWriteExecute"],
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
    (
        "SignalErrorKind",
        &[
            "Unsupported",
            "PermissionDenied",
            "TimedOut",
            "InvalidSignal",
            "RuntimeFailure",
        ],
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = declarations()
        .into_iter()
        .map(|(name, declaration)| {
            surface(
                name,
                StdlibCategory::Type,
                namespace(name).into(),
                SurfaceDeclaration::Type(TypeDeclaration {
                    type_parameters: Vec::new(),
                    declaration,
                }),
            )
        })
        .collect::<Vec<_>>();
    surfaces.extend(CONSTRUCTORS.iter().flat_map(|(owner, variants)| {
        variants
            .iter()
            .enumerate()
            .map(move |(tag, variant)| constructor_surface(owner, variant, tag as u32))
    }));
    let frontend = surfaces
        .iter()
        .map(|surface| {
            type_frontend(
                surface.key.clone(),
                RegistrationPhase::StdlibType,
                Vec::new(),
            )
        })
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: Vec::new(),
        artifact_abis: Vec::new(),
    }
}

/// Returns the module that declares `name`.
fn namespace(name: &str) -> &'static str {
    if name.starts_with("Signal") {
        "std.os.signal"
    } else if name.starts_with("Daemon") {
        "std.os.daemon"
    } else {
        "std.os.memory"
    }
}

fn declarations() -> Vec<(&'static str, TypeDeclarationKind)> {
    let named = |name: &str| generic(name, vec![]);
    let option = |value| generic("Option", vec![value]);
    let flags = || generic("Set", vec![named("MmapFlags")]);
    let mut declarations = vec![
        ("Signal", TypeDeclarationKind::Alias { target: named("Int") }),
        (
            "SignalInfo",
            record(vec![
                ("signal", named("Signal")),
                ("sender", option(named("ProcessId"))),
            ]),
        ),
        (
            "SignalDetail",
            record(vec![
                ("info", named("SignalInfo")),
                ("timestamp", option(named("Timestamp"))),
                ("payload", option(named("Json"))),
                ("source_pid", option(named("ProcessId"))),
                ("raw_code", option(named("Int"))),
            ]),
        ),
        (
            "SignalError",
            record(vec![
                ("kind", named("SignalErrorKind")),
                ("message", named("Str")),
            ]),
        ),
        (
            "DaemonOptions",
            record(vec![
                ("name", named("Str")),
                ("pid_file", option(named("Path"))),
                ("working_dir", option(named("Path"))),
            ]),
        ),
        (
            "DaemonError",
            record(vec![
                ("kind", named("DaemonErrorKind")),
                ("message", named("Str")),
            ]),
        ),
        (
            "MmapRequest",
            record(vec![
                ("addr", option(generic("Ptr", vec![named("UInt8")]))),
                ("file", option(named("Path"))),
                ("flags", flags()),
                ("len", named("Int")),
                ("offset", option(named("Int64"))),
                ("protection", named("MemoryProtection")),
            ]),
        ),
        (
            "SharedMemoryRequest",
            record(vec![
                ("create", named("Bool")),
                ("flags", flags()),
                ("name", option(named("Str"))),
                ("protection", named("MemoryProtection")),
                ("size", named("Int")),
            ]),
        ),
    ];
    declarations.extend(["MappedMemory", "SharedMemory"].map(|name| {
        let layout_owner = "runtime/src/platform/memory.rs".into();
        (name, TypeDeclarationKind::Opaque { layout_owner })
    }));
    declarations.extend(CONSTRUCTORS.iter().map(|(owner, variants)| {
        let constructors = variants
            .iter()
            .map(|variant| constructor_key(owner, variant))
            .collect();
        (*owner, TypeDeclarationKind::Sum { constructors })
    }));
    declarations
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    surface(
        &format!("{owner}::{variant}"),
        StdlibCategory::Constructor,
        format!("{}.{owner}", namespace(owner)),
        SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: if (owner, variant) == ("MmapFlags", "Custom") {
                vec![generic("Str", vec![])]
            } else {
                Vec::new()
            },
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_belongs_to_the_module_of_its_operations() {
        let contract = catalog_contract();
        let of = |module: &str, category| {
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == category)
                .filter(|surface| surface.namespace.starts_with(module))
                .count()
        };
        for (module, types, constructors) in [
            ("std.os.signal", 5, 5),
            ("std.os.daemon", 3, 4),
            ("std.os.memory", 6, 10),
        ] {
            assert_eq!(of(module, StdlibCategory::Type), types, "{module}");
            assert_eq!(
                of(module, StdlibCategory::Constructor),
                constructors,
                "{module}"
            );
        }
    }

    #[test]
    fn records_keep_their_public_field_order() {
        let declarations = declarations();
        for (name, expected) in [
            ("SignalInfo", &["signal", "sender"][..]),
            (
                "SignalDetail",
                &["info", "timestamp", "payload", "source_pid", "raw_code"],
            ),
            ("SignalError", &["kind", "message"]),
            ("DaemonOptions", &["name", "pid_file", "working_dir"]),
            ("DaemonError", &["kind", "message"]),
        ] {
            let (_, TypeDeclarationKind::Record { fields }) = declarations
                .iter()
                .find(|(declared, _)| *declared == name)
                .expect("std.os record")
            else {
                panic!("{name} must be a record")
            };
            let names = fields.iter().map(|field| field.name.as_str());
            assert_eq!(names.collect::<Vec<_>>(), expected, "{name}");
        }
    }
}
