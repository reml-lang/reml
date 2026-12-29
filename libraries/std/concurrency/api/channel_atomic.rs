//! Canonical contracts for `std.concurrency.atomic`, `std.concurrency.channel`,
//! `std.concurrency.stream`, and `std.concurrency.sync`, resumed in P50.

use super::*;
use crate::stdlib::*;

const VALUES: &[&str] = &[
    "std.concurrency.atomic.compare_exchange",
    "std.concurrency.atomic.exchange",
    "std.concurrency.atomic.fetch_add",
    "std.concurrency.atomic.fetch_sub",
    "std.concurrency.atomic.load",
    "std.concurrency.atomic.new",
    "std.concurrency.atomic.store",
    "std.concurrency.channel.bounded",
    "std.concurrency.channel.capacity",
    "std.concurrency.channel.close",
    "std.concurrency.channel.is_closed",
    "std.concurrency.channel.receive",
    "std.concurrency.channel.send",
    "std.concurrency.channel.try_receive",
    "std.concurrency.channel.try_send",
    "std.concurrency.stream.buffer",
    "std.concurrency.stream.cancel",
    "std.concurrency.stream.collect",
    "std.concurrency.stream.filter",
    "std.concurrency.stream.from_receiver",
    "std.concurrency.stream.map",
    "std.concurrency.stream.next",
    "std.concurrency.stream.pipe",
    "std.concurrency.sync.acquire",
    "std.concurrency.sync.barrier",
    "std.concurrency.sync.lock",
    "std.concurrency.sync.mutex",
    "std.concurrency.sync.once",
    "std.concurrency.sync.read",
    "std.concurrency.sync.rw_lock",
    "std.concurrency.sync.semaphore",
    "std.concurrency.sync.try_acquire",
    "std.concurrency.sync.try_lock",
    "std.concurrency.sync.try_read",
    "std.concurrency.sync.try_write",
    "std.concurrency.sync.wait",
    "std.concurrency.sync.with_lock",
    "std.concurrency.sync.with_permit",
    "std.concurrency.sync.write",
    "std.concurrency.task.cancel",
    "std.concurrency.task.cancellation",
    "std.concurrency.task.race",
    "std.concurrency.task.race_index",
    "std.concurrency.task.race_cancel_remaining",
    "std.concurrency.task.select",
    "std.concurrency.task.select_cancel_remaining",
    "std.concurrency.task.try_race",
    "std.concurrency.task.first_success",
    "std.concurrency.task.with_deadline",
    "std.concurrency.task.yield_now",
];
const MEMORY_ORDERS: &[&str] = &["Relaxed", "Acquire", "Release", "AcqRel", "SeqCst"];
const STREAM_ORDERINGS: &[&str] = &["Preserve", "Unordered"];
const TRY_RECEIVE_STATES: &[&str] = &["Item", "Pending", "Closed"];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(type_surfaces());
    surfaces.extend(MEMORY_ORDERS.iter().enumerate().map(|(tag, variant)| {
        let path = format!("MemoryOrder::{variant}");
        SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
            canonical_path: path,
            category: StdlibCategory::Constructor,
            stability: Stability::Stable,
            namespace: "std.concurrency.atomic".into(),
            catalog_family: "concurrency".into(),
            subfamily: Some("atomic_channel_p50".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "MemoryOrder"),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
            specification_owner: "libraries/std/concurrency/reference.md".into(),
        }
    }));
    surfaces.extend(STREAM_ORDERINGS.iter().enumerate().map(|(tag, variant)| {
        let path = format!("StreamOrdering::{variant}");
        SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
            canonical_path: path,
            category: StdlibCategory::Constructor,
            stability: Stability::Stable,
            namespace: "std.concurrency.stream".into(),
            catalog_family: "concurrency".into(),
            subfamily: Some("try_channel_stream_p50".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "StreamOrdering"),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
            specification_owner: "libraries/std/concurrency/reference.md".into(),
        }
    }));
    surfaces.extend(TRY_RECEIVE_STATES.iter().enumerate().map(|(tag, variant)| {
        let path = format!("TryReceiveState::{variant}");
        SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
            canonical_path: path,
            category: StdlibCategory::Constructor,
            stability: Stability::Stable,
            namespace: "std.concurrency.channel".into(),
            catalog_family: "concurrency".into(),
            subfamily: Some("try_channel_stream_p50".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "TryReceiveState"),
                parameters: if *variant == "Item" {
                    vec![var("T")]
                } else {
                    Vec::new()
                },
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
            specification_owner: "libraries/std/concurrency/reference.md".into(),
        }
    }));
    let mut frontend = VALUES.iter().map(|path| frontend(path)).collect::<Vec<_>>();
    frontend.extend(
        surfaces
            .iter()
            .filter(|surface| surface.category != StdlibCategory::Value)
            .map(|surface| FrontendSemantics {
                surface_key: surface.key.clone(),
                signature: None,
                binding: FrontendBinding::None,
                registration_phase: if surface.category == StdlibCategory::Type {
                    RegistrationPhase::StdlibType
                } else {
                    RegistrationPhase::Constructor
                },
                depends_on: if let SurfaceDeclaration::Constructor(constructor) =
                    &surface.declaration
                {
                    vec![RegistrationDependency::Surface {
                        key: constructor.owner_type.clone(),
                    }]
                } else {
                    Vec::new()
                },
                produces: Vec::new(),
                aliases: Vec::new(),
                fingerprint_policy: FingerprintPolicy::Exact,
                source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
            }),
    );
    let mut execution = VALUES
        .iter()
        .map(|path| execution(path))
        .collect::<Vec<_>>();
    // アトミック操作は命令になるので、ランタイムの ABI を持たない。
    let mut artifact_abis = VALUES
        .iter()
        .filter(|path| !path.contains(".atomic."))
        .map(|path| abi(path))
        .collect::<Vec<_>>();
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    frontend.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    execution.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    artifact_abis.sort_by(|a, b| a.abi_key.cmp(&b.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path
            .rsplit_once('.')
            .expect("qualified concurrency path")
            .0
            .into(),
        catalog_family: "concurrency".into(),
        subfamily: Some(if path.contains(".task.") {
            "sync_task_p50".into()
        } else if path.contains(".sync.") || path.ends_with(".next") || path.ends_with(".pipe") {
            "stream_sync_p50".into()
        } else if path.contains(".stream.") || path.contains(".try_") {
            "try_channel_stream_p50".into()
        } else {
            "atomic_channel_p50".into()
        }),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/concurrency/reference.md".into(),
    }
}

fn type_surfaces() -> Vec<SurfaceCatalogEntry> {
    let type_surface = |path: &str, parameters: &[&str], declaration| SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.concurrency".into(),
        catalog_family: "concurrency".into(),
        subfamily: Some("atomic_channel_p50".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters.iter().map(|name| tp(name)).collect(),
            declaration,
        }),
        specification_owner: "libraries/std/concurrency/reference.md".into(),
    };
    vec![
        type_surface(
            "Atomic",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "compiler/backend/llvm/src/codegen/c_structs/atomic.rs".into(),
            },
        ),
        type_surface(
            "MemoryOrder",
            &[],
            TypeDeclarationKind::Sum {
                constructors: MEMORY_ORDERS
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("MemoryOrder::{variant}"),
                        )
                    })
                    .collect(),
            },
        ),
        type_surface(
            "Sender",
            &["T"],
            TypeDeclarationKind::Alias {
                target: named("DslSender", vec![var("T")]),
            },
        ),
        type_surface(
            "Receiver",
            &["T"],
            TypeDeclarationKind::Alias {
                target: named("DslReceiver", vec![var("T")]),
            },
        ),
        type_surface(
            "Cancellation",
            &[],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/native/src/intrinsics.c".into(),
            },
        ),
        type_surface(
            "ReceiveError",
            &[],
            TypeDeclarationKind::Alias {
                target: named("AsyncError", vec![]),
            },
        ),
        type_surface(
            "SendError",
            &["T"],
            TypeDeclarationKind::Record {
                fields: vec![
                    RecordField {
                        name: "error".into(),
                        ty: named("AsyncError", vec![]),
                        layout_index: 0,
                    },
                    RecordField {
                        name: "value".into(),
                        ty: var("T"),
                        layout_index: 1,
                    },
                ],
            },
        ),
        type_surface(
            "TryReceiveError",
            &[],
            TypeDeclarationKind::Alias {
                target: named("ReceiveError", vec![]),
            },
        ),
        type_surface(
            "TryReceiveState",
            &["T"],
            TypeDeclarationKind::Sum {
                constructors: TRY_RECEIVE_STATES
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("TryReceiveState::{variant}"),
                        )
                    })
                    .collect(),
            },
        ),
        type_surface(
            "TrySendError",
            &["T"],
            TypeDeclarationKind::Alias {
                target: named("SendError", vec![var("T")]),
            },
        ),
        type_surface(
            "StreamError",
            &[],
            TypeDeclarationKind::Alias {
                target: named("AsyncError", vec![]),
            },
        ),
        type_surface(
            "StreamOrdering",
            &[],
            TypeDeclarationKind::Sum {
                constructors: STREAM_ORDERINGS
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("StreamOrdering::{variant}"),
                        )
                    })
                    .collect(),
            },
        ),
        type_surface(
            "CancelReason",
            &[],
            TypeDeclarationKind::Alias {
                target: named("Option", vec![named("Str", vec![])]),
            },
        ),
        type_surface(
            "Semaphore",
            &[],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "Deadline",
            &[],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "Permit",
            &[],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "LockError",
            &[],
            TypeDeclarationKind::Alias {
                target: named("AsyncError", vec![]),
            },
        ),
        type_surface(
            "Barrier",
            &[],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "Mutex",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "MutexGuard",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "Once",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "RwLock",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "ReadGuard",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
        type_surface(
            "WriteGuard",
            &["T"],
            TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/lib.rs".into(),
            },
        ),
    ]
}

fn frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
            .into(),
    }
}

fn signature(path: &str) -> Signature {
    let t = || var("T");
    let atomic = || named("Atomic", vec![t()]);
    let sender = || named("Sender", vec![t()]);
    let receiver = || named("Receiver", vec![t()]);
    let result = |ok, error| named("Result", vec![ok, error]);
    let lock_result = |ok| result(ok, named("LockError", vec![]));
    let deadline = || named("Option", vec![named("Deadline", vec![])]);
    let instant_result = |owner| lock_result(named("Option", vec![owner]));
    let stream = || named("AsyncStream", vec![t()]);
    let (parameters, output) = match path {
        "std.concurrency.atomic.compare_exchange" => (
            vec![
                atomic(),
                t(),
                t(),
                named("MemoryOrder", vec![]),
                named("MemoryOrder", vec![]),
            ],
            t(),
        ),
        "std.concurrency.atomic.new" => (vec![t()], atomic()),
        "std.concurrency.atomic.store" => (
            vec![atomic(), t(), named("MemoryOrder", vec![])],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        "std.concurrency.atomic.exchange"
        | "std.concurrency.atomic.fetch_add"
        | "std.concurrency.atomic.fetch_sub" => {
            (vec![atomic(), t(), named("MemoryOrder", vec![])], t())
        }
        "std.concurrency.atomic.load" => (vec![atomic(), named("MemoryOrder", vec![])], t()),
        "std.concurrency.channel.bounded" => (
            vec![TypeExpr::primitive(PrimitiveType::Int)],
            named("Tuple", vec![sender(), receiver()]),
        ),
        "std.concurrency.channel.capacity" => {
            (vec![sender()], TypeExpr::primitive(PrimitiveType::Int))
        }
        "std.concurrency.channel.close" => {
            (vec![sender()], TypeExpr::primitive(PrimitiveType::Unit))
        }
        "std.concurrency.channel.is_closed" => {
            (vec![receiver()], TypeExpr::primitive(PrimitiveType::Bool))
        }
        "std.concurrency.channel.receive" => (
            vec![receiver(), named("Cancellation", vec![])],
            result(named("Option", vec![t()]), named("ReceiveError", vec![])),
        ),
        "std.concurrency.channel.send" => (
            vec![sender(), t(), named("Cancellation", vec![])],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("SendError", vec![t()]),
            ),
        ),
        "std.concurrency.channel.try_receive" => (
            vec![receiver()],
            result(
                named("TryReceiveState", vec![t()]),
                named("TryReceiveError", vec![]),
            ),
        ),
        "std.concurrency.channel.try_send" => (
            vec![sender(), t()],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("TrySendError", vec![t()]),
            ),
        ),
        "std.concurrency.stream.buffer" => (
            vec![
                stream(),
                TypeExpr::primitive(PrimitiveType::Int),
                named("StreamOrdering", vec![]),
            ],
            stream(),
        ),
        "std.concurrency.stream.cancel" => (
            vec![stream(), named("CancelReason", vec![])],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        "std.concurrency.stream.collect" => (
            vec![
                stream(),
                TypeExpr::primitive(PrimitiveType::Int),
                named("Cancellation", vec![]),
            ],
            result(named("List", vec![t()]), named("StreamError", vec![])),
        ),
        "std.concurrency.stream.filter" => (
            vec![
                stream(),
                function(vec![t()], TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            stream(),
        ),
        "std.concurrency.stream.from_receiver" => (vec![receiver()], stream()),
        "std.concurrency.stream.map" => (
            vec![stream(), function(vec![t()], var("U"))],
            named("AsyncStream", vec![var("U")]),
        ),
        "std.concurrency.stream.next" => (
            vec![stream(), named("Cancellation", vec![])],
            result(named("Option", vec![t()]), named("StreamError", vec![])),
        ),
        "std.concurrency.stream.pipe" => (
            vec![stream(), sender(), named("Cancellation", vec![])],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("StreamError", vec![]),
            ),
        ),
        "std.concurrency.sync.acquire" => (
            vec![
                named("Semaphore", vec![]),
                TypeExpr::primitive(PrimitiveType::Int),
                named("Option", vec![named("Deadline", vec![])]),
            ],
            result(named("Permit", vec![]), named("LockError", vec![])),
        ),
        "std.concurrency.sync.barrier" => (
            vec![TypeExpr::primitive(PrimitiveType::Int)],
            named("Barrier", vec![]),
        ),
        "std.concurrency.sync.lock" => (
            vec![
                named("Mutex", vec![t()]),
                named("Option", vec![named("Deadline", vec![])]),
            ],
            result(named("MutexGuard", vec![t()]), named("LockError", vec![])),
        ),
        "std.concurrency.sync.mutex" => (vec![t()], named("Mutex", vec![t()])),
        "std.concurrency.sync.once" => (vec![function(vec![], t())], named("Once", vec![t()])),
        "std.concurrency.sync.read" => (
            vec![
                named("RwLock", vec![t()]),
                named("Option", vec![named("Deadline", vec![])]),
            ],
            result(named("ReadGuard", vec![t()]), named("LockError", vec![])),
        ),
        "std.concurrency.sync.rw_lock" => (vec![t()], named("RwLock", vec![t()])),
        "std.concurrency.sync.semaphore" => (
            vec![TypeExpr::primitive(PrimitiveType::Int)],
            result(named("Semaphore", vec![]), named("LockError", vec![])),
        ),
        "std.concurrency.sync.wait" => (
            vec![
                named("Barrier", vec![]),
                named("Option", vec![named("Deadline", vec![])]),
            ],
            result(
                TypeExpr::primitive(PrimitiveType::Int),
                named("LockError", vec![]),
            ),
        ),
        "std.concurrency.sync.write" => (
            vec![
                named("RwLock", vec![t()]),
                named("Option", vec![named("Deadline", vec![])]),
            ],
            result(named("WriteGuard", vec![t()]), named("LockError", vec![])),
        ),
        "std.concurrency.sync.try_acquire" => (
            vec![
                named("Semaphore", vec![]),
                TypeExpr::primitive(PrimitiveType::Int),
            ],
            instant_result(named("Permit", vec![])),
        ),
        "std.concurrency.sync.try_lock" => (
            vec![named("Mutex", vec![t()])],
            instant_result(named("MutexGuard", vec![t()])),
        ),
        "std.concurrency.sync.try_read" => (
            vec![named("RwLock", vec![t()])],
            instant_result(named("ReadGuard", vec![t()])),
        ),
        "std.concurrency.sync.try_write" => (
            vec![named("RwLock", vec![t()])],
            instant_result(named("WriteGuard", vec![t()])),
        ),
        "std.concurrency.sync.with_lock" => (
            vec![
                named("Mutex", vec![t()]),
                deadline(),
                function(vec![named("MutexGuard", vec![t()])], lock_result(var("U"))),
            ],
            lock_result(var("U")),
        ),
        "std.concurrency.sync.with_permit" => (
            vec![
                named("Semaphore", vec![]),
                TypeExpr::primitive(PrimitiveType::Int),
                deadline(),
                function(vec![named("Permit", vec![])], lock_result(t())),
            ],
            lock_result(t()),
        ),
        "std.concurrency.task.cancel" => (
            vec![named("Task", vec![t()]), named("CancelReason", vec![])],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        "std.concurrency.task.cancellation" => (
            vec![named("TaskScope", vec![])],
            named("Cancellation", vec![]),
        ),
        "std.concurrency.task.race" | "std.concurrency.task.first_success" => (
            vec![
                named("List", vec![named("Task", vec![t()])]),
                named("Cancellation", vec![]),
            ],
            result(t(), named("AsyncError", vec![])),
        ),
        "std.concurrency.task.race_index" => (
            vec![
                named("List", vec![named("Task", vec![t()])]),
                named("Cancellation", vec![]),
            ],
            result(
                TypeExpr::primitive(PrimitiveType::Int),
                named("AsyncError", vec![]),
            ),
        ),
        "std.concurrency.task.try_race" => (
            vec![named("List", vec![named("Task", vec![t()])])],
            result(named("Option", vec![t()]), named("AsyncError", vec![])),
        ),
        "std.concurrency.task.race_cancel_remaining" => (
            vec![
                named("List", vec![named("Task", vec![t()])]),
                named("Cancellation", vec![]),
                named("Duration", vec![]),
            ],
            result(t(), named("AsyncError", vec![])),
        ),
        "std.concurrency.task.select" | "std.concurrency.task.select_cancel_remaining" => {
            let mut parameters = vec![named("List", vec![named("Future", vec![t()])])];
            if path.ends_with(".select_cancel_remaining") {
                parameters.push(named("Duration", vec![]));
            }
            let selected = TypeExpr::Tuple {
                elements: vec![TypeExpr::primitive(PrimitiveType::Int), t()],
            };
            (
                parameters,
                named(
                    "Future",
                    vec![result(selected, named("AsyncError", vec![]))],
                ),
            )
        }
        "std.concurrency.task.with_deadline" => (
            vec![
                named("Deadline", vec![]),
                function(
                    vec![named("Cancellation", vec![])],
                    result(t(), named("AsyncError", vec![])),
                ),
            ],
            result(t(), named("AsyncError", vec![])),
        ),
        "std.concurrency.task.yield_now" => (Vec::new(), TypeExpr::primitive(PrimitiveType::Unit)),
        _ => unreachable!("P50 concurrency path"),
    };
    let count = parameters.len();
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: if path.ends_with(".map") || path.ends_with(".with_lock") {
            vec![tp("T"), tp("U")]
        } else if path.ends_with(".barrier")
            || path.ends_with(".semaphore")
            || path.ends_with(".acquire")
            || path.ends_with(".try_acquire")
            || path.ends_with(".wait")
            || path.ends_with(".cancellation")
            || path.ends_with(".yield_now")
        {
            Vec::new()
        } else {
            let mut result = tp("T");
            if path.contains(".atomic.fetch_") {
                result.constraints.push("AtomicInteger".into());
            } else if path.contains(".atomic.") {
                result.constraints.push("AtomicValue".into());
            }
            if matches!(
                path,
                "std.concurrency.task.race"
                    | "std.concurrency.task.race_cancel_remaining"
                    | "std.concurrency.task.try_race"
                    | "std.concurrency.task.first_success"
            ) {
                result.constraints.push("Immutable".into());
                result.constraints.push("Shareable".into());
            }
            vec![result]
        },
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result: output,
        effects: if path.contains(".atomic.")
            || matches!(
                path,
                "std.concurrency.task.select" | "std.concurrency.task.select_cancel_remaining"
            ) {
            EffectSet {
                effects: vec!["mem".into()],
                open_row: None,
            }
        } else if matches!(
            path,
            "std.concurrency.sync.acquire"
                | "std.concurrency.sync.lock"
                | "std.concurrency.sync.read"
                | "std.concurrency.sync.write"
                | "std.concurrency.sync.try_acquire"
                | "std.concurrency.sync.try_lock"
                | "std.concurrency.sync.try_read"
                | "std.concurrency.sync.try_write"
                | "std.concurrency.sync.with_lock"
                | "std.concurrency.sync.with_permit"
                | "std.concurrency.task.try_race"
        ) {
            EffectSet {
                effects: vec!["scheduler".into()],
                open_row: None,
            }
        } else if path.ends_with(".receive")
            || path.ends_with(".send")
            || path.ends_with(".cancel")
            || path.ends_with(".collect")
            || path.ends_with(".next")
            || path.ends_with(".pipe")
            || path.ends_with(".wait")
            || path.ends_with(".race")
            || path.ends_with(".race_index")
            || path.ends_with(".race_cancel_remaining")
            || path.ends_with(".first_success")
            || path.ends_with(".with_deadline")
            || path.ends_with(".yield_now")
        {
            EffectSet {
                effects: vec!["async".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed; count],
            result: Ownership::Owned,
        },
    }
}

fn atomic_execution(path: &str, operation: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: "std.concurrency.atomic".into(),
        evidence: vec!["tools/reml/tests/shared_atomics.rs".into()],
        reopen_condition: "アトミック命令の出力を変える".into(),
    };
    let supported = || evidence(Availability::Supported, "アトミック命令として出力する");
    let unsupported = || evidence(Availability::Unsupported, "LLVM のコード生成を使う");
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(format!("atomic.{}", operation.replace('_', "-"))),
            abi_keys: Vec::new(),
        },
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: supported(),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: supported(),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: unsupported(),
                },
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: supported(),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["tools/reml/tests/shared_atomics.rs".into()],
            required_engines: vec![Engine::LlvmAot],
            owner: "std.concurrency.atomic".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/codegen/c_structs/atomic.rs".into(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    if let Some(operation) = path.strip_prefix("std.concurrency.atomic.") {
        return atomic_execution(path, operation);
    }
    let slice = if path.ends_with(".yield_now") {
        "P50-concurrency-portable-std-multi-layer-gap-004"
    } else if path.ends_with(".rw_lock")
        || path.ends_with(".semaphore")
        || path.ends_with(".wait")
        || path.ends_with(".write")
        || path.contains(".task.")
    {
        "P50-concurrency-portable-std-multi-layer-gap-003"
    } else if path.contains(".sync.") || path.ends_with(".next") || path.ends_with(".pipe") {
        "P50-concurrency-portable-std-multi-layer-gap-005"
    } else if path.contains(".stream.") || path.contains(".try_") {
        "P50-concurrency-portable-std-multi-layer-gap-002"
    } else {
        "P50-concurrency-portable-std-multi-layer-gap-001"
    };
    let supported = |source: &str| AvailabilityEvidence {
        status: Availability::Supported,
        reason: "P50 typed providerと所有権fixtureを確認".into(),
        owner: slice.into(),
        evidence: vec![source.into()],
        reopen_condition: "providerまたはABIが変化する".into(),
    };
    let not_audited = AvailabilityEvidence {
        status: Availability::NotAudited,
        reason: "このsliceでは実行証拠を取得していない".into(),
        owner: slice.into(),
        evidence: Vec::new(),
        reopen_condition: "対象engine/targetの実行fixtureを追加する".into(),
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: supported("compiler/frontend"),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: supported("runtime/src/lib.rs"),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: supported("compiler/backend/llvm/src/builtin_api_routes.rs"),
                },
                EngineAvailability {
                    engine: Engine::Jit,
                    availability: not_audited.clone(),
                },
                EngineAvailability {
                    engine: Engine::Interpreter,
                    availability: not_audited.clone(),
                },
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: not_audited.clone(),
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "native".into(),
                    availability: supported("runtime/src/lib.rs"),
                },
                TargetAvailability {
                    target: "wasm32-wasip2".into(),
                    availability: not_audited,
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                if slice == "P50-concurrency-portable-std-multi-layer-gap-004" {
                    "runtime/native/tests/test_std_concurrency_p50_fifth_contract.c".into()
                } else if slice == "P50-concurrency-portable-std-multi-layer-gap-003" {
                    "runtime/native/tests/test_std_concurrency_p50_fourth_contract.c".into()
                } else if path.contains(".sync.")
                    || path.ends_with(".next")
                    || path.ends_with(".pipe")
                {
                    "runtime/native/tests/test_std_concurrency_p50_third_contract.c".into()
                } else if path.contains(".stream.") || path.contains(".try_") {
                    "runtime/native/tests/test_std_concurrency_p50_second_contract.c".into()
                } else {
                    "runtime/native/tests/test_std_concurrency_p50_first_contract.c".into()
                },
            ],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: slice.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}

fn abi(path: &str) -> ArtifactAbiContractV3 {
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let ptr = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: pointer(),
        ownership,
    };
    let scalar = |name: &str, scalar| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar { scalar },
        ownership: Ownership::Copy,
    };
    let (symbol, parameters, result) = match path {
        "std.concurrency.sync.rw_lock" => (
            "reml_std_concurrency_sync_rw_lock",
            vec![ptr("value", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.sync.semaphore" => (
            "reml_std_concurrency_sync_semaphore",
            vec![scalar("permits", AbiScalar::I64)],
            pointer(),
        ),
        "std.concurrency.sync.wait" => (
            "reml_std_concurrency_sync_wait",
            vec![
                ptr("barrier", Ownership::BorrowedMut),
                ptr("deadline", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.sync.write" => (
            "reml_std_concurrency_sync_write",
            vec![
                ptr("lock", Ownership::BorrowedMut),
                ptr("deadline", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.sync.try_acquire" => (
            "reml_std_concurrency_sync_try_acquire",
            vec![
                ptr("semaphore", Ownership::BorrowedMut),
                scalar("permits", AbiScalar::I64),
            ],
            pointer(),
        ),
        "std.concurrency.sync.try_lock" => (
            "reml_std_concurrency_sync_try_lock",
            vec![ptr("mutex", Ownership::BorrowedMut)],
            pointer(),
        ),
        "std.concurrency.sync.try_read" => (
            "reml_std_concurrency_sync_try_read",
            vec![ptr("lock", Ownership::BorrowedMut)],
            pointer(),
        ),
        "std.concurrency.sync.try_write" => (
            "reml_std_concurrency_sync_try_write",
            vec![ptr("lock", Ownership::BorrowedMut)],
            pointer(),
        ),
        "std.concurrency.sync.with_lock" => (
            "reml_std_concurrency_sync_with_lock",
            vec![
                ptr("mutex", Ownership::BorrowedMut),
                ptr("deadline", Ownership::Borrowed),
                ptr("body", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.sync.with_permit" => (
            "reml_std_concurrency_sync_with_permit",
            vec![
                ptr("semaphore", Ownership::BorrowedMut),
                scalar("permits", AbiScalar::I64),
                ptr("deadline", Ownership::Borrowed),
                ptr("body", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.cancel" => (
            "reml_std_concurrency_task_cancel",
            vec![
                ptr("task", Ownership::BorrowedMut),
                ptr("reason", Ownership::Borrowed),
            ],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
        ),
        "std.concurrency.task.cancellation" => (
            "reml_std_concurrency_task_cancellation",
            vec![ptr("scope", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.task.race" => (
            "reml_std_concurrency_task_race",
            vec![
                ptr("tasks", Ownership::Borrowed),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.race_index" => (
            "reml_std_concurrency_task_race_index_v1",
            vec![
                ptr("tasks", Ownership::Borrowed),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.try_race" => (
            "reml_std_concurrency_task_try_race",
            vec![ptr("tasks", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.task.race_cancel_remaining" => (
            "reml_std_concurrency_task_race_cancel_remaining",
            vec![
                ptr("tasks", Ownership::Borrowed),
                ptr("cancellation", Ownership::Borrowed),
                ptr("cleanup_timeout", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.select" => (
            "reml_std_concurrency_task_select",
            vec![ptr("futures", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.task.select_cancel_remaining" => (
            "reml_std_concurrency_task_select_cancel_remaining",
            vec![
                ptr("futures", Ownership::Borrowed),
                ptr("cleanup_timeout", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.first_success" => (
            "reml_std_concurrency_task_first_success",
            vec![
                ptr("tasks", Ownership::Borrowed),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.with_deadline" => (
            "reml_std_concurrency_task_with_deadline",
            vec![
                ptr("deadline", Ownership::Borrowed),
                ptr("run", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.task.yield_now" => (
            "reml_std_concurrency_task_yield_now",
            Vec::new(),
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
        ),
        "std.concurrency.channel.bounded" => (
            "reml_std_concurrency_channel_bounded",
            vec![scalar("capacity", AbiScalar::I64)],
            pointer(),
        ),
        "std.concurrency.channel.capacity" => (
            "reml_std_concurrency_channel_capacity",
            vec![ptr("sender", Ownership::Borrowed)],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
        ),
        "std.concurrency.channel.close" => (
            "reml_std_concurrency_channel_close",
            vec![ptr("sender", Ownership::Borrowed)],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
        ),
        "std.concurrency.channel.is_closed" => (
            "reml_std_concurrency_channel_is_closed",
            vec![ptr("receiver", Ownership::Borrowed)],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
        ),
        "std.concurrency.channel.receive" => (
            "reml_std_concurrency_channel_receive",
            vec![
                ptr("receiver", Ownership::BorrowedMut),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.channel.send" => (
            "reml_std_concurrency_channel_send",
            vec![
                ptr("sender", Ownership::BorrowedMut),
                ptr("value", Ownership::Borrowed),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.channel.try_receive" => (
            "reml_std_concurrency_channel_try_receive",
            vec![ptr("receiver", Ownership::BorrowedMut)],
            pointer(),
        ),
        "std.concurrency.channel.try_send" => (
            "reml_std_concurrency_channel_try_send",
            vec![
                ptr("sender", Ownership::BorrowedMut),
                ptr("value", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.stream.buffer" => (
            "reml_std_concurrency_stream_buffer",
            vec![
                ptr("stream", Ownership::Borrowed),
                scalar("capacity", AbiScalar::I64),
                ptr("ordering", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.stream.cancel" => (
            "reml_std_concurrency_stream_cancel",
            vec![
                ptr("stream", Ownership::BorrowedMut),
                ptr("reason", Ownership::Borrowed),
            ],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
        ),
        "std.concurrency.stream.collect" => (
            "reml_std_concurrency_stream_collect",
            vec![
                ptr("stream", Ownership::BorrowedMut),
                scalar("limit", AbiScalar::I64),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.stream.filter" => (
            "reml_std_concurrency_stream_filter",
            vec![
                ptr("stream", Ownership::Borrowed),
                ptr("predicate", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.stream.from_receiver" => (
            "reml_std_concurrency_stream_from_receiver",
            vec![ptr("receiver", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.stream.map" => (
            "reml_std_concurrency_stream_map",
            vec![
                ptr("stream", Ownership::Borrowed),
                ptr("transform", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.stream.next" => (
            "reml_std_concurrency_stream_next",
            vec![
                ptr("stream", Ownership::BorrowedMut),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.stream.pipe" => (
            "reml_std_concurrency_stream_pipe",
            vec![
                ptr("stream", Ownership::BorrowedMut),
                ptr("sender", Ownership::BorrowedMut),
                ptr("cancellation", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.sync.acquire" => (
            "reml_std_concurrency_sync_acquire",
            vec![
                ptr("semaphore", Ownership::BorrowedMut),
                scalar("permits", AbiScalar::I64),
                ptr("deadline", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.sync.barrier" => (
            "reml_std_concurrency_sync_barrier",
            vec![scalar("parties", AbiScalar::I64)],
            pointer(),
        ),
        "std.concurrency.sync.lock" => (
            "reml_std_concurrency_sync_lock",
            vec![
                ptr("mutex", Ownership::BorrowedMut),
                ptr("deadline", Ownership::Borrowed),
            ],
            pointer(),
        ),
        "std.concurrency.sync.mutex" => (
            "reml_std_concurrency_sync_mutex",
            vec![ptr("value", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.sync.once" => (
            "reml_std_concurrency_sync_once",
            vec![ptr("init", Ownership::Borrowed)],
            pointer(),
        ),
        "std.concurrency.sync.read" => (
            "reml_std_concurrency_sync_read",
            vec![
                ptr("lock", Ownership::BorrowedMut),
                ptr("deadline", Ownership::Borrowed),
            ],
            pointer(),
        ),
        _ => unreachable!("P50 concurrency ABI"),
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
            abi_variant: if path.ends_with(".rw_lock")
                || path.ends_with(".semaphore")
                || path.ends_with(".wait")
                || path.ends_with(".write")
                || path.contains(".task.")
            {
                "concurrency-p50-v4".into()
            } else if path.contains(".sync.") || path.ends_with(".next") || path.ends_with(".pipe")
            {
                "concurrency-p50-v3".into()
            } else if path.contains(".stream.") || path.contains(".try_") {
                "concurrency-p50-v2".into()
            } else {
                "concurrency-p50-v1".into()
            },
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/lib.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}
fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
}
fn function(parameters: Vec<TypeExpr>, result: TypeExpr) -> TypeExpr {
    TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    }
}
fn tp(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrency_slices_have_43_direct_native_values_and_7_atomic_operations() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 84);
        assert_eq!(contract.execution.len(), 50);
        assert_eq!(contract.artifact_abis.len(), 43);
        let direct = contract
            .execution
            .iter()
            .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }));
        assert_eq!(direct.count(), 43);
    }
}
