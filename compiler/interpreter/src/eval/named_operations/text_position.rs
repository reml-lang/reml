//! 元文字列上の位置を変換する標準API。

use super::super::*;
use super::ValueOperationContext;
use reml_text_core::position::{self, DisplayColumnBias, GraphemeRange, Utf16Range, Utf8ByteRange};

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let malformed = || {
        at_expr(
            context.function_name,
            context.expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )
    };
    let (text, rest) = args.split_first().ok_or_else(malformed)?;
    let text = text.as_str().ok_or_else(malformed)?;
    let result = match (name, rest) {
        ("std.text.slice_by_byte", [MirValue::Record(fields)]) => {
            let range = byte_range(fields).ok_or_else(malformed)?;
            position::slice_by_utf8_bytes(text, range)
                .map(|slice| MirValue::String(slice.to_owned()))
        }
        ("std.text.slice_from_byte", [start]) => {
            let start = uint(Some(start)).ok_or_else(malformed)?;
            position::slice_from_utf8_byte(text, start)
                .map(|slice| MirValue::String(slice.to_owned()))
        }
        ("std.text.unicode.utf16_range_to_utf8_bytes", [MirValue::Record(fields)]) => {
            let start_utf16 = uint(fields.get("start_utf16")).ok_or_else(malformed)?;
            let end_utf16 = uint(fields.get("end_utf16")).ok_or_else(malformed)?;
            position::utf16_range_to_utf8_bytes(
                text,
                Utf16Range {
                    start_utf16,
                    end_utf16,
                },
            )
            .map(|range| range_record("start_byte", range.start_byte, "end_byte", range.end_byte))
        }
        ("std.text.unicode.utf8_bytes_to_utf16_range", [MirValue::Record(fields)]) => {
            let range = byte_range(fields).ok_or_else(malformed)?;
            position::utf8_bytes_to_utf16_range(text, range).map(|range| {
                range_record(
                    "start_utf16",
                    range.start_utf16,
                    "end_utf16",
                    range.end_utf16,
                )
            })
        }
        ("std.text.unicode.utf8_bytes_to_grapheme_range", [MirValue::Record(fields)]) => {
            let range = byte_range(fields).ok_or_else(malformed)?;
            position::utf8_bytes_to_grapheme_range(text, range).map(|range| {
                range_record(
                    "start_grapheme",
                    range.start_grapheme,
                    "end_grapheme",
                    range.end_grapheme,
                )
            })
        }
        ("std.text.unicode.grapheme_range_to_utf8_bytes", [MirValue::Record(fields)]) => {
            let start_grapheme = uint(fields.get("start_grapheme")).ok_or_else(malformed)?;
            let end_grapheme = uint(fields.get("end_grapheme")).ok_or_else(malformed)?;
            position::grapheme_range_to_utf8_bytes(
                text,
                GraphemeRange {
                    start_grapheme,
                    end_grapheme,
                },
            )
            .map(|range| range_record("start_byte", range.start_byte, "end_byte", range.end_byte))
        }
        (
            "std.text.unicode.expand_utf8_byte_range_to_grapheme_boundaries",
            [MirValue::Record(fields)],
        ) => {
            let range = byte_range(fields).ok_or_else(malformed)?;
            position::expand_utf8_byte_range_to_grapheme_boundaries(text, range).map(|range| {
                range_record("start_byte", range.start_byte, "end_byte", range.end_byte)
            })
        }
        (
            "std.text.unicode.display_column_to_utf8_byte",
            [column, MirValue::Constructor { name, args }],
        ) if args.is_empty() => {
            let column = uint(Some(column)).ok_or_else(malformed)?;
            let bias = match constructor_leaf(name) {
                "Before" => DisplayColumnBias::Before,
                "After" => DisplayColumnBias::After,
                _ => return Err(malformed()),
            };
            position::display_column_to_utf8_byte(text, column, bias)
                .map(|byte| MirValue::UInt(u128::from(byte)))
        }
        _ => return Err(malformed()),
    };
    context.allocate(match result {
        Ok(value) => adt("Ok", vec![value]),
        Err(error) => {
            let (kind, _, offset) = error.parts();
            let value = MirValue::Record(BTreeMap::from([
                (
                    "kind".into(),
                    adt(&format!("TextPositionErrorKind::{kind}"), Vec::new()),
                ),
                ("offset".into(), MirValue::UInt(u128::from(offset))),
            ]));
            adt("Err", vec![value])
        }
    })
}

fn uint(value: Option<&MirValue>) -> Option<u64> {
    match value? {
        MirValue::UInt(value) => u64::try_from(*value).ok(),
        MirValue::Int(value) => u64::try_from(*value).ok(),
        _ => None,
    }
}

fn byte_range(fields: &BTreeMap<String, MirValue>) -> Option<Utf8ByteRange> {
    Some(Utf8ByteRange {
        start_byte: uint(fields.get("start_byte"))?,
        end_byte: uint(fields.get("end_byte"))?,
    })
}

fn range_record(start: &str, start_value: u64, end: &str, end_value: u64) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (start.into(), MirValue::UInt(u128::from(start_value))),
        (end.into(), MirValue::UInt(u128::from(end_value))),
    ]))
}
