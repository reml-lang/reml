//! 可変な格納位置を持つ Slot、Buffer、Queue の公開契約。

use super::*;
use crate::stdlib::*;

pub const SLOT_NEW: &str = "std.collections.slot.new";
pub const SLOT_GET: &str = "std.collections.slot.get";
pub use reml_api_ids::SLOT_BORROW;
pub const SLOT_SET: &str = "std.collections.slot.set";
pub const SLOT_SHARE: &str = "std.collections.slot.share";
pub const SLOT_FREEZE: &str = "std.collections.slot.freeze";
pub const BUFFER_NEW: &str = "std.collections.buffer.new";
pub const BUFFER_WITH_CAPACITY: &str = "std.collections.buffer.with_capacity";
pub const BUFFER_GENERATE: &str = "std.collections.buffer.generate";
pub const BUFFER_FROM_ITER: &str = "std.collections.buffer.from_iter";
pub const BUFFER_GET: &str = "std.collections.buffer.get";
pub const BUFFER_READ_AT: &str = "std.collections.buffer.read_at";
pub const BUFFER_MAX_BY_KEY: &str = "std.collections.buffer.max_by_key";
pub use reml_api_ids::BUFFER_BORROW_AT;
pub const BUFFER_SET: &str = "std.collections.buffer.set";
pub const BUFFER_SWAP: &str = "std.collections.buffer.swap";
pub const BUFFER_LEN: &str = "std.collections.buffer.len";
pub const BUFFER_PUSH: &str = "std.collections.buffer.push";
pub const BUFFER_POP: &str = "std.collections.buffer.pop";
pub const BUFFER_RESERVE: &str = "std.collections.buffer.reserve";
pub const BUFFER_SHRINK_TO_FIT: &str = "std.collections.buffer.shrink_to_fit";
pub const BUFFER_SHARE: &str = "std.collections.buffer.share";
pub const BUFFER_FREEZE: &str = "std.collections.buffer.freeze";
pub const BUFFER_VIEW: &str = "std.collections.buffer.view";
pub const QUEUE_NEW: &str = "std.collections.queue.new";
pub const QUEUE_PUSH_BACK: &str = "std.collections.queue.push_back";
pub const QUEUE_POP_FRONT: &str = "std.collections.queue.pop_front";
pub const QUEUE_LEN: &str = "std.collections.queue.len";
pub const READ_VIEW_GET: &str = "std.collections.read_view.get";
pub use reml_api_ids::READ_VIEW_BORROW_AT;
pub const READ_VIEW_LEN: &str = "std.collections.read_view.len";

pub const STORAGE_PROJECTIONS: [&str; 3] = [SLOT_BORROW, BUFFER_BORROW_AT, READ_VIEW_BORROW_AT];

pub fn is_storage_projection(id: reml_api_ids::StdApiId) -> bool {
    STORAGE_PROJECTIONS
        .into_iter()
        .any(|path| reml_api_ids::StdApiId::from_canonical_path(path) == id)
}

const SPEC: &str = "libraries/std/collections/reference.md";
const FRONTEND: &str = "compiler/analysis/src/typeck/driver/expression/assign.rs";
const INTERPRETER: &str = "compiler/interpreter/src/eval/named_operations/collections_storage.rs";
const NATIVE_BUFFER: &str = "runtime/src/buffer_abi.rs";

pub fn catalog_contract() -> StdlibContractV3 {
    let mut catalog = StdlibContractV3::default();
    for (name, namespace) in [
        ("Slot", "std.collections.slot"),
        ("Buffer", "std.collections.buffer"),
        ("Queue", "std.collections.queue"),
        ("ReadView", "std.collections.read_view"),
    ] {
        let key = SurfaceKey::from_category_path(StdlibCategory::Type, name);
        catalog.surfaces.push(SurfaceCatalogEntry {
            key: key.clone(),
            canonical_path: name.into(),
            category: StdlibCategory::Type,
            stability: Stability::Experimental,
            namespace: namespace.into(),
            catalog_family: "collections".into(),
            subfamily: Some("mutable_storage".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters: vec![parameter(None)],
                declaration: TypeDeclarationKind::Opaque {
                    layout_owner: INTERPRETER.into(),
                },
            }),
            specification_owner: SPEC.into(),
        });
        catalog.frontend.push(frontend(key, None, Vec::new()));
    }

    for path in [
        SLOT_NEW,
        SLOT_GET,
        SLOT_SET,
        SLOT_SHARE,
        SLOT_FREEZE,
        BUFFER_NEW,
        BUFFER_WITH_CAPACITY,
        BUFFER_GENERATE,
        BUFFER_FROM_ITER,
        BUFFER_GET,
        BUFFER_READ_AT,
        BUFFER_MAX_BY_KEY,
        BUFFER_SET,
        BUFFER_SWAP,
        BUFFER_LEN,
        BUFFER_PUSH,
        BUFFER_POP,
        BUFFER_RESERVE,
        BUFFER_SHRINK_TO_FIT,
        BUFFER_SHARE,
        BUFFER_FREEZE,
        BUFFER_VIEW,
        QUEUE_NEW,
        QUEUE_PUSH_BACK,
        QUEUE_POP_FRONT,
        QUEUE_LEN,
        READ_VIEW_GET,
        READ_VIEW_LEN,
    ]
    .into_iter()
    .chain(STORAGE_PROJECTIONS)
    {
        let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
        let aliases = match path {
            SLOT_NEW => vec![alias("Slot")],
            BUFFER_NEW => vec![alias("Buffer")],
            BUFFER_GENERATE => vec![alias("Buffer.generate")],
            _ => Vec::new(),
        };
        catalog.surfaces.push(SurfaceCatalogEntry {
            key: key.clone(),
            canonical_path: path.into(),
            category: StdlibCategory::Value,
            stability: Stability::Experimental,
            namespace: path.rsplit_once('.').expect("標準 API の名前空間").0.into(),
            catalog_family: "collections".into(),
            subfamily: Some("mutable_storage".into()),
            aliases: aliases.clone(),
            declaration: SurfaceDeclaration::ValueIdentity,
            specification_owner: SPEC.into(),
        });
        catalog
            .frontend
            .push(frontend(key.clone(), Some(signature(path)), aliases));
        let abi = native_storage_abi(path, &key);
        let abi_key = abi.abi_key.clone();
        catalog.artifact_abis.push(abi);
        let engines = [
            (Engine::Frontend, FRONTEND),
            (Engine::PublicMir, INTERPRETER),
            (Engine::LlvmAot, NATIVE_BUFFER),
        ];
        let available = |source: &str, reason: &str| AvailabilityEvidence {
            status: Availability::Supported,
            reason: reason.into(),
            owner: "可変データ移行".into(),
            evidence: vec![source.into()],
            reopen_condition: "所有権または実行方式が変わる場合".into(),
        };
        catalog.execution.push(ExecutionContractV3 {
            surface_key: key,
            route: ExecutionRouteV3::DirectNative { abi_key },
            availability: AvailabilityContract {
                engines: engines
                    .into_iter()
                    .map(|(engine, source)| EngineAvailability {
                        engine,
                        availability: available(source, "格納操作を提供する"),
                    })
                    .collect(),
                targets: vec![TargetAvailability {
                    target: "arm64-apple-darwin".into(),
                    availability: available(NATIVE_BUFFER, "LLVM AOT の Rust ランタイムで提供する"),
                }],
                required_features: Vec::new(),
            },
            evidence_policy: EvidencePolicy {
                fixtures: vec![INTERPRETER.into(), NATIVE_BUFFER.into()],
                required_engines: vec![Engine::PublicMir, Engine::LlvmAot],
                owner: "可変データ移行".into(),
            },
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: INTERPRETER.into(),
        });
    }
    catalog
}

fn native_storage_abi(path: &str, key: &SurfaceKey) -> ArtifactAbiContractV3 {
    use Ownership::{Borrowed, BorrowedMut, Copy, Owned};

    let value_type = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let value = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: value_type(),
        ownership,
    };
    let index = || AbiParameter {
        name: "index".into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        ownership: Copy,
    };
    let capacity = || AbiParameter {
        name: "capacity".into(),
        ..index()
    };
    let read = || vec![value("handle", Borrowed)];
    let write = || vec![value("handle", BorrowedMut)];
    let mut result = value_type();
    let mut result_ownership = Owned;
    let (operation, parameters) = match path {
        SLOT_NEW => ("slot_new", vec![value("value", Borrowed)]),
        SLOT_GET => ("slot_get", read()),
        SLOT_BORROW => ("slot_borrow", read()),
        SLOT_SET => {
            result = AbiType::Scalar {
                scalar: AbiScalar::Void,
            };
            result_ownership = Copy;
            (
                "slot_set",
                vec![value("handle", BorrowedMut), value("value", Borrowed)],
            )
        }
        SLOT_SHARE => ("slot_share", write()),
        SLOT_FREEZE => ("slot_freeze", read()),
        BUFFER_NEW => ("buffer_new", vec![value("items", Borrowed)]),
        BUFFER_WITH_CAPACITY => ("buffer_with_capacity", vec![capacity()]),
        BUFFER_GENERATE => (
            "buffer_generate",
            vec![
                AbiParameter {
                    name: "count".into(),
                    ..index()
                },
                value("init", Borrowed),
            ],
        ),
        BUFFER_FROM_ITER => ("buffer_from_iter", vec![value("iter", Borrowed)]),
        BUFFER_GET => ("buffer_get", vec![value("handle", Borrowed), index()]),
        BUFFER_READ_AT => ("buffer_read_at", vec![value("handle", Borrowed), index()]),
        BUFFER_MAX_BY_KEY => (
            "buffer_max_by_key",
            vec![value("handle", Borrowed), value("key", Borrowed)],
        ),
        BUFFER_BORROW_AT => ("buffer_borrow_at", vec![value("handle", Borrowed), index()]),
        BUFFER_SET => {
            result = AbiType::Scalar {
                scalar: AbiScalar::Void,
            };
            result_ownership = Copy;
            (
                "buffer_set",
                vec![
                    value("handle", BorrowedMut),
                    index(),
                    value("value", Borrowed),
                ],
            )
        }
        BUFFER_SWAP => {
            result = AbiType::Scalar {
                scalar: AbiScalar::Void,
            };
            result_ownership = Copy;
            (
                "buffer_swap",
                vec![
                    value("handle", BorrowedMut),
                    AbiParameter {
                        name: "first".into(),
                        ..index()
                    },
                    AbiParameter {
                        name: "second".into(),
                        ..index()
                    },
                ],
            )
        }
        BUFFER_LEN => {
            result = index().ty;
            result_ownership = Copy;
            ("buffer_len", read())
        }
        BUFFER_PUSH => {
            result = AbiType::Scalar {
                scalar: AbiScalar::Void,
            };
            result_ownership = Copy;
            (
                "buffer_push",
                vec![value("handle", BorrowedMut), value("value", Owned)],
            )
        }
        BUFFER_POP => ("buffer_pop", write()),
        QUEUE_NEW => ("queue_new", vec![]),
        QUEUE_PUSH_BACK => {
            result = AbiType::Scalar {
                scalar: AbiScalar::Void,
            };
            result_ownership = Copy;
            (
                "queue_push_back",
                vec![value("handle", BorrowedMut), value("value", Owned)],
            )
        }
        QUEUE_POP_FRONT => ("queue_pop_front", write()),
        QUEUE_LEN => {
            result = index().ty;
            result_ownership = Copy;
            ("queue_len", read())
        }
        BUFFER_RESERVE => (
            "buffer_reserve",
            vec![
                value("handle", BorrowedMut),
                AbiParameter {
                    name: "additional".into(),
                    ..index()
                },
            ],
        ),
        BUFFER_SHRINK_TO_FIT => ("buffer_shrink_to_fit", write()),
        BUFFER_SHARE => ("buffer_share", write()),
        BUFFER_FREEZE => ("buffer_freeze", read()),
        BUFFER_VIEW => ("buffer_view", read()),
        READ_VIEW_GET => ("read_view_get", vec![value("handle", Borrowed), index()]),
        READ_VIEW_BORROW_AT => (
            "read_view_borrow_at",
            vec![value("handle", Borrowed), index()],
        ),
        READ_VIEW_LEN => {
            result = index().ty;
            result_ownership = Copy;
            ("read_view_len", read())
        }
        _ => unreachable!("標準の格納操作"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface { key: key.clone() },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "arm64-apple-darwin".into(),
            feature_condition: Vec::new(),
            symbol: if path == BUFFER_NEW {
                "reml_buffer_from_list_checked_v2".into()
            } else {
                format!("reml_{operation}_checked_v1")
            },
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if path == BUFFER_NEW {
                "storage-v2"
            } else {
                "storage-v1"
            }
            .into(),
            source_owner: NATIVE_BUFFER.into(),
            implementation_hook: None,
        }],
        runtime_owner: NATIVE_BUFFER.into(),
        native_owner: NATIVE_BUFFER.into(),
    }
}

fn alias(path: &str) -> SurfaceAlias {
    SurfaceAlias {
        path: path.into(),
        owner: SPEC.into(),
        removal_gate: None,
    }
}

fn parameter(constraint: Option<&str>) -> TypeParameter {
    let constraints = match constraint {
        Some("Immutable") => vec!["Immutable".into(), "Shareable".into()],
        _ => constraint.into_iter().map(str::to_owned).collect(),
    };
    TypeParameter {
        name: "T".into(),
        constraints,
    }
}

fn frontend(
    key: SurfaceKey,
    signature: Option<Signature>,
    aliases: Vec<SurfaceAlias>,
) -> FrontendSemantics {
    let (binding, registration_phase) = match &signature {
        Some(signature) if !signature.type_parameters[0].constraints.is_empty() => (
            FrontendBinding::Custom {
                id: CustomSchemeId::new(signature.id.clone()),
            },
            RegistrationPhase::DependentValue,
        ),
        Some(_) => (
            FrontendBinding::Generated,
            RegistrationPhase::DependentValue,
        ),
        None => (FrontendBinding::None, RegistrationPhase::StdlibType),
    };
    FrontendSemantics {
        surface_key: key,
        signature,
        binding,
        registration_phase,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases,
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: FRONTEND.into(),
    }
}

fn signature(path: &str) -> Signature {
    use Ownership::{Borrowed, BorrowedMut, Copy, Owned};
    let t = || TypeExpr::variable("T");
    let slot = || TypeExpr::named("Slot", vec![t()]);
    let buffer = || TypeExpr::named("Buffer", vec![t()]);
    let queue = || TypeExpr::named("Queue", vec![t()]);
    let collect_result = |value| {
        TypeExpr::named(
            "Result",
            vec![value, TypeExpr::named("CollectError", Vec::new())],
        )
    };
    let view = || TypeExpr::named("ReadView", vec![t()]);
    let index = || TypeExpr::primitive(PrimitiveType::Int);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let (inputs, result, effects, constraint, result_ownership): (_, _, &[_], _, _) = match path {
        SLOT_NEW => (vec![("value", t(), Owned)], slot(), &["mem"], None, Owned),
        SLOT_GET => (
            vec![("slot", slot(), Borrowed)],
            t(),
            &["read", "panic"],
            Some("Copy"),
            Copy,
        ),
        SLOT_BORROW => (
            vec![("slot", slot(), Borrowed)],
            t(),
            &["read", "mem", "panic"],
            None,
            Borrowed,
        ),
        SLOT_SET => (
            vec![("slot", slot(), BorrowedMut), ("value", t(), Owned)],
            unit(),
            &["write", "panic"],
            None,
            Copy,
        ),
        SLOT_SHARE => (
            vec![("slot", slot(), BorrowedMut)],
            slot(),
            &["rc", "panic"],
            None,
            Owned,
        ),
        SLOT_FREEZE => (
            vec![("slot", slot(), Borrowed)],
            t(),
            &["read", "mem", "panic"],
            Some("Immutable"),
            Owned,
        ),
        BUFFER_NEW => (
            vec![("items", TypeExpr::named("List", vec![t()]), Owned)],
            buffer(),
            &["mem"],
            None,
            Owned,
        ),
        BUFFER_WITH_CAPACITY => (
            vec![("capacity", index(), Copy)],
            collect_result(buffer()),
            &["mem"],
            None,
            Owned,
        ),
        BUFFER_GENERATE => (
            vec![
                ("count", index(), Copy),
                (
                    "init",
                    TypeExpr::Function {
                        parameters: vec![index()],
                        result: Box::new(t()),
                        effects: EffectSet::default(),
                    },
                    Borrowed,
                ),
            ],
            collect_result(buffer()),
            &["mem", "panic"],
            None,
            Owned,
        ),
        BUFFER_FROM_ITER => (
            vec![("iter", TypeExpr::named("Iter", vec![t()]), Owned)],
            collect_result(buffer()),
            &["mem", "panic"],
            None,
            Owned,
        ),
        BUFFER_GET => (
            vec![("buffer", buffer(), Borrowed), ("index", index(), Copy)],
            t(),
            &["read", "panic"],
            Some("Copy"),
            Copy,
        ),
        BUFFER_READ_AT => (
            vec![("buffer", buffer(), Borrowed), ("index", index(), Copy)],
            t(),
            &["read", "mem", "panic"],
            Some("Immutable"),
            Owned,
        ),
        BUFFER_MAX_BY_KEY => (
            vec![
                ("buffer", buffer(), Borrowed),
                (
                    "key",
                    TypeExpr::Function {
                        parameters: vec![t()],
                        result: Box::new(TypeExpr::variable("K")),
                        effects: EffectSet::default(),
                    },
                    Borrowed,
                ),
            ],
            TypeExpr::named("Option", vec![t()]),
            &["read", "mem", "panic"],
            Some("Copy"),
            Owned,
        ),
        BUFFER_BORROW_AT => (
            vec![("buffer", buffer(), Borrowed), ("index", index(), Copy)],
            t(),
            &["read", "mem", "panic"],
            None,
            Borrowed,
        ),
        BUFFER_SET => (
            vec![
                ("buffer", buffer(), BorrowedMut),
                ("index", index(), Copy),
                ("value", t(), Owned),
            ],
            unit(),
            &["write", "panic"],
            None,
            Copy,
        ),
        BUFFER_SWAP => (
            vec![
                ("buffer", buffer(), BorrowedMut),
                ("first", index(), Copy),
                ("second", index(), Copy),
            ],
            unit(),
            &["write", "panic"],
            None,
            Copy,
        ),
        BUFFER_LEN => (
            vec![("buffer", buffer(), Borrowed)],
            index(),
            &["read", "panic"],
            None,
            Copy,
        ),
        BUFFER_PUSH => (
            vec![("buffer", buffer(), BorrowedMut), ("value", t(), Owned)],
            unit(),
            &["write", "mem", "panic"],
            None,
            Copy,
        ),
        BUFFER_POP => (
            vec![("buffer", buffer(), BorrowedMut)],
            TypeExpr::named("Option", vec![t()]),
            &["write", "mem", "panic"],
            None,
            Owned,
        ),
        QUEUE_NEW => (vec![], queue(), &["mem", "panic"], None, Owned),
        QUEUE_PUSH_BACK => (
            vec![("queue", queue(), BorrowedMut), ("value", t(), Owned)],
            unit(),
            &["write", "mem", "panic"],
            None,
            Copy,
        ),
        QUEUE_POP_FRONT => (
            vec![("queue", queue(), BorrowedMut)],
            TypeExpr::named("Option", vec![t()]),
            &["write", "mem", "panic"],
            None,
            Owned,
        ),
        QUEUE_LEN => (
            vec![("queue", queue(), Borrowed)],
            index(),
            &["read", "panic"],
            None,
            Copy,
        ),
        BUFFER_RESERVE => (
            vec![
                ("buffer", buffer(), BorrowedMut),
                ("additional", index(), Copy),
            ],
            collect_result(unit()),
            &["write", "mem", "panic"],
            None,
            Owned,
        ),
        BUFFER_SHRINK_TO_FIT => (
            vec![("buffer", buffer(), BorrowedMut)],
            collect_result(unit()),
            &["write", "mem", "panic"],
            None,
            Owned,
        ),
        BUFFER_SHARE => (
            vec![("buffer", buffer(), BorrowedMut)],
            buffer(),
            &["rc", "panic"],
            None,
            Owned,
        ),
        BUFFER_FREEZE => (
            vec![("buffer", buffer(), Borrowed)],
            TypeExpr::named("List", vec![t()]),
            &["read", "mem", "panic"],
            Some("Immutable"),
            Owned,
        ),
        BUFFER_VIEW => (
            vec![("buffer", buffer(), Borrowed)],
            view(),
            &["rc", "panic"],
            None,
            Owned,
        ),
        READ_VIEW_GET => (
            vec![("view", view(), Borrowed), ("index", index(), Copy)],
            t(),
            &["read", "mem", "panic"],
            Some("Immutable"),
            Owned,
        ),
        READ_VIEW_BORROW_AT => (
            vec![("view", view(), Borrowed), ("index", index(), Copy)],
            t(),
            &["read", "mem", "panic"],
            None,
            Borrowed,
        ),
        READ_VIEW_LEN => (
            vec![("view", view(), Borrowed)],
            index(),
            &["read", "panic"],
            None,
            Copy,
        ),
        _ => unreachable!("可変格納位置の既知の API"),
    };
    let ownership = OwnershipContract {
        parameters: inputs.iter().map(|(_, _, ownership)| *ownership).collect(),
        result: result_ownership,
    };
    let mut type_parameters = vec![parameter(constraint)];
    if path == BUFFER_MAX_BY_KEY {
        type_parameters.push(TypeParameter {
            name: "K".into(),
            constraints: vec!["Integer".into()],
        });
    }
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters: inputs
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
        ownership,
    }
}
