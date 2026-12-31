//! Source for the `std.encode` value surface.

use super::*;
use crate::stdlib::*;


pub const VALUES: &[&str] = &[
    "std.encode.json.array",
    "std.encode.json.bool",
    "std.encode.json.decode",
    "std.encode.json.decoder",
    "std.encode.json.encode",
    "std.encode.json.encoder",
    "std.encode.json.null",
    "std.encode.json.number",
    "std.encode.json.object",
    "std.encode.json.parse",
    "std.encode.json.read",
    "std.encode.json.string",
    "std.encode.json.stringify",
    "std.encode.json.write",
    "std.encode.base64.decode",
    "std.encode.base64.encode",
    "std.encode.binary.read",
    "std.encode.binary.write",
    "std.encode.csv.read_record",
    "std.encode.csv.reader",
    "std.encode.csv.reader_with_mode",
    "std.encode.csv.write_record",
    "std.encode.hex.decode",
    "std.encode.hex.encode",
];

const P50_ENCODE_FIRST_VALUES: &[&str] = &[
    "std.encode.json.array",
    "std.encode.json.bool",
    "std.encode.json.null",
    "std.encode.json.number",
    "std.encode.json.object",
    "std.encode.json.string",
];

const N116_CSV_VALUES: &[&str] = &[
    "std.encode.csv.read_record",
    "std.encode.csv.reader",
    "std.encode.csv.reader_with_mode",
];

const P50_ENCODE_CODEC_VALUES: &[&str] = &[
    "std.encode.base64.decode",
    "std.encode.base64.encode",
    "std.encode.binary.read",
    "std.encode.binary.write",
];

const P50_ENCODE_SECOND_CODEC_VALUES: &[&str] = &[
    "std.encode.csv.write_record",
    "std.encode.hex.decode",
    "std.encode.hex.encode",
    "std.encode.json.decode",
    "std.encode.json.decoder",
    "std.encode.json.encode",
];

const P50_ENCODE_THIRD_CODEC_VALUES: &[&str] = &[
    "std.encode.json.encoder",
    "std.encode.json.parse",
    "std.encode.json.read",
    "std.encode.json.write",
];

const P50_ENCODE_FOURTH_CODEC_VALUES: &[&str] = &["std.encode.json.stringify"];

const TYPES: &[(&str, &[&str], &str)] = &[
    ("Json", &[], "json"),
    ("Base64Options", &[], "base64"),
    ("BinaryDecode", &[], "binary"),
    ("BinaryEncode", &[], "binary"),
    ("CsvOptions", &[], "csv"),
    ("CsvReadError", &[], "csv"),
    ("CsvReadMode", &[], "csv"),
    ("CsvReader", &[], "csv"),
    ("DecodeError", &[], "codec_error"),
    ("EncodeError", &[], "codec_error"),
    ("Endian", &[], "binary"),
    ("LetterCase", &[], "hex"),
    ("JsonDecodeOptions", &[], "json"),
    ("JsonDecoder", &["T"], "json"),
    ("JsonEncoder", &["T"], "json"),
    ("JsonLimits", &[], "json"),
    ("JsonWriteOptions", &[], "json"),
];

const ENDIAN_CONSTRUCTORS: &[(&str, u32)] = &[("Endian::Big", 0), ("Endian::Little", 1)];
const LETTER_CASE_CONSTRUCTORS: &[(&str, u32)] =
    &[("LetterCase::Lower", 0), ("LetterCase::Upper", 1)];
const CSV_READ_MODE_CONSTRUCTORS: &[(&str, u32)] = &[
    ("CsvReadMode::FailFast", 0),
    ("CsvReadMode::RecoverRecord", 1),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES.iter().map(|path| surface(path)).collect::<Vec<_>>();
    surfaces.extend(
        TYPES
            .iter()
            .map(|(path, parameters, lane)| type_surface(path, parameters, lane)),
    );
    surfaces.extend(
        ENDIAN_CONSTRUCTORS
            .iter()
            .chain(LETTER_CASE_CONSTRUCTORS.iter())
            .chain(CSV_READ_MODE_CONSTRUCTORS)
            .map(|(path, tag)| constructor_surface(path, *tag)),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES.iter().map(|path| frontend(path)).collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|(path, _, _)| type_frontend(path)));
    frontend.extend(
        ENDIAN_CONSTRUCTORS
            .iter()
            .chain(LETTER_CASE_CONSTRUCTORS.iter())
            .chain(CSV_READ_MODE_CONSTRUCTORS)
            .map(|(path, _)| constructor_frontend(path)),
    );
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUES
        .iter()
        .map(|path| execution(path))
        .collect::<Vec<_>>();
    let mut artifact_abis = P50_ENCODE_FIRST_VALUES
        .iter()
        .chain(P50_ENCODE_CODEC_VALUES.iter())
        .chain(P50_ENCODE_SECOND_CODEC_VALUES.iter())
        .chain(P50_ENCODE_THIRD_CODEC_VALUES.iter())
        .chain(P50_ENCODE_FOURTH_CODEC_VALUES.iter())
        .chain(N116_CSV_VALUES)
        .map(|path| direct_abi(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    let mut contract = StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    };
    super::encode_reads_catalog::extend(&mut contract);
    contract
}

fn type_surface(path: &str, parameters: &[&str], lane: &str) -> SurfaceCatalogEntry {
    let named = |name: &str, arguments| TypeExpr::named(name, arguments);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let record = |fields: Vec<(&str, TypeExpr)>| TypeDeclarationKind::Record {
        fields: fields
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
    };
    let declaration = match path {
        "Endian" => TypeDeclarationKind::Sum {
            constructors: ENDIAN_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "LetterCase" => TypeDeclarationKind::Sum {
            constructors: LETTER_CASE_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "Base64Options" => record(vec![
            ("alphabet", string()),
            ("padding", boolean()),
            ("ignore_whitespace", boolean()),
            ("max_decoded_bytes", TypeExpr::primitive(PrimitiveType::Int)),
        ]),
        "CsvOptions" => record(vec![
            ("delimiter", string()),
            ("quote", string()),
            ("allow_crlf", boolean()),
            ("max_record_bytes", TypeExpr::primitive(PrimitiveType::Int)),
            ("max_field_bytes", TypeExpr::primitive(PrimitiveType::Int)),
            ("max_fields", TypeExpr::primitive(PrimitiveType::Int)),
        ]),
        "CsvReadError" => record(vec![
            ("byte_offset", named("Option", vec![named("UInt", vec![])])),
            ("can_continue", boolean()),
            ("code", string()),
            ("message", string()),
            (
                "record_number",
                named("Option", vec![named("UInt", vec![])]),
            ),
        ]),
        "CsvReadMode" => TypeDeclarationKind::Sum {
            constructors: CSV_READ_MODE_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "JsonDecodeOptions" => record(vec![
            ("max_input_bytes", TypeExpr::primitive(PrimitiveType::Int)),
            ("max_depth", TypeExpr::primitive(PrimitiveType::Int)),
            ("reject_duplicate_keys", boolean()),
        ]),
        "JsonWriteOptions" => record(vec![
            ("pretty", boolean()),
            ("sort_keys", boolean()),
            ("max_output_bytes", TypeExpr::primitive(PrimitiveType::Int)),
        ]),
        "JsonLimits" => record(vec![
            ("max_depth", TypeExpr::primitive(PrimitiveType::Int)),
            ("max_input_bytes", TypeExpr::primitive(PrimitiveType::Int)),
        ]),
        "DecodeError" | "EncodeError" => record(vec![("code", string()), ("message", string())]),
        "BinaryDecode" => binary_trait_declaration("BinaryDecode"),
        "BinaryEncode" => binary_trait_declaration("BinaryEncode"),
        "CsvReader" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/encode_codec.rs::CsvReader".into(),
        },
        "JsonDecoder" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/encode_codec.rs::JsonDecoder".into(),
        },
        "JsonEncoder" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/encode_codec.rs::JsonEncoder".into(),
        },
        _ => TypeDeclarationKind::Opaque {
            layout_owner: match path {
                "Json" => "runtime/core/src/data/json.rs",
                _ => unreachable!("std.encode の不透明型にレイアウトの担当がありません: {path}"),
            }
            .into(),
        },
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.encode".into(),
        catalog_family: "encode".into(),
        subfamily: Some(lane.into()),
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
        specification_owner: "libraries/std/encode/reference.md".into(),
    }
}

fn binary_trait_declaration(name: &str) -> TypeDeclarationKind {
    let is_decode = name == "BinaryDecode";
    let value = TypeExpr::variable("Self");
    let bytes = TypeExpr::primitive(PrimitiveType::Bytes);
    let endian = TypeExpr::named("Endian", vec![]);
    let error = TypeExpr::named(
        "Result",
        vec![
            if is_decode {
                value.clone()
            } else {
                bytes.clone()
            },
            TypeExpr::named(
                if is_decode {
                    "DecodeError"
                } else {
                    "EncodeError"
                },
                vec![],
            ),
        ],
    );
    TypeDeclarationKind::Trait {
        associated_types: Vec::new(),
        methods: vec![Signature {
            id: format!("{name}.{}", if is_decode { "decode" } else { "encode" }),
            type_parameters: Vec::new(),
            parameters: if is_decode {
                vec![
                    Parameter {
                        name: "bytes".into(),
                        ty: bytes,
                    },
                    Parameter {
                        name: "endian".into(),
                        ty: endian,
                    },
                ]
            } else {
                vec![
                    Parameter {
                        name: "self".into(),
                        ty: value,
                    },
                    Parameter {
                        name: "endian".into(),
                        ty: endian,
                    },
                ]
            },
            result: error,
            effects: EffectSet::default(),
            ownership: OwnershipContract {
                parameters: vec![Ownership::Borrowed, Ownership::Copy],
                result: Ownership::Owned,
            },
        }],
    }
}

fn constructor_surface(path: &str, tag: u32) -> SurfaceCatalogEntry {
    let (owner, _) = path.split_once("::").expect("encode constructor owner");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: format!("std.encode.{owner}"),
        catalog_family: "encode".into(),
        subfamily: Some(
            match owner {
                "Endian" => "binary",
                "LetterCase" => "hex",
                "CsvReadMode" => "csv",
                _ => unreachable!("fixed std.encode constructor owner: {owner}"),
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: Vec::new(),
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/encode/reference.md".into(),
    }
}

fn constructor_frontend(path: &str) -> FrontendSemantics {
    let (owner, _) = path.split_once("::").expect("encode constructor owner");
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn type_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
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
    }
}

fn lane(path: &str) -> &'static str {
    if path.contains(".base64.") {
        "base64"
    } else if path.contains(".binary.") {
        "binary"
    } else if path.contains(".csv.") {
        "csv"
    } else if path.contains(".hex.") {
        "hex"
    } else if path.contains(".json.") {
        "json"
    } else if path.contains(".manifest.") {
        "manifest"
    } else if matches!(
        path.rsplit('.').next(),
        Some("schema" | "infer_schema" | "validate_data_quality" | "auto_fix_quality_issues")
    ) {
        "schema_build_quality"
    } else if matches!(
        path.rsplit('.').next(),
        Some(
            "diff"
                | "apply_patch"
                | "identity_patch"
                | "combine_patches"
                | "merge_patches"
                | "set_required"
                | "replace_field_type"
                | "set_description"
                | "plan"
        )
    ) {
        "schema_diff_patch"
    } else {
        "schema_stats_advanced"
    }
}

fn surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("encode path").0.into(),
        catalog_family: "encode".into(),
        subfamily: Some(lane(path).into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/encode/reference.md".into(),
    }
}

fn frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path), signature: signature(path),
        binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.encode.family-schemes-v1:{path}")) },
        registration_phase: RegistrationPhase::DependentValue, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: if path == "std.encode.json.stringify" {
            "compiler/analysis/src/typeck/driver/stdlib_surface/values/json.rs::apply_std_data_json"
        } else {
            "compiler/analysis/src/typeck/driver/stdlib_surface/values/encode.rs::apply_stdlib_contract_encode_hook"
        }
        .into(),
    }
}

fn signature(path: &str) -> Option<Signature> {
    if !P50_ENCODE_FIRST_VALUES.contains(&path)
        && !P50_ENCODE_CODEC_VALUES.contains(&path)
        && !P50_ENCODE_SECOND_CODEC_VALUES.contains(&path)
        && !P50_ENCODE_THIRD_CODEC_VALUES.contains(&path)
        && !P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path)
        && !N116_CSV_VALUES.contains(&path)
    {
        return None;
    }
    let named = |name: &str, arguments| TypeExpr::named(name, arguments);
    let var = || TypeExpr::variable("T");
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let json = || named("Json", vec![]);
    let (type_parameters, parameters, result) = match path {
        "std.encode.json.null" => (vec![], vec![], json()),
        "std.encode.json.string" => (vec![], vec![string()], json()),
        "std.encode.json.bool" => (vec![], vec![boolean()], json()),
        "std.encode.json.number" => (
            vec![TypeParameter {
                name: "N".into(),
                constraints: vec!["Numeric".into()],
            }],
            vec![TypeExpr::variable("N")],
            json(),
        ),
        "std.encode.json.array" => (vec![], vec![named("List", vec![json()])], json()),
        "std.encode.json.object" => (vec![], vec![named("Map", vec![string(), json()])], json()),
        "std.encode.base64.decode" => (
            vec![],
            vec![string(), named("Base64Options", vec![])],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Bytes),
                    named("DecodeError", vec![]),
                ],
            ),
        ),
        "std.encode.base64.encode" => (
            vec![],
            vec![
                TypeExpr::primitive(PrimitiveType::Bytes),
                named("Base64Options", vec![]),
            ],
            string(),
        ),
        "std.encode.binary.read" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["BinaryDecode".into()],
            }],
            vec![named("Reader", vec![]), named("Endian", vec![])],
            named("Result", vec![var(), named("DecodeError", vec![])]),
        ),
        "std.encode.binary.write" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["BinaryEncode".into()],
            }],
            vec![named("Writer", vec![]), var(), named("Endian", vec![])],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("EncodeError", vec![]),
                ],
            ),
        ),
        "std.encode.csv.read_record" => (
            vec![],
            vec![named("CsvReader", vec![])],
            named(
                "Result",
                vec![
                    named("Option", vec![named("List", vec![string()])]),
                    named("CsvReadError", vec![]),
                ],
            ),
        ),
        "std.encode.csv.reader" => (
            vec![],
            vec![named("Reader", vec![]), named("CsvOptions", vec![])],
            named("CsvReader", vec![]),
        ),
        "std.encode.csv.reader_with_mode" => (
            vec![],
            vec![
                named("Reader", vec![]),
                named("CsvOptions", vec![]),
                named("CsvReadMode", vec![]),
            ],
            named("CsvReader", vec![]),
        ),
        "std.encode.csv.write_record" => (
            vec![],
            vec![
                named("Writer", vec![]),
                named("Iter", vec![string()]),
                named("CsvOptions", vec![]),
            ],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("EncodeError", vec![]),
                ],
            ),
        ),
        "std.encode.hex.decode" => (
            vec![],
            vec![string()],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Bytes),
                    named("DecodeError", vec![]),
                ],
            ),
        ),
        "std.encode.hex.encode" => (
            vec![],
            vec![
                TypeExpr::primitive(PrimitiveType::Bytes),
                named("LetterCase", vec![]),
            ],
            string(),
        ),
        "std.encode.json.decode" => (
            vec![],
            vec![string(), named("JsonDecodeOptions", vec![])],
            named("Result", vec![json(), named("DecodeError", vec![])]),
        ),
        "std.encode.json.decoder" => (
            vec![],
            vec![named("JsonDecodeOptions", vec![])],
            named("JsonDecoder", vec![json()]),
        ),
        "std.encode.json.encode" => (
            vec![],
            vec![json(), named("JsonWriteOptions", vec![])],
            named("Result", vec![string(), named("EncodeError", vec![])]),
        ),
        "std.encode.json.encoder" => (
            vec![],
            vec![named("JsonWriteOptions", vec![])],
            named("JsonEncoder", vec![json()]),
        ),
        "std.encode.json.parse" => (
            vec![],
            vec![string(), named("JsonLimits", vec![])],
            named("Result", vec![json(), named("DecodeError", vec![])]),
        ),
        "std.encode.json.read" => (
            vec![
                TypeParameter {
                    name: "R".into(),
                    constraints: vec!["Reader".into()],
                },
            ],
            vec![TypeExpr::variable("R"), named("JsonDecodeOptions", vec![])],
            named("Result", vec![json(), named("DecodeError", vec![])]),
        ),
        "std.encode.json.write" => (
            vec![
                TypeParameter {
                    name: "W".into(),
                    constraints: vec!["Writer".into()],
                },
            ],
            vec![
                TypeExpr::variable("W"),
                json(),
                named("JsonWriteOptions", vec![]),
            ],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("EncodeError", vec![]),
                ],
            ),
        ),
        "std.encode.json.stringify" => (vec![], vec![named("Option", vec![json()])], string()),
        _ => unreachable!("fixed P50 encode path"),
    };
    Some(Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result,
        effects: if path == "std.encode.csv.read_record" {
            EffectSet {
                effects: vec!["io".into(), "io.blocking".into(), "write".into()],
                open_row: None,
            }
        } else if matches!(
            path,
            "std.encode.binary.read"
                | "std.encode.binary.write"
                | "std.encode.csv.write_record"
                | "std.encode.json.read"
                | "std.encode.json.write"
        ) {
            EffectSet {
                effects: vec!["io".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: match path {
                "std.encode.json.null" => vec![],
                "std.encode.base64.decode" | "std.encode.base64.encode" => {
                    vec![Ownership::Borrowed, Ownership::Borrowed]
                }
                "std.encode.binary.read" => vec![Ownership::BorrowedMut, Ownership::Copy],
                "std.encode.binary.write" => {
                    vec![Ownership::BorrowedMut, Ownership::Borrowed, Ownership::Copy]
                }
                "std.encode.csv.read_record" => vec![Ownership::BorrowedMut],
                "std.encode.csv.reader" => vec![Ownership::Owned, Ownership::Borrowed],
                "std.encode.csv.reader_with_mode" => {
                    vec![Ownership::Owned, Ownership::Borrowed, Ownership::Borrowed]
                }
                "std.encode.csv.write_record" => vec![
                    Ownership::BorrowedMut,
                    Ownership::Owned,
                    Ownership::Borrowed,
                ],
                "std.encode.hex.decode" => vec![Ownership::Borrowed],
                "std.encode.hex.encode" => vec![Ownership::Borrowed, Ownership::Copy],
                "std.encode.json.decode" => vec![Ownership::Borrowed, Ownership::Borrowed],
                "std.encode.json.decoder" => vec![Ownership::Borrowed],
                "std.encode.json.encode" => vec![Ownership::Borrowed, Ownership::Borrowed],
                "std.encode.json.encoder" => vec![Ownership::Borrowed],
                "std.encode.json.parse" => vec![Ownership::Borrowed, Ownership::Borrowed],
                "std.encode.json.read" => vec![Ownership::BorrowedMut, Ownership::Borrowed],
                "std.encode.json.write" => vec![
                    Ownership::BorrowedMut,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                "std.encode.json.stringify" => vec![Ownership::Borrowed],
                _ => vec![Ownership::Borrowed],
            },
            result: Ownership::Owned,
        },
    })
}

fn execution(path: &str) -> ExecutionContractV3 {
    let owner = "runtime/src";
    let connected = P50_ENCODE_FIRST_VALUES.contains(&path)
        || P50_ENCODE_CODEC_VALUES.contains(&path)
        || P50_ENCODE_SECOND_CODEC_VALUES.contains(&path)
        || P50_ENCODE_THIRD_CODEC_VALUES.contains(&path)
        || P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path)
        || N116_CSV_VALUES.contains(&path);
    let owner_scope = if N116_CSV_VALUES.contains(&path) {
        "N116"
    } else if P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-test-only-001"
    } else if P50_ENCODE_THIRD_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-multi-layer-gap-005"
    } else if P50_ENCODE_SECOND_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-multi-layer-gap-003"
    } else if P50_ENCODE_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-multi-layer-gap-001"
    } else {
        "P50-encode-portable-std-test-only-001"
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: if connected {
            ExecutionRouteV3::DirectNative {
                abi_key: AbiKey::new(format!("abi:value:{path}")),
            }
        } else {
            ExecutionRouteV3::Unsupported {
                reason: "canonical pathへjoin済みのLLVM/native providerがない".into(),
                owner: owner.into(),
                reopen_condition: "canonical signatureを満たすproviderとfamily fixtureを追加する"
                    .into(),
            }
        },
        availability: availability(connected, owner_scope),
        evidence_policy: EvidencePolicy {
            fixtures: if N116_CSV_VALUES.contains(&path) {
                vec![
                    "tools/reml/tests/fixtures/reliability/io/csv_record_recovery.reml"
                        .into(),
                ]
            } else if connected {
                vec!["runtime/src/lib.rs".into()]
            } else {
                vec![owner.into()]
            },
            required_engines: if connected {
                vec![Engine::DirectRuntime, Engine::LlvmAot]
            } else {
                Vec::new()
            },
            owner: if connected {
                owner_scope.into()
            } else {
                "SIC2-W7-encode-FG5".into()
            },
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if connected {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            owner.into()
        },
    }
}

fn availability(connected: bool, owner_scope: &str) -> AvailabilityContract {
    let ev = |status| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "frontend family hookで登録済み".into()
        } else if status == Availability::Unsupported {
            "exact execution providerなし".into()
        } else {
            "optional engine/targetは未監査".into()
        },
        owner: if connected {
            owner_scope.into()
        } else {
            "SIC2-W7-encode-FG5".into()
        },
        evidence: (status == Availability::Supported)
            .then(|| "compiler/analysis/src/typeck/driver/stdlib_surface/values/encode.rs".into())
            .into_iter()
            .collect(),
        reopen_condition: "providerまたはengine evidenceが変化する".into(),
    };
    AvailabilityContract {
        engines: vec![
            EngineAvailability {
                engine: Engine::Frontend,
                availability: ev(Availability::Supported),
            },
            EngineAvailability {
                engine: Engine::LlvmAot,
                availability: ev(if connected {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                }),
            },
            EngineAvailability {
                engine: Engine::DirectRuntime,
                availability: ev(if connected {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                }),
            },
        ],
        targets: vec![TargetAvailability {
            target: "native".into(),
            availability: ev(if connected {
                Availability::Supported
            } else {
                Availability::NotAudited
            }),
        }],
        required_features: Vec::new(),
    }
}

fn direct_symbol(path: &str) -> &'static str {
    match path {
        "std.encode.json.array" => "reml_std_encode_json_array_v1",
        "std.encode.json.bool" => "reml_std_encode_json_bool_v1",
        "std.encode.json.null" => "reml_std_encode_json_null_v1",
        "std.encode.json.number" => "reml_std_encode_json_number_v1",
        "std.encode.json.object" => "reml_std_encode_json_object_v1",
        "std.encode.json.string" => "reml_std_encode_json_string_v1",
        "std.encode.base64.decode" => "reml_std_encode_base64_decode_v1",
        "std.encode.base64.encode" => "reml_std_encode_base64_encode_v1",
        "std.encode.binary.read" => "reml_std_encode_binary_read_v1",
        "std.encode.binary.write" => "reml_std_encode_binary_write_v1",
        "std.encode.csv.read_record" => "reml_std_encode_csv_read_record_v2",
        "std.encode.csv.reader" => "reml_std_encode_csv_reader_v2",
        "std.encode.csv.reader_with_mode" => "reml_std_encode_csv_reader_with_mode_v1",
        "std.encode.csv.write_record" => "reml_std_encode_csv_write_record_v1",
        "std.encode.hex.decode" => "reml_std_encode_hex_decode_v1",
        "std.encode.hex.encode" => "reml_std_encode_hex_encode_v1",
        "std.encode.json.decode" => "reml_std_encode_json_decode_v1",
        "std.encode.json.decoder" => "reml_std_encode_json_decoder_v1",
        "std.encode.json.encode" => "reml_std_encode_json_encode_v1",
        "std.encode.json.encoder" => "reml_std_encode_json_encoder_v1",
        "std.encode.json.parse" => "reml_std_encode_json_parse_v1",
        "std.encode.json.read" => "reml_std_encode_json_read_v1",
        "std.encode.json.write" => "reml_std_encode_json_write_v1",
        "std.encode.json.stringify" => "reml_std_encode_json_stringify_v1",
        _ => unreachable!("fixed P50 encode path"),
    }
}

fn direct_abi(path: &str) -> ArtifactAbiContractV3 {
    let parameter = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let value = |name: &str| parameter(name, Ownership::Borrowed);
    let owned = |name: &str| parameter(name, Ownership::Owned);
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let parameters = match path {
        "std.encode.json.null" => vec![],
        "std.encode.json.string" | "std.encode.json.bool" | "std.encode.json.number" => {
            vec![value("value")]
        }
        "std.encode.json.array" => vec![value("values")],
        "std.encode.json.object" => vec![value("values")],
        "std.encode.base64.decode" => vec![string("input"), value("options")],
        "std.encode.base64.encode" => vec![value("input"), value("options")],
        "std.encode.binary.read" => vec![value("reader"), value("endian")],
        "std.encode.binary.write" => {
            vec![value("writer"), value("value"), value("endian")]
        }
        "std.encode.csv.read_record" => vec![parameter("reader", Ownership::BorrowedMut)],
        "std.encode.csv.reader" => vec![owned("reader"), value("options")],
        "std.encode.csv.reader_with_mode" => vec![owned("reader"), value("options"), value("mode")],
        "std.encode.csv.write_record" => {
            vec![value("writer"), owned("fields"), value("options")]
        }
        "std.encode.hex.decode" => vec![string("input")],
        "std.encode.hex.encode" => vec![value("input"), value("letter_case")],
        "std.encode.json.decode" => vec![string("input"), value("options")],
        "std.encode.json.decoder" => vec![value("options")],
        "std.encode.json.encode" => vec![value("value"), value("options")],
        "std.encode.json.encoder" => vec![value("options")],
        "std.encode.json.parse" => vec![string("input"), value("limits")],
        "std.encode.json.read" => vec![value("reader"), value("options")],
        "std.encode.json.write" => {
            vec![value("writer"), value("value"), value("options")]
        }
        "std.encode.json.stringify" => vec![value("value")],
        _ => unreachable!("fixed P50 encode path"),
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
            result: if matches!(
                path,
                "std.encode.base64.encode" | "std.encode.hex.encode" | "std.encode.json.stringify"
            ) {
                AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                }
            } else {
                AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                }
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: direct_symbol(path).into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-encode-value-v1".into(),
            source_owner: if N116_CSV_VALUES.contains(&path) {
                "runtime/src/encode_codec/csv_reader.rs"
            } else if P50_ENCODE_CODEC_VALUES.contains(&path)
                || P50_ENCODE_SECOND_CODEC_VALUES.contains(&path)
                || P50_ENCODE_THIRD_CODEC_VALUES.contains(&path)
                || P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path)
            {
                "runtime/src/encode_codec.rs"
            } else {
                "runtime/src/lib.rs"
            }
            .into(),
            implementation_hook: None,
        }],
        runtime_owner: if N116_CSV_VALUES.contains(&path) {
            "runtime/src/encode_codec/csv_reader.rs"
        } else if P50_ENCODE_CODEC_VALUES.contains(&path)
            || P50_ENCODE_SECOND_CODEC_VALUES.contains(&path)
            || P50_ENCODE_THIRD_CODEC_VALUES.contains(&path)
            || P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path)
        {
            "runtime/src/encode_codec.rs"
        } else {
            "runtime/src/lib.rs"
        }
        .into(),
        native_owner: "not-applicable".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encode_contract_groups_74_values_into_10_lanes() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 65);
        assert_eq!(contract.frontend.len(), 65);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
        assert_eq!(contract.artifact_abis.len(), 42);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .map(|entry| entry.subfamily.as_deref().unwrap())
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            6
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Type)
                .count(),
            17
        );
    }

}
