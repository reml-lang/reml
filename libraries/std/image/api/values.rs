//! `std.image` の宣言。PNG と JPEG の展開。

use crate::stdlib::*;

use super::*;

const MODULE: &str = "std.image";
const DECODE: &str = "std.image.decode";
const SYMBOL: &str = "reml_std_image_decode_v1";
const SPEC: &str = "libraries/std/image/reference.md";
const RUNTIME: &str = "libraries/std/image/src/mod.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/image/decode.reml";

/// `libraries/std/image/src/mod.rs` の `ErrorKind` と同じ順に並べる。
const ERROR_KINDS: &[&str] = &[
    "Unsupported",
    "UnknownFormat",
    "InvalidInput",
    "InvalidLimit",
    "LimitExceeded",
    "ProviderFailure",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let named = |name| TypeExpr::named(name, Vec::new());
    let integer = || TypeExpr::primitive(PrimitiveType::Int);
    let mut surfaces = vec![
        surface(
            StdlibCategory::Value,
            DECODE,
            MODULE.into(),
            SurfaceDeclaration::ValueIdentity,
        ),
        // レコードの欄は名前順に並べ、実行時の並びと揃える。
        record(
            "Image",
            vec![
                ("height", integer()),
                ("pixels", TypeExpr::primitive(PrimitiveType::Bytes)),
                ("width", integer()),
            ],
        ),
        record(
            "ImageError",
            vec![("kind", named("ImageErrorKind")), ("message", named("Str"))],
        ),
        type_surface(
            "ImageErrorKind",
            TypeDeclarationKind::Sum {
                constructors: ERROR_KINDS
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("ImageErrorKind::{variant}"),
                        )
                    })
                    .collect(),
            },
        ),
    ];
    surfaces.extend(ERROR_KINDS.iter().enumerate().map(|(tag, variant)| {
        surface(
            StdlibCategory::Constructor,
            &format!("ImageErrorKind::{variant}"),
            format!("{MODULE}.ImageErrorKind"),
            SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "ImageErrorKind"),
                parameters: Vec::new(),
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag as u32),
            }),
        )
    }));
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let signature = Signature {
        id: DECODE.into(),
        type_parameters: Vec::new(),
        parameters: vec![
            Parameter {
                name: "input".into(),
                ty: TypeExpr::primitive(PrimitiveType::Bytes),
            },
            Parameter {
                name: "max_pixels".into(),
                ty: integer(),
            },
        ],
        result: TypeExpr::named("Result", vec![named("Image"), named("ImageError")]),
        effects: EffectSet {
            effects: Vec::new(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: vec![Ownership::Borrowed, Ownership::Copy],
            result: Ownership::Owned,
        },
    };
    let frontend = surfaces
        .iter()
        .map(|surface| {
            let value = surface.category == StdlibCategory::Value;
            FrontendSemantics {
                surface_key: surface.key.clone(),
                signature: value.then(|| signature.clone()),
                binding: if value {
                    FrontendBinding::Generated
                } else {
                    FrontendBinding::None
                },
                registration_phase: match surface.category {
                    StdlibCategory::Type => RegistrationPhase::StdlibType,
                    StdlibCategory::Constructor => RegistrationPhase::Constructor,
                    _ => RegistrationPhase::DependentValue,
                },
                depends_on: Vec::new(),
                produces: Vec::new(),
                aliases: Vec::new(),
                fingerprint_policy: FingerprintPolicy::Exact,
                source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_image".into(),
            }
        })
        .collect();

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: vec![execution()],
        artifact_abis: vec![artifact_abi()],
    }
}

fn execution() -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "読める形式、画素の並び、対象環境のどれかが変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let unchecked = "画像の展開は LLVM AOT だけで確かめている";
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, DECODE),
        route: ExecutionRouteV3::DirectNative { abi_key: abi_key() },
        availability: AvailabilityContract {
            engines: vec![
                engine(
                    Engine::Frontend,
                    Availability::Supported,
                    "契約から署名を登録する",
                    &["compiler/frontend/tests/typeck_std_image.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムが ImageIO を呼ぶ",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "macOS arm64 で確かめた",
                    &[FIXTURE],
                ),
                engine(Engine::Jit, Availability::NotAudited, unchecked, &[]),
                engine(
                    Engine::Interpreter,
                    Availability::NotAudited,
                    unchecked,
                    &[],
                ),
                engine(Engine::Wasm, Availability::NotAudited, unchecked, &[]),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64".into(),
                    availability: evidence(Availability::Supported, "ImageIO を使う", &[FIXTURE]),
                },
                TargetAvailability {
                    target: "other".into(),
                    availability: evidence(
                        Availability::Unsupported,
                        "実行時に `ImageErrorKind.Unsupported` を返す",
                        &[RUNTIME],
                    ),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), FIXTURE.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/image.rs".into(),
    }
}

fn abi_key() -> AbiKey {
    AbiKey::new(format!("abi:std:image:value:{DECODE}"))
}

fn artifact_abi() -> ArtifactAbiContractV3 {
    let value = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    ArtifactAbiContractV3 {
        abi_key: abi_key(),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, DECODE),
        },
        logical_operation: DECODE.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: vec![
                AbiParameter {
                    name: "input".into(),
                    ty: value(),
                    ownership: Ownership::Borrowed,
                },
                AbiParameter {
                    name: "max_pixels".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            result: value(),
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "all-supported-native".into(),
            feature_condition: Vec::new(),
            symbol: SYMBOL.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-image-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/native/generated/v3/image.mk".into(),
    }
}

fn surface(
    category: StdlibCategory,
    path: &str,
    namespace: String,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Experimental,
        namespace,
        catalog_family: "image".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    surface(
        StdlibCategory::Type,
        name,
        MODULE.into(),
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
    )
}

fn record(name: &str, fields: Vec<(&str, TypeExpr)>) -> SurfaceCatalogEntry {
    let fields = fields
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect();
    type_surface(name, TypeDeclarationKind::Record { fields })
}
