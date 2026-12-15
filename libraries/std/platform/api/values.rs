//! `std.platform` values, target routes, and ABI.

use super::*;
use crate::stdlib::*;

#[derive(Clone, Copy)]
enum Route {
    Direct(&'static str, &'static str),
    Custom(&'static str, &'static str, &'static str),
    Unsupported,
}

const MEMORY_PREFIX: &str = "std.platform.system.memory.";

macro_rules! memory_value {
    ($name:literal) => {
        (
            concat!("std.platform.system.memory.", $name),
            "memory",
            Route::Direct(
                concat!("reml_std_platform_system_memory_", $name, "_v1"),
                "unix",
            ),
        )
    };
}

const VALUES: &[(&str, &str, Route)] = &[
    (
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
        "mac_foundation",
        Route::Custom(
            "std-platform-mac-foundation-nsstring-utf16-len.lowering-v1",
            "std_u002Eplatform_u002Emac_u002Ecocoa_u002Efoundation_u002Ensstring_utf16_len",
            "apple-darwin",
        ),
    ),
    (
        "std.platform.posix.process.kill",
        "posix_process",
        Route::Custom(
            "std-platform-posix-process-kill.lowering-v1",
            "reml_std_platform_posix_process_kill_v2",
            "unix",
        ),
    ),
    (
        "std.platform.posix.process.spawn",
        "posix_process",
        Route::Custom(
            "std-platform-posix-process-spawn.lowering-v1",
            "std_u002Eplatform_u002Eposix_u002Eprocess_u002Espawn",
            "unix",
        ),
    ),
    (
        "std.platform.posix.process.spawn_handle",
        "posix_process",
        Route::Custom(
            "std-platform-posix-process-spawn-handle.lowering-v1",
            "reml_std_platform_posix_process_spawn_handle_v2",
            "unix",
        ),
    ),
    (
        "std.platform.posix.process.wait",
        "posix_process",
        Route::Custom(
            "std-platform-posix-process-wait.lowering-v1",
            "std_u002Eplatform_u002Eposix_u002Eprocess_u002Ewait",
            "unix",
        ),
    ),
    (
        "std.platform.system.daemon.daemonize",
        "daemon",
        Route::Custom(
            "std-platform-system-daemon-daemonize.lowering-v1",
            "std_u002Eplatform_u002Esystem_u002Edaemon_u002Edaemonize",
            "unix",
        ),
    ),
    (
        "std.platform.system.daemon.write_pid_file",
        "daemon",
        Route::Direct("reml_std_platform_system_daemon_write_pid_file_v2", "unix"),
    ),
    (
        "std.platform.system.env.cache_dir",
        "environment",
        Route::Unsupported,
    ),
    (
        "std.platform.system.env.config_dir",
        "environment",
        Route::Unsupported,
    ),
    (
        "std.platform.system.env.get_env",
        "environment",
        Route::Unsupported,
    ),
    (
        "std.platform.system.env.get_temp_dir",
        "environment",
        Route::Unsupported,
    ),
    (
        "std.platform.system.env.has_capability",
        "environment",
        Route::Direct("reml_std_platform_system_env_has_capability", "native"),
    ),
    (
        "std.platform.system.env.platform_info",
        "environment",
        Route::Direct("reml_std_platform_system_env_platform_info", "native"),
    ),
    (
        "std.platform.system.env.remove_env",
        "environment",
        Route::Direct("reml_std_platform_system_env_remove_env", "native"),
    ),
    (
        "std.platform.system.env.set_env",
        "environment",
        Route::Direct("reml_std_platform_system_env_set_env_v1", "native"),
    ),
    memory_value!("into_mapped"),
    memory_value!("into_shared"),
    memory_value!("len"),
    memory_value!("map_file"),
    memory_value!("map_shared_buffer"),
    memory_value!("mmap"),
    memory_value!("munmap"),
    memory_value!("read"),
    memory_value!("remap"),
    memory_value!("shared_close"),
    memory_value!("shared_open"),
    memory_value!("shared_read"),
    memory_value!("shared_unlink"),
    memory_value!("shared_write"),
    memory_value!("unmap"),
    memory_value!("write"),
    (
        "std.platform.system.process.collected_output",
        "generic_process",
        Route::Direct(
            "reml_std_platform_system_process_collected_output_v1",
            "native",
        ),
    ),
    (
        "std.platform.system.process.from_child",
        "generic_process",
        Route::Direct("reml_std_platform_system_process_from_child_v1", "native"),
    ),
    (
        "std.platform.system.process.into_child",
        "generic_process",
        Route::Direct("reml_std_platform_system_process_into_child_v1", "native"),
    ),
    (
        "std.platform.system.process.kill",
        "generic_process",
        Route::Direct("reml_std_platform_system_process_kill_v2", "native"),
    ),
    (
        "std.platform.system.process.spawn",
        "generic_process",
        Route::Direct("reml_std_platform_system_process_spawn_v1", "native"),
    ),
    (
        "std.platform.system.process.spawn_piped",
        "generic_process",
        Route::Direct("reml_std_platform_system_process_spawn_piped_v1", "native"),
    ),
    (
        "std.platform.system.process.wait",
        "generic_process",
        Route::Direct("reml_std_platform_system_process_wait_v1", "native"),
    ),
    (
        "std.platform.system.process.wait_with_options",
        "generic_process",
        Route::Direct(
            "reml_std_platform_system_process_wait_with_options_v1",
            "native",
        ),
    ),
    (
        "std.platform.system.signal.from_runtime_info",
        "signal",
        Route::Direct(
            "reml_std_platform_system_signal_from_runtime_info_v1",
            "native",
        ),
    ),
    (
        "std.platform.system.signal.raise",
        "signal",
        Route::Direct("reml_std_platform_system_signal_raise_v1", "unix"),
    ),
    (
        "std.platform.system.signal.send",
        "signal",
        Route::Direct("reml_std_platform_system_signal_send_v1", "unix"),
    ),
    (
        "std.platform.system.signal.wait",
        "signal",
        Route::Direct("reml_std_platform_system_signal_wait_v1", "native"),
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let surfaces = VALUES
        .iter()
        .map(|(path, lane, _)| surface(path, lane))
        .collect::<Vec<_>>();
    let frontend = surfaces
        .iter()
        .map(|surface| value_frontend(&surface.canonical_path))
        .collect();
    let execution = VALUES
        .iter()
        .map(|(path, lane, route)| execution(path, lane, *route))
        .collect();
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|(path, _, route)| match route {
            Route::Direct(symbol, target) => Some(abi(
                path,
                symbol,
                if *target == "native" {
                    ArtifactProviderStrength::StrongRust
                } else {
                    ArtifactProviderStrength::PlatformSpecific
                },
                target,
            )),
            Route::Custom(_, symbol, target) => Some(abi(
                path,
                symbol,
                ArtifactProviderStrength::PlatformSpecific,
                target,
            )),
            Route::Unsupported => None,
        })
        .collect::<Vec<_>>();
    artifact_abis.extend([daemon_compat_abi(false), daemon_compat_abi(true)]);
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn surface(path: &str, lane: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("platform path").0.into(),
        catalog_family: "platform".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/platform/reference.md".into(),
    }
}

const AUTHORED_PLATFORM_VALUES: &[&str] = &[
    "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
    "std.platform.posix.process.kill",
    "std.platform.posix.process.spawn_handle",
    "std.platform.system.daemon.daemonize",
    "std.platform.system.daemon.write_pid_file",
    "std.platform.system.env.has_capability",
    "std.platform.system.env.platform_info",
    "std.platform.system.env.remove_env",
    "std.platform.system.env.set_env",
    "std.platform.system.process.collected_output",
    "std.platform.system.process.from_child",
    "std.platform.system.process.into_child",
    "std.platform.system.process.kill",
    "std.platform.system.process.spawn",
    "std.platform.system.process.spawn_piped",
    "std.platform.system.process.wait",
    "std.platform.system.process.wait_with_options",
    "std.platform.system.signal.from_runtime_info",
    "std.platform.system.signal.raise",
    "std.platform.system.signal.send",
    "std.platform.system.signal.wait",
];

fn value_frontend(path: &str) -> FrontendSemantics {
    let authored = path.starts_with(MEMORY_PREFIX) || AUTHORED_PLATFORM_VALUES.contains(&path);
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: authored.then(|| platform_signature(path)),
        binding: if authored {
            FrontendBinding::Generated
        } else {
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("std.platform.family-schemes-v1:{path}")),
            }
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: if authored {
            platform_dependencies(path)
        } else {
            Vec::new()
        },
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if authored {
            FingerprintPolicy::Exact
        } else {
            FingerprintPolicy::CustomScheme
        },
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_platform".into(),
    }
}

fn platform_dependencies(_path: &str) -> Vec<RegistrationDependency> {
    // Platform values and declarations are validated independently. The composed contract
    // checks referenced types and registration order through its type closure and phase gates.
    Vec::new()
}

fn platform_signature(path: &str) -> Signature {
    if let Some(operation) = path.strip_prefix(MEMORY_PREFIX) {
        return memory_signature(path, operation);
    }
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let bool_ty = || TypeExpr::primitive(PrimitiveType::Bool);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let list = |item| TypeExpr::named("List", vec![item]);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (parameters, output, effects, ownership) = match path {
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len" => (
            vec![string()],
            int(),
            vec!["ffi"],
            (vec![Ownership::Borrowed], Ownership::Copy),
        ),
        "std.platform.posix.process.kill" => (
            vec![named("ProcessHandle")],
            result(unit(), named("ProcessError")),
            vec!["process", "signal"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.platform.posix.process.spawn_handle" => (
            vec![string(), list(string())],
            result(named("ProcessHandle"), named("ProcessError")),
            vec!["process"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.platform.system.daemon.daemonize" => (
            vec![named("DaemonOptions")],
            result(unit(), named("DaemonError")),
            vec!["process", "io", "security"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.platform.system.daemon.write_pid_file" => (
            vec![named("Path"), named("ProcessId")],
            result(unit(), named("DaemonError")),
            vec!["io", "security"],
            (vec![Ownership::Borrowed, Ownership::Copy], Ownership::Owned),
        ),
        "std.platform.system.env.has_capability" => (
            vec![named("CapabilityId")],
            bool_ty(),
            vec!["runtime"],
            (vec![Ownership::Borrowed], Ownership::Copy),
        ),
        "std.platform.system.env.platform_info" => (
            vec![],
            named("PlatformInfo"),
            vec!["runtime"],
            (vec![], Ownership::Owned),
        ),
        "std.platform.system.env.remove_env" => (
            vec![string()],
            result(unit(), named("EnvError")),
            vec!["io", "security", "audit"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.platform.system.env.set_env" => (
            vec![string(), string()],
            result(unit(), named("EnvError")),
            vec!["io", "security", "audit"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.platform.system.process.kill" => (
            vec![named("ProcessHandle"), named("Signal")],
            result(unit(), named("ProcessError")),
            vec!["process", "signal"],
            (vec![Ownership::Borrowed, Ownership::Copy], Ownership::Owned),
        ),
        "std.platform.system.process.collected_output" => (
            vec![named("ProcessHandle")],
            result(named("ProcessOutput"), named("ProcessError")),
            vec!["process", "memory"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.platform.system.process.spawn_piped" => (
            vec![named("Command")],
            result(named("ProcessHandle"), named("ProcessError")),
            vec!["process", "memory"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.platform.system.process.wait_with_options" => (
            vec![named("ProcessHandle"), named("WaitOptions")],
            result(named("ExitStatus"), named("ProcessError")),
            vec!["process", "io.blocking", "memory"],
            (
                vec![Ownership::BorrowedMut, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.platform.system.process.from_child" | "std.platform.system.process.into_child" => {
            let (source, target) = if path.ends_with(".from_child") {
                ("Child", "ProcessHandle")
            } else {
                ("ProcessHandle", "Child")
            };
            (
                vec![named(source)],
                result(
                    named(target),
                    TypeExpr::Tuple {
                        elements: vec![named(source), named("ProcessError")],
                    },
                ),
                vec!["process"],
                (vec![Ownership::Owned], Ownership::Owned),
            )
        }
        "std.platform.system.process.spawn" => (
            vec![named("Command"), named("SpawnOptions")],
            result(named("ProcessHandle"), named("ProcessError")),
            vec!["process"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.platform.system.process.wait" => (
            vec![
                named("ProcessHandle"),
                TypeExpr::named("Option", vec![named("Duration")]),
            ],
            result(named("ExitStatus"), named("ProcessError")),
            vec!["process", "io.blocking"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.platform.system.signal.from_runtime_info" => (
            vec![named("SignalInfo")],
            named("SignalDetail"),
            Vec::new(),
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.platform.system.signal.raise" => (
            vec![named("Signal")],
            result(unit(), named("SignalError")),
            vec!["signal"],
            (vec![Ownership::Copy], Ownership::Owned),
        ),
        "std.platform.system.signal.send" => (
            vec![named("ProcessId"), named("Signal")],
            result(unit(), named("SignalError")),
            vec!["signal", "process"],
            (vec![Ownership::Copy, Ownership::Copy], Ownership::Owned),
        ),
        "std.platform.system.signal.wait" => (
            vec![
                TypeExpr::named("Set", vec![named("Signal")]),
                TypeExpr::named("Option", vec![named("Duration")]),
            ],
            result(named("SignalDetail"), named("SignalError")),
            vec!["signal", "io.blocking"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        _ => unreachable!("authored platform signature"),
    };
    Signature {
        id: format!("{}-v2", path.replace('.', "-")),
        type_parameters: Vec::new(),
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership.0,
            result: ownership.1,
        },
    }
}
fn memory_signature(path: &str, operation: &str) -> Signature {
    use Ownership::{Borrowed, BorrowedMut, Copy, Owned};
    let named = |name| TypeExpr::named(name, Vec::new());
    let mapped = || named("MappedMemory");
    let shared = || named("SharedMemory");
    let error = || named("MemoryError");
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let bytes = || TypeExpr::primitive(PrimitiveType::Bytes);
    let (parameters, ok, failure, extra_effects): (_, _, _, &[&str]) = match operation {
        "mmap" => (
            vec![("request", named("MmapRequest"), Borrowed)],
            mapped(),
            error(),
            &["unsafe", "io"][..],
        ),
        "map_file" => (
            vec![
                ("path", named("Path"), Borrowed),
                ("protection", named("MemoryProtection"), Borrowed),
            ],
            mapped(),
            error(),
            &["unsafe", "io"],
        ),
        "map_shared_buffer" => (
            vec![
                ("name", named("Str"), Borrowed),
                ("size", named("UInt"), Copy),
            ],
            shared(),
            error(),
            &["unsafe", "process"],
        ),
        "shared_open" => (
            vec![("request", named("SharedMemoryRequest"), Borrowed)],
            shared(),
            error(),
            &["unsafe", "process"],
        ),
        "shared_unlink" => (
            vec![("name", named("Str"), Borrowed)],
            unit(),
            error(),
            &["process"],
        ),
        "unmap" | "munmap" => (vec![("memory", mapped(), Owned)], unit(), error(), &[]),
        "shared_close" => (vec![("memory", shared(), Owned)], unit(), error(), &[]),
        "len" => (
            vec![("memory", mapped(), Borrowed)],
            named("UInt"),
            error(),
            &[],
        ),
        "remap" => (
            vec![
                ("memory", mapped(), BorrowedMut),
                ("new_len", named("UInt"), Copy),
            ],
            unit(),
            error(),
            &["unsafe"],
        ),
        "read" | "shared_read" => {
            let memory = if operation == "read" {
                mapped()
            } else {
                shared()
            };
            (
                vec![
                    ("memory", memory, Borrowed),
                    ("offset", named("UInt"), Copy),
                    ("len", named("UInt"), Copy),
                ],
                bytes(),
                error(),
                &["unsafe"],
            )
        }
        "write" | "shared_write" => {
            let memory = if operation == "write" {
                mapped()
            } else {
                shared()
            };
            (
                vec![
                    ("memory", memory, BorrowedMut),
                    ("offset", named("UInt"), Copy),
                    ("bytes", bytes(), Borrowed),
                ],
                unit(),
                error(),
                &["unsafe"],
            )
        }
        "into_mapped" | "into_shared" => {
            let (source, target) = if operation == "into_mapped" {
                (shared(), mapped())
            } else {
                (mapped(), shared())
            };
            let failure = TypeExpr::Tuple {
                elements: vec![source.clone(), error()],
            };
            (vec![("memory", source, Owned)], target, failure, &[])
        }
        _ => unreachable!(),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: Vec::new(),
        parameters: parameters
            .iter()
            .map(|(name, ty, _)| Parameter {
                name: (*name).into(),
                ty: ty.clone(),
            })
            .collect(),
        result: TypeExpr::named("Result", vec![ok, failure]),
        effects: EffectSet {
            effects: std::iter::once("memory")
                .chain(extra_effects.iter().copied())
                .map(str::to_owned)
                .collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: parameters
                .into_iter()
                .map(|(_, _, ownership)| ownership)
                .collect(),
            result: Owned,
        },
    }
}

fn ev(status: Availability, lane: &str, target: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            format!("current exact providerを{target} profileで確認")
        } else {
            "exact providerがないためfail-closed".into()
        },
        owner: format!("SIC2-W13-platform-{lane}-FG5"),
        evidence: if status == Availability::Supported {
            vec!["runtime/src/lib.rs".into()]
        } else {
            Vec::new()
        },
        reopen_condition: "target providerまたはavailabilityが変化する".into(),
    }
}
fn execution(path: &str, lane: &str, route: Route) -> ExecutionContractV3 {
    let (route, status, target) = match route {
        Route::Direct(_, target) => (
            ExecutionRouteV3::DirectNative {
                abi_key: AbiKey::new(format!("abi:value:{path}")),
            },
            Availability::Supported,
            target,
        ),
        Route::Custom(id, _, target) => (
            ExecutionRouteV3::CustomLlvm {
                id: BuiltinLoweringId(id.into()),
                abi_keys: vec![AbiKey::new(format!("abi:value:{path}"))],
            },
            Availability::Supported,
            target,
        ),
        Route::Unsupported => (
            ExecutionRouteV3::Unsupported {
                reason: "canonical exact providerがない".into(),
                owner: format!("SIC2-W13-platform-{lane}-FG3"),
                reopen_condition: "typed providerとtarget evidenceが追加される".into(),
            },
            Availability::Unsupported,
            "native",
        ),
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: ev(Availability::Supported, lane, target),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: ev(status, lane, target),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: ev(status, lane, target),
                },
            ],
            targets: vec![TargetAvailability {
                target: target.into(),
                availability: ev(status, lane, target),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/src/lib.rs::runtime_abi_tests".into()],
            required_engines: Vec::new(),
            owner: format!("SIC2-W13-platform-{lane}-FG5"),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm".into(),
    }
}

#[derive(Clone, Copy)]
enum P {
    Ptr,
    Str,
    CStr,
}
fn p(index: usize, kind: P) -> AbiParameter {
    AbiParameter {
        name: format!("arg{index}"),
        ty: match kind {
            P::Ptr => AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            P::Str => AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            P::CStr => AbiType::Struct {
                layout_id: "c_string".into(),
            },
        },
        ownership: if matches!(kind, P::Ptr | P::CStr) {
            Ownership::Borrowed
        } else {
            Ownership::Copy
        },
    }
}
fn shape(path: &str) -> AbiShape {
    if path.starts_with(MEMORY_PREFIX) {
        let signature = platform_signature(path);
        let mut parameters = signature
            .parameters
            .into_iter()
            .zip(signature.ownership.parameters)
            .enumerate()
            .map(|(index, (parameter, ownership))| {
                let str_parameter =
                    matches!(parameter.ty, TypeExpr::Named { ref path, .. } if path == "Str");
                let mut abi = p(index, if str_parameter { P::Str } else { P::Ptr });
                abi.name = parameter.name;
                abi.ownership = ownership;
                if matches!(parameter.ty, TypeExpr::Named { ref path, .. } if path == "UInt") {
                    abi.ty = AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    };
                }
                abi
            })
            .collect::<Vec<_>>();
        parameters.push(AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        });
        return AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        };
    }
    let (parameters, result, ownership) = match path {
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len"
        | "std.platform.posix.process.spawn" => (
            vec![p(0, P::Str)],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.platform.posix.process.spawn_handle" => (
            vec![p(0, P::Str), p(1, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.posix.process.wait" => (
            vec![p(0, P::Ptr)],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.platform.posix.process.kill" => (
            vec![p(0, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.daemon.daemonize" => (
            vec![p(0, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.env.platform_info" => (
            Vec::new(),
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.daemon.write_pid_file" => (
            vec![
                p(0, P::Ptr),
                AbiParameter {
                    name: "pid".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.env.has_capability" => (
            vec![p(0, P::Str)],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.platform.system.env.remove_env" => (
            vec![p(0, P::Str)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.env.set_env" => (
            vec![p(0, P::Str), p(1, P::Str)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.process.kill" => (
            vec![
                p(0, P::Ptr),
                AbiParameter {
                    name: "signal".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.process.spawn" | "std.platform.system.process.wait" => (
            vec![p(0, P::Ptr), p(1, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.process.from_child"
        | "std.platform.system.process.into_child"
        | "std.platform.system.process.spawn_piped"
        | "std.platform.system.process.collected_output"
        | "std.platform.system.process.wait_with_options" => {
            let mut args = platform_signature(path)
                .ownership
                .parameters
                .into_iter()
                .enumerate()
                .map(|(index, ownership)| AbiParameter {
                    ownership,
                    ..p(index, P::Ptr)
                })
                .collect::<Vec<_>>();
            args.push(AbiParameter {
                name: "launch_id".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::U64,
                },
                ownership: Ownership::Copy,
            });
            (
                args,
                AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                },
                Ownership::Owned,
            )
        }
        "std.platform.system.signal.from_runtime_info" => (
            vec![p(0, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.signal.raise" => (
            vec![AbiParameter {
                name: "signal".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
                ownership: Ownership::Copy,
            }],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.signal.send" => (
            vec![
                AbiParameter {
                    name: "pid".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                },
                AbiParameter {
                    name: "signal".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.platform.system.signal.wait" => (
            vec![p(0, P::Ptr), p(1, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        _ => unreachable!(),
    };
    AbiShape::Explicit {
        parameters,
        result,
        result_ownership: ownership,
        failure: FailureEnvelope::None,
    }
}
fn abi(
    path: &str,
    symbol: &str,
    strength: ArtifactProviderStrength,
    target: &str,
) -> ArtifactAbiContractV3 {
    let memory = path.starts_with(MEMORY_PREFIX);
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: shape(path),
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: target.into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength,
            abi_variant: "std-platform-v1".into(),
            source_owner: if memory {
                "runtime/src/platform_memory_abi.rs"
            } else {
                "runtime/src/lib.rs"
            }
            .into(),
            implementation_hook: None,
        }],
        runtime_owner: if memory {
            "runtime/src/platform/memory.rs"
        } else {
            "runtime/src/platform"
        }
        .into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}
fn daemon_compat_abi(write: bool) -> ArtifactAbiContractV3 {
    let operation = if write { "write_pid_file" } else { "daemonize" };
    let symbol = if write {
        "reml_std_platform_system_daemon_write_pid_file"
    } else {
        "reml_std_platform_system_daemon_daemonize"
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:internal:platform.daemon.compat.{operation}")),
        owner: AbiOwnerKey::InternalOperation {
            key: InternalOperationKey::new(format!("platform.daemon.compat.{operation}")),
        },
        logical_operation: format!("internal.platform.daemon.compat.{operation}"),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: if write {
                vec![
                    p(0, P::CStr),
                    AbiParameter {
                        name: "pid".into(),
                        ty: AbiType::Scalar {
                            scalar: AbiScalar::I64,
                        },
                        ownership: Ownership::Copy,
                    },
                ]
            } else {
                vec![p(0, P::CStr), p(1, P::CStr), p(2, P::CStr), p(3, P::CStr)]
            },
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
            role: ProviderRole::Internal,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "legacy-platform-daemon-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "compatibility ABI; canonical source route is separate or unsupported"
            .into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_values_classify_43_entries_as_39_supported_and_four_unsupported() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 43);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            33
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            6
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            4
        );
        assert_eq!(contract.artifact_abis.len(), 41);
    }

    #[test]
    fn process_type_contracts_use_native_handle_operations() {
        let contract = catalog_contract();
        for path in [
            "std.platform.system.process.collected_output",
            "std.platform.system.process.from_child",
            "std.platform.system.process.into_child",
            "std.platform.system.process.spawn",
            "std.platform.system.process.spawn_piped",
            "std.platform.system.process.wait",
            "std.platform.system.process.wait_with_options",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|execution| execution.surface_key.0 == format!("value:{path}"))
                .expect("canonical process execution route");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert_eq!(execution.availability.targets[0].target, "native");
        }
        let posix_handle = contract
            .execution
            .iter()
            .find(|execution| {
                execution.surface_key.0 == "value:std.platform.posix.process.spawn_handle"
            })
            .expect("POSIX ProcessHandle producer");
        assert!(matches!(
            posix_handle.route,
            ExecutionRouteV3::CustomLlvm { .. }
        ));
        let kill = contract
            .execution
            .iter()
            .find(|execution| execution.surface_key.0 == "value:std.platform.system.process.kill")
            .expect("system ProcessHandle kill provider");
        assert!(matches!(kill.route, ExecutionRouteV3::DirectNative { .. }));
    }

    #[test]
    fn daemon_environment_type_contracts_keep_unconnected_functions_unsupported() {
        let contract = catalog_contract();
        let daemonize = contract
            .execution
            .iter()
            .find(|execution| {
                execution.surface_key.0 == "value:std.platform.system.daemon.daemonize"
            })
            .expect("canonical daemonize route");
        assert!(matches!(
            daemonize.route,
            ExecutionRouteV3::CustomLlvm { .. }
        ));

        {
            let path = "std.platform.system.env.get_env";
            let execution = contract
                .execution
                .iter()
                .find(|execution| execution.surface_key.0 == format!("value:{path}"))
                .unwrap_or_else(|| panic!("missing canonical route: {path}"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::Unsupported { .. }
            ));
        }
        for path in [
            "std.platform.system.daemon.write_pid_file",
            "std.platform.system.env.has_capability",
            "std.platform.system.env.remove_env",
            "std.platform.system.env.set_env",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|execution| execution.surface_key.0 == format!("value:{path}"))
                .unwrap_or_else(|| panic!("missing canonical route: {path}"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
        }
    }

    #[test]
    fn p50_platform_groups_001_and_002_preserve_14_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        for path in AUTHORED_PLATFORM_VALUES {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.0 == format!("value:{path}"))
                .expect("P50 platform frontend");
            assert!(frontend.signature.is_some(), "{path}");
            assert!(matches!(frontend.binding, FrontendBinding::Generated));
        }
        let kill = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.0 == "value:std.platform.posix.process.kill")
            .and_then(|entry| entry.signature.as_ref())
            .expect("kill signature");
        assert_eq!(kill.effects.effects, vec!["process", "signal"]);
        assert_eq!(kill.ownership.parameters, vec![Ownership::Borrowed]);
        assert_eq!(kill.ownership.result, Ownership::Owned);
        let wait = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.0 == "value:std.platform.system.signal.wait")
            .and_then(|entry| entry.signature.as_ref())
            .expect("signal wait signature");
        assert_eq!(wait.effects.effects, vec!["signal", "io.blocking"]);
        assert_eq!(
            wait.ownership.parameters,
            vec![Ownership::Borrowed, Ownership::Borrowed]
        );
    }
}
