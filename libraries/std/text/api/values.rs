//! Source for the `std.text` value surface and family-specific custom scheme hooks.

use super::*;
use crate::stdlib::*;

/// Inclusive upper bound for each `DecodeLimits` byte count.
pub const UTF8_DECODER_MAX_BYTES: usize = 16 * 1024 * 1024;
pub const TEXT_GENERATE: &str = "std.text.generate";
const GENERATE_FIXTURE: &str =
    "tools/reml/tests/fixtures/reliability/modules/text_generation.reml";

pub const VALUES: &[&str] = &[
    "std.text.append",
    "std.text.builder.finish",
    "std.text.builder.new",
    "std.text.builder.push_str",
    "std.text.byte_len",
    "std.text.bytes.from_list",
    "std.text.bytes.slice_by_byte",
    "std.text.char.is_alphabetic",
    "std.text.char.is_alphanumeric",
    "std.text.char.is_digit",
    "std.text.char.is_numeric",
    "std.text.char.is_punctuation",
    "std.text.char.is_symbol",
    "std.text.char.is_whitespace",
    "std.text.char.is_xid_continue",
    "std.text.char.is_xid_start",
    "std.text.char.utf8_len",
    "std.text.char_at",
    "std.text.contains",
    "std.text.convert.format_bool",
    "std.text.convert.format_float",
    "std.text.convert.format_int",
    "std.text.convert.parse_bool",
    "std.text.convert.parse_finite_float",
    "std.text.convert.parse_float",
    "std.text.convert.parse_int",
    "std.text.display_width",
    "std.text.doc.extract",
    "std.text.doc.render_html",
    "std.text.doc.render_markdown",
    "std.text.doc.run_doctest",
    "std.text.empty",
    "std.text.ends_with",
    "std.text.find",
    "std.text.from_char",
    "std.text.from_int",
    TEXT_GENERATE,
    "std.text.is_empty",
    "std.text.join",
    "std.text.len",
    "std.text.lines",
    "std.text.log_grapheme_stats",
    "std.text.pretty.concat",
    "std.text.pretty.cst_doc",
    "std.text.pretty.cst_printer",
    "std.text.pretty.group",
    "std.text.pretty.line",
    "std.text.pretty.nest",
    "std.text.pretty.render",
    "std.text.pretty.softline",
    "std.text.pretty.text",
    "std.text.regex.compile",
    "std.text.regex.is_match",
    "std.text.regex.options.default",
    "std.text.regex.run",
    "std.text.regex.run_mode.default",
    "std.text.regex.to_diagnostic",
    "std.text.replace",
    "std.text.split",
    "std.text.split_once",
    "std.text.split_whitespace",
    "std.text.starts_with",
    "std.text.string.all",
    "std.text.string.char_at",
    "std.text.string.char_len",
    "std.text.string.chars",
    "std.text.string.is_empty",
    "std.text.string.repeat",
    "std.text.string.slice_by_scalar",
    "std.text.string.slice_from_scalar",
    "std.text.string.split",
    "std.text.string.to_lowercase",
    "std.text.string.to_uppercase",
    "std.text.string.trim",
    "std.text.template.compile",
    "std.text.template.filter_registry.empty",
    "std.text.template.render_to_string",
    "std.text.template.to_diagnostic",
    "std.text.trim",
    "std.text.unicode.chars",
    "std.text.unicode.grapheme.display_width",
    "std.text.unicode.grapheme.graphemes",
    "std.text.unicode.grapheme.slice_by_grapheme",
    "std.text.unicode.eq_bytes",
    "std.text.unicode.eq_canonical",
    "std.text.unicode.eq_codepoint",
    "std.text.unicode.find_canonical",
    "std.text.unicode.normalize",
    "std.text.unicode.prepare_identifier",
    "std.text.unicode.to_casefold",
    "std.text.unicode.graphemes",
    "std.text.utf8.decode",
    "std.text.utf8.decode_lossy",
    "std.text.utf8.decoder",
    "std.text.utf8.decoder_lossy",
    "std.text.utf8.encode",
    "std.text.utf8.feed",
    "std.text.utf8.finish",
];

const OPAQUE_TYPES: &[(&str, &str)] = &[
    ("Doc", "pretty"),
    ("CstPrinter", "pretty"),
    ("Grapheme", "grapheme"),
    ("GraphemeSeq", "grapheme"),
    ("LocaleId", "locale"),
    ("RegexHandle", "regex"),
    ("RegexMatch", "regex"),
    ("RegexRunMode", "regex"),
    ("TemplateFilterRegistry", "template"),
    ("TextBuilder", "builder"),
    ("Utf8Decoder", "utf8"),
];

struct PositionOperation {
    path: &'static str,
    input: &'static str,
    output: &'static str,
    symbol: &'static str,
}

const POSITION_OPERATIONS: &[PositionOperation] = &[
    PositionOperation {
        path: "std.text.slice_by_byte",
        input: "Utf8ByteRange",
        output: "Str",
        symbol: "reml_std_text_slice_by_byte_checked_v2",
    },
    PositionOperation {
        path: "std.text.slice_from_byte",
        input: "UInt",
        output: "Str",
        symbol: "reml_std_text_slice_from_byte_checked_v2",
    },
    PositionOperation {
        path: "std.text.unicode.utf16_range_to_utf8_bytes",
        input: "Utf16Range",
        output: "Utf8ByteRange",
        symbol: "reml_std_text_unicode_utf16_range_to_utf8_bytes_v1",
    },
    PositionOperation {
        path: "std.text.unicode.utf8_bytes_to_utf16_range",
        input: "Utf8ByteRange",
        output: "Utf16Range",
        symbol: "reml_std_text_unicode_utf8_bytes_to_utf16_range_v1",
    },
    PositionOperation {
        path: "std.text.unicode.utf8_bytes_to_grapheme_range",
        input: "Utf8ByteRange",
        output: "GraphemeRange",
        symbol: "reml_std_text_unicode_utf8_bytes_to_grapheme_range_v1",
    },
    PositionOperation {
        path: "std.text.unicode.grapheme_range_to_utf8_bytes",
        input: "GraphemeRange",
        output: "Utf8ByteRange",
        symbol: "reml_std_text_unicode_grapheme_range_to_utf8_bytes_v1",
    },
    PositionOperation {
        path: "std.text.unicode.expand_utf8_byte_range_to_grapheme_boundaries",
        input: "Utf8ByteRange",
        output: "Utf8ByteRange",
        symbol: "reml_std_text_unicode_expand_utf8_byte_range_to_grapheme_boundaries_v1",
    },
    PositionOperation {
        path: "std.text.unicode.display_column_to_utf8_byte",
        input: "DisplayColumnBias",
        output: "UInt",
        symbol: "reml_std_text_unicode_display_column_to_utf8_byte_v1",
    },
];

fn position_operation(path: &str) -> Option<&'static PositionOperation> {
    POSITION_OPERATIONS
        .iter()
        .find(|operation| operation.path == path)
}

pub fn is_text_position_operation(path: &str) -> bool {
    position_operation(path).is_some()
}

const TEXT_POSITION_ERROR_CONSTRUCTORS: &[(&str, u32)] = &[
    ("TextPositionErrorKind::Reversed", 0),
    ("TextPositionErrorKind::OutOfBounds", 1),
    ("TextPositionErrorKind::InsideScalar", 2),
    ("TextPositionErrorKind::InsideGrapheme", 3),
];

const DISPLAY_COLUMN_BIAS_CONSTRUCTORS: &[(&str, u32)] = &[
    ("DisplayColumnBias::Before", 0),
    ("DisplayColumnBias::After", 1),
];

const TEXT_PATTERN_CONSTRUCTORS: &[(&str, u32)] =
    &[("TextPattern::Literal", 0), ("TextPattern::GraphemeSeq", 1)];

const NORMALIZATION_CONSTRUCTORS: &[(&str, u32)] = &[
    ("NormalizationForm::Nfc", 0),
    ("NormalizationForm::Nfd", 1),
    ("NormalizationForm::Nfkc", 2),
    ("NormalizationForm::Nfkd", 3),
];

const UNICODE_ERROR_KIND_CONSTRUCTORS: &[(&str, u32)] = &[
    ("UnicodeErrorKind::InvalidUtf8", 0),
    ("UnicodeErrorKind::UnsupportedScalar", 1),
    ("UnicodeErrorKind::UnsupportedLocale", 2),
    ("UnicodeErrorKind::InvalidIdentifier", 3),
    ("UnicodeErrorKind::InvalidRange", 4),
    ("UnicodeErrorKind::DecodeFailure", 5),
    ("UnicodeErrorKind::EncodeFailure", 6),
];

const DOC_ERROR_KIND_CONSTRUCTORS: &[(&str, u32)] = &[
    ("DocErrorKind::ParseFailed", 0),
    ("DocErrorKind::RenderFailed", 1),
    ("DocErrorKind::DoctestFailed", 2),
];

pub fn text_value_can_panic(path: &str) -> bool {
    matches!(
        path,
        "std.text.char_at"
            | "std.text.string.char_at"
            | "std.text.string.slice_by_scalar"
            | "std.text.string.slice_from_scalar"
            | "std.text.utf8.decoder"
            | "std.text.utf8.decoder_lossy"
    )
}

pub fn catalog_contract() -> StdlibContractV3 {
    let values = || {
        VALUES
            .iter()
            .copied()
            .chain(POSITION_OPERATIONS.iter().map(|operation| operation.path))
    };
    let mut surfaces = values().map(surface).collect::<Vec<_>>();
    surfaces.extend(
        OPAQUE_TYPES
            .iter()
            .map(|(path, lane)| opaque_type(path, lane)),
    );
    surfaces.extend([
        record_type("GraphemeStats", "unicode", grapheme_stats_fields()),
        record_type("StringError", "unicode", string_error_fields()),
        record_type("UnicodeError", "unicode", unicode_error_fields()),
        record_type("DecodeLimits", "utf8", decode_limits_fields()),
        record_type(
            "Utf16Range",
            "unicode",
            position_range_fields("end_utf16", "start_utf16"),
        ),
        record_type(
            "Utf8ByteRange",
            "unicode",
            position_range_fields("end_byte", "start_byte"),
        ),
        record_type(
            "GraphemeRange",
            "unicode",
            position_range_fields("end_grapheme", "start_grapheme"),
        ),
        record_type(
            "TextPositionError",
            "unicode",
            vec![
                RecordField {
                    name: "kind".into(),
                    ty: TypeExpr::named("TextPositionErrorKind", Vec::new()),
                    layout_index: 0,
                },
                RecordField {
                    name: "offset".into(),
                    ty: TypeExpr::named("UInt", Vec::new()),
                    layout_index: 1,
                },
            ],
        ),
        sum_type(
            "TextPositionErrorKind",
            "unicode",
            TEXT_POSITION_ERROR_CONSTRUCTORS,
        ),
        sum_type(
            "DisplayColumnBias",
            "unicode",
            DISPLAY_COLUMN_BIAS_CONSTRUCTORS,
        ),
        record_type("DocItem", "doc", doc_item_fields()),
        record_type("DocPage", "doc", doc_page_fields()),
        record_type("DocError", "doc", doc_error_fields()),
        sum_type("DocErrorKind", "doc", DOC_ERROR_KIND_CONSTRUCTORS),
        sum_type("TextPattern", "base", TEXT_PATTERN_CONSTRUCTORS),
        sum_type("NormalizationForm", "unicode", NORMALIZATION_CONSTRUCTORS),
        sum_type(
            "UnicodeErrorKind",
            "unicode",
            UNICODE_ERROR_KIND_CONSTRUCTORS,
        ),
    ]);
    for (owner, constructors) in [
        ("TextPositionErrorKind", TEXT_POSITION_ERROR_CONSTRUCTORS),
        ("DisplayColumnBias", DISPLAY_COLUMN_BIAS_CONSTRUCTORS),
    ] {
        surfaces.extend(
            constructors
                .iter()
                .map(|(path, tag)| constructor_surface(path, owner, "unicode", *tag, false)),
        );
    }
    surfaces.extend(
        TEXT_PATTERN_CONSTRUCTORS
            .iter()
            .map(|(path, tag)| constructor_surface(path, "TextPattern", "base", *tag, true)),
    );
    surfaces.extend(
        NORMALIZATION_CONSTRUCTORS.iter().map(|(path, tag)| {
            constructor_surface(path, "NormalizationForm", "unicode", *tag, false)
        }),
    );
    surfaces.extend(
        UNICODE_ERROR_KIND_CONSTRUCTORS.iter().map(|(path, tag)| {
            constructor_surface(path, "UnicodeErrorKind", "unicode", *tag, false)
        }),
    );
    surfaces.extend(
        DOC_ERROR_KIND_CONSTRUCTORS
            .iter()
            .map(|(path, tag)| constructor_surface(path, "DocErrorKind", "doc", *tag, false)),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = values().map(frontend).collect::<Vec<_>>();
    frontend.extend(
        surfaces
            .iter()
            .filter(|surface| surface.category != StdlibCategory::Value)
            .map(declaration_frontend),
    );
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut contract = StdlibContractV3 {
        surfaces,
        frontend,
        execution: values().map(execution).collect(),
        artifact_abis: values().filter_map(direct_abi).collect(),
    };
    super::text_bytes_catalog::extend(&mut contract);
    contract
}

fn position_range_fields(end: &str, start: &str) -> Vec<RecordField> {
    [end, start]
        .into_iter()
        .enumerate()
        .map(|(layout_index, name)| RecordField {
            name: name.into(),
            ty: TypeExpr::named("UInt", Vec::new()),
            layout_index,
        })
        .collect()
}

fn opaque_type(path: &str, lane: &str) -> SurfaceCatalogEntry {
    let layout_owner = if path == "TextBuilder" {
        "libraries/std/text/src/builder.rs::TextBuilder".to_string()
    } else if path == "Utf8Decoder" {
        "runtime/src/lib.rs::RuntimeUtf8Decoder".to_string()
    } else {
        format!("libraries/std/text/src/{lane}.rs")
    };
    type_surface(path, lane, TypeDeclarationKind::Opaque { layout_owner })
}

fn record_type(path: &str, lane: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(path, lane, TypeDeclarationKind::Record { fields })
}

fn grapheme_stats_fields() -> Vec<RecordField> {
    let uint = || TypeExpr::named("UInt", Vec::new());
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    [
        ("grapheme_count", uint()),
        ("total_bytes", uint()),
        ("total_display_width", uint()),
        ("avg_width", float()),
        ("emoji_ratio", float()),
        ("primary_script", string()),
        ("primary_ratio", float()),
        ("script_mix_ratio", float()),
        ("rtl_ratio", float()),
        ("cache_hits", uint()),
        ("cache_miss", uint()),
        ("cache_generation", uint()),
        ("cache_version", uint()),
        ("unicode_version", string()),
        ("version_mismatch_evictions", uint()),
    ]
    .into_iter()
    .enumerate()
    .map(|(layout_index, (name, ty))| RecordField {
        name: name.into(),
        ty,
        layout_index,
    })
    .collect()
}

fn string_error_fields() -> Vec<RecordField> {
    [
        ("offset", TypeExpr::primitive(PrimitiveType::Int)),
        ("byte", TypeExpr::named("UInt", Vec::new())),
        ("detail", TypeExpr::primitive(PrimitiveType::String)),
    ]
    .into_iter()
    .enumerate()
    .map(|(layout_index, (name, ty))| RecordField {
        name: name.into(),
        ty,
        layout_index,
    })
    .collect()
}

fn unicode_error_fields() -> Vec<RecordField> {
    [
        ("kind", TypeExpr::named("UnicodeErrorKind", Vec::new())),
        ("message", TypeExpr::primitive(PrimitiveType::String)),
        (
            "offset",
            TypeExpr::named("Option", vec![TypeExpr::primitive(PrimitiveType::Int)]),
        ),
        ("phase", TypeExpr::primitive(PrimitiveType::String)),
    ]
    .into_iter()
    .enumerate()
    .map(|(layout_index, (name, ty))| RecordField {
        name: name.into(),
        ty,
        layout_index,
    })
    .collect()
}

fn decode_limits_fields() -> Vec<RecordField> {
    [
        ("max_output_bytes", TypeExpr::named("UInt", Vec::new())),
        ("max_chunk_bytes", TypeExpr::named("UInt", Vec::new())),
    ]
    .into_iter()
    .enumerate()
    .map(|(layout_index, (name, ty))| RecordField {
        name: name.into(),
        ty,
        layout_index,
    })
    .collect()
}

fn doc_item_fields() -> Vec<RecordField> {
    [
        ("name", TypeExpr::primitive(PrimitiveType::String)),
        ("summary", TypeExpr::primitive(PrimitiveType::String)),
        ("body", TypeExpr::primitive(PrimitiveType::String)),
        (
            "examples",
            TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::String)]),
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(layout_index, (name, ty))| RecordField {
        name: name.into(),
        ty,
        layout_index,
    })
    .collect()
}

fn doc_page_fields() -> Vec<RecordField> {
    vec![RecordField {
        name: "items".into(),
        ty: TypeExpr::named("List", vec![TypeExpr::named("DocItem", Vec::new())]),
        layout_index: 0,
    }]
}

fn doc_error_fields() -> Vec<RecordField> {
    [
        ("kind", TypeExpr::named("DocErrorKind", Vec::new())),
        ("message", TypeExpr::primitive(PrimitiveType::String)),
    ]
    .into_iter()
    .enumerate()
    .map(|(layout_index, (name, ty))| RecordField {
        name: name.into(),
        ty,
        layout_index,
    })
    .collect()
}

fn sum_type(path: &str, lane: &str, constructors: &[(&str, u32)]) -> SurfaceCatalogEntry {
    type_surface(
        path,
        lane,
        TypeDeclarationKind::Sum {
            constructors: constructors
                .iter()
                .map(|(constructor, _)| {
                    SurfaceKey::from_category_path(StdlibCategory::Constructor, constructor)
                })
                .collect(),
        },
    )
}

fn type_surface(path: &str, lane: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.text".into(),
        catalog_family: "text".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: "libraries/std/text/reference.md".into(),
    }
}

fn constructor_surface(
    path: &str,
    owner: &str,
    lane: &str,
    tag: u32,
    string_payload: bool,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: format!("std.text.{owner}"),
        catalog_family: "text".into(),
        subfamily: Some(lane.into()),
        aliases: text_constructor_aliases(path),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: if owner == "TextPattern" && path == "TextPattern::GraphemeSeq" {
                vec![TypeExpr::named("GraphemeSeq", Vec::new())]
            } else if string_payload {
                vec![TypeExpr::primitive(PrimitiveType::String)]
            } else {
                Vec::new()
            },
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/text/reference.md".into(),
    }
}

fn text_constructor_aliases(path: &str) -> Vec<SurfaceAlias> {
    let aliases: &[&str] = match path {
        "TextPattern::Literal" => &["Literal", "TextPattern.Literal"],
        "TextPattern::GraphemeSeq" => &["GraphemeSeq", "TextPattern.GraphemeSeq"],
        _ => &[],
    };
    aliases
        .iter()
        .map(|alias| SurfaceAlias {
            path: (*alias).into(),
            owner: "libraries/std/text/reference.md".into(),
            removal_gate: Some("next-major".into()),
        })
        .collect()
}

fn declaration_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: if surface.category == StdlibCategory::Type {
            RegistrationPhase::StdlibType
        } else {
            RegistrationPhase::Constructor
        },
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn subfamily(path: &str) -> String {
    path.strip_prefix("std.text.")
        .and_then(|tail| tail.split_once('.').map(|(head, _)| head))
        .unwrap_or("base")
        .to_string()
}

fn surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path
            .rsplit_once('.')
            .map_or("std.text", |(owner, _)| owner)
            .into(),
        catalog_family: "text".into(),
        subfamily: Some(subfamily(path)),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/text/reference.md".into(),
    }
}

fn frontend(path: &str) -> FrontendSemantics {
    let generated = path == TEXT_GENERATE;
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: portable_conversion_signature(path),
        binding: if generated {
            FrontendBinding::Generated
        } else {
            FrontendBinding::Custom {
                id: CustomSchemeId(format!("std.text.family-schemes-v1:{path}")),
            }
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: if generated { FingerprintPolicy::Exact } else { FingerprintPolicy::CustomScheme },
        source_owner: if generated {
            "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs"
        } else {
            "compiler/analysis/src/typeck/driver/stdlib_surface/values/text.rs::apply_stdlib_contract_text_hook"
        }.into(),
    }
}

fn portable_conversion_signature(path: &str) -> Option<Signature> {
    let str_ty = || TypeExpr::primitive(PrimitiveType::String);
    let bool_ty = || TypeExpr::primitive(PrimitiveType::Bool);
    let int_ty = || TypeExpr::primitive(PrimitiveType::Int);
    let float_ty = || TypeExpr::primitive(PrimitiveType::Float);
    let result = |ok| TypeExpr::named("Result", vec![ok, TypeExpr::named("ParseError", vec![])]);
    let text_result = |ok| {
        TypeExpr::named(
            "Result",
            vec![ok, TypeExpr::named("UnicodeError", Vec::new())],
        )
    };
    let iter = |item| TypeExpr::named("Iter", vec![item]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let (parameters, output) = match path {
        path if is_text_position_operation(path) => {
            let operation = position_operation(path).expect("position operation");
            let named = |name| TypeExpr::named(name, Vec::new());
            let mut parameters = vec![parameter("text", str_ty())];
            if operation.input == "DisplayColumnBias" {
                parameters.push(parameter("column", named("UInt")));
                parameters.push(parameter("bias", named(operation.input)));
            } else if operation.input == "UInt" {
                parameters.push(parameter("start", named("UInt")));
            } else {
                parameters.push(parameter("range", named(operation.input)));
            }
            let output = if operation.output == "Str" {
                str_ty()
            } else {
                named(operation.output)
            };
            (
                parameters,
                TypeExpr::named("Result", vec![output, named("TextPositionError")]),
            )
        }
        "std.text.append" => (
            vec![parameter("left", str_ty()), parameter("right", str_ty())],
            str_ty(),
        ),
        "std.text.builder.finish" => (
            vec![parameter(
                "builder",
                TypeExpr::named("TextBuilder", Vec::new()),
            )],
            str_ty(),
        ),
        "std.text.builder.new" => (Vec::new(), TypeExpr::named("TextBuilder", Vec::new())),
        "std.text.builder.push_str" => (
            vec![
                parameter("builder", TypeExpr::named("TextBuilder", Vec::new())),
                parameter("text", str_ty()),
            ],
            TypeExpr::primitive(PrimitiveType::Unit),
        ),
        "std.text.byte_len" => (vec![parameter("text", str_ty())], int_ty()),
        "std.text.bytes.from_list" => (
            vec![parameter("values", TypeExpr::named("List", vec![int_ty()]))],
            text_result(TypeExpr::primitive(PrimitiveType::Bytes)),
        ),
        "std.text.bytes.slice_by_byte" => (
            vec![
                parameter("bytes", TypeExpr::primitive(PrimitiveType::Bytes)),
                parameter("start", int_ty()),
                parameter("end", int_ty()),
            ],
            text_result(TypeExpr::primitive(PrimitiveType::Bytes)),
        ),
        "std.text.char.is_alphabetic"
        | "std.text.char.is_alphanumeric"
        | "std.text.char.is_digit"
        | "std.text.char.is_numeric"
        | "std.text.char.is_punctuation"
        | "std.text.char.is_symbol"
        | "std.text.char.is_whitespace" => (
            vec![parameter("value", TypeExpr::primitive(PrimitiveType::Char))],
            bool_ty(),
        ),
        "std.text.char.is_xid_continue" | "std.text.char.is_xid_start" => (
            vec![parameter("value", TypeExpr::primitive(PrimitiveType::Char))],
            bool_ty(),
        ),
        "std.text.char.utf8_len" => (
            vec![parameter("value", TypeExpr::primitive(PrimitiveType::Char))],
            int_ty(),
        ),
        "std.text.char_at" => (
            vec![parameter("text", str_ty()), parameter("index", int_ty())],
            TypeExpr::primitive(PrimitiveType::Char),
        ),
        "std.text.display_width" => (vec![parameter("text", str_ty())], int_ty()),
        "std.text.doc.extract" => (
            vec![parameter("source", str_ty())],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("DocPage", Vec::new()),
                    TypeExpr::named("DocError", Vec::new()),
                ],
            ),
        ),
        "std.text.doc.render_html" | "std.text.doc.render_markdown" => (
            vec![parameter("page", TypeExpr::named("DocPage", Vec::new()))],
            str_ty(),
        ),
        "std.text.contains" => (
            vec![parameter("text", str_ty()), parameter("needle", str_ty())],
            bool_ty(),
        ),
        "std.text.ends_with" => (
            vec![parameter("text", str_ty()), parameter("suffix", str_ty())],
            bool_ty(),
        ),
        TEXT_GENERATE => (
            vec![
                parameter("count", int_ty()),
                parameter(
                    "init",
                    TypeExpr::Function {
                        parameters: vec![int_ty()],
                        result: Box::new(TypeExpr::primitive(PrimitiveType::Char)),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            TypeExpr::named(
                "Result",
                vec![str_ty(), TypeExpr::named("CollectError", vec![])],
            ),
        ),
        "std.text.join" => (
            vec![
                parameter("parts", iter(str_ty())),
                parameter("separator", str_ty()),
            ],
            text_result(str_ty()),
        ),
        "std.text.lines" => (vec![parameter("text", str_ty())], iter(str_ty())),
        "std.text.split" => (
            vec![
                parameter("text", str_ty()),
                parameter("separator", str_ty()),
            ],
            iter(str_ty()),
        ),
        "std.text.split_once" => (
            vec![
                parameter("text", str_ty()),
                parameter("separator", str_ty()),
            ],
            TypeExpr::named(
                "Option",
                vec![TypeExpr::named("Tuple", vec![str_ty(), str_ty()])],
            ),
        ),
        "std.text.trim" => (vec![parameter("text", str_ty())], str_ty()),
        "std.text.pretty.text" => (
            vec![parameter("value", str_ty())],
            TypeExpr::named("Doc", Vec::new()),
        ),
        "std.text.regex.run" => (
            vec![
                parameter("regex", TypeExpr::named("RegexHandle", Vec::new())),
                parameter("text", str_ty()),
                parameter("mode", TypeExpr::named("RegexRunMode", Vec::new())),
            ],
            TypeExpr::named("RegexMatch", Vec::new()),
        ),
        "std.text.replace" => (
            vec![
                parameter("text", str_ty()),
                parameter("pattern", TypeExpr::named("TextPattern", Vec::new())),
                parameter("replacement", str_ty()),
            ],
            text_result(str_ty()),
        ),
        "std.text.split_whitespace" => (
            vec![parameter("value", str_ty())],
            TypeExpr::named("List", vec![str_ty()]),
        ),
        "std.text.starts_with" => (
            vec![parameter("value", str_ty()), parameter("prefix", str_ty())],
            bool_ty(),
        ),
        "std.text.string.all" => (
            vec![
                parameter("value", str_ty()),
                parameter(
                    "predicate",
                    TypeExpr::Function {
                        parameters: vec![TypeExpr::primitive(PrimitiveType::Char)],
                        result: Box::new(bool_ty()),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            bool_ty(),
        ),
        "std.text.string.char_at" => (
            vec![parameter("text", str_ty()), parameter("index", int_ty())],
            TypeExpr::primitive(PrimitiveType::Char),
        ),
        "std.text.string.char_len" => (vec![parameter("text", str_ty())], int_ty()),
        "std.text.string.repeat" => (
            vec![parameter("text", str_ty()), parameter("count", int_ty())],
            str_ty(),
        ),
        "std.text.string.slice_by_scalar" => (
            vec![
                parameter("text", str_ty()),
                parameter("start", int_ty()),
                parameter("end", int_ty()),
            ],
            str_ty(),
        ),
        "std.text.string.slice_from_scalar" => (
            vec![parameter("text", str_ty()), parameter("start", int_ty())],
            str_ty(),
        ),
        "std.text.string.to_lowercase" | "std.text.string.to_uppercase" => {
            (vec![parameter("text", str_ty())], str_ty())
        }
        "std.text.template.filter_registry.empty" => (
            Vec::new(),
            TypeExpr::named("TemplateFilterRegistry", Vec::new()),
        ),
        "std.text.pretty.concat" => (
            vec![
                parameter("left", TypeExpr::named("Doc", Vec::new())),
                parameter("right", TypeExpr::named("Doc", Vec::new())),
            ],
            TypeExpr::named("Doc", Vec::new()),
        ),
        "std.text.pretty.cst_doc" => (
            vec![
                parameter("printer", TypeExpr::named("CstPrinter", Vec::new())),
                parameter("node", TypeExpr::named("CstNode", Vec::new())),
            ],
            TypeExpr::named("Doc", Vec::new()),
        ),
        "std.text.pretty.cst_printer" => (Vec::new(), TypeExpr::named("CstPrinter", Vec::new())),
        "std.text.pretty.group" => (
            vec![parameter("doc", TypeExpr::named("Doc", Vec::new()))],
            TypeExpr::named("Doc", Vec::new()),
        ),
        "std.text.pretty.line" => (Vec::new(), TypeExpr::named("Doc", Vec::new())),
        "std.text.pretty.nest" => (
            vec![
                parameter("indent", int_ty()),
                parameter("doc", TypeExpr::named("Doc", Vec::new())),
            ],
            TypeExpr::named("Doc", Vec::new()),
        ),
        "std.text.pretty.render" => (
            vec![
                parameter("doc", TypeExpr::named("Doc", Vec::new())),
                parameter("width", int_ty()),
            ],
            str_ty(),
        ),
        "std.text.pretty.softline" => (Vec::new(), TypeExpr::named("Doc", Vec::new())),
        "std.text.unicode.chars" => (
            vec![parameter("text", str_ty())],
            iter(TypeExpr::primitive(PrimitiveType::Char)),
        ),
        "std.text.unicode.graphemes" => (vec![parameter("text", str_ty())], iter(str_ty())),
        "std.text.unicode.eq_bytes"
        | "std.text.unicode.eq_canonical"
        | "std.text.unicode.eq_codepoint" => (
            vec![parameter("left", str_ty()), parameter("right", str_ty())],
            bool_ty(),
        ),
        "std.text.unicode.find_canonical" => (
            vec![parameter("text", str_ty()), parameter("needle", str_ty())],
            TypeExpr::named(
                "Option",
                vec![TypeExpr::named("Tuple", vec![int_ty(), int_ty()])],
            ),
        ),
        "std.text.unicode.grapheme.display_width" => (vec![parameter("text", str_ty())], int_ty()),
        "std.text.unicode.grapheme.graphemes" => (
            vec![parameter("text", str_ty())],
            TypeExpr::named("GraphemeSeq", Vec::new()),
        ),
        "std.text.unicode.grapheme.slice_by_grapheme" => (
            vec![
                parameter("text", str_ty()),
                parameter("start", int_ty()),
                parameter("end", int_ty()),
            ],
            text_result(str_ty()),
        ),
        "std.text.unicode.normalize" => (
            vec![
                parameter("text", str_ty()),
                parameter("form", TypeExpr::named("NormalizationForm", Vec::new())),
            ],
            text_result(str_ty()),
        ),
        "std.text.unicode.prepare_identifier" | "std.text.unicode.to_casefold" => {
            (vec![parameter("text", str_ty())], text_result(str_ty()))
        }
        "std.text.utf8.decode" => (
            vec![parameter(
                "bytes",
                TypeExpr::primitive(PrimitiveType::Bytes),
            )],
            text_result(str_ty()),
        ),
        "std.text.utf8.decode_lossy" => (
            vec![parameter(
                "bytes",
                TypeExpr::primitive(PrimitiveType::Bytes),
            )],
            str_ty(),
        ),
        "std.text.utf8.decoder" | "std.text.utf8.decoder_lossy" => (
            vec![parameter(
                "limits",
                TypeExpr::named("DecodeLimits", Vec::new()),
            )],
            TypeExpr::named("Utf8Decoder", Vec::new()),
        ),
        "std.text.utf8.encode" => (
            vec![parameter("text", str_ty())],
            TypeExpr::primitive(PrimitiveType::Bytes),
        ),
        "std.text.utf8.feed" => (
            vec![
                parameter("decoder", TypeExpr::named("Utf8Decoder", Vec::new())),
                parameter("bytes", TypeExpr::primitive(PrimitiveType::Bytes)),
            ],
            text_result(str_ty()),
        ),
        "std.text.utf8.finish" => (
            vec![parameter(
                "decoder",
                TypeExpr::named("Utf8Decoder", Vec::new()),
            )],
            text_result(str_ty()),
        ),
        "std.text.convert.format_bool" => (vec![parameter("value", bool_ty())], str_ty()),
        "std.text.convert.format_float" => (vec![parameter("value", float_ty())], str_ty()),
        "std.text.convert.format_int" => (vec![parameter("value", int_ty())], str_ty()),
        "std.text.convert.parse_bool" => (vec![parameter("text", str_ty())], result(bool_ty())),
        "std.text.convert.parse_float" | "std.text.convert.parse_finite_float" => {
            (vec![parameter("text", str_ty())], result(float_ty()))
        }
        "std.text.convert.parse_int" => (vec![parameter("text", str_ty())], result(int_ty())),
        _ => return None,
    };
    let parameter_count = parameters.len();
    let ownership = match path {
        TEXT_GENERATE => vec![Ownership::Copy, Ownership::Borrowed],
        "std.text.builder.push_str" => vec![Ownership::BorrowedMut, Ownership::Borrowed],
        "std.text.builder.finish" => vec![Ownership::Owned],
        "std.text.utf8.feed" => vec![Ownership::BorrowedMut, Ownership::Borrowed],
        "std.text.utf8.finish" => vec![Ownership::Owned],
        _ => vec![Ownership::Borrowed; parameter_count],
    };
    let effects = if path == TEXT_GENERATE {
        EffectSet {
            effects: vec!["mem".into(), "panic".into()],
            open_row: None,
        }
    } else if text_value_can_panic(path) {
        EffectSet {
            effects: vec!["panic".into()],
            open_row: None,
        }
    } else if matches!(
        path,
        "std.text.unicode.eq_canonical"
            | "std.text.unicode.find_canonical"
            | "std.text.unicode.grapheme.graphemes"
            | "std.text.unicode.grapheme.slice_by_grapheme"
            | "std.text.unicode.normalize"
            | "std.text.unicode.prepare_identifier"
            | "std.text.unicode.to_casefold"
    ) {
        EffectSet {
            effects: vec!["mem".into(), "unicode".into()],
            open_row: None,
        }
    } else if matches!(
        path,
        "std.text.bytes.slice_by_byte" | "std.text.slice_by_byte" | "std.text.slice_from_byte"
    ) {
        EffectSet {
            effects: vec!["mem".into()],
            open_row: None,
        }
    } else {
        EffectSet::default()
    };
    Some(Signature {
        id: if path == TEXT_GENERATE {
            "std-text-generate-v1".into()
        } else if matches!(path, "std.text.slice_by_byte" | "std.text.slice_from_byte") {
            format!("std-text-byte-slice-v2:{path}")
        } else {
            format!("p50-text-portable-v1:{path}")
        },
        type_parameters: Vec::new(),
        parameters,
        result: output,
        effects,
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    })
}

fn execution(path: &str) -> ExecutionContractV3 {
    let direct = direct_symbol(path).is_some();
    let custom = false;
    let route = if direct {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else if custom {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(format!("{}.lowering-v1", path.replace('.', "-"))),
            abi_keys: Vec::new(),
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: unsupported_reason(path).into(),
            owner: execution_source(path).into(),
            reopen_condition: "canonical signatureと一致するproviderまたはtyped loweringを追加しfamily fixtureを通す".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: availability(path, direct, custom),
        evidence_policy: EvidencePolicy {
            fixtures: if path == TEXT_GENERATE {
                vec![execution_source(path).into(), GENERATE_FIXTURE.into()]
            } else {
                vec![execution_source(path).into()]
            },
            required_engines: if path == TEXT_GENERATE {
                vec![Engine::DirectRuntime, Engine::PublicMir, Engine::LlvmAot]
            } else if direct {
                vec![Engine::DirectRuntime, Engine::LlvmAot]
            } else if custom {
                vec![Engine::LlvmAot]
            } else {
                Vec::new()
            },
            owner: "SIC2-W6-text-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if custom {
            "compiler/backend/llvm/src/codegen.rs::TextAsBytes/TextBytesDecodeUtf8".into()
        } else if direct {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            execution_source(path).into()
        },
    }
}

fn direct_symbol(path: &str) -> Option<&'static str> {
    if let Some(operation) = position_operation(path) {
        return Some(operation.symbol);
    }
    Some(match path {
        "std.text.append" => "reml_std_text_append_v1",
        "std.text.builder.finish" => "reml_std_text_builder_finish_v1",
        "std.text.builder.new" => "reml_std_text_builder_new_v1",
        "std.text.builder.push_str" => "reml_std_text_builder_push_str_v1",
        "std.text.byte_len" => "reml_std_text_byte_len_v1",
        "std.text.bytes.from_list" => "reml_std_text_bytes_from_list_v1",
        "std.text.bytes.slice_by_byte" => "reml_std_text_bytes_slice_by_byte_v1",
        "std.text.char.is_alphabetic" => "reml_std_text_char_is_alphabetic_v1",
        "std.text.char.is_alphanumeric" => "reml_std_text_char_is_alphanumeric_v1",
        "std.text.char.is_digit" => "reml_std_text_char_is_digit_v1",
        "std.text.char.is_numeric" => "reml_std_text_char_is_numeric_v1",
        "std.text.char.is_punctuation" => "reml_std_text_char_is_punctuation_v1",
        "std.text.char.is_symbol" => "reml_std_text_char_is_symbol_v1",
        "std.text.char.is_whitespace" => "reml_std_text_char_is_whitespace_v1",
        "std.text.char.is_xid_continue" => "reml_std_text_char_is_xid_continue_v1",
        "std.text.char.is_xid_start" => "reml_std_text_char_is_xid_start_v1",
        "std.text.char.utf8_len" => "reml_std_text_char_utf8_len_v1",
        "std.text.char_at" => "reml_std_text_char_at_v1",
        "std.text.contains" => "reml_std_text_contains_v1",
        "std.text.convert.format_bool" => "reml_std_text_convert_format_bool_v1",
        "std.text.convert.format_float" => "reml_std_text_convert_format_float_v1",
        "std.text.convert.format_int" => "reml_std_text_convert_format_int_v1",
        "std.text.convert.parse_bool" => "reml_std_text_convert_parse_bool_v1",
        "std.text.convert.parse_float" => "reml_std_text_convert_parse_float_v1",
        "std.text.convert.parse_finite_float" => "reml_std_text_convert_parse_finite_float_v1",
        "std.text.convert.parse_int" => "reml_std_text_convert_parse_int_v1",
        "std.text.display_width" => "reml_std_text_display_width_v1",
        "std.text.doc.extract" => "reml_std_text_doc_extract_v1",
        "std.text.doc.render_html" => "reml_std_text_doc_render_html_v1",
        "std.text.doc.render_markdown" => "reml_std_text_doc_render_markdown_v1",
        "std.text.doc.run_doctest" => "reml_std_text_doc_run_doctest_v1",
        "std.text.empty" => "reml_std_text_empty_v1",
        "std.text.ends_with" => "reml_std_text_ends_with_v1",
        "std.text.find" => "reml_std_text_find_v1",
        "std.text.from_char" => "reml_std_text_from_char_v1",
        "std.text.from_int" => "reml_std_text_from_int_v1",
        TEXT_GENERATE => "reml_std_text_generate_v1",
        "std.text.is_empty" => "reml_std_text_is_empty_v1",
        "std.text.join" => "reml_std_text_join_v1",
        "std.text.len" => "reml_std_text_len_v1",
        "std.text.lines" => "reml_std_text_lines_v1",
        "std.text.log_grapheme_stats" => "reml_std_text_log_grapheme_stats_v1",
        "std.text.pretty.concat" => "reml_std_text_pretty_concat_v1",
        "std.text.pretty.cst_doc" => "reml_std_text_pretty_cst_doc_v1",
        "std.text.pretty.cst_printer" => "reml_std_text_pretty_cst_printer_v1",
        "std.text.pretty.group" => "reml_std_text_pretty_group_v1",
        "std.text.pretty.line" => "reml_std_text_pretty_line_v1",
        "std.text.pretty.nest" => "reml_std_text_pretty_nest_v1",
        "std.text.pretty.render" => "reml_std_text_pretty_render_v1",
        "std.text.pretty.softline" => "reml_std_text_pretty_softline_v1",
        "std.text.pretty.text" => "reml_std_text_pretty_text_v1",
        "std.text.regex.run" => "reml_std_text_regex_run_v1",
        "std.text.replace" => "reml_std_text_replace_v1",
        "std.text.split_whitespace" => "reml_std_text_split_whitespace_v1",
        "std.text.split" => "reml_std_text_split_v1",
        "std.text.split_once" => "reml_std_text_split_once_v1",
        "std.text.starts_with" => "reml_std_text_starts_with_v1",
        "std.text.string.all" => "reml_std_text_string_all_v1",
        "std.text.string.char_at" => "reml_std_text_string_char_at_v1",
        "std.text.string.char_len" => "reml_std_text_string_char_len_v1",
        "std.text.string.repeat" => "reml_std_text_string_repeat_v1",
        "std.text.string.slice_by_scalar" => "reml_std_text_string_slice_v1",
        "std.text.string.slice_from_scalar" => "reml_std_text_string_slice_from_v1",
        "std.text.string.chars" => "reml_std_text_string_chars",
        "std.text.string.is_empty" => "std_u002Etext_u002Eis_empty",
        "std.text.string.split" => "reml_std_text_string_split",
        "std.text.string.to_lowercase" => "reml_std_text_string_to_lowercase_v1",
        "std.text.string.to_uppercase" => "reml_std_text_string_to_uppercase_v1",
        "std.text.string.trim" => "reml_std_text_trim",
        "std.text.template.filter_registry.empty" => {
            "reml_std_text_template_filter_registry_empty_v1"
        }
        "std.text.trim" => "reml_std_text_trim_v1",
        "std.text.unicode.chars" => "reml_std_text_unicode_chars_v1",
        "std.text.unicode.eq_bytes" => "reml_std_text_unicode_eq_bytes_v1",
        "std.text.unicode.eq_canonical" => "reml_std_text_unicode_eq_canonical_v1",
        "std.text.unicode.eq_codepoint" => "reml_std_text_unicode_eq_codepoint_v1",
        "std.text.unicode.find_canonical" => "reml_std_text_unicode_find_canonical_v1",
        "std.text.unicode.grapheme.display_width" => {
            "reml_std_text_unicode_grapheme_display_width_v1"
        }
        "std.text.unicode.grapheme.graphemes" => "reml_std_text_unicode_grapheme_graphemes_v1",
        "std.text.unicode.grapheme.slice_by_grapheme" => {
            "reml_std_text_unicode_grapheme_slice_by_grapheme_v1"
        }
        "std.text.unicode.graphemes" => "reml_std_text_unicode_graphemes_v1",
        "std.text.unicode.normalize" => "reml_std_text_unicode_normalize_v1",
        "std.text.unicode.prepare_identifier" => "reml_std_text_unicode_prepare_identifier_v1",
        "std.text.unicode.to_casefold" => "reml_std_text_unicode_to_casefold_v1",
        "std.text.utf8.decode" => "reml_std_text_utf8_decode_v1",
        "std.text.utf8.decode_lossy" => "reml_std_text_utf8_decode_lossy_v1",
        "std.text.utf8.decoder" => "reml_std_text_utf8_decoder_v1",
        "std.text.utf8.decoder_lossy" => "reml_std_text_utf8_decoder_lossy_v1",
        "std.text.utf8.encode" => "reml_std_text_utf8_encode_v1",
        "std.text.utf8.feed" => "reml_std_text_utf8_feed_v1",
        "std.text.utf8.finish" => "reml_std_text_utf8_finish_v1",
        _ => return None,
    })
}

fn execution_source(path: &str) -> &'static str {
    if is_text_position_operation(path) {
        return "runtime/src/text_position_abi.rs";
    }
    if path == TEXT_GENERATE {
        return "runtime/src/text_iteration_abi.rs";
    }
    if matches!(
        path,
        "std.text.append"
            | "std.text.builder.finish"
            | "std.text.builder.new"
            | "std.text.builder.push_str"
            | "std.text.byte_len"
            | "std.text.bytes.from_list"
            | "std.text.bytes.slice_by_byte"
            | "std.text.char.is_alphabetic"
            | "std.text.char.is_alphanumeric"
            | "std.text.char.is_digit"
            | "std.text.char.is_numeric"
            | "std.text.char.is_punctuation"
            | "std.text.char.is_symbol"
            | "std.text.char.is_whitespace"
            | "std.text.char.is_xid_continue"
            | "std.text.char.is_xid_start"
            | "std.text.char.utf8_len"
            | "std.text.char_at"
            | "std.text.contains"
            | "std.text.convert.format_bool"
            | "std.text.convert.format_float"
            | "std.text.convert.format_int"
            | "std.text.convert.parse_bool"
            | "std.text.convert.parse_float"
            | "std.text.convert.parse_finite_float"
            | "std.text.convert.parse_int"
            | "std.text.display_width"
            | "std.text.doc.extract"
            | "std.text.doc.render_html"
            | "std.text.doc.render_markdown"
            | "std.text.doc.run_doctest"
            | "std.text.empty"
            | "std.text.ends_with"
            | "std.text.find"
            | "std.text.from_char"
            | "std.text.from_int"
            | "std.text.is_empty"
            | "std.text.join"
            | "std.text.len"
            | "std.text.lines"
            | "std.text.log_grapheme_stats"
            | "std.text.pretty.concat"
            | "std.text.pretty.cst_doc"
            | "std.text.pretty.cst_printer"
            | "std.text.pretty.group"
            | "std.text.pretty.line"
            | "std.text.pretty.nest"
            | "std.text.pretty.render"
            | "std.text.pretty.softline"
            | "std.text.pretty.text"
            | "std.text.regex.run"
            | "std.text.replace"
            | "std.text.slice_by_byte"
            | "std.text.slice_from_byte"
            | "std.text.split"
            | "std.text.split_once"
            | "std.text.split_whitespace"
            | "std.text.starts_with"
            | "std.text.string.all"
            | "std.text.string.char_at"
            | "std.text.string.char_len"
            | "std.text.string.chars"
            | "std.text.string.is_empty"
            | "std.text.string.repeat"
            | "std.text.string.slice_by_scalar"
            | "std.text.string.slice_from_scalar"
            | "std.text.string.split"
            | "std.text.string.to_lowercase"
            | "std.text.string.to_uppercase"
            | "std.text.string.trim"
            | "std.text.template.filter_registry.empty"
            | "std.text.trim"
            | "std.text.unicode.chars"
            | "std.text.unicode.eq_bytes"
            | "std.text.unicode.eq_canonical"
            | "std.text.unicode.eq_codepoint"
            | "std.text.unicode.find_canonical"
            | "std.text.unicode.grapheme.display_width"
            | "std.text.unicode.grapheme.graphemes"
            | "std.text.unicode.grapheme.slice_by_grapheme"
            | "std.text.unicode.graphemes"
            | "std.text.unicode.normalize"
            | "std.text.unicode.prepare_identifier"
            | "std.text.unicode.to_casefold"
            | "std.text.utf8.decode"
            | "std.text.utf8.decode_lossy"
            | "std.text.utf8.decoder"
            | "std.text.utf8.decoder_lossy"
            | "std.text.utf8.encode"
            | "std.text.utf8.feed"
            | "std.text.utf8.finish"
    ) {
        "runtime/src/lib.rs"
    } else if direct_symbol(path).is_some() {
        "runtime/native/src/std_text_exports.c"
    } else {
        "compiler/contracts/data/stdlib_implementation_inventory.json"
    }
}

fn unsupported_reason(path: &str) -> &'static str {
    match path {
        "std.text.replace" => "現存C providerは裸のStringを返すがcanonical frontend resultはResult<String, UnicodeError>",
        _ => "canonical pathへjoin済みのexact ABI provider/loweringがない",
    }
}

/// Float text conversions sharing a native and MIR implementation.
pub fn is_text_float_conversion_operation(path: &str) -> bool {
    matches!(
        path,
        "std.text.convert.format_float"
            | "std.text.convert.parse_float"
            | "std.text.convert.parse_finite_float"
    )
}

pub fn is_text_utf8_conversion_operation(path: &str) -> bool {
    matches!(
        path,
        "std.text.utf8.encode" | "std.text.utf8.decode" | "std.text.utf8.decode_lossy"
    )
}

fn availability(path: &str, direct: bool, custom: bool) -> AvailabilityContract {
    let implemented = direct || custom;
    let float_conversion = is_text_float_conversion_operation(path);
    let utf8_conversion = is_text_utf8_conversion_operation(path);
    let jit_evidence = match path {
        "std.text.slice_by_byte" | "std.text.slice_from_byte" => {
            Some("tests/examples/runtime_smoke/std-text-checked-byte-slices.reml")
        }
        _ if utf8_conversion => {
            Some("tests/examples/runtime_smoke/std-text-utf8-canonical-smoke.reml")
        }
        _ if float_conversion => Some("runtime/src/text_conversion_abi.rs"),
        _ => None,
    };
    let mir = if matches!(path, "std.text.join" | TEXT_GENERATE)
        || float_conversion
        || utf8_conversion
        || is_text_position_operation(path)
        || matches!(
            path,
            "std.text.utf8.decoder"
                | "std.text.utf8.decoder_lossy"
                | "std.text.utf8.feed"
                | "std.text.utf8.finish"
        ) {
        Availability::Supported
    } else {
        Availability::NotAudited
    };
    let mir_source = if path == TEXT_GENERATE {
        GENERATE_FIXTURE
    } else if float_conversion || path == "std.text.join" {
        "compiler/interpreter/src/eval/named_operations/text.rs"
    } else if is_text_position_operation(path) {
        "compiler/interpreter/src/eval/named_operations/text_position.rs"
    } else {
        "compiler/interpreter/src/eval/named_operations/text_utf8.rs"
    };
    let wasm = if path == TEXT_GENERATE
        || float_conversion
        || utf8_conversion
        || is_text_position_operation(path)
        || matches!(
            path,
            "std.text.unicode.find_canonical" | "std.text.utf8.decoder_lossy"
        ) {
        Availability::Unsupported
    } else {
        Availability::NotAudited
    };
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current exact provider/loweringで実装を確認".into(),
            Availability::Unsupported => "canonical exact providerがない、またはABI不一致".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "optional engine/targetは未監査".into(),
        },
        owner: "SIC2-W6-text-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、ABI、engine evidenceが変化する".into(),
    };
    let row = |engine, status, source: &str| EngineAvailability {
        engine,
        availability: ev(status, source),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
            ),
            row(Engine::PublicMir, mir, mir_source),
            row(
                Engine::DirectRuntime,
                if direct {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime",
            ),
            row(
                Engine::FixedPipeline,
                Availability::NotAudited,
                "stdlib-rebuild-pipeline",
            ),
            row(
                Engine::LlvmAot,
                if implemented {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "compiler/backend/llvm",
            ),
            row(
                Engine::Jit,
                if jit_evidence.is_some() {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                jit_evidence.unwrap_or("SIC2-W6"),
            ),
            row(Engine::Interpreter, mir, mir_source),
            row(Engine::Wasm, wasm, "SIC2-W6"),
        ],
        targets: vec![
            TargetAvailability {
                target: "native".into(),
                availability: ev(
                    if implemented {
                        Availability::Supported
                    } else {
                        Availability::NotAudited
                    },
                    "runtime",
                ),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: ev(wasm, "SIC2-W6"),
            },
        ],
        required_features: Vec::new(),
    }
}

fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = direct_symbol(path)?;
    let source = execution_source(path);
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let pointer_with = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let integer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        ownership: Ownership::Copy,
    };
    let boolean = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::Bool,
        },
        ownership: Ownership::Copy,
    };
    let float = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::F64,
        },
        ownership: Ownership::Copy,
    };
    let str_result = || AbiType::Struct {
        layout_id: "reml_string_t".into(),
    };
    let ptr_result = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let (parameters, result, result_ownership) = match path {
        "std.text.unicode.display_column_to_utf8_byte" => (
            vec![
                string("text"),
                AbiParameter {
                    name: "column".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    },
                    ownership: Ownership::Copy,
                },
                pointer("bias"),
            ],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.slice_from_byte" => (
            vec![
                string("text"),
                AbiParameter {
                    name: "start".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::U64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            ptr_result(),
            Ownership::Owned,
        ),
        path if is_text_position_operation(path) => (
            vec![string("text"), pointer("range")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.append" => (
            vec![string("left"), string("right")],
            str_result(),
            Ownership::Owned,
        ),
        "std.text.builder.finish" => (
            vec![pointer_with("builder", Ownership::Owned)],
            str_result(),
            Ownership::Owned,
        ),
        "std.text.builder.new" => (vec![], ptr_result(), Ownership::Owned),
        "std.text.builder.push_str" => (
            vec![
                pointer_with("builder", Ownership::BorrowedMut),
                string("text"),
            ],
            ptr_result(),
            Ownership::Copy,
        ),
        "std.text.byte_len" | "std.text.display_width" | "std.text.len" => (
            vec![string("value")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.text.contains" => (
            vec![string("text"), string("needle")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.ends_with" => (
            vec![string("text"), string("suffix")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.convert.format_bool" => (vec![boolean("value")], str_result(), Ownership::Owned),
        "std.text.convert.format_float" => (vec![float("value")], str_result(), Ownership::Owned),
        "std.text.convert.format_int" => (vec![integer("value")], str_result(), Ownership::Owned),
        "std.text.convert.parse_bool"
        | "std.text.convert.parse_float"
        | "std.text.convert.parse_finite_float"
        | "std.text.convert.parse_int" => (vec![string("text")], ptr_result(), Ownership::Owned),
        "std.text.empty" => (vec![], str_result(), Ownership::Owned),
        "std.text.find" => (
            vec![string("value"), pointer("pattern")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.is_empty" => (
            vec![string("value")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.from_char" => (vec![pointer("value")], str_result(), Ownership::Owned),
        "std.text.from_int" => (vec![integer("value")], str_result(), Ownership::Owned),
        TEXT_GENERATE => (
            vec![integer("count"), pointer("init")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.join" => (
            vec![pointer("parts"), string("separator")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.lines" | "std.text.unicode.chars" | "std.text.unicode.graphemes" => {
            (vec![string("text")], ptr_result(), Ownership::Owned)
        }
        "std.text.unicode.eq_bytes"
        | "std.text.unicode.eq_canonical"
        | "std.text.unicode.eq_codepoint" => (
            vec![string("left"), string("right")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.unicode.find_canonical" => (
            vec![string("text"), string("needle")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.unicode.grapheme.display_width" => (
            vec![string("text")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.text.unicode.grapheme.graphemes" => {
            (vec![string("text")], ptr_result(), Ownership::Owned)
        }
        "std.text.unicode.normalize" => (
            vec![string("text"), pointer("form")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.unicode.grapheme.slice_by_grapheme" => (
            vec![string("text"), integer("start"), integer("end")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.unicode.prepare_identifier" | "std.text.unicode.to_casefold" => {
            (vec![string("text")], ptr_result(), Ownership::Owned)
        }
        "std.text.split" | "std.text.split_once" => (
            vec![string("text"), string("separator")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.trim" => (vec![string("text")], str_result(), Ownership::Owned),
        "std.text.utf8.decode" => (vec![pointer("bytes")], ptr_result(), Ownership::Owned),
        "std.text.bytes.slice_by_byte" => (
            vec![pointer("bytes"), integer("start"), integer("end")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.bytes.from_list" => (vec![pointer("input")], ptr_result(), Ownership::Owned),
        "std.text.char.is_alphabetic"
        | "std.text.char.is_alphanumeric"
        | "std.text.char.is_digit"
        | "std.text.char.is_numeric"
        | "std.text.char.is_punctuation"
        | "std.text.char.is_symbol"
        | "std.text.char.is_whitespace"
        | "std.text.char.is_xid_continue"
        | "std.text.char.is_xid_start" => (
            vec![pointer("value")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.char.utf8_len" => (
            vec![pointer("value")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.text.char_at" => (
            vec![string("text"), integer("index")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.doc.extract" => (vec![string("source")], ptr_result(), Ownership::Owned),
        "std.text.doc.run_doctest" => (vec![pointer("page")], ptr_result(), Ownership::Owned),
        "std.text.doc.render_html" | "std.text.doc.render_markdown" => {
            (vec![pointer("page")], str_result(), Ownership::Owned)
        }
        "std.text.log_grapheme_stats" => (vec![string("text")], ptr_result(), Ownership::Owned),
        "std.text.pretty.concat" => (
            vec![pointer("left"), pointer("right")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.pretty.cst_doc" => (
            vec![pointer("printer"), pointer("node")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.pretty.cst_printer" | "std.text.pretty.line" | "std.text.pretty.softline" => {
            (vec![], ptr_result(), Ownership::Owned)
        }
        "std.text.pretty.group" => (vec![pointer("doc")], ptr_result(), Ownership::Owned),
        "std.text.pretty.nest" => (
            vec![integer("indent"), pointer("doc")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.pretty.render" => (
            vec![pointer("doc"), integer("width")],
            str_result(),
            Ownership::Owned,
        ),
        "std.text.pretty.text" => (vec![string("value")], ptr_result(), Ownership::Owned),
        "std.text.regex.run" => (
            vec![pointer("regex"), string("text"), pointer("mode")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.replace" => (
            vec![string("text"), pointer("pattern"), string("replacement")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.utf8.decode_lossy" => (vec![pointer("bytes")], str_result(), Ownership::Owned),
        "std.text.utf8.decoder" | "std.text.utf8.decoder_lossy" => {
            (vec![pointer("limits")], ptr_result(), Ownership::Owned)
        }
        "std.text.utf8.encode" => (vec![string("text")], ptr_result(), Ownership::Owned),
        "std.text.utf8.feed" => (
            vec![pointer("decoder"), pointer("bytes")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.utf8.finish" => (vec![pointer("decoder")], ptr_result(), Ownership::Owned),
        "std.text.string.chars" => (vec![string("value")], ptr_result(), Ownership::Owned),
        "std.text.string.is_empty" => (
            vec![string("value")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.string.split" => (
            vec![string("value"), string("separator")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.string.to_lowercase"
        | "std.text.string.to_uppercase"
        | "std.text.string.trim" => (vec![string("value")], str_result(), Ownership::Owned),
        "std.text.split_whitespace" => (vec![string("value")], ptr_result(), Ownership::Owned),
        "std.text.starts_with" => (
            vec![string("value"), string("prefix")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.string.all" => (
            vec![string("value"), pointer("predicate")],
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        ),
        "std.text.string.char_at" => (
            vec![string("text"), integer("index")],
            ptr_result(),
            Ownership::Owned,
        ),
        "std.text.string.char_len" => (
            vec![string("text")],
            AbiType::Scalar {
                scalar: AbiScalar::I64,
            },
            Ownership::Copy,
        ),
        "std.text.string.repeat" => (
            vec![string("text"), integer("count")],
            str_result(),
            Ownership::Owned,
        ),
        "std.text.string.slice_by_scalar" => (
            vec![string("text"), integer("start"), integer("end")],
            str_result(),
            Ownership::Owned,
        ),
        "std.text.string.slice_from_scalar" => (
            vec![string("text"), integer("start")],
            str_result(),
            Ownership::Owned,
        ),
        "std.text.template.filter_registry.empty" => (Vec::new(), ptr_result(), Ownership::Owned),
        _ => unreachable!("fixed direct text ABI"),
    };
    let rust = source.ends_with(".rs");
    let failure = match path {
        path if is_text_position_operation(path) => FailureEnvelope::CheckedResult {
            layout_id: format!("Result<{},TextPositionError>", position_operation(path).expect("position operation").output),
        },
        "std.text.char_at" | "std.text.string.char_at" => FailureEnvelope::NullOrSentinel {
            contract:
                "NULL means negative index, out-of-bounds scalar index, or invalid UTF-8 input"
                    .into(),
        },
        "std.text.string.repeat" | "std.text.string.slice_by_scalar" | "std.text.string.slice_from_scalar" => {
            FailureEnvelope::NullOrSentinel {
                contract: "a null string carrier means invalid scalar range, negative count, overflow, or the 16 MiB output bound was exceeded".into(),
            }
        }
        "std.text.doc.extract" => FailureEnvelope::CheckedResult {
            layout_id: "Result<DocPage,DocError>".into(),
        },
        "std.text.bytes.slice_by_byte" => FailureEnvelope::CheckedResult {
            layout_id: "Result<Bytes,UnicodeError>".into(),
        },
        "std.text.utf8.decoder" | "std.text.utf8.decoder_lossy" => FailureEnvelope::NullOrSentinel {
            contract: "NULL means a decoder limit is outside 1 byte to 16 MiB".into(),
        },
        "std.text.unicode.grapheme.slice_by_grapheme"
        | "std.text.unicode.normalize"
        | "std.text.unicode.prepare_identifier"
        | "std.text.unicode.to_casefold" => FailureEnvelope::CheckedResult {
            layout_id: "Result<Str,UnicodeError>".into(),
        },
        _ => FailureEnvelope::None,
    };
    Some(ArtifactAbiContractV3 {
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
            failure,
        },
        providers: vec![ArtifactProvider {
            artifact: if rust {
                ArtifactKind::RustStaticlib
            } else {
                ArtifactKind::NativeArchive
            },
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: if rust {
                ArtifactProviderStrength::StrongRust
            } else {
                ArtifactProviderStrength::WeakC
            },
            abi_variant: if matches!(path, "std.text.slice_by_byte" | "std.text.slice_from_byte") {
                "std-text-byte-slice-v2".into()
            } else if symbol.ends_with("_v1") {
                "std-text-portable-v1".into()
            } else {
                "std-text-v1".into()
            },
            source_owner: source.into(),
            implementation_hook: None,
        }],
        runtime_owner: "libraries/std/text/src".into(),
        native_owner: source.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_contract_has_unique_values_and_native_routes() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 159);
        assert_eq!(contract.frontend.len(), 159);
        assert_eq!(contract.execution.len(), 109);
        assert_eq!(contract.artifact_abis.len(), 101);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            101
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            0
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            8
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Type)
                .count(),
            28
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|entry| entry.category == StdlibCategory::Constructor)
                .count(),
            22
        );
    }

    #[test]
    fn text_public_records_have_stable_field_order_and_types() {
        let contract = catalog_contract();
        for (name, expected) in [
            (
                "GraphemeStats",
                vec![
                    "grapheme_count",
                    "total_bytes",
                    "total_display_width",
                    "avg_width",
                    "emoji_ratio",
                    "primary_script",
                    "primary_ratio",
                    "script_mix_ratio",
                    "rtl_ratio",
                    "cache_hits",
                    "cache_miss",
                    "cache_generation",
                    "cache_version",
                    "unicode_version",
                    "version_mismatch_evictions",
                ],
            ),
            ("StringError", vec!["offset", "byte", "detail"]),
            ("UnicodeError", vec!["kind", "message", "offset", "phase"]),
            ("DocItem", vec!["name", "summary", "body", "examples"]),
            ("DocPage", vec!["items"]),
            ("DocError", vec!["kind", "message"]),
        ] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect(name);
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = &surface.declaration
            else {
                panic!("{name} must be a record")
            };
            assert_eq!(
                fields
                    .iter()
                    .map(|field| field.name.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(
                fields
                    .iter()
                    .map(|field| field.layout_index)
                    .collect::<Vec<_>>(),
                (0..fields.len()).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn text_pattern_has_two_canonical_constructors() {
        let contract = catalog_contract();
        for (variant, tag) in [("Literal", 0), ("GraphemeSeq", 1)] {
            let canonical = format!("TextPattern::{variant}");
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == canonical)
                .expect("text pattern canonical constructor");
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("text pattern surface must be a constructor")
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert_eq!(surface.aliases.len(), 2);
            assert!(surface
                .aliases
                .iter()
                .all(|alias| alias.removal_gate.as_deref() == Some("next-major")));
        }
        let grapheme = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "TextPattern::GraphemeSeq")
            .expect("grapheme sequence constructor");
        let SurfaceDeclaration::Constructor(declaration) = &grapheme.declaration else {
            unreachable!()
        };
        assert_eq!(
            declaration.parameters,
            vec![TypeExpr::named("GraphemeSeq", Vec::new())]
        );
    }

    #[test]
    fn unicode_error_kind_has_seven_canonical_constructors_with_explicit_tags() {
        let contract = catalog_contract();
        for (variant, tag) in [
            ("InvalidUtf8", 0),
            ("UnsupportedScalar", 1),
            ("UnsupportedLocale", 2),
            ("InvalidIdentifier", 3),
            ("InvalidRange", 4),
            ("DecodeFailure", 5),
            ("EncodeFailure", 6),
        ] {
            let canonical = format!("UnicodeErrorKind::{variant}");
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == canonical)
                .expect("unicode error kind constructor");
            assert_eq!(surface.namespace, "std.text.UnicodeErrorKind");
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("unicode error kind surface must be a constructor")
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert!(declaration.parameters.is_empty());
        }
    }

    #[test]
    fn normalization_form_has_four_canonical_tags() {
        let contract = catalog_contract();
        for (variant, tag) in [("Nfc", 0), ("Nfd", 1), ("Nfkc", 2), ("Nfkd", 3)] {
            let canonical = format!("NormalizationForm::{variant}");
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == canonical)
                .expect("normalization canonical constructor");
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("normalization surface must be a constructor")
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert!(surface.aliases.is_empty());
        }
        assert!(!contract.surfaces.iter().any(|surface| {
            surface.category == StdlibCategory::Constructor
                && surface.canonical_path.contains("NFC")
        }));
    }

    #[test]
    fn two_canonical_grapheme_paths_have_no_aliases() {
        let contract = catalog_contract();
        for member in ["display_width", "graphemes"] {
            let canonical = format!("std.text.unicode.grapheme.{member}");
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == canonical)
                .expect("grapheme canonical surface");
            assert!(surface.aliases.is_empty());
        }
    }

    #[test]
    fn fifth_pretty_group_binds_eight_surfaces_to_versioned_direct_abi() {
        let contract = catalog_contract();
        for path in [
            "std.text.pretty.softline",
            "std.text.pretty.concat",
            "std.text.pretty.nest",
            "std.text.pretty.group",
            "std.text.pretty.cst_printer",
            "std.text.pretty.cst_doc",
            "std.text.pretty.render",
            "std.text.pretty.line",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect("pretty execution");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
        let text = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.text.pretty.text")
            .expect("text execution");
        assert!(matches!(text.route, ExecutionRouteV3::DirectNative { .. }));
    }

    #[test]
    fn sixth_text_group_has_eight_full_signatures_and_versioned_direct_abi() {
        let contract = catalog_contract();
        for path in [
            "std.text.pretty.text",
            "std.text.regex.run",
            "std.text.replace",
            "std.text.slice_by_byte",
            "std.text.slice_from_byte",
            "std.text.split_whitespace",
            "std.text.starts_with",
            "std.text.string.all",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect(path);
            assert!(frontend.signature.is_some(), "{path}");
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect(path);
            assert!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                "{path}"
            );
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
    }

    #[test]
    fn seventh_text_group_has_eight_full_signatures_and_versioned_direct_abi() {
        let contract = catalog_contract();
        for path in [
            "std.text.string.char_at",
            "std.text.string.char_len",
            "std.text.string.repeat",
            "std.text.string.slice_by_scalar",
            "std.text.string.slice_from_scalar",
            "std.text.string.to_lowercase",
            "std.text.string.to_uppercase",
            "std.text.template.filter_registry.empty",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect(path);
            assert!(frontend.signature.is_some(), "{path}");
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect(path);
            assert!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                "{path}"
            );
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
        assert!(contract.surfaces.iter().any(|surface| {
            surface.key.as_str() == "type:TemplateFilterRegistry"
                && matches!(&surface.declaration, SurfaceDeclaration::Type(declaration)
                    if matches!(&declaration.declaration, TypeDeclarationKind::Opaque { .. }))
        }));
    }

    #[test]
    fn text_unicode_group_has_full_signatures_and_versioned_direct_abi() {
        let contract = catalog_contract();
        for path in [
            "std.text.unicode.eq_bytes",
            "std.text.unicode.eq_canonical",
            "std.text.unicode.eq_codepoint",
            "std.text.unicode.find_canonical",
            "std.text.unicode.grapheme.display_width",
            "std.text.unicode.grapheme.graphemes",
            "std.text.unicode.normalize",
            "std.text.unicode.prepare_identifier",
            "std.text.unicode.to_casefold",
        ] {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect(path);
            assert!(frontend.signature.is_some(), "{path}");
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .expect(path);
            assert!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                "{path}"
            );
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
    }
}
