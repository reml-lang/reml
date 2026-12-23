//! Source for the `std.encode` value surface.

use super::*;
use crate::stdlib::*;

const MERGE_PATCHES: &str = "std.encode.schema.merge_patches";
const PREPARE_MAPPING: &str = "std.encode.schema.prepare_mapping";
const APPLY_MAPPING: &str = "std.encode.schema.apply_mapping";
const N115_MAPPING_VALUES: &[&str] = &[PREPARE_MAPPING, APPLY_MAPPING];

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
    "std.encode.manifest.as_manifest",
    "std.encode.manifest.declared_effects",
    "std.encode.manifest.iter_dsl",
    "std.encode.manifest.load_manifest",
    "std.encode.manifest.prepare_manifest",
    "std.encode.manifest.update_dsl_signature",
    "std.encode.manifest.validate_manifest",
    "std.encode.schema.apply_patch",
    APPLY_MAPPING,
    "std.encode.schema.as_metric",
    "std.encode.schema.auto_fix_quality_issues",
    "std.encode.schema.auto_version_schema",
    "std.encode.schema.check_compatibility",
    "std.encode.schema.combine_patches",
    "std.encode.schema.diff",
    "std.encode.schema.identity_patch",
    "std.encode.schema.infer_schema",
    "std.encode.schema.intersect_schemas",
    "std.encode.schema.map_schema",
    MERGE_PATCHES,
    "std.encode.schema.merge_stats",
    "std.encode.schema.plan",
    PREPARE_MAPPING,
    "std.encode.schema.project_schema",
    "std.encode.schema.replace_field_type",
    "std.encode.schema.schema",
    "std.encode.schema.set_description",
    "std.encode.schema.set_required",
    "std.encode.schema.transform_data",
    "std.encode.schema.union_schemas",
    "std.encode.schema.update_stats",
    "std.encode.schema.validate_data_quality",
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
    "std.encode.manifest.declared_effects",
    "std.encode.manifest.iter_dsl",
];

const P50_ENCODE_SECOND_VALUES: &[&str] = &[
    "std.encode.manifest.load_manifest",
    "std.encode.manifest.update_dsl_signature",
    "std.encode.manifest.validate_manifest",
    "std.encode.schema.apply_patch",
    "std.encode.schema.as_metric",
    "std.encode.schema.auto_fix_quality_issues",
    "std.encode.schema.auto_version_schema",
    "std.encode.schema.check_compatibility",
];

const N111_MANIFEST_VALUES: &[&str] = &[
    "std.encode.manifest.as_manifest",
    "std.encode.manifest.prepare_manifest",
];

const N116_CSV_VALUES: &[&str] = &[
    "std.encode.csv.read_record",
    "std.encode.csv.reader",
    "std.encode.csv.reader_with_mode",
];

const P50_ENCODE_THIRD_VALUES: &[&str] = &[
    "std.encode.schema.combine_patches",
    "std.encode.schema.diff",
    "std.encode.schema.identity_patch",
    "std.encode.schema.infer_schema",
    "std.encode.schema.intersect_schemas",
    "std.encode.schema.map_schema",
    "std.encode.schema.merge_stats",
    "std.encode.schema.plan",
];

const P50_ENCODE_FOURTH_VALUES: &[&str] = &[
    "std.encode.schema.project_schema",
    "std.encode.schema.replace_field_type",
    "std.encode.schema.schema",
    "std.encode.schema.set_description",
    "std.encode.schema.set_required",
    "std.encode.schema.transform_data",
    "std.encode.schema.union_schemas",
    "std.encode.schema.update_stats",
];

const P50_ENCODE_FIFTH_VALUES: &[&str] = &["std.encode.schema.validate_data_quality"];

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
    ("Manifest", &[], "manifest"),
    ("ValidatedConfigManifest", &[], "manifest"),
    ("DslEntry", &[], "manifest"),
    ("DslCategory", &[], "manifest"),
    ("DslExportRef", &[], "manifest"),
    ("Json", &[], "json"),
    ("Schema", &["T"], "schema_build_quality"),
    ("SchemaBuilder", &["T"], "schema_build_quality"),
    ("SchemaRecord", &["T"], "schema_build_quality"),
    ("Patch", &["T"], "schema_diff_patch"),
    ("PatchConflict", &[], "schema_diff_patch"),
    ("SchemaDiff", &["T"], "schema_diff_patch"),
    ("ChangeSet", &[], "schema_diff_patch"),
    ("DataQualityRule", &["T"], "schema_build_quality"),
    ("QualitySeverity", &[], "schema_build_quality"),
    ("QualityViolation", &[], "schema_build_quality"),
    ("QualityReport", &[], "schema_build_quality"),
    ("DataError", &[], "schema_build_quality"),
    ("ColumnStats", &[], "schema_stats_advanced"),
    ("MetricPoint", &["T"], "schema_stats_advanced"),
    ("TypeRef", &["T"], "schema_diff_patch"),
    ("FieldAttribute", &[], "schema_diff_patch"),
    ("Field", &["T"], "schema_diff_patch"),
    ("FieldChange", &["T"], "schema_diff_patch"),
    ("SchemaVersion", &[], "schema_stats_advanced"),
    ("SchemaVersionError", &[], "schema_stats_advanced"),
    ("CompatibilityResult", &[], "schema_stats_advanced"),
    ("FieldMapping", &[], "schema_stats_advanced"),
    ("FieldConversion", &[], "schema_stats_advanced"),
    ("ValidatedMapping", &["T", "U"], "schema_stats_advanced"),
    ("MappingError", &[], "schema_stats_advanced"),
    ("TransformError", &[], "schema_stats_advanced"),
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
    ("JsonDecode", &[], "json"),
    ("JsonDecodeOptions", &[], "json"),
    ("JsonDecoder", &["T"], "json"),
    ("JsonEncode", &[], "json"),
    ("JsonEncoder", &["T"], "json"),
    ("JsonLimits", &[], "json"),
    ("JsonWriteOptions", &[], "json"),
];

const QUALITY_SEVERITY_CONSTRUCTORS: &[(&str, u32)] = &[
    ("QualitySeverity::Info", 0),
    ("QualitySeverity::Warning", 1),
    ("QualitySeverity::Error", 2),
    ("QualitySeverity::Critical", 3),
];

const ENDIAN_CONSTRUCTORS: &[(&str, u32)] = &[("Endian::Big", 0), ("Endian::Little", 1)];
const LETTER_CASE_CONSTRUCTORS: &[(&str, u32)] =
    &[("LetterCase::Lower", 0), ("LetterCase::Upper", 1)];
const CSV_READ_MODE_CONSTRUCTORS: &[(&str, u32)] = &[
    ("CsvReadMode::FailFast", 0),
    ("CsvReadMode::RecoverRecord", 1),
];

const PATCH_CONFLICT_CONSTRUCTORS: &[(&str, u32)] = &[
    ("PatchConflict::Required", 0),
    ("PatchConflict::FieldType", 1),
    ("PatchConflict::Description", 2),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES.iter().map(|path| surface(path)).collect::<Vec<_>>();
    surfaces.extend(
        TYPES
            .iter()
            .map(|(path, parameters, lane)| type_surface(path, parameters, lane)),
    );
    surfaces.extend(
        QUALITY_SEVERITY_CONSTRUCTORS
            .iter()
            .chain(ENDIAN_CONSTRUCTORS.iter())
            .chain(LETTER_CASE_CONSTRUCTORS.iter())
            .chain(CSV_READ_MODE_CONSTRUCTORS)
            .chain(PATCH_CONFLICT_CONSTRUCTORS)
            .map(|(path, tag)| constructor_surface(path, *tag)),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES.iter().map(|path| frontend(path)).collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|(path, _, _)| type_frontend(path)));
    frontend.extend(
        QUALITY_SEVERITY_CONSTRUCTORS
            .iter()
            .chain(ENDIAN_CONSTRUCTORS.iter())
            .chain(LETTER_CASE_CONSTRUCTORS.iter())
            .chain(CSV_READ_MODE_CONSTRUCTORS)
            .chain(PATCH_CONFLICT_CONSTRUCTORS)
            .map(|(path, _)| constructor_frontend(path)),
    );
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUES
        .iter()
        .map(|path| execution(path))
        .collect::<Vec<_>>();
    let mut artifact_abis = P50_ENCODE_FIRST_VALUES
        .iter()
        .chain(P50_ENCODE_SECOND_VALUES.iter())
        .chain(P50_ENCODE_THIRD_VALUES.iter())
        .chain(P50_ENCODE_FOURTH_VALUES.iter())
        .chain(P50_ENCODE_FIFTH_VALUES.iter())
        .chain(P50_ENCODE_CODEC_VALUES.iter())
        .chain(P50_ENCODE_SECOND_CODEC_VALUES.iter())
        .chain(P50_ENCODE_THIRD_CODEC_VALUES.iter())
        .chain(P50_ENCODE_FOURTH_CODEC_VALUES.iter())
        .chain(N111_MANIFEST_VALUES.iter())
        .chain(N116_CSV_VALUES)
        .chain([&MERGE_PATCHES])
        .chain(N115_MAPPING_VALUES)
        .map(|path| direct_abi(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn type_surface(path: &str, parameters: &[&str], lane: &str) -> SurfaceCatalogEntry {
    let var = || TypeExpr::variable("T");
    let named = |name: &str, arguments| TypeExpr::named(name, arguments);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let function = |parameters, result| TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    };
    let field = || named("Field", vec![var()]);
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
        "SchemaRecord" => TypeDeclarationKind::Alias {
            target: named("Schema", vec![var()]),
        },
        "TypeRef" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/core/src/data/schema.rs".into(),
        },
        "FieldAttribute" | "DslCategory" => TypeDeclarationKind::Alias { target: string() },
        "DslExportRef" => record(vec![
            ("name", string()),
            (
                "signature",
                named(
                    "Option",
                    vec![named("DslExportSignature", vec![named("Json", vec![])])],
                ),
            ),
        ]),
        "DslEntry" => record(vec![
            ("entry", named("Path", vec![])),
            (
                "exports",
                named("List", vec![named("DslExportRef", vec![])]),
            ),
            ("kind", named("DslCategory", vec![])),
            (
                "expect_effects",
                named("Set", vec![named("EffectTag", vec![])]),
            ),
            ("allow_prerelease", boolean()),
            (
                "capabilities",
                named("List", vec![named("CapabilityId", vec![])]),
            ),
            ("summary", named("Option", vec![string()])),
        ]),
        "DataQualityRule" => record(vec![
            ("name", string()),
            ("description", string()),
            (
                "validator",
                function(
                    vec![var()],
                    named("Result", vec![unit(), named("QualityViolation", vec![])]),
                ),
            ),
            ("severity", named("QualitySeverity", vec![])),
        ]),
        "QualitySeverity" => TypeDeclarationKind::Sum {
            constructors: QUALITY_SEVERITY_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "PatchConflict" => TypeDeclarationKind::Sum {
            constructors: PATCH_CONFLICT_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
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
        "JsonDecode" => json_trait_declaration(true),
        "JsonEncode" => json_trait_declaration(false),
        "CsvReader" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/encode_codec.rs::CsvReader".into(),
        },
        "JsonDecoder" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/encode_codec.rs::JsonDecoder".into(),
        },
        "JsonEncoder" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/encode_codec.rs::JsonEncoder".into(),
        },
        "QualityViolation" => record(vec![("diagnostic", named("Diagnostic", vec![]))]),
        "Field" => record(vec![
            ("data_type", named("TypeRef", vec![var()])),
            ("description", named("Option", vec![string()])),
            ("name", string()),
            ("required", boolean()),
        ]),
        "FieldChange" => record(vec![
            ("name", string()),
            ("previous", field()),
            ("current", field()),
            (
                "attributes",
                named("List", vec![named("FieldAttribute", vec![])]),
            ),
        ]),
        "SchemaDiff" => record(vec![
            ("added", named("List", vec![field()])),
            ("removed", named("List", vec![field()])),
            (
                "modified",
                named("List", vec![named("FieldChange", vec![var()])]),
            ),
        ]),
        "MetricPoint" => record(vec![
            ("name", string()),
            ("value", var()),
            ("timestamp", named("Timestamp", vec![])),
            ("tags", named("Map", vec![string(), string()])),
            ("audit_id", named("Option", vec![string()])),
        ]),
        "FieldMapping" => record(vec![("description", string())]),
        "FieldConversion" => record(vec![
            (
                "convert",
                function(
                    vec![named("Json", vec![])],
                    named("Result", vec![named("Json", vec![]), string()]),
                ),
            ),
            ("source", string()),
            ("target", string()),
        ]),
        "SchemaVersionError" => record(vec![("component", string()), ("version", string())]),
        "MappingError" => record(vec![("code", string())]),
        "TransformError" => record(vec![
            ("code", string()),
            ("field", named("Option", vec![string()])),
            ("reason", string()),
        ]),
        _ => TypeDeclarationKind::Opaque {
            layout_owner: match path {
                "Manifest" => "runtime/core/src/config/manifest_bridge.rs",
                "ValidatedConfigManifest" => "runtime/core/src/config/manifest_bridge.rs",
                "Json" => "runtime/core/src/data/json.rs",
                "Schema" | "SchemaBuilder" => "runtime/core/src/data/schema.rs",
                "Patch" => "runtime/src/lib.rs::RuntimeSchemaPatchHandle",
                "ChangeSet" => "runtime/core/src/data/change_set.rs",
                "QualityReport" | "ColumnStats" | "DataError" => "runtime/core/src/data/quality_stats.rs",
                "SchemaVersion" | "CompatibilityResult" => "runtime/core/src/data/schema.rs",
                "ValidatedMapping" => "runtime/src/schema_mapping_abi.rs",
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

fn json_trait_declaration(decode: bool) -> TypeDeclarationKind {
    let name = if decode { "JsonDecode" } else { "JsonEncode" };
    let self_ty = TypeExpr::variable("Self");
    TypeDeclarationKind::Trait {
        associated_types: Vec::new(),
        methods: vec![Signature {
            id: format!(
                "{name}.{}",
                if decode { "decode_json" } else { "encode_json" }
            ),
            type_parameters: Vec::new(),
            parameters: vec![Parameter {
                name: if decode { "json" } else { "self" }.into(),
                ty: if decode {
                    TypeExpr::named("Json", vec![])
                } else {
                    self_ty.clone()
                },
            }],
            result: TypeExpr::named(
                "Result",
                vec![
                    if decode {
                        self_ty
                    } else {
                        TypeExpr::named("Json", vec![])
                    },
                    TypeExpr::named(if decode { "DecodeError" } else { "EncodeError" }, vec![]),
                ],
            ),
            effects: EffectSet::default(),
            ownership: OwnershipContract {
                parameters: vec![Ownership::Borrowed],
                result: Ownership::Owned,
            },
        }],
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
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let parameters = match path {
        "PatchConflict::Required" => vec![
            string(),
            TypeExpr::primitive(PrimitiveType::Bool),
            TypeExpr::primitive(PrimitiveType::Bool),
        ],
        "PatchConflict::FieldType" => vec![string(), string(), string()],
        "PatchConflict::Description" => {
            let description = TypeExpr::named("Option", vec![string()]);
            vec![string(), description.clone(), description]
        }
        _ => Vec::new(),
    };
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
                "PatchConflict" => "schema_diff_patch",
                _ => "schema_build_quality",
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
        && !P50_ENCODE_SECOND_VALUES.contains(&path)
        && !P50_ENCODE_THIRD_VALUES.contains(&path)
        && !P50_ENCODE_FOURTH_VALUES.contains(&path)
        && !P50_ENCODE_FIFTH_VALUES.contains(&path)
        && !P50_ENCODE_CODEC_VALUES.contains(&path)
        && !P50_ENCODE_SECOND_CODEC_VALUES.contains(&path)
        && !P50_ENCODE_THIRD_CODEC_VALUES.contains(&path)
        && !P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path)
        && !N111_MANIFEST_VALUES.contains(&path)
        && !N116_CSV_VALUES.contains(&path)
        && path != MERGE_PATCHES
        && !N115_MAPPING_VALUES.contains(&path)
    {
        return None;
    }
    let named = |name: &str, arguments| TypeExpr::named(name, arguments);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let json = || named("Json", vec![]);
    let manifest = || named("Manifest", vec![]);
    let var = || TypeExpr::variable("T");
    let schema = || named("Schema", vec![var()]);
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
        "std.encode.manifest.declared_effects" => (
            vec![],
            vec![manifest(), string()],
            named(
                "Result",
                vec![
                    named("Set", vec![named("EffectTag", vec![])]),
                    named("Diagnostic", vec![]),
                ],
            ),
        ),
        "std.encode.manifest.iter_dsl" => (
            vec![],
            vec![manifest()],
            named(
                "Iter",
                vec![named("Tuple", vec![string(), named("DslEntry", vec![])])],
            ),
        ),
        "std.encode.manifest.load_manifest" => (
            vec![],
            vec![named("Path", vec![])],
            named("Result", vec![manifest(), named("Diagnostic", vec![])]),
        ),
        "std.encode.manifest.validate_manifest" => (
            vec![],
            vec![manifest()],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    named("Diagnostic", vec![]),
                ],
            ),
        ),
        "std.encode.manifest.prepare_manifest" => (
            vec![],
            vec![manifest()],
            named(
                "Result",
                vec![
                    named("ValidatedConfigManifest", vec![]),
                    named("Diagnostic", vec![]),
                ],
            ),
        ),
        "std.encode.manifest.as_manifest" => (
            vec![],
            vec![named("ValidatedConfigManifest", vec![])],
            manifest(),
        ),
        "std.encode.manifest.update_dsl_signature" => (
            vec![],
            vec![
                manifest(),
                string(),
                named("DslExportSignature", vec![json()]),
            ],
            manifest(),
        ),
        "std.encode.schema.apply_patch" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![schema(), named("Patch", vec![var()])],
            schema(),
        ),
        "std.encode.schema.as_metric" => (
            vec![],
            vec![named("ColumnStats", vec![])],
            named(
                "List",
                vec![named(
                    "MetricPoint",
                    vec![TypeExpr::primitive(PrimitiveType::Float)],
                )],
            ),
        ),
        "std.encode.schema.auto_fix_quality_issues" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![
                var(),
                named("List", vec![named("DataQualityRule", vec![var()])]),
            ],
            named("Result", vec![var(), named("DataError", vec![])]),
        ),
        "std.encode.schema.validate_data_quality" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![
                named("Iter", vec![var()]),
                named("List", vec![named("DataQualityRule", vec![var()])]),
            ],
            named("QualityReport", vec![]),
        ),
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
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["JsonDecode".into()],
            }],
            vec![string(), named("JsonDecodeOptions", vec![])],
            named("Result", vec![var(), named("DecodeError", vec![])]),
        ),
        "std.encode.json.decoder" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["JsonDecode".into()],
            }],
            vec![named("JsonDecodeOptions", vec![])],
            named("JsonDecoder", vec![var()]),
        ),
        "std.encode.json.encode" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["JsonEncode".into()],
            }],
            vec![var(), named("JsonWriteOptions", vec![])],
            named("Result", vec![string(), named("EncodeError", vec![])]),
        ),
        "std.encode.json.encoder" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec!["JsonEncode".into()],
            }],
            vec![named("JsonWriteOptions", vec![])],
            named("JsonEncoder", vec![var()]),
        ),
        "std.encode.json.parse" => (
            vec![],
            vec![string(), named("JsonLimits", vec![])],
            named("Result", vec![json(), named("DecodeError", vec![])]),
        ),
        "std.encode.json.read" => (
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: vec!["JsonDecode".into()],
                },
                TypeParameter {
                    name: "R".into(),
                    constraints: vec!["Reader".into()],
                },
            ],
            vec![TypeExpr::variable("R"), named("JsonDecodeOptions", vec![])],
            named("Result", vec![var(), named("DecodeError", vec![])]),
        ),
        "std.encode.json.write" => (
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: vec!["JsonEncode".into()],
                },
                TypeParameter {
                    name: "W".into(),
                    constraints: vec!["Writer".into()],
                },
            ],
            vec![
                TypeExpr::variable("W"),
                var(),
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
        "std.encode.schema.auto_version_schema" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![schema(), schema()],
            named(
                "Result",
                vec![
                    named("SchemaVersion", vec![]),
                    named("SchemaVersionError", vec![]),
                ],
            ),
        ),
        "std.encode.schema.check_compatibility" => (
            vec![],
            vec![
                named("SchemaVersion", vec![]),
                named("SchemaVersion", vec![]),
            ],
            named("CompatibilityResult", vec![]),
        ),
        "std.encode.schema.combine_patches" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![named("Patch", vec![var()]), named("Patch", vec![var()])],
            named("Patch", vec![var()]),
        ),
        MERGE_PATCHES => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![named("Patch", vec![var()]), named("Patch", vec![var()])],
            named(
                "Result",
                vec![named("Patch", vec![var()]), named("PatchConflict", vec![])],
            ),
        ),
        "std.encode.schema.diff" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![schema(), schema()],
            named("SchemaDiff", vec![var()]),
        ),
        "std.encode.schema.identity_patch" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![],
            named("Patch", vec![var()]),
        ),
        "std.encode.schema.infer_schema" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![named("Iter", vec![json()])],
            named("Result", vec![schema(), named("DataError", vec![])]),
        ),
        "std.encode.schema.intersect_schemas" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![named("List", vec![schema()])],
            named("Option", vec![schema()]),
        ),
        "std.encode.schema.map_schema" => (
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: vec![],
                },
                TypeParameter {
                    name: "U".into(),
                    constraints: vec![],
                },
            ],
            vec![
                named("Schema", vec![TypeExpr::variable("T")]),
                named("Schema", vec![TypeExpr::variable("U")]),
                named("FieldMapping", vec![]),
            ],
            named(
                "Result",
                vec![
                    named("Schema", vec![TypeExpr::variable("U")]),
                    named("MappingError", vec![]),
                ],
            ),
        ),
        PREPARE_MAPPING | APPLY_MAPPING => {
            let source = TypeExpr::variable("T");
            let target = TypeExpr::variable("U");
            let plan = named("ValidatedMapping", vec![source.clone(), target.clone()]);
            let result = |ok, err| named("Result", vec![ok, err]);
            let function = |parameters, result| TypeExpr::Function {
                parameters,
                result: Box::new(result),
                effects: EffectSet::default(),
            };
            let (parameters, output) = if path == PREPARE_MAPPING {
                (
                    vec![
                        schema(),
                        named("Schema", vec![target.clone()]),
                        named("FieldMapping", vec![]),
                        named("List", vec![named("FieldConversion", vec![])]),
                        function(vec![source], result(json(), string())),
                        function(vec![json()], result(target, string())),
                    ],
                    result(plan, named("MappingError", vec![])),
                )
            } else {
                (
                    vec![plan, source],
                    result(target, named("TransformError", vec![])),
                )
            };
            (
                ["T", "U"]
                    .iter()
                    .map(|name| TypeParameter {
                        name: (*name).into(),
                        constraints: vec![],
                    })
                    .collect(),
                parameters,
                output,
            )
        }
        "std.encode.schema.merge_stats" => (
            vec![],
            vec![named("ColumnStats", vec![]), named("ColumnStats", vec![])],
            named("ColumnStats", vec![]),
        ),
        "std.encode.schema.plan" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![schema(), schema()],
            named("ChangeSet", vec![]),
        ),
        "std.encode.schema.project_schema" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![schema(), named("List", vec![string()])],
            schema(),
        ),
        "std.encode.schema.replace_field_type" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![string(), string()],
            named("Patch", vec![var()]),
        ),
        "std.encode.schema.schema" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![
                string(),
                TypeExpr::Function {
                    parameters: vec![named("SchemaBuilder", vec![var()])],
                    result: Box::new(TypeExpr::primitive(PrimitiveType::Unit)),
                    effects: EffectSet::default(),
                },
            ],
            schema(),
        ),
        "std.encode.schema.set_description" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![string(), named("Option", vec![string()])],
            named("Patch", vec![var()]),
        ),
        "std.encode.schema.set_required" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![string(), boolean()],
            named("Patch", vec![var()]),
        ),
        "std.encode.schema.transform_data" => (
            vec![
                TypeParameter {
                    name: "T".into(),
                    constraints: vec![],
                },
                TypeParameter {
                    name: "U".into(),
                    constraints: vec![],
                },
            ],
            vec![
                TypeExpr::variable("T"),
                named("Schema", vec![TypeExpr::variable("T")]),
                named("Schema", vec![TypeExpr::variable("U")]),
            ],
            named(
                "Result",
                vec![TypeExpr::variable("U"), named("TransformError", vec![])],
            ),
        ),
        "std.encode.schema.union_schemas" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: vec![],
            }],
            vec![named("List", vec![schema()])],
            schema(),
        ),
        "std.encode.schema.update_stats" => (
            vec![],
            vec![named("ColumnStats", vec![]), named("Iter", vec![json()])],
            named(
                "Result",
                vec![named("ColumnStats", vec![]), named("Diagnostic", vec![])],
            ),
        ),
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
        } else if path == "std.encode.manifest.load_manifest" {
            EffectSet {
                effects: vec!["io".into(), "config".into()],
                open_row: None,
            }
        } else if path == "std.encode.schema.infer_schema" {
            EffectSet {
                effects: vec!["audit".into()],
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
                "std.encode.manifest.declared_effects" => {
                    vec![Ownership::Borrowed, Ownership::Borrowed]
                }
                "std.encode.manifest.update_dsl_signature" => vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                "std.encode.schema.auto_fix_quality_issues" => {
                    vec![Ownership::Borrowed, Ownership::Borrowed]
                }
                "std.encode.schema.apply_patch"
                | "std.encode.schema.auto_version_schema"
                | "std.encode.schema.check_compatibility"
                | "std.encode.schema.combine_patches"
                | MERGE_PATCHES
                | APPLY_MAPPING
                | "std.encode.schema.diff"
                | "std.encode.schema.merge_stats"
                | "std.encode.schema.plan" => {
                    vec![Ownership::Borrowed, Ownership::Borrowed]
                }
                "std.encode.schema.identity_patch" => vec![],
                "std.encode.schema.infer_schema" => vec![Ownership::Owned],
                "std.encode.schema.intersect_schemas" => vec![Ownership::Borrowed],
                "std.encode.schema.map_schema" => vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                "std.encode.schema.project_schema"
                | "std.encode.schema.replace_field_type"
                | "std.encode.schema.schema"
                | "std.encode.schema.set_description"
                | "std.encode.schema.set_required" => {
                    vec![Ownership::Borrowed, Ownership::Borrowed]
                }
                "std.encode.schema.transform_data" => vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                PREPARE_MAPPING => vec![Ownership::Borrowed; 6],
                "std.encode.schema.union_schemas" => vec![Ownership::Borrowed],
                "std.encode.schema.update_stats" => {
                    vec![Ownership::Borrowed, Ownership::Owned]
                }
                "std.encode.schema.validate_data_quality" => {
                    vec![Ownership::Owned, Ownership::Borrowed]
                }
                _ => vec![Ownership::Borrowed],
            },
            result: Ownership::Owned,
        },
    })
}

fn execution(path: &str) -> ExecutionContractV3 {
    let owner = if N115_MAPPING_VALUES.contains(&path) {
        "runtime/src/schema_mapping_abi.rs"
    } else if path == MERGE_PATCHES {
        "runtime/src/schema_patch_abi.rs"
    } else if path.starts_with("std.encode.schema.") {
        "runtime/native/src/std_encode_schema_exports.c"
    } else {
        "runtime/src"
    };
    let connected = P50_ENCODE_FIRST_VALUES.contains(&path)
        || P50_ENCODE_SECOND_VALUES.contains(&path)
        || P50_ENCODE_THIRD_VALUES.contains(&path)
        || P50_ENCODE_FOURTH_VALUES.contains(&path)
        || P50_ENCODE_FIFTH_VALUES.contains(&path)
        || P50_ENCODE_CODEC_VALUES.contains(&path)
        || P50_ENCODE_SECOND_CODEC_VALUES.contains(&path)
        || P50_ENCODE_THIRD_CODEC_VALUES.contains(&path)
        || P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path)
        || N111_MANIFEST_VALUES.contains(&path)
        || N116_CSV_VALUES.contains(&path)
        || N115_MAPPING_VALUES.contains(&path)
        || path == MERGE_PATCHES;
    let owner_scope = if N115_MAPPING_VALUES.contains(&path) {
        "N115"
    } else if path == MERGE_PATCHES {
        "N114"
    } else if N111_MANIFEST_VALUES.contains(&path) {
        "N111"
    } else if N116_CSV_VALUES.contains(&path) {
        "N116"
    } else if P50_ENCODE_FOURTH_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-test-only-001"
    } else if P50_ENCODE_THIRD_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-multi-layer-gap-005"
    } else if P50_ENCODE_SECOND_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-multi-layer-gap-003"
    } else if P50_ENCODE_CODEC_VALUES.contains(&path) {
        "P50-encoding-portable-std-multi-layer-gap-001"
    } else if P50_ENCODE_FIFTH_VALUES.contains(&path) {
        "P50-encode-portable-std-test-only-005"
    } else if P50_ENCODE_FOURTH_VALUES.contains(&path) {
        "P50-encode-portable-std-test-only-004"
    } else if P50_ENCODE_THIRD_VALUES.contains(&path) {
        "P50-encode-portable-std-test-only-003"
    } else if P50_ENCODE_SECOND_VALUES.contains(&path) {
        "P50-encode-portable-std-test-only-002"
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
                reason: if matches!(
                    path.rsplit('.').next(),
                    Some(
                        "schema"
                            | "infer_schema"
                            | "validate_data_quality"
                            | "auto_fix_quality_issues"
                            | "update_stats"
                            | "merge_stats"
                            | "as_metric"
                    )
                ) {
                    "現存C facadeはstubまたはcanonical generic signatureと異なるためexact providerとして昇格できない".into()
                } else {
                    "canonical pathへjoin済みのLLVM/native providerがない".into()
                },
                owner: owner.into(),
                reopen_condition: "canonical signatureを満たすproviderとfamily fixtureを追加する"
                    .into(),
            }
        },
        availability: availability(connected, owner_scope),
        evidence_policy: EvidencePolicy {
            fixtures: if N115_MAPPING_VALUES.contains(&path) {
                vec!["tools/reml/tests/fixtures/schema-mapping.reml".into()]
            } else if path == MERGE_PATCHES {
                vec!["tools/reml/tests/fixtures/schema-patch-conflicts.reml".into()]
            } else if N116_CSV_VALUES.contains(&path) {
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
        "std.encode.manifest.declared_effects" => "reml_std_encode_manifest_declared_effects_v1",
        "std.encode.manifest.iter_dsl" => "reml_std_encode_manifest_iter_dsl_v1",
        "std.encode.manifest.load_manifest" => "reml_std_encode_manifest_load_manifest_v1",
        "std.encode.manifest.update_dsl_signature" => {
            "reml_std_encode_manifest_update_dsl_signature_v1"
        }
        "std.encode.manifest.validate_manifest" => "reml_std_encode_manifest_validate_manifest_v1",
        "std.encode.manifest.prepare_manifest" => "reml_std_encode_manifest_prepare_manifest_v1",
        "std.encode.manifest.as_manifest" => "reml_std_encode_manifest_as_manifest_v1",
        "std.encode.schema.apply_patch" => "reml_std_encode_schema_apply_patch_v1",
        "std.encode.schema.as_metric" => "reml_std_encode_schema_as_metric_v1",
        "std.encode.schema.auto_fix_quality_issues" => {
            "reml_std_encode_schema_auto_fix_quality_issues_v1"
        }
        "std.encode.schema.auto_version_schema" => "reml_std_encode_schema_auto_version_schema_v2",
        "std.encode.schema.check_compatibility" => "reml_std_encode_schema_check_compatibility_v2",
        "std.encode.schema.combine_patches" => "reml_std_encode_schema_combine_patches_v1",
        MERGE_PATCHES => "reml_std_encode_schema_merge_patches_v1",
        PREPARE_MAPPING => "reml_std_encode_schema_prepare_mapping_v1",
        APPLY_MAPPING => "reml_std_encode_schema_apply_mapping_v1",
        "std.encode.schema.diff" => "reml_std_encode_schema_diff_v1",
        "std.encode.schema.identity_patch" => "reml_std_encode_schema_identity_patch_v1",
        "std.encode.schema.infer_schema" => "reml_std_encode_schema_infer_schema_v1",
        "std.encode.schema.intersect_schemas" => "reml_std_encode_schema_intersect_schemas_v1",
        "std.encode.schema.map_schema" => "reml_std_encode_schema_map_schema_v1",
        "std.encode.schema.merge_stats" => "reml_std_encode_schema_merge_stats_v1",
        "std.encode.schema.plan" => "reml_std_encode_schema_plan_v1",
        "std.encode.schema.project_schema" => "reml_std_encode_schema_project_schema_v1",
        "std.encode.schema.replace_field_type" => "reml_std_encode_schema_replace_field_type_v1",
        "std.encode.schema.schema" => "reml_std_encode_schema_schema_v1",
        "std.encode.schema.set_description" => "reml_std_encode_schema_set_description_v1",
        "std.encode.schema.set_required" => "reml_std_encode_schema_set_required_v1",
        "std.encode.schema.transform_data" => "reml_std_encode_schema_transform_data_v2",
        "std.encode.schema.union_schemas" => "reml_std_encode_schema_union_schemas_v1",
        "std.encode.schema.update_stats" => "reml_std_encode_schema_update_stats_v1",
        "std.encode.schema.validate_data_quality" => {
            "reml_std_encode_schema_validate_data_quality_v1"
        }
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
        "std.encode.manifest.declared_effects" => {
            vec![value("manifest"), value("dsl")]
        }
        "std.encode.manifest.iter_dsl" => vec![value("manifest")],
        "std.encode.manifest.load_manifest" => vec![value("path")],
        "std.encode.manifest.validate_manifest" => vec![value("manifest")],
        "std.encode.manifest.prepare_manifest" => vec![value("manifest")],
        "std.encode.manifest.as_manifest" => vec![value("validated")],
        "std.encode.manifest.update_dsl_signature" => {
            vec![value("manifest"), value("dsl"), value("signature")]
        }
        "std.encode.schema.apply_patch" => vec![value("schema"), value("patch")],
        "std.encode.schema.as_metric" => vec![value("stats")],
        "std.encode.schema.auto_fix_quality_issues" => {
            vec![value("data"), value("rules")]
        }
        "std.encode.schema.auto_version_schema" => {
            vec![value("old_schema"), value("new_schema")]
        }
        "std.encode.schema.check_compatibility" => {
            vec![value("old_version"), value("new_version")]
        }
        "std.encode.schema.combine_patches" | MERGE_PATCHES => vec![value("left"), value("right")],
        PREPARE_MAPPING => ["from", "to", "descriptor", "converters", "read", "write"]
            .into_iter()
            .map(value)
            .collect(),
        APPLY_MAPPING => vec![value("mapping"), value("input")],
        "std.encode.schema.diff" => vec![value("old"), value("new")],
        "std.encode.schema.identity_patch" => vec![],
        "std.encode.schema.infer_schema" => vec![owned("samples")],
        "std.encode.schema.intersect_schemas" => vec![value("schemas")],
        "std.encode.schema.map_schema" => {
            vec![value("from"), value("to"), value("mapping")]
        }
        "std.encode.schema.merge_stats" => vec![value("left"), value("right")],
        "std.encode.schema.plan" => vec![value("old"), value("new")],
        "std.encode.schema.project_schema" => vec![value("schema"), value("fields")],
        "std.encode.schema.replace_field_type" => {
            vec![value("field_name"), value("next_type")]
        }
        "std.encode.schema.schema" => vec![value("name"), value("build")],
        "std.encode.schema.set_description" => {
            vec![value("field_name"), value("description")]
        }
        "std.encode.schema.set_required" => vec![value("field_name"), value("required")],
        "std.encode.schema.transform_data" => {
            vec![value("data"), value("from_schema"), value("to_schema")]
        }
        "std.encode.schema.union_schemas" => vec![value("schemas")],
        "std.encode.schema.update_stats" => vec![value("column"), owned("values")],
        "std.encode.schema.validate_data_quality" => {
            vec![owned("data"), value("rules")]
        }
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
            abi_variant: if matches!(
                path,
                "std.encode.schema.auto_version_schema"
                    | "std.encode.schema.check_compatibility"
                    | "std.encode.schema.transform_data"
            ) {
                "std-encode-value-v2"
            } else {
                "std-encode-value-v1"
            }
            .into(),
            source_owner: if N115_MAPPING_VALUES.contains(&path) {
                "runtime/src/schema_mapping_abi.rs"
            } else if path == MERGE_PATCHES {
                "runtime/src/schema_patch_abi.rs"
            } else if N116_CSV_VALUES.contains(&path) {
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
        runtime_owner: if N115_MAPPING_VALUES.contains(&path) {
            "runtime/src/schema_mapping_abi.rs"
        } else if path == MERGE_PATCHES {
            "runtime/src/schema_patch_abi.rs"
        } else if N116_CSV_VALUES.contains(&path) {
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
    fn encode_contract_groups_56_values_into_10_lanes() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 119);
        assert_eq!(contract.frontend.len(), 119);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
        assert_eq!(contract.artifact_abis.len(), 56);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .map(|entry| entry.subfamily.as_deref().unwrap())
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            10
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Type)
                .count(),
            50
        );
    }

    #[test]
    fn encode_manifest_schema_and_quality_types_preserve_public_record_boundaries() {
        let contract = catalog_contract();
        let declaration = |path: &str| {
            &contract
                .surfaces
                .iter()
                .find(|surface| {
                    surface.category == StdlibCategory::Type && surface.canonical_path == path
                })
                .unwrap_or_else(|| panic!("std.encode.{path} type declaration"))
                .declaration
        };
        let record_fields = |path: &str| match declaration(path) {
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) => fields,
            other => panic!("std.encode.{path} must be record: {other:?}"),
        };

        assert_eq!(
            record_fields("DslEntry")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            [
                "entry",
                "exports",
                "kind",
                "expect_effects",
                "allow_prerelease",
                "capabilities",
                "summary",
            ]
        );
        assert_eq!(
            record_fields("DataQualityRule")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["name", "description", "validator", "severity"]
        );
        assert_eq!(
            record_fields("Field")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["data_type", "description", "name", "required"]
        );
        assert_eq!(
            record_fields("FieldChange")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["name", "previous", "current", "attributes"]
        );
        assert_eq!(
            record_fields("MetricPoint")
                .iter()
                .map(|field| field.name.as_str())
                .collect::<Vec<_>>(),
            ["name", "value", "timestamp", "tags", "audit_id"]
        );

        match declaration("SchemaRecord") {
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Alias { target },
                ..
            }) => assert_eq!(
                target,
                &TypeExpr::named("Schema", vec![TypeExpr::variable("T")])
            ),
            other => panic!("std.encode.SchemaRecord must alias Schema<T>: {other:?}"),
        }
        match declaration("TypeRef") {
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Opaque { layout_owner },
                ..
            }) => assert_eq!(layout_owner, "runtime/core/src/data/schema.rs"),
            other => panic!("std.encode.TypeRef must be opaque: {other:?}"),
        }
    }
}
