//! Source for the high-level `std.interop.ffi` and `std.interop.resource` contracts.

use super::*;
use crate::stdlib::*;

const VALUES: &[&str] = &[
    "std.interop.ffi.arena",
    "std.interop.ffi.bind_verified",
    "std.interop.ffi.call",
    "std.interop.ffi.call_verified",
    "std.interop.ffi.close",
    "std.interop.ffi.load",
    "std.interop.ffi.marshal",
    "std.interop.ffi.symbol",
    "std.interop.ffi.unmarshal",
    "std.interop.resource.borrow",
    "std.interop.resource.close",
    "std.interop.resource.is_closed",
    "std.interop.resource.limit",
    "std.interop.resource.owned",
    "std.interop.resource.transfer",
];

const TYPES: &[(&str, &[&str], bool)] = &[
    ("std.interop.ffi.DynamicLibrary", &[], false),
    ("std.interop.ffi.ForeignArena", &[], false),
    ("std.interop.ffi.ForeignFunction", &["Args", "Ret"], false),
    ("std.interop.ffi.ForeignLayout", &[], true),
    ("std.interop.ffi.ForeignValue", &["T"], false),
    (
        "std.interop.ffi.VerifiedForeignFunction",
        &["Args", "Ret"],
        false,
    ),
    ("std.interop.resource.BorrowedHandle", &["T"], false),
    ("std.interop.resource.OwnedHandle", &["T"], false),
];

pub const LAUNCH_ROUTES: &[(&str, &str)] = &[
    (
        "std.interop.ffi.bind_verified",
        "reml_std_interop_ffi_bind_verified_v1",
    ),
    (
        "std.interop.ffi.call_verified",
        "reml_std_interop_ffi_call_verified_v1",
    ),
    ("std.interop.ffi.call", "reml_std_interop_ffi_call_v2"),
    ("std.interop.ffi.close", "reml_std_interop_ffi_close_v2"),
    ("std.interop.ffi.load", "reml_std_interop_ffi_load_v2"),
    ("std.interop.ffi.symbol", "reml_std_interop_ffi_symbol_v2"),
    (
        "std.interop.c.bind_library",
        "reml_std_interop_c_bind_library_v2",
    ),
    ("std.interop.c.call_ffi", "reml_std_interop_c_call_ffi_v2"),
    (
        "std.interop.c.call_with_capability",
        "reml_std_interop_c_call_with_capability_v2",
    ),
    (
        "std.interop.c.get_function",
        "reml_std_interop_c_get_function_v2",
    ),
    (
        "std.interop.c.dsl.bind_library",
        "reml_std_interop_c_dsl_bind_library_v2",
    ),
    (
        "std.interop.c.dsl.bind_verified",
        "reml_std_interop_c_dsl_bind_verified_v1",
    ),
    (
        "std.interop.c.dsl.ffi_library.bind_fn",
        "reml_std_interop_c_dsl_bind_fn_v2",
    ),
    ("std.interop.c.dsl.wrap", "reml_std_interop_c_dsl_wrap_v2"),
];

pub(super) const NATIVE_FFI_OWNER: &str = "runtime/src/stdlib/interop/native_ffi.rs";

pub(super) fn launch_symbol(path: &str) -> Option<&'static str> {
    LAUNCH_ROUTES
        .iter()
        .find_map(|(api, symbol)| (*api == path).then_some(*symbol))
}

pub(super) fn launch_parameter() -> AbiParameter {
    AbiParameter {
        name: "launch_id".into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::U64,
        },
        ownership: Ownership::Copy,
    }
}

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = TYPES
        .iter()
        .map(|(path, parameters, is_trait)| type_surface(path, parameters, *is_trait))
        .collect::<Vec<_>>();
    surfaces.push(library_options_surface());
    surfaces.push(library_options_local_surface());
    surfaces.push(foreign_ptr_surface());
    surfaces.push(resource_limit_surface());
    surfaces.push(ownership_target_surface());
    surfaces.push(ownership_target_native_host_surface());
    surfaces.push(type_surface(
        "std.interop.resource.TransferredHandle",
        &["T"],
        false,
    ));
    surfaces.extend(VALUES.iter().map(|path| value_surface(path)));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value {
                FrontendBinding::Custom {
                    id: CustomSchemeId(format!(
                        "std.interop-platform.family-schemes-v1:{}",
                        surface.canonical_path
                    )),
                }
            } else {
                FrontendBinding::None
            },
            registration_phase: if surface.category == StdlibCategory::Value {
                RegistrationPhase::DependentValue
            } else {
                RegistrationPhase::StdlibType
            },
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: surface.aliases.clone(),
            fingerprint_policy: if surface.category == StdlibCategory::Value {
                FingerprintPolicy::CustomScheme
            } else {
                FingerprintPolicy::Exact
            },
            source_owner: "libraries/std/interop/api/platform.rs".into(),
        })
        .collect();
    let execution = VALUES.iter().map(direct_execution).collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis: VALUES.iter().map(|path| direct_abi(path)).collect(),
    }
}

fn foreign_ptr_surface() -> SurfaceCatalogEntry {
    // The runtime validates the raw address, layout, and release trampoline together.
    // The canonical surface is an opaque owner. Undeclared `Layout` and `FnPtr`
    // stay out of public fields so callers cannot fabricate descriptors.
    type_surface("std.interop.c.memory.ForeignPtr", &["T"], false)
}

fn resource_limit_surface() -> SurfaceCatalogEntry {
    type_surface_with_declaration(
        "std.interop.resource.ResourceLimit",
        &[],
        TypeDeclarationKind::Record {
            fields: vec![
                RecordField {
                    name: "max_active_borrows".into(),
                    ty: TypeExpr::named("USize", Vec::new()),
                    layout_index: 0,
                },
                RecordField {
                    name: "allow_transfer".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Bool),
                    layout_index: 1,
                },
            ],
        },
    )
}

fn ownership_target_surface() -> SurfaceCatalogEntry {
    type_surface_with_declaration(
        "std.interop.resource.OwnershipTarget",
        &[],
        TypeDeclarationKind::Sum {
            constructors: vec![SurfaceKey::from_category_path(
                StdlibCategory::Constructor,
                "std.interop.resource.OwnershipTarget::NativeHost",
            )],
        },
    )
}

fn ownership_target_native_host_surface() -> SurfaceCatalogEntry {
    let path = "std.interop.resource.OwnershipTarget::NativeHost";
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Experimental,
        namespace: "std.interop.resource".into(),
        catalog_family: "interop-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(
                StdlibCategory::Type,
                "std.interop.resource.OwnershipTarget",
            ),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(0),
        }),
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

fn type_surface_with_declaration(
    path: &str,
    parameters: &[&str],
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    let mut surface = type_surface(path, parameters, false);
    surface.declaration = SurfaceDeclaration::Type(TypeDeclaration {
        type_parameters: parameters
            .iter()
            .map(|name| TypeParameter {
                name: (*name).into(),
                constraints: Vec::new(),
            })
            .collect(),
        declaration,
    });
    surface
}

fn type_surface(path: &str, parameters: &[&str], is_trait: bool) -> SurfaceCatalogEntry {
    let declaration = if is_trait {
        TypeDeclarationKind::Trait {
            associated_types: Vec::new(),
            methods: Vec::new(),
        }
    } else {
        TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/ffi/platform.rs".into(),
        }
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: path
            .rsplit_once('.')
            .expect("qualified interop type")
            .0
            .into(),
        catalog_family: "interop-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            declaration,
        }),
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

fn library_options_surface() -> SurfaceCatalogEntry {
    let path = "std.interop.ffi.LibraryOptions";
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: "std.interop.ffi".into(),
        catalog_family: "interop-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Sum {
                constructors: vec![SurfaceKey::from_category_path(
                    StdlibCategory::Constructor,
                    "std.interop.ffi.LibraryOptions::Local",
                )],
            },
        }),
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

fn library_options_local_surface() -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(
            StdlibCategory::Constructor,
            "std.interop.ffi.LibraryOptions::Local",
        ),
        canonical_path: "std.interop.ffi.LibraryOptions::Local".into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Experimental,
        namespace: "std.interop.ffi".into(),
        catalog_family: "interop-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(
                StdlibCategory::Type,
                "std.interop.ffi.LibraryOptions",
            ),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(0),
        }),
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: path.rsplit_once('.').expect("interop value").0.into(),
        catalog_family: "interop-platform".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/interop/reference.md".into(),
    }
}

fn signature(path: &str) -> Signature {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let applied = |path: &str, arguments| TypeExpr::named(path, arguments);
    let var = TypeExpr::variable;
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let ffi_error = named("std.interop.c.FfiError");
    let result = |ok| applied("Result", vec![ok, ffi_error.clone()]);
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let verified_function = || {
        applied(
            "std.interop.ffi.VerifiedForeignFunction",
            vec![float(), float()],
        )
    };
    let (type_parameters, parameters, output, ownership, output_ownership, effects) = match path {
        "std.interop.ffi.bind_verified" => (
            vec![],
            vec![parameter("name", named("Str"))],
            result(verified_function()),
            vec![Ownership::Borrowed],
            Ownership::Owned,
            vec!["ffi"],
        ),
        "std.interop.ffi.call_verified" => (
            vec![],
            vec![
                parameter("function", verified_function()),
                parameter("arguments", float()),
            ],
            result(float()),
            vec![Ownership::Borrowed; 2],
            Ownership::Owned,
            vec!["ffi"],
        ),
        "std.interop.ffi.arena" => (
            vec![],
            vec![parameter("limit", named("USize"))],
            result(named("std.interop.ffi.ForeignArena")),
            vec![Ownership::Copy],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.ffi.load" => (
            vec![],
            vec![
                parameter("path", named("Path")),
                parameter("options", named("std.interop.ffi.LibraryOptions")),
            ],
            result(named("std.interop.ffi.DynamicLibrary")),
            vec![Ownership::Borrowed, Ownership::Copy],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.ffi.close" => (
            vec![],
            vec![parameter(
                "library",
                named("std.interop.ffi.DynamicLibrary"),
            )],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Owned],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.ffi.symbol" => (
            vec![tp("Args", &[]), tp("Ret", &[])],
            vec![
                parameter("library", named("std.interop.ffi.DynamicLibrary")),
                parameter("name", named("Text")),
            ],
            result(applied(
                "std.interop.ffi.ForeignFunction",
                vec![var("Args"), var("Ret")],
            )),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.ffi.call" => (
            vec![tp("Args", &[]), tp("Ret", &[])],
            vec![
                parameter(
                    "function",
                    applied(
                        "std.interop.ffi.ForeignFunction",
                        vec![var("Args"), var("Ret")],
                    ),
                ),
                parameter("arguments", var("Args")),
            ],
            result(var("Ret")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.ffi.marshal" => (
            vec![tp("T", &["std.interop.ffi.ForeignLayout"])],
            vec![
                parameter("value", var("T")),
                parameter("arena", named("std.interop.ffi.ForeignArena")),
            ],
            result(applied("std.interop.ffi.ForeignValue", vec![var("T")])),
            vec![Ownership::Borrowed, Ownership::BorrowedMut],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.ffi.unmarshal" => (
            vec![tp("T", &["std.interop.ffi.ForeignLayout"])],
            vec![parameter(
                "value",
                applied("std.interop.ffi.ForeignValue", vec![var("T")]),
            )],
            result(var("T")),
            vec![Ownership::Borrowed],
            Ownership::Owned,
            vec!["ffi", "unsafe"],
        ),
        "std.interop.resource.borrow" => (
            vec![tp("T", &[]), tp("U", &[])],
            vec![
                parameter(
                    "handle",
                    applied("std.interop.resource.OwnedHandle", vec![var("T")]),
                ),
                parameter(
                    "use",
                    TypeExpr::Function {
                        parameters: vec![applied(
                            "std.interop.resource.BorrowedHandle",
                            vec![var("T")],
                        )],
                        result: Box::new(result(var("U"))),
                        effects: EffectSet {
                            effects: Vec::new(),
                            open_row: None,
                        },
                    },
                ),
            ],
            result(var("U")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            Ownership::Owned,
            vec!["ffi"],
        ),
        "std.interop.resource.close" => (
            vec![tp("T", &[])],
            vec![parameter(
                "handle",
                applied("std.interop.resource.OwnedHandle", vec![var("T")]),
            )],
            result(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Owned],
            Ownership::Owned,
            vec!["ffi"],
        ),
        "std.interop.resource.is_closed" => (
            vec![tp("T", &[])],
            vec![parameter(
                "handle",
                applied("std.interop.resource.OwnedHandle", vec![var("T")]),
            )],
            TypeExpr::primitive(PrimitiveType::Bool),
            vec![Ownership::Borrowed],
            Ownership::Copy,
            vec![],
        ),
        "std.interop.resource.limit" => (
            vec![tp("T", &[])],
            vec![
                parameter(
                    "handle",
                    applied("std.interop.resource.OwnedHandle", vec![var("T")]),
                ),
                parameter("policy", named("std.interop.resource.ResourceLimit")),
            ],
            applied("std.interop.resource.OwnedHandle", vec![var("T")]),
            vec![Ownership::Owned, Ownership::Borrowed],
            Ownership::Owned,
            vec![],
        ),
        "std.interop.resource.owned" => {
            let foreign_ptr = applied("std.interop.c.memory.ForeignPtr", vec![var("T")]);
            let release = TypeExpr::Function {
                parameters: vec![foreign_ptr.clone()],
                result: Box::new(TypeExpr::primitive(PrimitiveType::Unit)),
                effects: EffectSet {
                    effects: vec!["unsafe".into()],
                    open_row: None,
                },
            };
            (
                vec![tp("T", &[])],
                vec![
                    parameter("raw", foreign_ptr.clone()),
                    parameter("release", release),
                ],
                applied(
                    "Result",
                    vec![
                        applied("std.interop.resource.OwnedHandle", vec![var("T")]),
                        TypeExpr::Tuple {
                            elements: vec![foreign_ptr, ffi_error.clone()],
                        },
                    ],
                ),
                vec![Ownership::Owned, Ownership::Borrowed],
                Ownership::Owned,
                vec!["unsafe"],
            )
        }
        "std.interop.resource.transfer" => (
            vec![tp("T", &[])],
            vec![
                parameter(
                    "handle",
                    applied("std.interop.resource.OwnedHandle", vec![var("T")]),
                ),
                parameter("target", named("std.interop.resource.OwnershipTarget")),
            ],
            applied(
                "Result",
                vec![
                    applied("std.interop.resource.TransferredHandle", vec![var("T")]),
                    TypeExpr::Tuple {
                        elements: vec![
                            applied("std.interop.resource.OwnedHandle", vec![var("T")]),
                            ffi_error.clone(),
                        ],
                    },
                ],
            ),
            vec![Ownership::Owned, Ownership::Borrowed],
            Ownership::Owned,
            vec!["ffi"],
        ),
        _ => unreachable!("fixed interop-platform value"),
    };
    Signature {
        id: format!("p50-interop-platform-v1:{path}"),
        type_parameters,
        ownership: OwnershipContract {
            parameters: ownership,
            result: output_ownership,
        },
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
    }
}

fn tp(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
    }
}

fn supported(path: &str, owner: &str, evidence: &str) -> AvailabilityEvidence {
    let (reason, reopen_condition) = match path {
        "std.interop.ffi.bind_verified" | "std.interop.ffi.call_verified" => (
            "検証済みの標準Cシンボルと起動時のc-ffi付与を照合",
            "対象ABIまたは確認済みのシステムライブラリが変化する",
        ),
        "std.interop.ffi.arena" => (
            "有限budgetを保持するnative arena ownerを確認",
            "arena ABIまたはbudget semanticsが変化する",
        ),
        "std.interop.ffi.load" => (
            "Local optionを検証して共有native loader ownerを生成する",
            "loader optionまたはnative loader ABIが変化する",
        ),
        "std.interop.ffi.close" => (
            "原子的な論理closeとloader ownerのlast-drop解放を確認",
            "closeまたはloader lease semanticsが変化する",
        ),
        "std.interop.ffi.symbol" => (
            "型付きlayout identityとloader leaseを保持するnative function ownerを確認",
            "symbol解決またはtyped function lease ABIが変化する",
        ),
        "std.interop.ffi.call" => (
            "保持済みlayoutを照合してnative functionを呼ぶtyped providerを確認",
            "typed call carrierまたは対応signature集合が変化する",
        ),
        "std.interop.ffi.marshal" => (
            "layout検証後にarena budgetへcommitしvalue leaseを生成する",
            "arena reservationまたはmarshal carrier ABIが変化する",
        ),
        "std.interop.ffi.unmarshal" => (
            "保持済みarena leaseとlayout identityを検証して値を復元する",
            "unmarshal layoutまたはvalue lease ABIが変化する",
        ),
        "std.interop.resource.borrow" => (
            "共有resource registry上でcallback scope世代を発行し全return経路で失効させる",
            "resource registryまたはborrow generation ABIが変化する",
        ),
        "std.interop.resource.close" => (
            "共有resource registryをclosingへ遷移させrelease callbackをexactly-onceで実行する",
            "resource closeまたはdeferred release semanticsが変化する",
        ),
        "std.interop.resource.is_closed" => (
            "resource registryのclosing/closed/transferred状態を借用観測する",
            "resource state machineが変化する",
        ),
        "std.interop.resource.limit" => (
            "borrow上限とtransfer許可policyを同じunique ownerへ設定する",
            "resource limit policyが変化する",
        ),
        "std.interop.resource.owned" => (
            "foreign pointerとunsafe release callbackを一つのexactly-once ownerへ登録する",
            "foreign pointerまたはrelease callback ABIが変化する",
        ),
        "std.interop.resource.transfer" => (
            "検証成功時だけnative host tokenへowner責任をcommitする",
            "ownership targetまたはconditional consume semanticsが変化する",
        ),
        _ => unreachable!("direct interop-platform surface"),
    };
    AvailabilityEvidence {
        status: Availability::Supported,
        reason: reason.into(),
        owner: owner.into(),
        evidence: vec![evidence.into()],
        reopen_condition: reopen_condition.into(),
    }
}

fn direct_execution(path: &&str) -> ExecutionContractV3 {
    let owner =
        if path.starts_with("std.interop.resource.") && *path != "std.interop.resource.borrow" {
            "P50-interop-platform-portable-std-multi-layer-gap-002"
        } else {
            "P50-interop-platform-portable-std-multi-layer-gap-003"
        };
    let native_source = "runtime/native/src/std_interop_platform_exports.c";
    let authoring_fixture = match *path {
        "std.interop.ffi.arena" => {
            "tests/examples/runtime_smoke/authoring-interop-platform-arena-aot-smoke.reml"
        }
        "std.interop.ffi.symbol" | "std.interop.ffi.call" => {
            "tests/examples/runtime_smoke/authoring-interop-platform-symbol-call-aot-smoke.reml"
        }
        "std.interop.ffi.marshal" | "std.interop.ffi.unmarshal" => {
            "tests/examples/runtime_smoke/authoring-interop-platform-marshal-unmarshal-aot-smoke.reml"
        }
        "std.interop.resource.borrow" => {
            "tests/examples/runtime_smoke/authoring-interop-platform-resource-borrow-aot-smoke.reml"
        }
        "std.interop.resource.close"
        | "std.interop.resource.is_closed"
        | "std.interop.resource.limit"
        | "std.interop.resource.owned"
        | "std.interop.resource.transfer" => {
            "tests/examples/runtime_smoke/authoring-interop-platform-resource-lifecycle-aot-smoke.reml"
        }
        _ => "tests/examples/runtime_smoke/authoring-interop-platform-load-close-aot-smoke.reml",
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
                    availability: supported(
                        path,
                        owner,
                        "libraries/std/interop/api/platform.rs",
                    ),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: supported(path, owner, "runtime/src/ffi/platform.rs"),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: supported(path, owner, native_source),
                },
                EngineAvailability {
                    engine: Engine::Wasm,
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "Wasm targetではnative high-level interop provider ABIを公開しない"
                            .into(),
                        owner: owner.into(),
                        evidence: vec![
                            "libraries/std/interop/api/platform.rs".into(),
                        ],
                        reopen_condition: "Wasm向けforeign memory providerを設計・監査する".into(),
                    },
                },
            ],
            targets: vec![
                TargetAvailability {
                    target: "native".into(),
                    availability: supported(path, owner, native_source),
                },
                TargetAvailability {
                    target: "wasm32-wasip2".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Unsupported,
                        reason: "native-dynamic-ffi featureを持たないためfail-close".into(),
                        owner: owner.into(),
                        evidence: vec![
                            "libraries/std/interop/api/platform.rs".into(),
                        ],
                        reopen_condition: "Wasm向けforeign memory providerを設計・監査する".into(),
                    },
                },
            ],
            required_features: vec!["native-dynamic-ffi".into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                "runtime/native/tests/test_std_interop_c_dsl.c".into(),
                "runtime/src/ffi/platform.rs".into(),
                "tools/reml/tests/stdlib_interop_platform_arena.rs".into(),
                authoring_fixture.into(),
            ],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: owner.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}

fn direct_abi(path: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let (mut parameters, previous_symbol) = match path {
        "std.interop.ffi.bind_verified" => (vec![pointer("name", Ownership::Borrowed)], ""),
        "std.interop.ffi.call_verified" => (
            vec![
                pointer("function", Ownership::Borrowed),
                pointer("arguments", Ownership::Borrowed),
            ],
            "",
        ),
        "std.interop.ffi.arena" => (
            vec![AbiParameter {
                name: "limit".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::Usize,
                },
                ownership: Ownership::Copy,
            }],
            "reml_std_interop_ffi_arena_v1",
        ),
        "std.interop.ffi.load" => (
            vec![
                pointer("path", Ownership::Borrowed),
                pointer("options", Ownership::Copy),
            ],
            "reml_std_interop_ffi_load_v1",
        ),
        "std.interop.ffi.close" => (
            vec![pointer("library", Ownership::Owned)],
            "reml_std_interop_ffi_close_v1",
        ),
        "std.interop.ffi.symbol" => (
            vec![
                pointer("library", Ownership::Borrowed),
                pointer("name", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_ffi_symbol_v1",
        ),
        "std.interop.ffi.call" => (
            vec![
                pointer("function", Ownership::Borrowed),
                pointer("arguments", Ownership::Borrowed),
            ],
            "reml_std_interop_ffi_call_v1",
        ),
        "std.interop.ffi.marshal" => (
            vec![
                pointer("value", Ownership::Borrowed),
                pointer("arena", Ownership::BorrowedMut),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_ffi_marshal_v1",
        ),
        "std.interop.ffi.unmarshal" => (
            vec![
                pointer("value", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_ffi_unmarshal_v1",
        ),
        "std.interop.resource.borrow" => (
            vec![
                pointer("handle", Ownership::Borrowed),
                pointer("use", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_resource_borrow_v1",
        ),
        "std.interop.resource.close" => (
            vec![
                pointer("handle", Ownership::Owned),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_resource_close_v1",
        ),
        "std.interop.resource.is_closed" => (
            vec![
                pointer("handle", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_resource_is_closed_v1",
        ),
        "std.interop.resource.limit" => (
            vec![
                pointer("handle", Ownership::Owned),
                pointer("policy", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_resource_limit_v1",
        ),
        "std.interop.resource.owned" => (
            vec![
                pointer("raw", Ownership::Owned),
                pointer("release", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_resource_owned_v1",
        ),
        "std.interop.resource.transfer" => (
            vec![
                pointer("handle", Ownership::Owned),
                pointer("target", Ownership::Borrowed),
                pointer("layouts", Ownership::Borrowed),
            ],
            "reml_std_interop_resource_transfer_v1",
        ),
        _ => unreachable!("direct interop-platform ABI"),
    };
    let (symbol, artifact, strength, source_owner, abi_variant) = match launch_symbol(path) {
        Some(symbol) => {
            parameters.push(launch_parameter());
            (
                symbol,
                ArtifactKind::RustStaticlib,
                ArtifactProviderStrength::StrongRust,
                NATIVE_FFI_OWNER,
                "std-interop-platform-launch-v1",
            )
        }
        None => (
            previous_symbol,
            ArtifactKind::NativeArchive,
            ArtifactProviderStrength::StrongC,
            "runtime/native/src/std_interop_platform_exports.c",
            "std-interop-platform-v1",
        ),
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
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact,
            target: "native".into(),
            feature_condition: vec!["native-dynamic-ffi".into()],
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength,
            abi_variant: abi_variant.into(),
            source_owner: source_owner.into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/ffi/platform.rs".into(),
        native_owner: "runtime/native/src/std_interop_platform_exports.c".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_level_interop_contract_has_closed_types_and_direct_routes() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("interop-platform contract");
        assert_eq!(contract.surfaces.len(), 30);
        assert_eq!(contract.execution.len(), 15);
        assert_eq!(contract.artifact_abis.len(), 15);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            15
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
        let function = contract
            .surfaces
            .iter()
            .find(|entry| entry.canonical_path == "std.interop.ffi.ForeignFunction")
            .expect("typed function");
        let SurfaceDeclaration::Type(declaration) = &function.declaration else {
            panic!("type")
        };
        assert_eq!(declaration.type_parameters.len(), 2);
    }
}
