//! Canonical public contracts for `std.crypto.digest` and `std.identity.uuid`.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};

const SPEC_OWNER: &str = "libraries/std/crypto-identity/reference.md";
pub const RANDOM_WEIGHTED_INDEX: &str = "std.random.weighted_index";
pub const RANDOM_WEIGHTED_INDEX_SYMBOL: &str = "reml_std_random_weighted_index_v1";
const RANDOM_FIXTURE: &str =
    "tools/reml/tests/fixtures/reliability/modules/markov_chain_features.reml";
const VALUES: &[&str] = &[
    "std.crypto.digest.constant_time_equal",
    "std.crypto.digest.digest",
    "std.crypto.digest.finish",
    "std.crypto.digest.format",
    "std.crypto.digest.hasher",
    "std.crypto.digest.parse",
    "std.crypto.digest.update",
    "std.identity.uuid.format",
    "std.identity.uuid.from_bytes",
    "std.identity.uuid.parse",
    "std.identity.uuid.to_bytes",
    "std.random.float",
    "std.random.int",
    "std.random.next_u64",
    "std.random.sample",
    "std.random.secure.bytes",
    "std.random.secure.token",
    "std.random.seeded",
    "std.random.shuffle",
    "std.random.split",
    "std.random.uuid.v4",
    "std.random.uuid.v7",
    RANDOM_WEIGHTED_INDEX,
];
const DIGEST_ALGORITHM: &[(&str, u32)] = &[
    ("DigestAlgorithm::Sha256", 0),
    ("DigestAlgorithm::Sha512", 1),
];
const DIGEST_ENCODING: &[(&str, u32)] = &[("DigestEncoding::Hex", 0)];
const CRYPTO_ERROR: &[(&str, u32)] = &[
    ("CryptoError::UnsupportedAlgorithm", 0),
    ("CryptoError::InvalidLength", 1),
    ("CryptoError::InvalidEncoding", 2),
    ("CryptoError::InputTooLarge", 3),
    ("CryptoError::Finalized", 4),
    ("CryptoError::Internal", 5),
];
const UUID_STYLE: &[(&str, u32)] = &[("UuidStyle::Hyphenated", 0), ("UuidStyle::Simple", 1)];
const UUID_ERROR: &[(&str, u32)] = &[
    ("UuidError::InvalidLength", 0),
    ("UuidError::InvalidEncoding", 1),
    ("UuidError::InvalidVariant", 2),
    ("UuidError::InvalidVersion", 3),
];
const ENTROPY_ERROR: &[(&str, u32)] = &[
    ("EntropyError::Unavailable", 0),
    ("EntropyError::Internal", 1),
];
const IDENTITY_ERROR: &[(&str, u32)] = &[
    ("IdentityError::Entropy", 0),
    ("IdentityError::ClockUnavailable", 1),
    ("IdentityError::InvalidTimestamp", 2),
    ("IdentityError::Internal", 3),
];
const RANGE_ERROR: &[(&str, u32)] = &[
    ("RangeError::Empty", 0),
    ("RangeError::Reversed", 1),
    ("RangeError::Overflow", 2),
];
const WEIGHT_ERROR: &[(&str, u32)] = &[
    ("WeightError::Empty", 0),
    ("WeightError::NegativeWeight", 1),
    ("WeightError::ZeroTotal", 2),
    ("WeightError::Overflow", 3),
    ("WeightError::RngUnavailable", 4),
];
const SAMPLE_ERROR: &[(&str, u32)] = &[
    ("SampleError::CountExceedsLength", 0),
    ("SampleError::RngUnavailable", 1),
    ("SampleError::AllocationFailed", 2),
];
const TOKEN_ALPHABET: &[(&str, u32)] = &[
    ("TokenAlphabet::UrlSafe", 0),
    ("TokenAlphabet::Alphanumeric", 1),
    ("TokenAlphabet::HexLower", 2),
];
const RANDOM_ALGORITHM: &[(&str, u32)] = &[("RandomAlgorithm::Stable", 0)];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend([
        alias_type("SecretBytes", TypeExpr::primitive(PrimitiveType::Bytes)),
        sum_type("DigestAlgorithm", DIGEST_ALGORITHM),
        sum_type("DigestEncoding", DIGEST_ENCODING),
        digest_type(),
        sum_type("CryptoError", CRYPTO_ERROR),
        opaque_type("Hasher"),
        sum_type("UuidStyle", UUID_STYLE),
        sum_type("UuidError", UUID_ERROR),
        sum_type("EntropyError", ENTROPY_ERROR),
        sum_type("IdentityError", IDENTITY_ERROR),
        opaque_type("Rng"),
        sum_type("RangeError", RANGE_ERROR),
        sum_type("WeightError", WEIGHT_ERROR),
        sum_type("SampleError", SAMPLE_ERROR),
        sum_type("TokenAlphabet", TOKEN_ALPHABET),
        opaque_type("SecretText"),
        sum_type("RandomAlgorithm", RANDOM_ALGORITHM),
    ]);
    for (owner, constructors) in [
        ("DigestAlgorithm", DIGEST_ALGORITHM),
        ("DigestEncoding", DIGEST_ENCODING),
        ("CryptoError", CRYPTO_ERROR),
        ("UuidStyle", UUID_STYLE),
        ("UuidError", UUID_ERROR),
        ("EntropyError", ENTROPY_ERROR),
        ("IdentityError", IDENTITY_ERROR),
        ("RangeError", RANGE_ERROR),
        ("WeightError", WEIGHT_ERROR),
        ("SampleError", SAMPLE_ERROR),
        ("TokenAlphabet", TOKEN_ALPHABET),
        ("RandomAlgorithm", RANDOM_ALGORITHM),
    ] {
        surfaces.extend(
            constructors
                .iter()
                .map(|(path, tag)| constructor_surface(owner, path, *tag)),
        );
    }
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| match surface.category {
            StdlibCategory::Value => value_frontend(&surface.canonical_path),
            StdlibCategory::Type | StdlibCategory::Constructor => declaration_frontend(surface),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    let mut execution = VALUES
        .iter()
        .map(|path| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUES
        .iter()
        .map(|path| direct_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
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
        namespace: path.rsplit_once('.').expect("qualified value").0.into(),
        catalog_family: "random-crypto-identity".into(),
        subfamily: Some(
            if path.starts_with("std.crypto") {
                "digest"
            } else if path.starts_with("std.random") {
                "random"
            } else {
                "uuid"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(path: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: type_namespace(path).into(),
        catalog_family: "random-crypto-identity".into(),
        subfamily: Some(
            if matches!(path, "UuidStyle" | "UuidError") {
                "uuid"
            } else if matches!(
                path,
                "Rng"
                    | "EntropyError"
                    | "IdentityError"
                    | "RangeError"
                    | "WeightError"
                    | "SampleError"
                    | "TokenAlphabet"
                    | "SecretText"
                    | "RandomAlgorithm"
            ) {
                "random"
            } else {
                "digest"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn alias_type(path: &str, target: TypeExpr) -> SurfaceCatalogEntry {
    type_surface(path, TypeDeclarationKind::Alias { target })
}

fn opaque_type(path: &str) -> SurfaceCatalogEntry {
    type_surface(
        path,
        TypeDeclarationKind::Opaque {
            layout_owner: format!(
                "runtime/src/crypto_digest.rs::{}",
                match path {
                    "Rng" => "RngOwner",
                    "SecretText" => "String",
                    _ => "HasherState",
                }
            ),
        },
    )
}

fn type_namespace(path: &str) -> &'static str {
    if matches!(path, "UuidStyle" | "UuidError") {
        "std.identity.uuid"
    } else if matches!(
        path,
        "Rng"
            | "EntropyError"
            | "IdentityError"
            | "RangeError"
            | "WeightError"
            | "SampleError"
            | "TokenAlphabet"
            | "SecretText"
            | "RandomAlgorithm"
    ) {
        "std.random"
    } else {
        "std.crypto.digest"
    }
}

fn digest_type() -> SurfaceCatalogEntry {
    type_surface(
        "Digest",
        TypeDeclarationKind::Record {
            fields: vec![
                RecordField {
                    name: "algorithm".into(),
                    ty: named("DigestAlgorithm"),
                    layout_index: 0,
                },
                RecordField {
                    name: "bytes".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Bytes),
                    layout_index: 1,
                },
            ],
        },
    )
}

fn sum_type(path: &str, constructors: &[(&str, u32)]) -> SurfaceCatalogEntry {
    type_surface(
        path,
        TypeDeclarationKind::Sum {
            constructors: constructors
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
    )
}

fn constructor_surface(owner: &str, path: &str, tag: u32) -> SurfaceCatalogEntry {
    let parameters = match path {
        "CryptoError::UnsupportedAlgorithm"
        | "CryptoError::InvalidEncoding"
        | "CryptoError::Internal" => vec![TypeExpr::primitive(PrimitiveType::String)],
        "CryptoError::InvalidLength" => vec![
            TypeExpr::primitive(PrimitiveType::Int),
            TypeExpr::primitive(PrimitiveType::Int),
        ],
        "CryptoError::InputTooLarge" => vec![TypeExpr::primitive(PrimitiveType::Int)],
        "UuidError::InvalidLength"
        | "UuidError::InvalidVersion"
        | "IdentityError::InvalidTimestamp" => {
            vec![TypeExpr::primitive(PrimitiveType::Int)]
        }
        "UuidError::InvalidEncoding"
        | "EntropyError::Unavailable"
        | "EntropyError::Internal"
        | "IdentityError::Entropy"
        | "IdentityError::ClockUnavailable"
        | "IdentityError::Internal" => vec![TypeExpr::primitive(PrimitiveType::String)],
        "SampleError::CountExceedsLength" => vec![named("USize"), named("USize")],
        "SampleError::AllocationFailed" => vec![TypeExpr::primitive(PrimitiveType::String)],
        _ => Vec::new(),
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: type_namespace(owner).into(),
        catalog_family: "random-crypto-identity".into(),
        subfamily: Some(
            if matches!(owner, "UuidStyle" | "UuidError") {
                "uuid"
            } else if matches!(
                owner,
                "EntropyError"
                    | "IdentityError"
                    | "RangeError"
                    | "WeightError"
                    | "SampleError"
                    | "TokenAlphabet"
                    | "RandomAlgorithm"
            ) {
                "random"
            } else {
                "digest"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn declaration_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let depends_on = match &surface.declaration {
        SurfaceDeclaration::Constructor(value) => vec![RegistrationDependency::Surface {
            key: value.owner_type.clone(),
        }],
        _ => Vec::new(),
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: if surface.category == StdlibCategory::Constructor {
            RegistrationPhase::Constructor
        } else {
            RegistrationPhase::StdlibType
        },
        depends_on,
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "libraries/std/crypto-identity/api/values.rs".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(value_signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: value_dependencies(path),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
            .into(),
    }
}

fn value_dependencies(path: &str) -> Vec<RegistrationDependency> {
    let names: &[&str] = match path {
        "std.crypto.digest.constant_time_equal" => &["SecretBytes"],
        "std.crypto.digest.digest" => &["DigestAlgorithm", "Digest", "CryptoError"],
        "std.crypto.digest.finish" => &["Hasher", "Digest", "CryptoError"],
        "std.crypto.digest.format" => &["Digest", "DigestEncoding"],
        "std.crypto.digest.hasher" => &["DigestAlgorithm", "Hasher", "CryptoError"],
        "std.crypto.digest.parse" => {
            &["DigestAlgorithm", "DigestEncoding", "Digest", "CryptoError"]
        }
        "std.crypto.digest.update" => &["Hasher", "CryptoError"],
        // `Uuid` is the existing String-backed alias from the errors family.
        // This family uses the alias in signatures and leaves its declaration with errors.
        "std.identity.uuid.format" => &["UuidStyle"],
        "std.identity.uuid.from_bytes" | "std.identity.uuid.parse" => &["UuidError"],
        "std.identity.uuid.to_bytes" => &[],
        "std.random.uuid.v4" => &["EntropyError"],
        "std.random.uuid.v7" => &["IdentityError"],
        "std.random.float" | "std.random.next_u64" => &["Rng"],
        // Uses the existing generic `Range` type from the prelude.
        "std.random.int" => &["Rng", "RangeError"],
        RANDOM_WEIGHTED_INDEX => &["Rng", "WeightError"],
        "std.random.sample" => &["Rng", "SampleError"],
        "std.random.secure.bytes" => &["SecretBytes", "EntropyError"],
        "std.random.secure.token" => &["TokenAlphabet", "SecretText", "EntropyError"],
        "std.random.seeded" => &["RandomAlgorithm", "Rng"],
        // Buffer belongs to the collections family, like the List used by sample.
        "std.random.shuffle" | "std.random.split" => &["Rng"],
        _ => unreachable!("fixed value"),
    };
    names
        .iter()
        .map(|name| RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        })
        .collect()
}

fn named(path: &str) -> TypeExpr {
    TypeExpr::named(path, Vec::new())
}
fn result(ok: TypeExpr) -> TypeExpr {
    TypeExpr::named("Result", vec![ok, named("CryptoError")])
}
fn result_with(ok: TypeExpr, error: &str) -> TypeExpr {
    TypeExpr::named("Result", vec![ok, named(error)])
}

fn value_signature(path: &str) -> Signature {
    let bytes = || TypeExpr::primitive(PrimitiveType::Bytes);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let (parameters, output, ownership, effects) = match path {
        "std.crypto.digest.constant_time_equal" => (
            vec![
                ("left", named("SecretBytes")),
                ("right", named("SecretBytes")),
            ],
            TypeExpr::primitive(PrimitiveType::Bool),
            vec![Ownership::Borrowed, Ownership::Borrowed],
            vec!["security".into()],
        ),
        "std.crypto.digest.digest" => (
            vec![("algorithm", named("DigestAlgorithm")), ("bytes", bytes())],
            result(named("Digest")),
            vec![Ownership::Copy, Ownership::Borrowed],
            Vec::new(),
        ),
        "std.crypto.digest.finish" => (
            vec![("hasher", named("Hasher"))],
            result(named("Digest")),
            vec![Ownership::Owned],
            Vec::new(),
        ),
        "std.crypto.digest.format" => (
            vec![
                ("digest", named("Digest")),
                ("encoding", named("DigestEncoding")),
            ],
            string(),
            vec![Ownership::Borrowed, Ownership::Copy],
            Vec::new(),
        ),
        "std.crypto.digest.hasher" => (
            vec![("algorithm", named("DigestAlgorithm"))],
            result(named("Hasher")),
            vec![Ownership::Copy],
            Vec::new(),
        ),
        "std.crypto.digest.parse" => (
            vec![
                ("algorithm", named("DigestAlgorithm")),
                ("text", string()),
                ("encoding", named("DigestEncoding")),
            ],
            result(named("Digest")),
            vec![Ownership::Copy, Ownership::Borrowed, Ownership::Copy],
            Vec::new(),
        ),
        "std.crypto.digest.update" => (
            vec![("hasher", named("Hasher")), ("bytes", bytes())],
            result(unit()),
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
            vec!["write".into()],
        ),
        "std.identity.uuid.format" => (
            vec![("value", named("Uuid")), ("style", named("UuidStyle"))],
            string(),
            vec![Ownership::Borrowed, Ownership::Copy],
            Vec::new(),
        ),
        "std.identity.uuid.from_bytes" => (
            vec![("bytes", bytes())],
            result_with(named("Uuid"), "UuidError"),
            vec![Ownership::Borrowed],
            Vec::new(),
        ),
        "std.identity.uuid.parse" => (
            vec![("text", string())],
            result_with(named("Uuid"), "UuidError"),
            vec![Ownership::Borrowed],
            Vec::new(),
        ),
        "std.identity.uuid.to_bytes" => (
            vec![("value", named("Uuid"))],
            bytes(),
            vec![Ownership::Borrowed],
            Vec::new(),
        ),
        "std.random.uuid.v4" => (
            Vec::new(),
            result_with(named("Uuid"), "EntropyError"),
            Vec::new(),
            vec!["random".into()],
        ),
        // `WallClock` and `Clock.utc` are unavailable as public types, so use a
        // zero-argument entry point with the system clock and avoid an invented default argument.
        "std.random.uuid.v7" => (
            Vec::new(),
            result_with(named("Uuid"), "IdentityError"),
            Vec::new(),
            vec!["random".into(), "time".into()],
        ),
        "std.random.float" => (
            vec![("rng", named("Rng"))],
            TypeExpr::primitive(PrimitiveType::Float),
            vec![Ownership::BorrowedMut],
            vec!["write".into()],
        ),
        "std.random.int" => (
            vec![
                ("rng", named("Rng")),
                (
                    "range",
                    TypeExpr::named("Range", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                ),
            ],
            result_with(TypeExpr::primitive(PrimitiveType::Int), "RangeError"),
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
            vec!["write".into()],
        ),
        RANDOM_WEIGHTED_INDEX => (
            vec![
                ("rng", named("Rng")),
                (
                    "weights",
                    TypeExpr::named(
                        "ReadOnlySlice",
                        vec![TypeExpr::primitive(PrimitiveType::Int)],
                    ),
                ),
            ],
            result_with(TypeExpr::primitive(PrimitiveType::Int), "WeightError"),
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
            vec!["write".into()],
        ),
        "std.random.next_u64" => (
            vec![("rng", named("Rng"))],
            named("UInt"),
            vec![Ownership::BorrowedMut],
            vec!["write".into()],
        ),
        "std.random.sample" => (
            vec![
                ("rng", named("Rng")),
                (
                    "values",
                    TypeExpr::named("List", vec![TypeExpr::variable("T")]),
                ),
                ("count", named("USize")),
            ],
            result_with(
                TypeExpr::named("List", vec![TypeExpr::variable("T")]),
                "SampleError",
            ),
            vec![Ownership::BorrowedMut, Ownership::Borrowed, Ownership::Copy],
            vec!["write".into()],
        ),
        "std.random.secure.bytes" => (
            vec![("length", named("USize"))],
            result_with(named("SecretBytes"), "EntropyError"),
            vec![Ownership::Copy],
            vec!["random".into(), "security".into()],
        ),
        // The current frontend cannot express default arguments, so take the alphabet explicitly.
        "std.random.secure.token" => (
            vec![
                ("length", named("USize")),
                ("alphabet", named("TokenAlphabet")),
            ],
            result_with(named("SecretText"), "EntropyError"),
            vec![Ownership::Copy, Ownership::Copy],
            vec!["random".into(), "security".into()],
        ),
        // For the same reason, take the algorithm explicitly.
        "std.random.seeded" => (
            vec![
                ("seed", named("UInt")),
                ("algorithm", named("RandomAlgorithm")),
            ],
            named("Rng"),
            vec![Ownership::Copy, Ownership::Copy],
            Vec::new(),
        ),
        "std.random.shuffle" => (
            vec![
                ("rng", named("Rng")),
                (
                    "values",
                    TypeExpr::named("Buffer", vec![TypeExpr::variable("T")]),
                ),
            ],
            unit(),
            vec![Ownership::BorrowedMut, Ownership::BorrowedMut],
            vec!["write".into(), "panic".into()],
        ),
        "std.random.split" => (
            vec![("rng", named("Rng"))],
            named("Rng"),
            vec![Ownership::BorrowedMut],
            vec!["write".into()],
        ),
        _ => unreachable!("fixed value"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: if matches!(path, "std.random.sample" | "std.random.shuffle") {
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }]
        } else {
            Vec::new()
        },
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet {
            effects,
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: if path == "std.random.shuffle" {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        },
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: availability(path),
        evidence_policy: EvidencePolicy {
            fixtures: vec![if has_public_random_test(path) {
                RANDOM_FIXTURE.into()
            } else {
                "runtime/src/crypto_digest.rs".into()
            }],
            required_engines: vec![Engine::Frontend, Engine::DirectRuntime],
            owner: if matches!(
                path,
                "std.random.sample"
                    | "std.random.secure.bytes"
                    | "std.random.secure.token"
                    | "std.random.seeded"
                    | "std.random.shuffle"
                    | "std.random.split"
            ) {
                "P50-random-crypto-identity-portable-std-multi-layer-gap-003"
            } else if path.starts_with("std.crypto.digest") || path == "std.identity.uuid.format" {
                "P50-random-crypto-identity-portable-std-multi-layer-gap-001"
            } else {
                "P50-random-crypto-identity-portable-std-multi-layer-gap-002"
            }
            .into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}

fn has_public_random_test(path: &str) -> bool {
    matches!(
        path,
        "std.random.int" | "std.random.float" | RANDOM_WEIGHTED_INDEX
    )
}

fn availability(path: &str) -> AvailabilityContract {
    let buffer_shuffle = path == "std.random.shuffle";
    let tested = has_public_random_test(path);
    let row = |engine, status, owner: &str, evidence: &str| EngineAvailability {
        engine,
        availability: availability_evidence(status, owner, evidence),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
                "libraries/std/crypto-identity/api/values.rs",
            ),
            row(
                Engine::PublicMir,
                Availability::Supported,
                "compiler/interpreter",
                if buffer_shuffle || tested {
                    "compiler/interpreter/src/eval/named_operations/random.rs"
                } else {
                    "P50 C2"
                },
            ),
            row(
                Engine::DirectRuntime,
                Availability::NotAudited,
                "runtime",
                "P50 C1 provider implementation",
            ),
            row(
                Engine::FixedPipeline,
                Availability::NotAudited,
                "P50",
                "P50 C2",
            ),
            row(
                Engine::LlvmAot,
                if buffer_shuffle || tested {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "compiler/backend/llvm",
                if buffer_shuffle {
                    "tools/reml/tests/fixtures/reliability/collections/buffer_shuffle.reml"
                } else if tested {
                    RANDOM_FIXTURE
                } else {
                    "P50 C2"
                },
            ),
            row(Engine::Jit, Availability::NotAudited, "P50", "P50 C2"),
            row(
                Engine::Interpreter,
                Availability::NotAudited,
                "P50",
                "P50 C2",
            ),
            row(
                Engine::Wasm,
                Availability::Unsupported,
                "compiler/backend/llvm",
                "native provider absence must fail closed",
            ),
        ],
        targets: vec![
            TargetAvailability {
                target: if buffer_shuffle || path == RANDOM_WEIGHTED_INDEX {
                    "arm64-apple-darwin"
                } else {
                    "native"
                }
                .into(),
                availability: availability_evidence(
                    Availability::Supported,
                    "runtime",
                    "P50 C1 provider implementation",
                ),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: availability_evidence(
                    Availability::Unsupported,
                    "compiler/backend/llvm",
                    "P50 C2 fail-close",
                ),
            },
        ],
        required_features: Vec::new(),
    }
}

fn availability_evidence(
    status: Availability,
    owner: &str,
    evidence: &str,
) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current slice contract/providerで実装を確認".into(),
            Availability::Unsupported => "portable providerを持たずfail closedとする".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "C2でcross-layer evidenceを追加する".into(),
        },
        owner: owner.into(),
        evidence: (status == Availability::Supported)
            .then(|| evidence.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、engine、target evidenceが変化する".into(),
    }
}

fn direct_abi(path: &str) -> ArtifactAbiContractV3 {
    let ptr = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let string_arg = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let (symbol, parameters, result, result_ownership) = match path {
        "std.crypto.digest.constant_time_equal" => (
            "reml_std_crypto_digest_constant_time_equal_v1",
            vec![
                ptr("left", Ownership::Borrowed),
                ptr("right", Ownership::Borrowed),
            ],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.crypto.digest.digest" => (
            "reml_std_crypto_digest_digest_v1",
            vec![
                ptr("algorithm", Ownership::Copy),
                ptr("bytes", Ownership::Borrowed),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.identity.uuid.from_bytes" => (
            "reml_std_identity_uuid_from_bytes_v1",
            vec![ptr("bytes", Ownership::Borrowed)],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.identity.uuid.parse" => (
            "reml_std_identity_uuid_parse_v1",
            vec![string_arg("text")],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.identity.uuid.to_bytes" => (
            "reml_std_identity_uuid_to_bytes_v1",
            vec![string_arg("value")],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.uuid.v4" => (
            "reml_std_identity_uuid_v4_v1",
            Vec::new(),
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.uuid.v7" => (
            "reml_std_identity_uuid_v7_v1",
            Vec::new(),
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.float" => (
            "reml_std_random_float_v1",
            vec![ptr("rng", Ownership::BorrowedMut)],
            AbiType::Scalar {
                scalar: AbiScalar::F64,
            },
            Ownership::Copy,
        ),
        "std.random.int" => (
            "reml_std_random_int_v1",
            vec![
                ptr("rng", Ownership::BorrowedMut),
                ptr("range", Ownership::Borrowed),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        RANDOM_WEIGHTED_INDEX => (
            RANDOM_WEIGHTED_INDEX_SYMBOL,
            vec![
                ptr("rng", Ownership::BorrowedMut),
                ptr("weights", Ownership::Borrowed),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.next_u64" => (
            "reml_std_random_next_u64_v1",
            vec![ptr("rng", Ownership::BorrowedMut)],
            AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            Ownership::Copy,
        ),
        "std.random.sample" => (
            "reml_std_random_sample_v1",
            vec![
                ptr("rng", Ownership::BorrowedMut),
                ptr("values", Ownership::Borrowed),
                AbiParameter {
                    name: "count".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::Usize,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.secure.bytes" => (
            "reml_std_random_secure_bytes_v1",
            vec![AbiParameter {
                name: "length".into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::Usize,
                },
                ownership: Ownership::Copy,
            }],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.secure.token" => (
            "reml_std_random_secure_token_v1",
            vec![
                AbiParameter {
                    name: "length".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::Usize,
                    },
                    ownership: Ownership::Copy,
                },
                ptr("alphabet", Ownership::Copy),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.seeded" => (
            "reml_std_random_seeded_v1",
            vec![
                AbiParameter {
                    name: "seed".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    },
                    ownership: Ownership::Copy,
                },
                ptr("algorithm", Ownership::Copy),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.random.shuffle" => (
            "reml_std_random_shuffle_buffer_v2",
            vec![
                ptr("rng", Ownership::BorrowedMut),
                ptr("values", Ownership::BorrowedMut),
            ],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
            Ownership::Copy,
        ),
        "std.random.split" => (
            "reml_std_random_split_v1",
            vec![ptr("rng", Ownership::BorrowedMut)],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.crypto.digest.finish" => (
            "reml_std_crypto_digest_finish_v1",
            vec![ptr("hasher", Ownership::Owned)],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.crypto.digest.format" => (
            "reml_std_crypto_digest_format_v1",
            vec![
                ptr("digest", Ownership::Borrowed),
                ptr("encoding", Ownership::Copy),
            ],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Owned,
        ),
        "std.crypto.digest.hasher" => (
            "reml_std_crypto_digest_hasher_v1",
            vec![ptr("algorithm", Ownership::Copy)],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.crypto.digest.parse" => (
            "reml_std_crypto_digest_parse_v1",
            vec![
                ptr("algorithm", Ownership::Copy),
                string_arg("text"),
                ptr("encoding", Ownership::Copy),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.crypto.digest.update" => (
            "reml_std_crypto_digest_update_v1",
            vec![
                ptr("hasher", Ownership::BorrowedMut),
                ptr("bytes", Ownership::Borrowed),
            ],
            pointer_result(),
            Ownership::Owned,
        ),
        "std.identity.uuid.format" => (
            "reml_std_identity_uuid_format_v1",
            vec![string_arg("value"), ptr("style", Ownership::Copy)],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Owned,
        ),
        _ => unreachable!("fixed value"),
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
            result_ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: if matches!(path, "std.random.shuffle" | RANDOM_WEIGHTED_INDEX) {
                "arm64-apple-darwin"
            } else {
                "native"
            }
            .into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if path == "std.random.shuffle" {
                "std-random-shuffle-buffer-v2"
            } else {
                "std-crypto-identity-v1"
            }
            .into(),
            source_owner: "runtime/src/crypto_digest.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/crypto_digest.rs".into(),
        native_owner: "not-applicable".into(),
    }
}

fn pointer_result() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;

    #[test]
    fn crypto_identity_catalog_has_complete_types_signatures_and_abis() {
        let contract = catalog_contract();
        // `Uuid` uses the existing alias from the errors family, so check the
        // cross-family dependency in the combined authored contract.
        validate_contract_v3(&crate::stdlib::v3::authored_contract())
            .expect("crypto/identity aggregate contract valid");
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Value)
                .count(),
            23
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            17
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            36
        );
        assert_eq!(contract.execution.len(), 23);
        assert_eq!(contract.artifact_abis.len(), 23);
        assert!(contract
            .frontend
            .iter()
            .filter_map(|entry| entry.signature.as_ref())
            .all(|signature| signature.validate().is_ok()));
    }

    #[test]
    fn hasher_and_security_ownership_are_explicit() {
        let contract = catalog_contract();
        let signature = |path: &str| {
            contract
                .frontend
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .and_then(|entry| entry.signature.as_ref())
                .expect("signature")
        };
        assert_eq!(
            signature("std.crypto.digest.update").ownership.parameters,
            [Ownership::BorrowedMut, Ownership::Borrowed]
        );
        assert_eq!(
            signature("std.crypto.digest.finish").ownership.parameters,
            [Ownership::Owned]
        );
        assert_eq!(
            signature("std.crypto.digest.constant_time_equal")
                .effects
                .effects,
            ["security"]
        );
        assert_eq!(
            signature("std.random.int").ownership.parameters,
            [Ownership::BorrowedMut, Ownership::Borrowed]
        );
        assert_eq!(signature("std.random.uuid.v7").parameters.len(), 0);
        assert_eq!(
            signature("std.random.uuid.v7").effects.effects,
            ["random", "time"]
        );
    }
}
