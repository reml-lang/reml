//! Contract for the operations in `std.os.signal`, `std.os.daemon`, and `std.os.memory`.

use super::os_catalog::{surface, FAMILY};
use super::*;
use crate::stdlib::*;

/// The runtime symbol and the target that provides it.
#[derive(Clone, Copy)]
struct Route(&'static str, &'static str);

const MEMORY_PREFIX: &str = "std.os.memory.";

macro_rules! memory_value {
    ($name:literal) => {
        (
            concat!("std.os.memory.", $name),
            "memory",
            Route(
                concat!("reml_std_platform_system_memory_", $name, "_v1"),
                "unix",
            ),
        )
    };
}

macro_rules! signal_value {
    ($name:literal) => {
        (
            concat!("std.os.signal.", $name),
            "signal",
            Route(
                concat!("reml_std_platform_system_signal_", $name, "_v1"),
                "unix",
            ),
        )
    };
}

const VALUES: &[(&str, &str, Route)] = &[
    (
        "std.os.daemon.daemonize",
        "daemon",
        Route("reml_std_platform_system_daemon_daemonize_v2", "unix"),
    ),
    (
        "std.os.daemon.write_pid_file",
        "daemon",
        Route("reml_std_platform_system_daemon_write_pid_file_v2", "unix"),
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
    signal_value!("cancellation"),
    signal_value!("close"),
    signal_value!("raise"),
    signal_value!("receive"),
    signal_value!("restore"),
    signal_value!("send"),
    signal_value!("subscribe"),
    signal_value!("termination"),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let surfaces = VALUES
        .iter()
        .map(|(path, _, _)| {
            surface(
                path,
                StdlibCategory::Value,
                path.rsplit_once('.').expect("std.os path").0.into(),
                SurfaceDeclaration::ValueIdentity,
            )
        })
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
        .map(|(path, _, Route(symbol, target))| {
            abi(
                path,
                symbol,
                if *target == "native" {
                    ArtifactProviderStrength::StrongRust
                } else {
                    ArtifactProviderStrength::PlatformSpecific
                },
                target,
            )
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

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(platform_signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_os".into(),
    }
}

fn platform_signature(path: &str) -> Signature {
    if let Some(operation) = path.strip_prefix(MEMORY_PREFIX) {
        return memory_signature(path, operation);
    }
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (parameters, output, effects, ownership) = match path {
        "std.os.daemon.daemonize" => (
            vec![named("DaemonOptions")],
            result(unit(), named("DaemonError")),
            vec!["process", "io", "security"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.os.daemon.write_pid_file" => (
            vec![named("Path"), named("ProcessId")],
            result(unit(), named("DaemonError")),
            vec!["io", "security"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.os.signal.cancellation" => (
            vec![named("SignalSubscription")],
            named("Cancellation"),
            Vec::new(),
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.os.signal.close" => (
            vec![named("SignalSubscription")],
            result(unit(), named("SignalError")),
            vec!["signal"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.os.signal.receive" => (
            vec![named("SignalSubscription"), named("Cancellation")],
            result(named("Signal"), named("SignalError")),
            vec!["signal", "io.async"],
            (
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ),
        "std.os.signal.restore" => (
            vec![named("SignalSubscription"), named("Signal")],
            result(unit(), named("SignalError")),
            vec!["signal"],
            (vec![Ownership::Borrowed, Ownership::Copy], Ownership::Owned),
        ),
        "std.os.signal.subscribe" => (
            vec![TypeExpr::named("Set", vec![named("Signal")])],
            result(named("SignalSubscription"), named("SignalError")),
            vec!["signal"],
            (vec![Ownership::Borrowed], Ownership::Owned),
        ),
        "std.os.signal.termination" => (
            Vec::new(),
            result(named("SignalSubscription"), named("SignalError")),
            vec!["signal"],
            (Vec::new(), Ownership::Owned),
        ),
        "std.os.signal.raise" => (
            vec![named("Signal")],
            result(unit(), named("SignalError")),
            vec!["signal"],
            (vec![Ownership::Copy], Ownership::Owned),
        ),
        "std.os.signal.send" => (
            vec![named("ProcessId"), named("Signal")],
            result(unit(), named("SignalError")),
            vec!["signal", "process"],
            (vec![Ownership::Borrowed, Ownership::Copy], Ownership::Owned),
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
    let Route(_, target) = route;
    let status = Availability::Supported;
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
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
        "std.os.daemon.daemonize" => (
            vec![p(0, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.os.daemon.write_pid_file" => (
            vec![
                p(0, P::Ptr),
                p(1, P::Ptr),
            ],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.os.signal.termination" => (
            Vec::new(),
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.os.signal.cancellation" | "std.os.signal.close" | "std.os.signal.subscribe" => (
            vec![p(0, P::Ptr)],
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            Ownership::Owned,
        ),
        "std.os.signal.raise" => (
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
        "std.os.signal.restore" | "std.os.signal.send" => (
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
        "std.os.signal.receive" => (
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
            abi_variant: format!("std-{FAMILY}-v1"),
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
        abi_key: AbiKey::new(format!("abi:internal:os.daemon.compat.{operation}")),
        owner: AbiOwnerKey::InternalOperation {
            key: InternalOperationKey::new(format!("os.daemon.compat.{operation}")),
        },
        logical_operation: format!("std.os.daemon.compat.{operation}"),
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
    fn every_operation_calls_the_runtime_directly() {
        let contract = catalog_contract();
        assert_eq!(contract.surfaces.len(), 26);
        // The daemon keeps two internal ABIs besides its two public operations.
        assert_eq!(contract.artifact_abis.len(), 28);
        for execution in &contract.execution {
            assert!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                "{}",
                execution.surface_key.as_str()
            );
        }
    }

    #[test]
    fn receiving_a_signal_can_be_cancelled_and_borrows_its_arguments() {
        let receive = platform_signature("std.os.signal.receive");
        assert_eq!(receive.effects.effects, ["signal", "io.async"]);
        assert_eq!(receive.ownership.parameters, [Ownership::Borrowed; 2]);
    }
}
