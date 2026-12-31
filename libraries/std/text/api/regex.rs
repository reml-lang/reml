//! `std.text.regex` の操作の型付き呼び出しとネイティブ ABI。

use super::native_operation::{push_native_operation, NativeOperation};
use super::*;
use crate::stdlib::*;

pub const REGEX_COMPILE: &str = "std.text.regex.compile";
pub const REGEX_IS_MATCH: &str = "std.text.regex.is_match";
pub const REGEX_FIND: &str = "std.text.regex.find";
pub const REGEX_CAPTURES: &str = "std.text.regex.captures";
pub const REGEX_REPLACE: &str = "std.text.regex.replace";
pub const REGEX_OPTIONS_DEFAULT: &str = "std.text.regex.options.default";
pub const REGEX_TO_DIAGNOSTIC: &str = "std.text.regex.to_diagnostic";

const REGEX_OPERATIONS: [&str; 7] = [
    REGEX_COMPILE,
    REGEX_IS_MATCH,
    REGEX_FIND,
    REGEX_CAPTURES,
    REGEX_REPLACE,
    REGEX_OPTIONS_DEFAULT,
    REGEX_TO_DIAGNOSTIC,
];

/// `std.text.regex` の操作か調べる。
pub fn is_text_regex_operation(path: &str) -> bool {
    REGEX_OPERATIONS.contains(&path)
}

pub(super) const REGEX_ERROR_KIND_CONSTRUCTORS: &[(&str, u32)] = &[
    ("RegexErrorKind::Syntax", 0),
    ("RegexErrorKind::Unsupported", 1),
    ("RegexErrorKind::TooLarge", 2),
    ("RegexErrorKind::UnknownGroup", 3),
];
pub(super) const REPLACEMENT_CONSTRUCTORS: &[(&str, u32)] =
    &[("Replacement::Literal", 0), ("Replacement::Expand", 1)];

/// レコードの型と欄。欄は名前順に並べ、実行時の並びと揃える。
pub(super) fn record_types() -> [(&'static str, Vec<RecordField>); 4] {
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let uint = || TypeExpr::named("UInt", Vec::new());
    let matched = TypeExpr::named("Option", vec![TypeExpr::named("Match", Vec::new())]);
    [
        (
            "RegexOptions",
            fields(vec![
                ("literal", TypeExpr::primitive(PrimitiveType::Bool)),
                ("max_ast_nodes", TypeExpr::primitive(PrimitiveType::Int)),
            ]),
        ),
        (
            "RegexError",
            fields(vec![
                ("kind", TypeExpr::named("RegexErrorKind", Vec::new())),
                ("message", string()),
            ]),
        ),
        (
            "Match",
            fields(vec![("end", uint()), ("start", uint()), ("text", string())]),
        ),
        (
            "Captures",
            fields(vec![("groups", TypeExpr::named("List", vec![matched]))]),
        ),
    ]
}

fn fields(fields: Vec<(&str, TypeExpr)>) -> Vec<RecordField> {
    fields
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect()
}

pub(super) fn extend(contract: &mut StdlibContractV3) {
    let named = |name| TypeExpr::named(name, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let option = |ty| TypeExpr::named("Option", vec![ty]);
    let result = |ty| TypeExpr::named("Result", vec![ty, named("RegexError")]);
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let value = |name, ty| (name, ty, pointer(), Ownership::Borrowed);
    let text = |name| {
        let layout_id = "reml_string_t".into();
        (
            name,
            string(),
            AbiType::Struct { layout_id },
            Ownership::Borrowed,
        )
    };
    let regex = || value("regex", named("Regex"));
    for path in REGEX_OPERATIONS {
        let (inputs, output) = match path {
            REGEX_COMPILE => (
                vec![text("pattern"), value("options", named("RegexOptions"))],
                result(named("Regex")),
            ),
            REGEX_IS_MATCH => (
                vec![regex(), text("text")],
                TypeExpr::primitive(PrimitiveType::Bool),
            ),
            REGEX_FIND => (vec![regex(), text("text")], option(named("Match"))),
            REGEX_CAPTURES => (vec![regex(), text("text")], option(named("Captures"))),
            REGEX_REPLACE => (
                vec![
                    regex(),
                    text("text"),
                    value("replacement", named("Replacement")),
                    value("limit", option(named("UInt"))),
                ],
                result(string()),
            ),
            REGEX_OPTIONS_DEFAULT => (Vec::new(), named("RegexOptions")),
            REGEX_TO_DIAGNOSTIC => (
                vec![value("error", named("RegexError"))],
                named("Diagnostic"),
            ),
            _ => unreachable!("登録した正規表現の操作"),
        };
        let (abi_result, ownership) = if path == REGEX_IS_MATCH {
            let scalar = AbiScalar::Bool;
            (AbiType::Scalar { scalar }, Ownership::Copy)
        } else {
            (pointer(), Ownership::Owned)
        };
        let member = path.trim_start_matches("std.text.regex.").replace('.', "_");
        push_native_operation(
            contract,
            NativeOperation {
                path,
                family: "text",
                subfamily: Some("regex"),
                inputs,
                result: output,
                abi_result,
                ownership,
                effects: &[],
                fixture: "tests/examples/practical/std_text/regex/canonical.reml",
                provider: "runtime/src/text_regex_abi.rs",
                symbol: format!("reml_std_text_regex_{member}_v1"),
                abi_variant: "std-text-regex-v1",
                reopen_condition: "正規表現の文法、または結果の並びを変更するとき",
            },
        );
    }
}
