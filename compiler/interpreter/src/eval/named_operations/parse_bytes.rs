//! Byte parser value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.parse.bytes.byte" => match args.as_slice() {
            [MirValue::Int(byte)] if (0..=255).contains(byte) => {
                context.allocate(MirValue::Parser(ParserValue::ByteLiteral(*byte as u8)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.byte_invalid",
                "bytes.byte requires 0..255",
            )),
        },
        "std.parse.bytes.byte_range" => match args.as_slice() {
            [MirValue::Int(min), MirValue::Int(max)]
                if (0..=255).contains(min) && *min <= *max && *max <= 255 =>
            {
                context.allocate(MirValue::Parser(ParserValue::ByteRange {
                    min: *min as u8,
                    max: *max as u8,
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.byte_range_invalid",
                "byte_range requires 0 <= min <= max <= 255",
            )),
        },
        "std.parse.bytes.any" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::ByteAny)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "bytes.any takes no arguments",
            )),
        },
        "std.parse.bytes.take" => match args.as_slice() {
            [MirValue::Int(length)] if (0..=i128::from(u32::MAX)).contains(length) => {
                context.allocate(MirValue::Parser(ParserValue::TakeBytes(*length as u32)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.length_invalid",
                "bytes.take requires UInt32-compatible length",
            )),
        },
        "std.parse.bytes.u8"
        | "std.parse.bytes.u16_be"
        | "std.parse.bytes.u16_le"
        | "std.parse.bytes.u32_be"
        | "std.parse.bytes.u32_le" => match args.as_slice() {
            [] => {
                let (width, endian) = match name {
                    "std.parse.bytes.u8" => (1, Endianness::Big),
                    "std.parse.bytes.u16_be" => (2, Endianness::Big),
                    "std.parse.bytes.u16_le" => (2, Endianness::Little),
                    "std.parse.bytes.u32_be" => (4, Endianness::Big),
                    _ => (4, Endianness::Little),
                };
                context.allocate(MirValue::Parser(ParserValue::Unsigned { width, endian }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "fixed-width byte parser takes no arguments",
            )),
        },
        "std.parse.bytes.remaining" => match args.as_slice() {
            [] => context.allocate(MirValue::Parser(ParserValue::RemainingBytes)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "bytes.remaining takes no arguments",
            )),
        },
        "std.parse.bytes.signed" | "std.parse.bytes.unsigned_wide" => match args.as_slice() {
            [MirValue::Int(width), endian]
                if matches!(width, 1 | 2 | 4 | 8) && mir_binary_endian(endian).is_some() =>
            {
                let endian = mir_binary_endian(endian).expect("guarded");
                let parser = if name == "std.parse.bytes.signed" {
                    ParserValue::Signed {
                        width: *width as u8,
                        endian,
                    }
                } else {
                    ParserValue::UnsignedWide {
                        width: *width as u8,
                        endian,
                    }
                };
                context.allocate(MirValue::Parser(parser))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.integer_config_invalid",
                "binary integer parser requires width 1, 2, 4, or 8 and explicit endian",
            )),
        },
        "std.parse.bytes.bit_fields" => match args.as_slice() {
            [widths, order, MirValue::Bool(require_zero_padding)]
                if mir_bytes_input(widths).is_ok() && mir_bit_order(order).is_some() =>
            {
                context.allocate(MirValue::Parser(ParserValue::BitFields {
                    widths: mir_bytes_input(widths).expect("guarded").to_vec(),
                    order: mir_bit_order(order).expect("guarded"),
                    require_zero_padding: *require_zero_padding,
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.bit_config_invalid",
                "bit_fields requires width bytes, explicit bit order, and padding policy",
            )),
        },
        "std.parse.bytes.bit_pattern" => match args.as_slice() {
            [bytes, MirValue::Int(width), order]
                if (1..=64).contains(width)
                    && mir_bytes_input(bytes).is_ok()
                    && mir_bit_order(order).is_some() =>
            {
                context.allocate(MirValue::Parser(ParserValue::BitPattern {
                    bytes: mir_bytes_input(bytes).expect("guarded").to_vec(),
                    width: *width as u8,
                    order: mir_bit_order(order).expect("guarded"),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.bit_config_invalid",
                "bit_pattern requires bytes, width 1..64, and explicit bit order",
            )),
        },
        "std.parse.bytes.varint" | "std.parse.bytes.varint_wide" => match args.as_slice() {
            [MirValue::Int(max_bytes)] if (1..=10).contains(max_bytes) => {
                context.allocate(MirValue::Parser(ParserValue::Varint {
                    max_bytes: *max_bytes as u8,
                    output: if name == "std.parse.bytes.varint" {
                        VarintOutput::Int
                    } else {
                        VarintOutput::Wide
                    },
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.varint_config_invalid",
                "varint requires max_bytes 1..10",
            )),
        },
        "std.parse.bytes.zigzag" => match args.as_slice() {
            [MirValue::Int(max_bytes)] if (1..=10).contains(max_bytes) => {
                context.allocate(MirValue::Parser(ParserValue::ZigZag(*max_bytes as u8)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.varint_config_invalid",
                "zigzag requires max_bytes 1..10",
            )),
        },
        "std.parse.bytes.magic" => match args.as_slice() {
            [bytes] if mir_bytes_input(bytes).is_ok() => context.allocate(MirValue::Parser(
                ParserValue::Magic(mir_bytes_input(bytes).expect("guarded").to_vec()),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.magic_config_invalid",
                "magic requires non-empty Bytes",
            )),
        },
        "std.parse.bytes.crc32" => match args.as_slice() {
            [MirValue::Int(payload_length), endian]
                if (1..=i128::from(u32::MAX)).contains(payload_length)
                    && mir_binary_endian(endian).is_some() =>
            {
                context.allocate(MirValue::Parser(ParserValue::Crc32 {
                    payload_length: *payload_length as u32,
                    endian: mir_binary_endian(endian).expect("guarded"),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.checksum_config_invalid",
                "crc32 requires positive UInt32-compatible payload length and endian",
            )),
        },
        "std.parse.bytes.length_prefixed_u8"
        | "std.parse.bytes.length_prefixed_u16_be"
        | "std.parse.bytes.length_prefixed_u16_le" => match args.as_slice() {
            [MirValue::Parser(child), MirValue::Int(max_length)] if *max_length > 0 => {
                let (prefix_width, endian) = match name {
                    "std.parse.bytes.length_prefixed_u8" => (1, Endianness::Big),
                    "std.parse.bytes.length_prefixed_u16_be" => (2, Endianness::Big),
                    _ => (2, Endianness::Little),
                };
                context.allocate(MirValue::Parser(ParserValue::LengthPrefixed {
                    child: Box::new(child.clone()),
                    prefix_width,
                    endian,
                    max_length: u64::try_from(*max_length).unwrap_or(u64::MAX),
                }))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "parse.binary.length_invalid",
                "length-prefixed parser requires parser and positive maximum",
            )),
        },
        _ => Err(at_expr(
            function_name,
            expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}
