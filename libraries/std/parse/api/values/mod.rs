//! Shared support for splitting the `std.parse` value contract into 12 bounded units.

use super::*;
use crate::stdlib::*;

mod binary_breadth;
mod composition;
mod core_result;
mod layout_cst;
mod lexer_base;
mod lexer_literal;
mod precedence;
mod primitive;
mod recovery;
mod repetition;
mod run_config;
mod streaming;

pub fn catalog_contract() -> StdlibContractV3 {
    let mut out = StdlibContractV3::default();
    for unit in [
        core_result::contract(),
        binary_breadth::contract(),
        primitive::contract(),
        composition::contract(),
        repetition::contract(),
        recovery::contract(),
        lexer_base::contract(),
        lexer_literal::contract(),
        layout_cst::contract(),
        run_config::contract(),
        streaming::contract(),
        precedence::contract(),
    ] {
        out.surfaces.extend(unit.surfaces);
        out.frontend.extend(unit.frontend);
        out.execution.extend(unit.execution);
        out.artifact_abis.extend(unit.artifact_abis);
    }
    out.surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    out.frontend
        .sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    out.execution
        .sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    out.artifact_abis.sort_by(|a, b| a.abi_key.cmp(&b.abi_key));
    out
}

fn unit_contract(unit: &str, paths: &[&str]) -> StdlibContractV3 {
    let surfaces = paths
        .iter()
        .map(|path| SurfaceCatalogEntry {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            canonical_path: (*path).into(),
            category: StdlibCategory::Value,
            stability: Stability::Stable,
            namespace: path.rsplit_once('.').unwrap().0.into(),
            catalog_family: "parse".into(),
            subfamily: Some(unit.into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::ValueIdentity,
            specification_owner: "libraries/std/parse/reference.md".into(),
        })
        .collect::<Vec<_>>();
    let frontend = surfaces.iter().map(|surface| FrontendSemantics { surface_key: surface.key.clone(), signature: explicit_signature(&surface.canonical_path), binding: FrontendBinding::Custom { id: CustomSchemeId(format!("std.parse.family-schemes-v1:{}", surface.canonical_path)) }, registration_phase: RegistrationPhase::DependentValue, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(), fingerprint_policy: FingerprintPolicy::CustomScheme, source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_parse".into() }).collect();
    let execution = paths.iter().map(|path| execution(unit, path)).collect();
    let artifact_abis = paths
        .iter()
        .filter_map(|path| direct_symbol(path).map(|symbol| direct_abi(path, symbol)))
        .collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

/// 公開宣言と同じ情報を型検査・補完で使う。
pub fn explicit_signature(path: &str) -> Option<Signature> {
    let variable = |name: &str| TypeExpr::variable(name);
    let named = |name: &str, arguments| TypeExpr::named(name, arguments);
    let parser = |inner| named("Parser", vec![inner]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let type_parameter = |name: &str| TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    };
    let function = |parameters, result| TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    };
    let (type_parameters, parameters, result, ownership) = match path {
        "std.parse.and_then" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("parser", parser(variable("A"))),
                parameter("bind", function(vec![variable("A")], parser(variable("B")))),
            ],
            parser(variable("B")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.attempt" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.between" => (
            vec![
                type_parameter("L"),
                type_parameter("T"),
                type_parameter("R"),
            ],
            vec![
                parameter("left", parser(variable("L"))),
                parameter("body", parser(variable("T"))),
                parameter("right", parser(variable("R"))),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.bol" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.bytes.any" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            Vec::new(),
        ),
        "std.parse.bytes.byte" => (
            Vec::new(),
            vec![parameter(
                "expected",
                TypeExpr::primitive(PrimitiveType::Int),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            vec![Ownership::Copy],
        ),
        "std.parse.bytes.bit_fields" => (
            Vec::new(),
            vec![
                parameter("widths", TypeExpr::primitive(PrimitiveType::Bytes)),
                parameter("order", TypeExpr::primitive(PrimitiveType::String)),
                parameter(
                    "require_zero_padding",
                    TypeExpr::primitive(PrimitiveType::Bool),
                ),
            ],
            parser(named("List", vec![TypeExpr::primitive(PrimitiveType::Int)])),
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.bytes.bit_pattern" => (
            Vec::new(),
            vec![
                parameter("pattern", TypeExpr::primitive(PrimitiveType::Bytes)),
                parameter("width", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("order", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed],
        ),
        "std.parse.bytes.byte_range" => (
            Vec::new(),
            vec![
                parameter("min", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("max", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            vec![Ownership::Copy, Ownership::Copy],
        ),
        "std.parse.bytes.crc32" => (
            Vec::new(),
            vec![
                parameter("payload_length", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("endian", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Bytes)),
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.parse.bytes.length_prefixed_u8"
        | "std.parse.bytes.length_prefixed_u16_be"
        | "std.parse.bytes.length_prefixed_u16_le" => (
            vec![type_parameter("T")],
            vec![
                parameter("body", parser(variable("T"))),
                parameter("max_length", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.bytes.magic" => (
            Vec::new(),
            vec![parameter(
                "expected",
                TypeExpr::primitive(PrimitiveType::Bytes),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Bytes)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.bytes.remaining" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            Vec::new(),
        ),
        "std.parse.bytes.signed" => (
            Vec::new(),
            vec![
                parameter("width", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("endian", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.parse.bytes.take" => (
            Vec::new(),
            vec![parameter("length", TypeExpr::primitive(PrimitiveType::Int))],
            parser(TypeExpr::primitive(PrimitiveType::Bytes)),
            vec![Ownership::Copy],
        ),
        "std.parse.bytes.u8"
        | "std.parse.bytes.u16_be"
        | "std.parse.bytes.u16_le"
        | "std.parse.bytes.u32_be"
        | "std.parse.bytes.u32_le" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            Vec::new(),
        ),
        "std.parse.bytes.unsigned_wide" => (
            Vec::new(),
            vec![
                parameter("width", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("endian", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(named("BinaryUInt", Vec::new())),
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.parse.bytes.varint" => (
            Vec::new(),
            vec![parameter(
                "max_bytes",
                TypeExpr::primitive(PrimitiveType::Int),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            vec![Ownership::Copy],
        ),
        "std.parse.bytes.varint_wide" => (
            Vec::new(),
            vec![parameter(
                "max_bytes",
                TypeExpr::primitive(PrimitiveType::Int),
            )],
            parser(named("BinaryUInt", Vec::new())),
            vec![Ownership::Copy],
        ),
        "std.parse.bytes.zigzag" => (
            Vec::new(),
            vec![parameter(
                "max_bytes",
                TypeExpr::primitive(PrimitiveType::Int),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            vec![Ownership::Copy],
        ),
        "std.parse.chainl1" | "std.parse.chainr1" => (
            vec![type_parameter("T")],
            vec![
                parameter("term", parser(variable("T"))),
                parameter(
                    "op",
                    parser(function(vec![variable("T"), variable("T")], variable("T"))),
                ),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.char" => (
            Vec::new(),
            vec![parameter(
                "expected",
                TypeExpr::primitive(PrimitiveType::Char),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            vec![Ownership::Copy],
        ),
        "std.parse.char_lit" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            Vec::new(),
        ),
        "std.parse.char_where" => (
            Vec::new(),
            vec![parameter(
                "predicate",
                function(
                    vec![TypeExpr::primitive(PrimitiveType::Char)],
                    TypeExpr::primitive(PrimitiveType::Bool),
                ),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.choice" => (
            vec![type_parameter("T")],
            vec![parameter(
                "parsers",
                named("List", vec![parser(variable("T"))]),
            )],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.cut" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.cut_here" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.delimited" => (
            vec![
                type_parameter("A"),
                type_parameter("B"),
                type_parameter("C"),
            ],
            vec![
                parameter("open", parser(variable("A"))),
                parameter("body", parser(variable("B"))),
                parameter("close", parser(variable("C"))),
            ],
            parser(variable("B")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.diagnostics_first_message" => (
            vec![type_parameter("T")],
            vec![parameter(
                "result",
                named("ParseResult", vec![variable("T")]),
            )],
            TypeExpr::primitive(PrimitiveType::String),
            vec![Ownership::Borrowed],
        ),
        "std.parse.do_notation" => (
            vec![type_parameter("T"), type_parameter("U")],
            vec![parameter(
                "build",
                function(
                    vec![function(vec![parser(variable("T"))], variable("T"))],
                    parser(variable("U")),
                ),
            )],
            parser(variable("U")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.eof" | "std.parse.eol" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.expect_keyword" => (
            Vec::new(),
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.expect_symbol" => (
            Vec::new(),
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.fail" => (
            vec![type_parameter("T")],
            vec![parameter(
                "message",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.fail_error" => (
            vec![type_parameter("T")],
            vec![parameter("error", named("ParseError", Vec::new()))],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.fail_with_expectations" => (
            vec![type_parameter("T")],
            vec![
                parameter("message", TypeExpr::primitive(PrimitiveType::String)),
                parameter(
                    "expected",
                    named("List", vec![TypeExpr::primitive(PrimitiveType::String)]),
                ),
                parameter("unexpected", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.float" | "std.parse.grapheme" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::String)),
            Vec::new(),
        ),
        "std.parse.forbid_bidi_controls" | "std.parse.hspace0" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.hspace1" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.identifier" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::String)),
            Vec::new(),
        ),
        "std.parse.identifier_profile.ascii_compat" | "std.parse.identifier_profile.unicode" => (
            Vec::new(),
            Vec::new(),
            named("IdentifierProfile", Vec::new()),
            Vec::new(),
        ),
        "std.parse.indent_eq" | "std.parse.indent_gt" => (
            Vec::new(),
            vec![parameter("column", TypeExpr::primitive(PrimitiveType::Int))],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Copy],
        ),
        "std.parse.int" => (
            Vec::new(),
            vec![parameter("radix", TypeExpr::primitive(PrimitiveType::Int))],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Copy],
        ),
        "std.parse.int10" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::String)),
            Vec::new(),
        ),
        "std.parse.int_auto" => (
            Vec::new(),
            Vec::new(),
            parser(named(
                "Tuple",
                vec![
                    TypeExpr::primitive(PrimitiveType::Int),
                    TypeExpr::primitive(PrimitiveType::String),
                ],
            )),
            Vec::new(),
        ),
        "std.parse.keyword" => (
            vec![type_parameter("S")],
            vec![
                parameter("space", parser(variable("S"))),
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.keyword_with" => (
            vec![type_parameter("S")],
            vec![
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
                parameter("space", parser(variable("S"))),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.label" => (
            vec![type_parameter("T")],
            vec![
                parameter("name", TypeExpr::primitive(PrimitiveType::String)),
                parameter("parser", parser(variable("T"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.label_with" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("name", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.layout" => (
            Vec::new(),
            vec![parameter("profile", named("LayoutProfile", Vec::new()))],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.layout_token" => (
            Vec::new(),
            vec![
                parameter("profile", named("LayoutProfile", Vec::new())),
                parameter("token", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.leading" => (
            vec![type_parameter("T")],
            vec![
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("parser", parser(variable("T"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.lex_profile.new" => (
            Vec::new(),
            vec![
                parameter(
                    "whitespace",
                    parser(TypeExpr::primitive(PrimitiveType::Unit)),
                ),
                parameter("identifier", named("IdentifierProfile", Vec::new())),
            ],
            named("LexProfile", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.lexeme" => (
            vec![type_parameter("S"), type_parameter("T")],
            vec![
                parameter("space", parser(variable("S"))),
                parameter("parser", parser(variable("T"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.lexeme_with" => (
            vec![type_parameter("T"), type_parameter("S")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("space", parser(variable("S"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.lexer_output.to_json" => (
            Vec::new(),
            vec![
                parameter("output", named("LexerOutput", Vec::new())),
                parameter("lossless", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            TypeExpr::primitive(PrimitiveType::String),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.lexer_spec.decode" => (
            Vec::new(),
            vec![parameter(
                "specification",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            named(
                "Result",
                vec![
                    named("LexerSpec", Vec::new()),
                    TypeExpr::primitive(PrimitiveType::String),
                ],
            ),
            vec![Ownership::Borrowed],
        ),
        "std.parse.line_ending" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.located" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(named("Located", vec![variable("T")])),
            vec![Ownership::Borrowed],
        ),
        "std.parse.location.map" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("item", named("Located", vec![variable("A")])),
                parameter("map", function(vec![variable("A")], variable("B"))),
            ],
            named("Located", vec![variable("B")]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.location.merge" => (
            vec![type_parameter("T")],
            vec![
                parameter("item", named("Located", vec![variable("T")])),
                parameter("span", named("Span", Vec::new())),
            ],
            named("Located", vec![variable("T")]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.lookahead" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.many" | "std.parse.many1" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(named("List", vec![variable("T")])),
            vec![Ownership::Borrowed],
        ),
        "std.parse.many_till" => (
            vec![type_parameter("T"), type_parameter("U")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("end", parser(variable("U"))),
            ],
            parser(named("List", vec![variable("T")])),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.map" | "std.parse.map_with" => (
            vec![type_parameter("T"), type_parameter("U")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("map", function(vec![variable("T")], variable("U"))),
            ],
            parser(variable("U")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.none_of" => (
            Vec::new(),
            vec![parameter(
                "characters",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.not_followed_by" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.numeric_overflow_error" => (
            Vec::new(),
            vec![
                parameter("digits", TypeExpr::primitive(PrimitiveType::String)),
                parameter("min", TypeExpr::primitive(PrimitiveType::String)),
                parameter("max", TypeExpr::primitive(PrimitiveType::String)),
                parameter("target", TypeExpr::primitive(PrimitiveType::String)),
                parameter("radix", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("span", named("Span", Vec::new())),
            ],
            named("ParseError", Vec::new()),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Copy,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.numeric_parse_error" => (
            Vec::new(),
            vec![
                parameter("repr", TypeExpr::primitive(PrimitiveType::String)),
                parameter("cause", TypeExpr::primitive(PrimitiveType::String)),
                parameter("span", named("Span", Vec::new())),
            ],
            named("ParseError", Vec::new()),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.observe" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("input", TypeExpr::primitive(PrimitiveType::String)),
                parameter("config", named("RunConfig", Vec::new())),
            ],
            TypeExpr::primitive(PrimitiveType::String),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.observe_bytes" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("input", TypeExpr::primitive(PrimitiveType::Bytes)),
                parameter("config", named("RunConfig", Vec::new())),
            ],
            TypeExpr::primitive(PrimitiveType::String),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.ok" => (
            vec![type_parameter("T")],
            vec![parameter("value", variable("T"))],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.one_of" => (
            Vec::new(),
            vec![parameter(
                "characters",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.op.op_builder.new" => (
            Vec::new(),
            Vec::new(),
            named("OpBuilder", Vec::new()),
            Vec::new(),
        ),
        "std.parse.op.precedence" => (
            vec![type_parameter("T"), type_parameter("C")],
            vec![
                parameter("atom", parser(variable("T"))),
                parameter("config", variable("C")),
            ],
            named("PrecedenceBuilder", vec![variable("T")]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.opt" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(named("Option", vec![variable("T")])),
            vec![Ownership::Borrowed],
        ),
        "std.parse.or" | "std.parse.or_with" => (
            vec![type_parameter("T")],
            vec![
                parameter("left", parser(variable("T"))),
                parameter("right", parser(variable("T"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.padded" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.parse_f64" => (
            Vec::new(),
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Float),
                    named("StringError", Vec::new()),
                ],
            ),
            vec![Ownership::Borrowed],
        ),
        "std.parse.parse_i64" => (
            Vec::new(),
            vec![
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
                parameter("radix", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Int),
                    named("StringError", Vec::new()),
                ],
            ),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.parse_limits.default" => (
            Vec::new(),
            Vec::new(),
            named("ParseLimits", Vec::new()),
            Vec::new(),
        ),
        "std.parse.parse_limits.new" => (
            Vec::new(),
            vec![
                parameter("max_input_bytes", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("max_depth", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("max_backtracks", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("max_memo_entries", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("max_ast_nodes", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            named("ParseLimits", Vec::new()),
            vec![Ownership::Copy; 5],
        ),
        "std.parse.parse_u64" => (
            Vec::new(),
            vec![
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
                parameter("radix", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            named(
                "Result",
                vec![named("UInt", Vec::new()), named("StringError", Vec::new())],
            ),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.peek" => (
            Vec::new(),
            Vec::new(),
            parser(named(
                "Option",
                vec![TypeExpr::primitive(PrimitiveType::Char)],
            )),
            Vec::new(),
        ),
        "std.parse.position" => (
            Vec::new(),
            Vec::new(),
            parser(named("Span", Vec::new())),
            Vec::new(),
        ),
        "std.parse.preceded" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("prefix", parser(variable("A"))),
                parameter("parser", parser(variable("B"))),
            ],
            parser(variable("B")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.recover" | "std.parse.recover_until" | "std.parse.recover_with_default" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("until", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("fallback", variable("T")),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.recover_with_context" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("until", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("message", TypeExpr::primitive(PrimitiveType::String)),
                parameter("fallback", variable("T")),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.recover_with_insert" | "std.parse.recovery.recover_missing" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("until", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("token", TypeExpr::primitive(PrimitiveType::String)),
                parameter("fallback", variable("T")),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.recovery.panic_until" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("until", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("fallback", variable("T")),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.recovery.panic_block" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("open", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("close", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("fallback", variable("T")),
            ],
            parser(variable("T")),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.recovery.sync_to" => (
            Vec::new(),
            vec![parameter(
                "sync",
                parser(TypeExpr::primitive(PrimitiveType::Unit)),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.recovery_mode.collect" | "std.parse.recovery_mode.fail_fast" => (
            Vec::new(),
            Vec::new(),
            named("RecoveryMode", Vec::new()),
            Vec::new(),
        ),
        "std.parse.recovery_profile.new" => (
            Vec::new(),
            vec![
                parameter("mode", named("RecoveryMode", Vec::new())),
                parameter("max_diagnostics", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            named("RecoveryProfile", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.recovery_profile.with_sync_token" => (
            Vec::new(),
            vec![
                parameter("profile", named("RecoveryProfile", Vec::new())),
                parameter("token", TypeExpr::primitive(PrimitiveType::String)),
            ],
            named("RecoveryProfile", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.recursive" => (
            vec![type_parameter("T")],
            vec![
                parameter("name", TypeExpr::primitive(PrimitiveType::String)),
                parameter(
                    "build",
                    function(vec![parser(variable("T"))], parser(variable("T"))),
                ),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.repeat" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("min", TypeExpr::primitive(PrimitiveType::Int)),
                parameter(
                    "max",
                    named("Option", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                ),
            ],
            parser(named("List", vec![variable("T")])),
            vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed],
        ),
        "std.parse.require_nfc" => (
            Vec::new(),
            vec![parameter(
                "input",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::String),
                    named("StringError", Vec::new()),
                ],
            ),
            vec![Ownership::Borrowed],
        ),
        "std.parse.rule" | "std.parse.rule_with" => (
            vec![type_parameter("T")],
            if path.ends_with("_with") {
                vec![
                    parameter("parser", parser(variable("T"))),
                    parameter("name", TypeExpr::primitive(PrimitiveType::String)),
                ]
            } else {
                vec![
                    parameter("name", TypeExpr::primitive(PrimitiveType::String)),
                    parameter("parser", parser(variable("T"))),
                ]
            },
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.run" | "std.parse.run_bytes" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter(
                    "input",
                    if path.ends_with("_bytes") {
                        TypeExpr::primitive(PrimitiveType::Bytes)
                    } else {
                        TypeExpr::primitive(PrimitiveType::String)
                    },
                ),
                parameter("config", named("RunConfig", Vec::new())),
            ],
            named("ParseResult", vec![variable("T")]),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.run_config.builder" => (
            Vec::new(),
            Vec::new(),
            named("RunConfigBuilder", Vec::new()),
            Vec::new(),
        ),
        "std.parse.run_config.default" => (
            Vec::new(),
            Vec::new(),
            named("RunConfig", Vec::new()),
            Vec::new(),
        ),
        "std.parse.run_config.with_lex" => (
            Vec::new(),
            vec![
                parameter("config", named("RunConfig", Vec::new())),
                parameter("profile", named("LexProfile", Vec::new())),
            ],
            named("RunConfig", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.run_config.with_limits" => (
            Vec::new(),
            vec![
                parameter("config", named("RunConfig", Vec::new())),
                parameter("limits", named("ParseLimits", Vec::new())),
            ],
            named("RunConfig", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.run_config.with_recovery" => (
            Vec::new(),
            vec![
                parameter("config", named("RunConfig", Vec::new())),
                parameter("profile", named("RecoveryProfile", Vec::new())),
            ],
            named("RunConfig", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.run_partial" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("input", TypeExpr::primitive(PrimitiveType::String)),
                parameter("config", named("RunConfig", Vec::new())),
            ],
            named("ParseResultWithRest", vec![variable("T")]),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.run_tokens" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("tokens", named("LexerOutput", Vec::new())),
                parameter("config", named("RunConfig", Vec::new())),
            ],
            named("ParseResult", vec![variable("T")]),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.satisfy" => (
            Vec::new(),
            vec![parameter(
                "predicate",
                function(
                    vec![TypeExpr::primitive(PrimitiveType::Char)],
                    TypeExpr::primitive(PrimitiveType::Bool),
                ),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.sep_by" | "std.parse.sep_by1" => (
            vec![type_parameter("A"), type_parameter("S")],
            vec![
                parameter("parser", parser(variable("A"))),
                parameter("separator", parser(variable("S"))),
            ],
            parser(named("List", vec![variable("A")])),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.skip_l" | "std.parse.skip_l_with" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("left", parser(variable("A"))),
                parameter("right", parser(variable("B"))),
            ],
            parser(variable("B")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.skip_many" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.skip_r" | "std.parse.skip_r_with" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("left", parser(variable("A"))),
                parameter("right", parser(variable("B"))),
            ],
            parser(variable("A")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.space" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.spaces0" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.span" => (
            Vec::new(),
            vec![
                parameter("start_byte", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("start_line", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("start_column", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("end_byte", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("end_line", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("end_column", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            named("Span", Vec::new()),
            vec![Ownership::Copy; 6],
        ),
        "std.parse.span.empty" => (
            Vec::new(),
            Vec::new(),
            named("Span", Vec::new()),
            Vec::new(),
        ),
        "std.parse.spanned" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(named(
                "Tuple",
                vec![variable("T"), named("Span", Vec::new())],
            )),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.DemandHint" => (
            Vec::new(),
            Vec::new(),
            named("DemandHint", Vec::new()),
            Vec::new(),
        ),
        "std.parse.stream.StreamOutcome" => (
            vec![type_parameter("T")],
            vec![parameter("value", variable("T"))],
            named("StreamOutcome", vec![variable("T")]),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.cancel" | "std.parse.stream.cancel_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "continuation",
                named("Continuation", vec![variable("T")]),
            )],
            named("StreamOutcome", vec![variable("T")]),
            vec![Ownership::Owned],
        ),
        "std.parse.stream.config" => (
            Vec::new(),
            vec![
                parameter(
                    "max_retained_bytes",
                    TypeExpr::primitive(PrimitiveType::Int),
                ),
                parameter("max_chunk_bytes", TypeExpr::primitive(PrimitiveType::Int)),
                parameter(
                    "max_backtrack_bytes",
                    TypeExpr::primitive(PrimitiveType::Int),
                ),
                parameter("max_token_bytes", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("max_diagnostics", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            named("StreamingConfig", Vec::new()),
            vec![Ownership::Copy; 5],
        ),
        "std.parse.stream.config_v2" => (
            Vec::new(),
            vec![
                parameter("window_bytes", TypeExpr::primitive(PrimitiveType::Int)),
                parameter(
                    "max_pending_chunk_bytes",
                    TypeExpr::primitive(PrimitiveType::Int),
                ),
                parameter(
                    "max_diagnostic_excerpt_bytes",
                    TypeExpr::primitive(PrimitiveType::Int),
                ),
                parameter("max_total_bytes", TypeExpr::primitive(PrimitiveType::Int)),
                parameter("require_eof", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            named("StreamingConfig", Vec::new()),
            vec![Ownership::Copy; 5],
        ),
        "std.parse.stream.with_lex" => (
            Vec::new(),
            vec![
                parameter("config", named("StreamingConfig", Vec::new())),
                parameter("profile", named("LexProfile", Vec::new())),
            ],
            named("StreamingConfig", Vec::new()),
            vec![Ownership::Borrowed; 2],
        ),
        "std.parse.stream.feeder" => (
            Vec::new(),
            vec![
                parameter("initial_chunk", TypeExpr::primitive(PrimitiveType::String)),
                parameter("finished", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            named("Feeder", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.stream.feeder_bytes" => (
            Vec::new(),
            vec![
                parameter("initial_chunk", TypeExpr::primitive(PrimitiveType::Bytes)),
                parameter("finished", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            named("Feeder", Vec::new()),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.stream.feeder_error_v2" | "std.parse.stream.finish" => (
            vec![type_parameter("T")],
            vec![parameter(
                "continuation",
                named("Continuation", vec![variable("T")]),
            )],
            named("StreamOutcome", vec![variable("T")]),
            vec![Ownership::Owned],
        ),
        "std.parse.stream.finish_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "continuation",
                named("Continuation", vec![variable("T")]),
            )],
            named("StreamOutcome", vec![variable("T")]),
            vec![Ownership::Owned],
        ),
        "std.parse.stream.take_continuation" | "std.parse.stream.take_continuation_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "outcome",
                named("StreamOutcome", vec![variable("T")]),
            )],
            named(
                "Result",
                vec![
                    named("Continuation", vec![variable("T")]),
                    named("StreamAccessError", Vec::new()),
                ],
            ),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.received_bytes_v2" | "std.parse.stream.reclaimed_bytes_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "outcome",
                named("StreamOutcome", vec![variable("T")]),
            )],
            named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Int),
                    named("StreamAccessError", Vec::new()),
                ],
            ),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.rest_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "outcome",
                named("StreamOutcome", vec![variable("T")]),
            )],
            TypeExpr::primitive(PrimitiveType::Bytes),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.resume" | "std.parse.stream.resume_v2" => (
            vec![type_parameter("T")],
            vec![
                parameter("continuation", named("Continuation", vec![variable("T")])),
                parameter("chunk", TypeExpr::primitive(PrimitiveType::String)),
            ],
            named("StreamOutcome", vec![variable("T")]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.stream.resume_bytes" | "std.parse.stream.resume_bytes_v2" => (
            vec![type_parameter("T")],
            vec![
                parameter("continuation", named("Continuation", vec![variable("T")])),
                parameter("chunk", TypeExpr::primitive(PrimitiveType::Bytes)),
            ],
            named("StreamOutcome", vec![variable("T")]),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.stream.run_stream" | "std.parse.stream.run_stream_v2" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("feeder", named("Feeder", Vec::new())),
                parameter("config", named("StreamingConfig", Vec::new())),
            ],
            named("StreamOutcome", vec![variable("T")]),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.stream.state" | "std.parse.stream.state_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "outcome",
                named("StreamOutcome", vec![variable("T")]),
            )],
            named(
                "Result",
                vec![
                    named("StreamState", vec![variable("T")]),
                    named("StreamAccessError", Vec::new()),
                ],
            ),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.status" | "std.parse.stream.status_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "outcome",
                named("StreamOutcome", vec![variable("T")]),
            )],
            TypeExpr::primitive(PrimitiveType::String),
            vec![Ownership::Borrowed],
        ),
        "std.parse.stream.to_result" | "std.parse.stream.to_result_v2" => (
            vec![type_parameter("T")],
            vec![parameter(
                "outcome",
                named("StreamOutcome", vec![variable("T")]),
            )],
            named("ParseResult", vec![variable("T")]),
            vec![Ownership::Borrowed],
        ),
        "std.parse.string" | "std.parse.string_case_insensitive" => (
            Vec::new(),
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.string_lit" | "std.parse.string_raw" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::String)),
            Vec::new(),
        ),
        "std.parse.string_multiline" => (
            Vec::new(),
            vec![parameter(
                "dedent",
                TypeExpr::primitive(PrimitiveType::Bool),
            )],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Copy],
        ),
        "std.parse.string_raw_hash" => (
            Vec::new(),
            vec![parameter("level", TypeExpr::primitive(PrimitiveType::Int))],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Copy],
        ),
        "std.parse.symbol" => (
            Vec::new(),
            vec![
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.symbol_with" => (
            Vec::new(),
            vec![
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.take" | "std.parse.take_codepoints" => (
            Vec::new(),
            vec![parameter("count", TypeExpr::primitive(PrimitiveType::Int))],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Copy],
        ),
        "std.parse.take_while" | "std.parse.take_while1" => (
            Vec::new(),
            vec![parameter(
                "predicate",
                function(
                    vec![TypeExpr::primitive(PrimitiveType::Char)],
                    TypeExpr::primitive(PrimitiveType::Bool),
                ),
            )],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.terminated" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("parser", parser(variable("A"))),
                parameter("terminator", parser(variable("B"))),
            ],
            parser(variable("A")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.then" | "std.parse.then_with" => (
            vec![type_parameter("A"), type_parameter("B")],
            vec![
                parameter("left", parser(variable("A"))),
                parameter("right", parser(variable("B"))),
            ],
            parser(named("Tuple", vec![variable("A"), variable("B")])),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.till" => (
            vec![type_parameter("T")],
            vec![parameter("terminator", parser(variable("T")))],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.trace" => (
            vec![type_parameter("T")],
            vec![parameter("parser", parser(variable("T")))],
            parser(variable("T")),
            vec![Ownership::Borrowed],
        ),
        "std.parse.trim" => (
            vec![type_parameter("T")],
            vec![
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
                parameter("parser", parser(variable("T"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.trim_with" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.unicode_category"
        | "std.parse.unicode_property"
        | "std.parse.unicode_script" => (
            Vec::new(),
            vec![parameter(
                "name",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Char)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.vspace0" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.whitespace" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            Vec::new(),
        ),
        "std.parse.warn_confusable" => (
            Vec::new(),
            vec![parameter(
                "identifier",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec![Ownership::Borrowed],
        ),
        "std.parse.token" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("space", parser(TypeExpr::primitive(PrimitiveType::Unit))),
            ],
            parser(named(
                "Tuple",
                vec![variable("T"), named("Span", Vec::new())],
            )),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.token_decode" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(named("TokenView", Vec::new()))),
                parameter(
                    "decoder",
                    function(vec![named("TokenView", Vec::new())], variable("T")),
                ),
            ],
            parser(named("TypedToken", vec![variable("T")])),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.token_kind" => (
            Vec::new(),
            vec![parameter("kind", TypeExpr::primitive(PrimitiveType::Int))],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Copy],
        ),
        "std.parse.token_lexeme" => (
            Vec::new(),
            vec![parameter(
                "lexeme",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::String)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.token_position" => (
            Vec::new(),
            Vec::new(),
            parser(named("Span", Vec::new())),
            Vec::new(),
        ),
        "std.parse.token_view_any" => (
            Vec::new(),
            Vec::new(),
            parser(named("TokenView", Vec::new())),
            Vec::new(),
        ),
        "std.parse.token_view_kind" => (
            Vec::new(),
            vec![parameter("kind", TypeExpr::primitive(PrimitiveType::Int))],
            parser(named("TokenView", Vec::new())),
            vec![Ownership::Copy],
        ),
        "std.parse.token_view_lexeme" => (
            Vec::new(),
            vec![parameter(
                "lexeme",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(named("TokenView", Vec::new())),
            vec![Ownership::Borrowed],
        ),
        "std.parse.tokenize" => (
            Vec::new(),
            vec![
                parameter("specification", named("LexerSpec", Vec::new())),
                parameter("source_id", TypeExpr::primitive(PrimitiveType::String)),
                parameter("source", TypeExpr::primitive(PrimitiveType::String)),
            ],
            named("LexerOutput", Vec::new()),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "std.parse.token_any" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::String)),
            Vec::new(),
        ),
        "std.parse.column" => (
            Vec::new(),
            Vec::new(),
            parser(TypeExpr::primitive(PrimitiveType::Int)),
            Vec::new(),
        ),
        "std.parse.comment_block" => (
            Vec::new(),
            vec![
                parameter("open", TypeExpr::primitive(PrimitiveType::String)),
                parameter("close", TypeExpr::primitive(PrimitiveType::String)),
                parameter("nested", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
        ),
        "std.parse.comment_line" => (
            Vec::new(),
            vec![parameter(
                "prefix",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.config_lexeme" => (
            vec![type_parameter("T")],
            vec![
                parameter("profile", named("ConfigTriviaProfile", Vec::new())),
                parameter("parser", parser(variable("T"))),
            ],
            parser(variable("T")),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.config_symbol" => (
            Vec::new(),
            vec![
                parameter("profile", named("ConfigTriviaProfile", Vec::new())),
                parameter("text", TypeExpr::primitive(PrimitiveType::String)),
            ],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.parse.config_trivia" => (
            Vec::new(),
            vec![parameter(
                "profile",
                named("ConfigTriviaProfile", Vec::new()),
            )],
            parser(TypeExpr::primitive(PrimitiveType::Unit)),
            vec![Ownership::Borrowed],
        ),
        "std.parse.cst.run_with_cst" | "std.parse.cst.run_with_cst_shared" => (
            vec![type_parameter("T")],
            vec![
                parameter("parser", parser(variable("T"))),
                parameter("input", TypeExpr::primitive(PrimitiveType::String)),
                parameter("config", named("RunConfig", Vec::new())),
            ],
            named("ParseResult", vec![named("CstOutput", vec![variable("T")])]),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        _ => return None,
    };
    Some(Signature {
        id: format!(
            "{}:{path}",
            if path == "std.parse.whitespace" {
                "p50-parse-test-only-019"
            } else if matches!(
                path,
                "std.parse.trace"
                    | "std.parse.trim"
                    | "std.parse.trim_with"
                    | "std.parse.unicode_category"
                    | "std.parse.unicode_property"
                    | "std.parse.unicode_script"
                    | "std.parse.vspace0"
                    | "std.parse.warn_confusable"
            ) {
                "p50-parse-test-only-026"
            } else if matches!(
                path,
                "std.parse.token_decode"
                    | "std.parse.token_kind"
                    | "std.parse.token_lexeme"
                    | "std.parse.token_position"
                    | "std.parse.token_view_any"
                    | "std.parse.token_view_kind"
                    | "std.parse.token_view_lexeme"
                    | "std.parse.tokenize"
            ) {
                "p50-parse-test-only-025"
            } else if matches!(
                path,
                "std.parse.take_while"
                    | "std.parse.take_while1"
                    | "std.parse.terminated"
                    | "std.parse.then"
                    | "std.parse.then_with"
                    | "std.parse.till"
                    | "std.parse.token"
                    | "std.parse.token_any"
            ) {
                "p50-parse-test-only-024"
            } else if matches!(
                path,
                "std.parse.string_lit"
                    | "std.parse.string_multiline"
                    | "std.parse.string_raw"
                    | "std.parse.string_raw_hash"
                    | "std.parse.symbol"
                    | "std.parse.symbol_with"
                    | "std.parse.take"
                    | "std.parse.take_codepoints"
            ) {
                "p50-parse-test-only-023"
            } else if matches!(
                path,
                "std.parse.stream.run_stream"
                    | "std.parse.stream.run_stream_v2"
                    | "std.parse.stream.state"
                    | "std.parse.stream.state_v2"
                    | "std.parse.stream.take_continuation"
                    | "std.parse.stream.take_continuation_v2"
                    | "std.parse.stream.status"
                    | "std.parse.stream.status_v2"
                    | "std.parse.stream.to_result"
                    | "std.parse.stream.to_result_v2"
                    | "std.parse.string"
                    | "std.parse.string_case_insensitive"
            ) {
                "p50-parse-test-only-022"
            } else if matches!(
                path,
                "std.parse.stream.finish_v2"
                    | "std.parse.stream.received_bytes_v2"
                    | "std.parse.stream.reclaimed_bytes_v2"
                    | "std.parse.stream.rest_v2"
                    | "std.parse.stream.resume"
                    | "std.parse.stream.resume_bytes"
                    | "std.parse.stream.resume_bytes_v2"
                    | "std.parse.stream.resume_v2"
            ) {
                "p50-parse-test-only-021"
            } else if matches!(
                path,
                "std.parse.stream.config"
                    | "std.parse.stream.config_v2"
                    | "std.parse.stream.with_lex"
                    | "std.parse.stream.feeder"
                    | "std.parse.stream.feeder_bytes"
                    | "std.parse.stream.feeder_error_v2"
                    | "std.parse.stream.finish"
            ) {
                "p50-parse-test-only-020"
            } else if matches!(
                path,
                "std.parse.spaces0"
                    | "std.parse.span"
                    | "std.parse.span.empty"
                    | "std.parse.spanned"
                    | "std.parse.stream.DemandHint"
                    | "std.parse.stream.StreamOutcome"
                    | "std.parse.stream.cancel"
                    | "std.parse.stream.cancel_v2"
            ) {
                "p50-parse-test-only-017"
            } else if matches!(
                path,
                "std.parse.sep_by"
                    | "std.parse.sep_by1"
                    | "std.parse.skip_l"
                    | "std.parse.skip_l_with"
                    | "std.parse.skip_many"
                    | "std.parse.skip_r"
                    | "std.parse.skip_r_with"
                    | "std.parse.space"
            ) {
                "p50-parse-test-only-018"
            } else if matches!(
                path,
                "std.parse.run_config.builder"
                    | "std.parse.run_config.default"
                    | "std.parse.run_config.with_lex"
                    | "std.parse.run_config.with_limits"
                    | "std.parse.run_config.with_recovery"
                    | "std.parse.run_partial"
                    | "std.parse.run_tokens"
                    | "std.parse.satisfy"
            ) {
                "p50-parse-test-only-014"
            } else if matches!(
                path,
                "std.parse.recovery_profile.with_sync_token"
                    | "std.parse.recursive"
                    | "std.parse.repeat"
                    | "std.parse.require_nfc"
                    | "std.parse.rule"
                    | "std.parse.rule_with"
                    | "std.parse.run"
                    | "std.parse.run_bytes"
            ) {
                "p50-parse-test-only-016"
            } else if matches!(
                path,
                "std.parse.recover_with_insert"
                    | "std.parse.recovery.panic_block"
                    | "std.parse.recovery.panic_until"
                    | "std.parse.recovery.recover_missing"
                    | "std.parse.recovery.sync_to"
                    | "std.parse.recovery_mode.collect"
                    | "std.parse.recovery_mode.fail_fast"
                    | "std.parse.recovery_profile.new"
            ) {
                "p50-parse-test-only-015"
            } else if matches!(
                path,
                "std.parse.parse_u64"
                    | "std.parse.peek"
                    | "std.parse.position"
                    | "std.parse.preceded"
                    | "std.parse.recover"
                    | "std.parse.recover_until"
                    | "std.parse.recover_with_context"
                    | "std.parse.recover_with_default"
            ) {
                "p50-parse-test-only-028"
            } else if matches!(
                path,
                "std.parse.op.precedence"
                    | "std.parse.opt"
                    | "std.parse.or"
                    | "std.parse.or_with"
                    | "std.parse.padded"
                    | "std.parse.parse_f64"
                    | "std.parse.parse_i64"
                    | "std.parse.parse_limits.default"
                    | "std.parse.parse_limits.new"
            ) {
                "p50-parse-test-only-013"
            } else if matches!(
                path,
                "std.parse.not_followed_by"
                    | "std.parse.numeric_overflow_error"
                    | "std.parse.numeric_parse_error"
                    | "std.parse.observe"
                    | "std.parse.observe_bytes"
                    | "std.parse.ok"
                    | "std.parse.one_of"
                    | "std.parse.op.op_builder.new"
            ) {
                "p50-parse-test-only-012"
            } else if matches!(
                path,
                "std.parse.location.merge"
                    | "std.parse.lookahead"
                    | "std.parse.many"
                    | "std.parse.many1"
                    | "std.parse.many_till"
                    | "std.parse.map"
                    | "std.parse.map_with"
                    | "std.parse.none_of"
            ) {
                "p50-parse-test-only-011"
            } else if matches!(
                path,
                "std.parse.lex_profile.new"
                    | "std.parse.lexeme"
                    | "std.parse.lexeme_with"
                    | "std.parse.lexer_output.to_json"
                    | "std.parse.lexer_spec.decode"
                    | "std.parse.line_ending"
                    | "std.parse.located"
                    | "std.parse.location.map"
            ) {
                "p50-parse-test-only-010"
            } else if matches!(
                path,
                "std.parse.int_auto"
                    | "std.parse.keyword"
                    | "std.parse.keyword_with"
                    | "std.parse.label"
                    | "std.parse.label_with"
                    | "std.parse.layout"
                    | "std.parse.layout_token"
                    | "std.parse.leading"
            ) {
                "p50-parse-test-only-009"
            } else if matches!(
                path,
                "std.parse.hspace1"
                    | "std.parse.identifier"
                    | "std.parse.identifier_profile.ascii_compat"
                    | "std.parse.identifier_profile.unicode"
                    | "std.parse.indent_eq"
                    | "std.parse.indent_gt"
                    | "std.parse.int"
                    | "std.parse.int10"
            ) {
                "p50-parse-test-only-008"
            } else if matches!(
                path,
                "std.parse.expect_symbol"
                    | "std.parse.fail"
                    | "std.parse.fail_error"
                    | "std.parse.fail_with_expectations"
                    | "std.parse.float"
                    | "std.parse.forbid_bidi_controls"
                    | "std.parse.grapheme"
                    | "std.parse.hspace0"
            ) {
                "p50-parse-test-only-007"
            } else if matches!(
                path,
                "std.parse.cut"
                    | "std.parse.cut_here"
                    | "std.parse.delimited"
                    | "std.parse.diagnostics_first_message"
                    | "std.parse.do_notation"
                    | "std.parse.eof"
                    | "std.parse.eol"
                    | "std.parse.expect_keyword"
            ) {
                "p50-parse-test-only-006"
            } else if matches!(
                path,
                "std.parse.column"
                    | "std.parse.comment_block"
                    | "std.parse.comment_line"
                    | "std.parse.config_lexeme"
                    | "std.parse.config_symbol"
                    | "std.parse.config_trivia"
                    | "std.parse.cst.run_with_cst"
                    | "std.parse.cst.run_with_cst_shared"
            ) {
                "p50-parse-test-only-005"
            } else if matches!(
                path,
                "std.parse.bytes.varint_wide"
                    | "std.parse.bytes.zigzag"
                    | "std.parse.chainl1"
                    | "std.parse.chainr1"
                    | "std.parse.char"
                    | "std.parse.char_lit"
                    | "std.parse.char_where"
                    | "std.parse.choice"
            ) {
                "p50-parse-test-only-004"
            } else if matches!(
                path,
                "std.parse.bytes.take"
                    | "std.parse.bytes.u16_be"
                    | "std.parse.bytes.u16_le"
                    | "std.parse.bytes.u32_be"
                    | "std.parse.bytes.u32_le"
                    | "std.parse.bytes.u8"
                    | "std.parse.bytes.unsigned_wide"
                    | "std.parse.bytes.varint"
            ) {
                "p50-parse-test-only-003"
            } else if matches!(
                path,
                "std.parse.bytes.byte_range"
                    | "std.parse.bytes.crc32"
                    | "std.parse.bytes.length_prefixed_u16_be"
                    | "std.parse.bytes.length_prefixed_u16_le"
                    | "std.parse.bytes.length_prefixed_u8"
                    | "std.parse.bytes.magic"
                    | "std.parse.bytes.remaining"
                    | "std.parse.bytes.signed"
            ) {
                "p50-parse-test-only-002"
            } else {
                "p50-parse-test-only-001"
            }
        ),
        type_parameters,
        parameters,
        result,
        effects: if path == "std.parse.warn_confusable" {
            EffectSet {
                effects: vec!["audit".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: if matches!(
                path,
                "std.parse.identifier_profile.ascii_compat"
                    | "std.parse.identifier_profile.unicode"
                    | "std.parse.run_config.default"
            ) {
                Ownership::Borrowed
            } else if matches!(path, "std.parse.warn_confusable") {
                Ownership::Copy
            } else {
                Ownership::Owned
            },
        },
    })
}

fn unsupported(path: &str) -> bool {
    let _ = path;
    false
}
fn direct_symbol(path: &str) -> Option<&'static str> {
    Some(match path {
        "std.parse.identifier_profile.ascii_compat" => {
            "reml_std_parse_identifier_profile_ascii_compat"
        }
        "std.parse.identifier_profile.unicode" => "reml_std_parse_identifier_profile_unicode",
        "std.parse.lexer_output.to_json" => "reml_std_parse_lexer_output_to_json",
        "std.parse.lexer_spec.decode" => "reml_std_parse_lexer_spec_decode",
        "std.parse.lex_profile.new" => "reml_std_parse_lex_profile_new",
        "std.parse.located" => "reml_std_parse_located",
        "std.parse.location.map" => "reml_std_parse_location_map",
        "std.parse.location.merge" => "reml_std_parse_location_merge",
        "std.parse.parse_f64" => "std_u002Eparse_u002Eparse_f64",
        "std.parse.parse_i64" => "std_u002Eparse_u002Eparse_i64",
        "std.parse.parse_limits.default" => "reml_std_parse_parse_limits_default",
        "std.parse.parse_limits.new" => "reml_std_parse_parse_limits_new",
        "std.parse.parse_all" => "reml_std_parse_parse_all_v1",
        "std.parse.parse_prefix" => "reml_std_parse_parse_prefix_v1",
        "std.parse.recovery_mode.collect" => "reml_std_parse_recovery_mode_collect",
        "std.parse.recovery_mode.fail_fast" => "reml_std_parse_recovery_mode_fail_fast",
        "std.parse.recovery_profile.new" => "reml_std_parse_recovery_profile_new",
        "std.parse.recovery_profile.with_sync_token" => {
            "reml_std_parse_recovery_profile_with_sync_token"
        }
        "std.parse.recursive" => "reml_std_parse_recursive",
        "std.parse.run_config.with_lex" => "reml_std_parse_run_config_with_lex",
        "std.parse.run_config.with_limits" => "reml_std_parse_run_config_with_limits",
        "std.parse.run_config.with_recovery" => "reml_std_parse_run_config_with_recovery",
        "std.parse.tokenize" => "reml_std_parse_tokenize",
        "std.parse.token_any" => "reml_std_parse_token_any",
        "std.parse.token_decode" => "reml_std_parse_token_decode",
        "std.parse.token_kind" => "reml_std_parse_token_kind",
        "std.parse.token_lexeme" => "reml_std_parse_token_lexeme",
        "std.parse.token_position" => "reml_std_parse_token_position",
        "std.parse.token_view_any" => "reml_std_parse_token_view_any",
        "std.parse.token_view_kind" => "reml_std_parse_token_view_kind",
        "std.parse.token_view_lexeme" => "reml_std_parse_token_view_lexeme",
        "std.parse.run_tokens" => "reml_std_parse_run_tokens_v1",
        "std.parse.bytes.any" => "reml_std_parse_bytes_any",
        "std.parse.bytes.byte" => "reml_std_parse_bytes_byte",
        "std.parse.bytes.byte_range" => "reml_std_parse_bytes_byte_range",
        "std.parse.bytes.bit_fields" => "reml_std_parse_bytes_bit_fields",
        "std.parse.bytes.bit_pattern" => "reml_std_parse_bytes_bit_pattern",
        "std.parse.bytes.crc32" => "reml_std_parse_bytes_crc32",
        "std.parse.bytes.length_prefixed_u16_be" => "reml_std_parse_bytes_length_prefixed_u16_be",
        "std.parse.bytes.length_prefixed_u16_le" => "reml_std_parse_bytes_length_prefixed_u16_le",
        "std.parse.bytes.length_prefixed_u8" => "reml_std_parse_bytes_length_prefixed_u8",
        "std.parse.bytes.magic" => "reml_std_parse_bytes_magic",
        "std.parse.bytes.remaining" => "reml_std_parse_bytes_remaining",
        "std.parse.bytes.take" => "reml_std_parse_bytes_take",
        "std.parse.bytes.signed" => "reml_std_parse_bytes_signed",
        "std.parse.bytes.u16_be" => "reml_std_parse_bytes_u16_be",
        "std.parse.bytes.u16_le" => "reml_std_parse_bytes_u16_le",
        "std.parse.bytes.u32_be" => "reml_std_parse_bytes_u32_be",
        "std.parse.bytes.u32_le" => "reml_std_parse_bytes_u32_le",
        "std.parse.bytes.u8" => "reml_std_parse_bytes_u8",
        "std.parse.bytes.unsigned_wide" => "reml_std_parse_bytes_unsigned_wide",
        "std.parse.bytes.varint" => "reml_std_parse_bytes_varint",
        "std.parse.bytes.varint_wide" => "reml_std_parse_bytes_varint_wide",
        "std.parse.bytes.zigzag" => "reml_std_parse_bytes_zigzag",
        "std.parse.run_bytes" => "reml_std_parse_run_bytes",
        "std.parse.observe" => "reml_std_parse_observe",
        "std.parse.observe_bytes" => "reml_std_parse_observe_bytes",
        "std.parse.stream.cancel" => "reml_std_parse_stream_cancel_owned_v3",
        "std.parse.stream.cancel_v2" => "reml_std_parse_stream_cancel_v2_owned_v3",
        "std.parse.stream.config" => "reml_std_parse_stream_config",
        "std.parse.stream.config_v2" => "reml_std_parse_stream_config_v2",
        "std.parse.stream.with_lex" => "reml_std_parse_stream_with_lex",
        "std.parse.stream.feeder" => "reml_std_parse_stream_feeder",
        "std.parse.stream.feeder_bytes" => "reml_std_parse_stream_feeder_bytes",
        "std.parse.stream.feeder_error_v2" => "reml_std_parse_stream_feeder_error_v2_owned_v3",
        "std.parse.stream.finish" => "reml_std_parse_stream_finish_owned_v3",
        "std.parse.stream.finish_v2" => "reml_std_parse_stream_finish_v2_owned_v3",
        "std.parse.stream.received_bytes_v2" => "reml_std_parse_stream_received_bytes_checked_v2",
        "std.parse.stream.reclaimed_bytes_v2" => "reml_std_parse_stream_reclaimed_bytes_checked_v2",
        "std.parse.stream.rest_v2" => "reml_std_parse_stream_rest_v2",
        "std.parse.stream.resume" => "reml_std_parse_stream_resume",
        "std.parse.stream.resume_bytes" => "reml_std_parse_stream_resume_bytes",
        "std.parse.stream.resume_bytes_v2" => "reml_std_parse_stream_resume_bytes_v2",
        "std.parse.stream.resume_v2" => "reml_std_parse_stream_resume_v2",
        "std.parse.stream.run_stream" => "reml_std_parse_stream_run",
        "std.parse.stream.run_stream_v2" => "reml_std_parse_stream_run_v2_session",
        "std.parse.stream.state" => "reml_std_parse_stream_state_v1",
        "std.parse.stream.state_v2" => "reml_std_parse_stream_state_v2",
        "std.parse.stream.take_continuation" => "reml_std_parse_stream_take_continuation_v1",
        "std.parse.stream.take_continuation_v2" => "reml_std_parse_stream_take_continuation_v2",
        "std.parse.stream.status" => "reml_std_parse_stream_status",
        "std.parse.stream.status_v2" => "reml_std_parse_stream_status_v2",
        "std.parse.stream.to_result" => "reml_std_parse_stream_to_result",
        "std.parse.stream.to_result_v2" => "reml_std_parse_stream_to_result_v2",
        _ => return None,
    })
}
fn ev(status: Availability, unit: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current typed route/providerを確認".into()
        } else {
            "canonical exact routeがないためfail-closed".into()
        },
        owner: format!("SIC2-W15-parse-{unit}-FG5"),
        evidence: if status == Availability::Supported {
            vec![
                "compiler/backend/llvm/src/codegen.rs".into(),
                "runtime/src/parse/ffi.rs".into(),
            ]
        } else {
            Vec::new()
        },
        reopen_condition: "typed providerとfixtureが追加される".into(),
    }
}
fn execution(unit: &str, path: &str) -> ExecutionContractV3 {
    let (route, status) = if direct_symbol(path).is_some() {
        (
            ExecutionRouteV3::DirectNative {
                abi_key: AbiKey::new(format!("abi:value:{path}")),
            },
            Availability::Supported,
        )
    } else if unsupported(path) {
        (
            ExecutionRouteV3::Unsupported {
                reason: "現行route/providerが未分類またはlifecycle不足".into(),
                owner: format!("SIC2-W15-parse-{unit}-FG3"),
                reopen_condition: "exact semanticsとprovider evidenceを追加する".into(),
            },
            Availability::Unsupported,
        )
    } else {
        (
            ExecutionRouteV3::CustomLlvm {
                id: BuiltinLoweringId(format!(
                    "std-parse-{}.lowering-v1",
                    path.trim_start_matches("std.parse.").replace('.', "-")
                )),
                abi_keys: Vec::new(),
            },
            Availability::Supported,
        )
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: ev(Availability::Supported, unit),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: ev(status, unit),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: ev(status, unit),
                },
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: ev(status, unit),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["compiler/frontend/tests/typeck_std_parse_bindings.rs".into()],
            required_engines: Vec::new(),
            owner: format!("SIC2-W15-parse-{unit}-FG5"),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm".into(),
    }
}
pub fn parse_stream_terminal_owns_continuation(path: &str) -> bool {
    matches!(
        path,
        "std.parse.stream.cancel"
            | "std.parse.stream.cancel_v2"
            | "std.parse.stream.feeder_error_v2"
            | "std.parse.stream.finish"
            | "std.parse.stream.finish_v2"
    )
}

fn direct_abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let is_native_c = path == "std.parse.parse_i64";
    let owns_continuation = parse_stream_terminal_owns_continuation(path);
    let source_owner = match path {
        "std.parse.parse_i64" => "runtime/native/src/result.c",
        "std.parse.parse_f64" => "runtime/src/lib.rs",
        _ if owns_continuation => "runtime/src/parse/ffi/stream_runtime.rs",
        _ => "runtime/src/parse/ffi.rs",
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: if is_native_c {
            AbiShape::Explicit {
                parameters: vec![
                    AbiParameter {
                        name: "value".into(),
                        ty: AbiType::Struct {
                            layout_id: "reml_string_t".into(),
                        },
                        ownership: Ownership::Copy,
                    },
                    AbiParameter {
                        name: "radix".into(),
                        ty: AbiType::Scalar {
                            scalar: AbiScalar::I64,
                        },
                        ownership: Ownership::Copy,
                    },
                ],
                result: AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                },
                result_ownership: Ownership::Owned,
                failure: FailureEnvelope::None,
            }
        } else if owns_continuation {
            AbiShape::Explicit {
                parameters: vec![AbiParameter {
                    name: "continuation".into(),
                    ty: AbiType::Pointer {
                        mutable: true,
                        pointee: "reml_stream_continuation".into(),
                    },
                    ownership: Ownership::Owned,
                }],
                result: AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_stream_outcome".into(),
                },
                result_ownership: Ownership::Owned,
                failure: FailureEnvelope::None,
            }
        } else {
            AbiShape::SignatureDerived {
                signature_id: format!("std-parse-direct-v1:{path}"),
                adapter: None,
            }
        },
        providers: vec![ArtifactProvider {
            artifact: if is_native_c {
                ArtifactKind::NativeArchive
            } else {
                ArtifactKind::RustStaticlib
            },
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: if is_native_c {
                ArtifactProviderStrength::StrongC
            } else {
                ArtifactProviderStrength::StrongRust
            },
            abi_variant: "std-parse-direct-v1".into(),
            source_owner: source_owner.into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/stdlib/parse/abi.rs".into(),
        native_owner: source_owner.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_classifies_all_values_in_12_units() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 215);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            84
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            131
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
    }

    #[test]
    fn parse_i64_abi_takes_copy_text_and_radix_and_returns_owned_result() {
        let contract = catalog_contract();
        let abi = contract
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.parse.parse_i64")
            .expect("parse_i64 ABI contract");
        let AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure,
        } = &abi.shape
        else {
            panic!("parse_i64 must use an explicit ABI shape");
        };
        assert_eq!(parameters.len(), 2);
        assert_eq!(parameters[0].ownership, Ownership::Copy);
        assert_eq!(parameters[1].ownership, Ownership::Copy);
        assert!(matches!(result, AbiType::Pointer { mutable: true, .. }));
        assert_eq!(*result_ownership, Ownership::Owned);
        assert_eq!(*failure, FailureEnvelope::None);
    }

    #[test]
    fn p50_parse_test_only_001_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        for path in [
            "std.parse.and_then",
            "std.parse.attempt",
            "std.parse.between",
            "std.parse.bol",
            "std.parse.bytes.any",
            "std.parse.bytes.bit_fields",
            "std.parse.bytes.bit_pattern",
            "std.parse.bytes.byte",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("parse frontend contract");
            let signature = frontend.signature.as_ref().expect("explicit signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.ownership.result, Ownership::Owned, "{path}");
        }
    }

    #[test]
    fn p50_parse_test_only_002_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        for path in [
            "std.parse.bytes.byte_range",
            "std.parse.bytes.crc32",
            "std.parse.bytes.length_prefixed_u16_be",
            "std.parse.bytes.length_prefixed_u16_le",
            "std.parse.bytes.length_prefixed_u8",
            "std.parse.bytes.magic",
            "std.parse.bytes.remaining",
            "std.parse.bytes.signed",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("parse frontend contract");
            let signature = frontend.signature.as_ref().expect("explicit signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-002:{path}"));
            assert_eq!(signature.ownership.result, Ownership::Owned, "{path}");
        }
    }

    #[test]
    fn p50_parse_test_only_003_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let paths = [
            "std.parse.bytes.take",
            "std.parse.bytes.u16_be",
            "std.parse.bytes.u16_le",
            "std.parse.bytes.u32_be",
            "std.parse.bytes.u32_le",
            "std.parse.bytes.u8",
            "std.parse.bytes.unsigned_wide",
            "std.parse.bytes.varint",
        ];
        for path in paths {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-003:{path}"));
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
        }
    }

    #[test]
    fn p50_parse_test_only_004_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.bytes.varint_wide", vec![Ownership::Copy]),
            ("std.parse.bytes.zigzag", vec![Ownership::Copy]),
            (
                "std.parse.chainl1",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.chainr1",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.char", vec![Ownership::Copy]),
            ("std.parse.char_lit", Vec::new()),
            ("std.parse.char_where", vec![Ownership::Borrowed]),
            ("std.parse.choice", vec![Ownership::Borrowed]),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-004:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            if matches!(
                path,
                "std.parse.bytes.varint_wide" | "std.parse.bytes.zigzag"
            ) {
                assert!(matches!(
                    execution.route,
                    ExecutionRouteV3::DirectNative { .. }
                ));
            } else {
                assert!(matches!(
                    execution.route,
                    ExecutionRouteV3::CustomLlvm { .. }
                ));
            }
        }
    }

    #[test]
    fn p50_parse_test_only_005_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.column", Vec::new()),
            (
                "std.parse.comment_block",
                vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Copy],
            ),
            ("std.parse.comment_line", vec![Ownership::Borrowed]),
            (
                "std.parse.config_lexeme",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.config_symbol",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.config_trivia", vec![Ownership::Borrowed]),
            (
                "std.parse.cst.run_with_cst",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.cst.run_with_cst_shared",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-005:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::CustomLlvm { .. }
            ));
        }
    }

    #[test]
    fn p50_parse_test_only_006_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.cut", vec![Ownership::Borrowed]),
            ("std.parse.cut_here", Vec::new()),
            (
                "std.parse.delimited",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.diagnostics_first_message",
                vec![Ownership::Borrowed],
            ),
            ("std.parse.do_notation", vec![Ownership::Borrowed]),
            ("std.parse.eof", Vec::new()),
            ("std.parse.eol", Vec::new()),
            ("std.parse.expect_keyword", vec![Ownership::Borrowed]),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-006:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::CustomLlvm { .. }
            ));
        }
    }

    #[test]
    fn p50_parse_test_only_007_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.expect_symbol", vec![Ownership::Borrowed]),
            ("std.parse.fail", vec![Ownership::Borrowed]),
            ("std.parse.fail_error", vec![Ownership::Borrowed]),
            (
                "std.parse.fail_with_expectations",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            ("std.parse.float", Vec::new()),
            ("std.parse.forbid_bidi_controls", Vec::new()),
            ("std.parse.grapheme", Vec::new()),
            ("std.parse.hspace0", Vec::new()),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-007:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::CustomLlvm { .. }
            ));
        }
    }

    #[test]
    fn p50_parse_test_only_008_has_eight_full_signatures_and_singleton_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.hspace1", Vec::new(), Ownership::Owned, false),
            ("std.parse.identifier", Vec::new(), Ownership::Owned, false),
            (
                "std.parse.identifier_profile.ascii_compat",
                Vec::new(),
                Ownership::Borrowed,
                true,
            ),
            (
                "std.parse.identifier_profile.unicode",
                Vec::new(),
                Ownership::Borrowed,
                true,
            ),
            (
                "std.parse.indent_eq",
                vec![Ownership::Copy],
                Ownership::Owned,
                false,
            ),
            (
                "std.parse.indent_gt",
                vec![Ownership::Copy],
                Ownership::Owned,
                false,
            ),
            (
                "std.parse.int",
                vec![Ownership::Copy],
                Ownership::Owned,
                false,
            ),
            ("std.parse.int10", Vec::new(), Ownership::Owned, false),
        ];
        for (path, parameter_ownership, result_ownership, direct) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-008:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, result_ownership);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
        }
    }

    #[test]
    fn p50_parse_test_only_009_has_eight_full_signatures_and_aggregate_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.int_auto", Vec::new()),
            (
                "std.parse.keyword",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.keyword_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.label",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.label_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.layout", vec![Ownership::Borrowed]),
            (
                "std.parse.layout_token",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.leading",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-009:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::CustomLlvm { .. }
            ));
        }
    }

    #[test]
    fn p50_parse_test_only_010_has_eight_full_signatures_and_aggregate_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.lex_profile.new",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                true,
            ),
            (
                "std.parse.lexeme",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.lexeme_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.lexer_output.to_json",
                vec![Ownership::Borrowed, Ownership::Copy],
                true,
            ),
            (
                "std.parse.lexer_spec.decode",
                vec![Ownership::Borrowed],
                true,
            ),
            ("std.parse.line_ending", Vec::new(), false),
            ("std.parse.located", vec![Ownership::Borrowed], true),
            (
                "std.parse.location.map",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                true,
            ),
        ];
        for (path, parameter_ownership, direct) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-010:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
        }
    }

    #[test]
    fn p50_parse_test_only_011_has_eight_full_signatures_and_aggregate_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.location.merge",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                true,
            ),
            ("std.parse.lookahead", vec![Ownership::Borrowed], false),
            ("std.parse.many", vec![Ownership::Borrowed], false),
            ("std.parse.many1", vec![Ownership::Borrowed], false),
            (
                "std.parse.many_till",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.map",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.map_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            ("std.parse.none_of", vec![Ownership::Borrowed], false),
        ];
        for (path, parameter_ownership, direct) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-011:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
        }
    }

    #[test]
    fn p50_parse_test_only_012_has_eight_full_signatures_and_aggregate_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.not_followed_by",
                vec![Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.numeric_overflow_error",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Copy,
                    Ownership::Borrowed,
                ],
                false,
            ),
            (
                "std.parse.numeric_parse_error",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                false,
            ),
            (
                "std.parse.observe",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                true,
            ),
            (
                "std.parse.observe_bytes",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                true,
            ),
            ("std.parse.ok", vec![Ownership::Borrowed], false),
            ("std.parse.one_of", vec![Ownership::Borrowed], false),
            ("std.parse.op.op_builder.new", Vec::new(), false),
        ];
        for (path, parameter_ownership, direct) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-012:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
        }
    }

    #[test]
    fn p50_parse_test_only_013_has_eight_full_signatures_and_aggregate_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.op.precedence",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            ("std.parse.opt", vec![Ownership::Borrowed], false),
            (
                "std.parse.or",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.or_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            (
                "std.parse.padded",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                false,
            ),
            ("std.parse.parse_f64", vec![Ownership::Borrowed], true),
            (
                "std.parse.parse_i64",
                vec![Ownership::Borrowed, Ownership::Copy],
                true,
            ),
            ("std.parse.parse_limits.new", vec![Ownership::Copy; 5], true),
        ];
        for (path, parameter_ownership, direct) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-013:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
        }

        let parse_i64 = contract
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.parse.parse_i64")
            .expect("parse_i64 ABI");
        let AbiShape::Explicit { parameters, .. } = &parse_i64.shape else {
            panic!("parse_i64 explicit ABI");
        };
        assert_eq!(parameters.len(), 2);
        assert_eq!(parameters[1].ownership, Ownership::Copy);
        assert_eq!(
            parse_i64.providers[0].symbol,
            "std_u002Eparse_u002Eparse_i64"
        );
    }

    #[test]
    fn p50_parse_test_only_028_has_eight_full_signatures_and_aggregate_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.parse_u64",
                vec![Ownership::Borrowed, Ownership::Copy],
            ),
            ("std.parse.peek", Vec::new()),
            ("std.parse.position", Vec::new()),
            (
                "std.parse.preceded",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.recover",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.recover_until",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.recover_with_context",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.recover_with_default",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-028:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("execution contract");
            assert!(
                matches!(execution.route, ExecutionRouteV3::CustomLlvm { .. }),
                "{path}"
            );
        }
    }

    #[test]
    fn p50_parse_test_only_015_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.recover_with_insert",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.recovery.panic_block",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.recovery.panic_until",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.recovery.recover_missing",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            ("std.parse.recovery.sync_to", vec![Ownership::Borrowed]),
            ("std.parse.recovery_mode.collect", Vec::new()),
            ("std.parse.recovery_mode.fail_fast", Vec::new()),
            (
                "std.parse.recovery_profile.new",
                vec![Ownership::Borrowed, Ownership::Copy],
            ),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-015:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_016_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.recovery_profile.with_sync_token",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.recursive",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.repeat",
                vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed],
            ),
            ("std.parse.require_nfc", vec![Ownership::Borrowed]),
            (
                "std.parse.rule",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.rule_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.run",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
            (
                "std.parse.run_bytes",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-016:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_014_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.run_config.builder", Vec::new(), Ownership::Owned),
            (
                "std.parse.run_config.default",
                Vec::new(),
                Ownership::Borrowed,
            ),
            (
                "std.parse.run_config.with_lex",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.run_config.with_limits",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.run_config.with_recovery",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.run_partial",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                Ownership::Owned,
            ),
            (
                "std.parse.run_tokens",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
                Ownership::Owned,
            ),
            (
                "std.parse.satisfy",
                vec![Ownership::Borrowed],
                Ownership::Owned,
            ),
        ];
        for (path, parameter_ownership, result_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-014:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, result_ownership);
        }
    }

    #[test]
    fn p50_parse_test_only_018_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.sep_by",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.sep_by1",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.skip_l",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.skip_l_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.skip_many", vec![Ownership::Borrowed]),
            (
                "std.parse.skip_r",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.skip_r_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.space", Vec::new()),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-018:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_017_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.spaces0", Vec::new()),
            ("std.parse.span", vec![Ownership::Copy; 6]),
            ("std.parse.span.empty", Vec::new()),
            ("std.parse.spanned", vec![Ownership::Borrowed]),
            ("std.parse.stream.DemandHint", Vec::new()),
            ("std.parse.stream.StreamOutcome", vec![Ownership::Borrowed]),
            ("std.parse.stream.cancel", vec![Ownership::Owned]),
            ("std.parse.stream.cancel_v2", vec![Ownership::Owned]),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-017:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_020_has_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.stream.config", vec![Ownership::Copy; 5]),
            ("std.parse.stream.config_v2", vec![Ownership::Copy; 5]),
            (
                "std.parse.stream.feeder",
                vec![Ownership::Borrowed, Ownership::Copy],
            ),
            (
                "std.parse.stream.feeder_bytes",
                vec![Ownership::Borrowed, Ownership::Copy],
            ),
            ("std.parse.stream.feeder_error_v2", vec![Ownership::Owned]),
            ("std.parse.stream.finish", vec![Ownership::Owned]),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-020:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_021_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.stream.finish_v2",
                vec![Ownership::Owned],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.received_bytes_v2",
                vec![Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.reclaimed_bytes_v2",
                vec![Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.rest_v2",
                vec![Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.resume",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.resume_bytes",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.resume_bytes_v2",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
            (
                "std.parse.stream.resume_v2",
                vec![Ownership::Borrowed, Ownership::Borrowed],
                Ownership::Owned,
            ),
        ];
        for (path, parameter_ownership, result_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-021:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, result_ownership);
        }
    }

    #[test]
    fn p50_parse_test_only_022_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.stream.run_stream", 3),
            ("std.parse.stream.run_stream_v2", 3),
            ("std.parse.stream.status", 1),
            ("std.parse.stream.status_v2", 1),
            ("std.parse.stream.to_result", 1),
            ("std.parse.stream.to_result_v2", 1),
            ("std.parse.string", 1),
            ("std.parse.string_case_insensitive", 1),
        ];
        for (path, arity) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-022:{path}"));
            assert_eq!(
                signature.ownership.parameters,
                vec![Ownership::Borrowed; arity]
            );
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_023_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.string_lit", Vec::new()),
            ("std.parse.string_multiline", vec![Ownership::Copy]),
            ("std.parse.string_raw", Vec::new()),
            ("std.parse.string_raw_hash", vec![Ownership::Copy]),
            (
                "std.parse.symbol",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.symbol_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.take", vec![Ownership::Copy]),
            ("std.parse.take_codepoints", vec![Ownership::Copy]),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-023:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_024_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.take_while", vec![Ownership::Borrowed]),
            ("std.parse.take_while1", vec![Ownership::Borrowed]),
            (
                "std.parse.terminated",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.then",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.then_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.till", vec![Ownership::Borrowed]),
            (
                "std.parse.token",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.token_any", Vec::new()),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-024:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_025_has_eight_full_signatures_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            (
                "std.parse.token_decode",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.token_kind", vec![Ownership::Copy]),
            ("std.parse.token_lexeme", vec![Ownership::Borrowed]),
            ("std.parse.token_position", Vec::new()),
            ("std.parse.token_view_any", Vec::new()),
            ("std.parse.token_view_kind", vec![Ownership::Copy]),
            ("std.parse.token_view_lexeme", vec![Ownership::Borrowed]),
            (
                "std.parse.tokenize",
                vec![
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                    Ownership::Borrowed,
                ],
            ),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-025:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            assert_eq!(signature.ownership.result, Ownership::Owned);
        }
    }

    #[test]
    fn p50_parse_test_only_026_has_eight_full_signatures_effects_and_ownership_contracts() {
        let contract = catalog_contract();
        let cases = [
            ("std.parse.trace", vec![Ownership::Borrowed]),
            (
                "std.parse.trim",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            (
                "std.parse.trim_with",
                vec![Ownership::Borrowed, Ownership::Borrowed],
            ),
            ("std.parse.unicode_category", vec![Ownership::Borrowed]),
            ("std.parse.unicode_property", vec![Ownership::Borrowed]),
            ("std.parse.unicode_script", vec![Ownership::Borrowed]),
            ("std.parse.vspace0", Vec::new()),
            ("std.parse.warn_confusable", vec![Ownership::Borrowed]),
        ];
        for (path, parameter_ownership) in cases {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("missing {path}"));
            let signature = frontend.signature.as_ref().expect("complete signature");
            signature.validate().expect("valid signature");
            assert_eq!(signature.id, format!("p50-parse-test-only-026:{path}"));
            assert_eq!(signature.ownership.parameters, parameter_ownership);
            if path == "std.parse.warn_confusable" {
                assert_eq!(signature.effects.effects, vec!["audit"]);
                assert_eq!(signature.ownership.result, Ownership::Copy);
            } else {
                assert!(signature.effects.effects.is_empty());
                assert_eq!(signature.ownership.result, Ownership::Owned);
            }
        }
    }

    #[test]
    fn p50_parse_test_only_019_whitespace_has_full_signature_and_returns_owned_parser() {
        let contract = catalog_contract();
        let key = SurfaceKey::from_category_path(StdlibCategory::Value, "std.parse.whitespace");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key == key)
            .expect("missing std.parse.whitespace");
        let signature = frontend.signature.as_ref().expect("complete signature");
        signature.validate().expect("valid signature");
        assert_eq!(signature.id, "p50-parse-test-only-019:std.parse.whitespace");
        assert!(signature.type_parameters.is_empty());
        assert!(signature.parameters.is_empty());
        assert!(signature.effects.effects.is_empty());
        assert!(signature.ownership.parameters.is_empty());
        assert_eq!(signature.ownership.result, Ownership::Owned);
    }
}
