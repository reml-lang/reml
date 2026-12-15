//! Validates byte parser constructors and registers shared plans. Native inputs are decoded at the boundary.
use super::runtime_plans::{
    parser_into_ptr_with_plan, primitive_runtime_plan, runtime_plan_from_ptr, unary_runtime_plan,
    RuntimePlanHandle,
};
use super::{reml_parse_parser_t, reml_string_t};
use crate::{abi::AbiStrInput, parse::combinator};
use reml_parse_plan::{BitOrder, Endianness, PlanNode, VarintOutput};
use std::ffi::c_void;
fn byte_only_parser(node: PlanNode) -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::fail("byte parser requires std.parse.run_bytes"),
        primitive_runtime_plan(node),
    )
}

#[export_name = "reml_std_parse_bytes_any"]
pub extern "C" fn reml_parse_bytes_any() -> *mut reml_parse_parser_t {
    byte_only_parser(PlanNode::ByteAny)
}

#[export_name = "reml_std_parse_bytes_byte"]
pub extern "C" fn reml_parse_bytes_byte(byte: i64) -> *mut reml_parse_parser_t {
    let Ok(byte) = u8::try_from(byte) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::ByteLiteral { byte })
}

#[export_name = "reml_std_parse_bytes_byte_range"]
pub extern "C" fn reml_parse_bytes_byte_range(min: i64, max: i64) -> *mut reml_parse_parser_t {
    let (Ok(min), Ok(max)) = (u8::try_from(min), u8::try_from(max)) else {
        return std::ptr::null_mut();
    };
    if min > max {
        return std::ptr::null_mut();
    }
    byte_only_parser(PlanNode::ByteRange { min, max })
}

#[export_name = "reml_std_parse_bytes_take"]
pub extern "C" fn reml_parse_bytes_take(length: i64) -> *mut reml_parse_parser_t {
    let Ok(length) = u32::try_from(length) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::TakeBytes { length })
}

fn unsigned_byte_parser(width: u8, endian: Endianness) -> *mut reml_parse_parser_t {
    byte_only_parser(PlanNode::Unsigned { width, endian })
}

fn binary_endian(value: reml_string_t) -> Option<Endianness> {
    let input = AbiStrInput::new(value.data, value.length);
    endian_spelling(unsafe { input.decode_utf8() }.ok()?)
}

fn binary_bit_order(value: reml_string_t) -> Option<BitOrder> {
    let input = AbiStrInput::new(value.data, value.length);
    bit_order_spelling(unsafe { input.decode_utf8() }.ok()?)
}

#[export_name = "reml_std_parse_bytes_signed"]
pub extern "C" fn reml_parse_bytes_signed(
    width: i64,
    endian: reml_string_t,
) -> *mut reml_parse_parser_t {
    let Some((width, endian)) = decoded_binary_width(width, endian) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::Signed { width, endian })
}

#[export_name = "reml_std_parse_bytes_unsigned_wide"]
pub extern "C" fn reml_parse_bytes_unsigned_wide(
    width: i64,
    endian: reml_string_t,
) -> *mut reml_parse_parser_t {
    let Some((width, endian)) = decoded_binary_width(width, endian) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::UnsignedWide { width, endian })
}

#[export_name = "reml_std_parse_bytes_bit_fields"]
pub extern "C" fn reml_parse_bytes_bit_fields(
    widths: *mut c_void,
    order: reml_string_t,
    require_zero_padding: bool,
) -> *mut reml_parse_parser_t {
    let (Ok(widths), Some(order)) = (
        unsafe { crate::net_bytes_from_value(widths) },
        binary_bit_order(order),
    ) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::BitFields {
        widths,
        order,
        require_zero_padding,
    })
}

#[export_name = "reml_std_parse_bytes_bit_pattern"]
pub extern "C" fn reml_parse_bytes_bit_pattern(
    bytes: *mut c_void,
    width: i64,
    order: reml_string_t,
) -> *mut reml_parse_parser_t {
    let (Ok(bytes), Ok(width), Some(order)) = (
        unsafe { crate::net_bytes_from_value(bytes) },
        u8::try_from(width),
        binary_bit_order(order),
    ) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::BitPattern {
        bytes,
        width,
        order,
    })
}

fn varint_byte_parser(max_bytes: i64, output: VarintOutput) -> *mut reml_parse_parser_t {
    let Some(max_bytes) = bounded_varint_max(max_bytes) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::Varint { max_bytes, output })
}

#[export_name = "reml_std_parse_bytes_varint"]
pub extern "C" fn reml_parse_bytes_varint(max_bytes: i64) -> *mut reml_parse_parser_t {
    varint_byte_parser(max_bytes, VarintOutput::Int)
}

#[export_name = "reml_std_parse_bytes_varint_wide"]
pub extern "C" fn reml_parse_bytes_varint_wide(max_bytes: i64) -> *mut reml_parse_parser_t {
    varint_byte_parser(max_bytes, VarintOutput::Wide)
}

#[export_name = "reml_std_parse_bytes_zigzag"]
pub extern "C" fn reml_parse_bytes_zigzag(max_bytes: i64) -> *mut reml_parse_parser_t {
    let Some(max_bytes) = bounded_varint_max(max_bytes) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::ZigZag { max_bytes })
}

#[export_name = "reml_std_parse_bytes_magic"]
pub extern "C" fn reml_parse_bytes_magic(bytes: *mut c_void) -> *mut reml_parse_parser_t {
    let Ok(bytes) = (unsafe { crate::net_bytes_from_value(bytes) }) else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::Magic { bytes })
}

#[export_name = "reml_std_parse_bytes_crc32"]
pub extern "C" fn reml_parse_bytes_crc32(
    payload_length: i64,
    endian: reml_string_t,
) -> *mut reml_parse_parser_t {
    let (Ok(payload_length), Some(endian)) = (u32::try_from(payload_length), binary_endian(endian))
    else {
        return std::ptr::null_mut();
    };
    byte_only_parser(PlanNode::Crc32 {
        payload_length,
        endian,
    })
}

#[export_name = "reml_std_parse_bytes_u8"]
pub extern "C" fn reml_parse_bytes_u8() -> *mut reml_parse_parser_t {
    unsigned_byte_parser(1, Endianness::Big)
}

#[export_name = "reml_std_parse_bytes_u16_be"]
pub extern "C" fn reml_parse_bytes_u16_be() -> *mut reml_parse_parser_t {
    unsigned_byte_parser(2, Endianness::Big)
}

#[export_name = "reml_std_parse_bytes_u16_le"]
pub extern "C" fn reml_parse_bytes_u16_le() -> *mut reml_parse_parser_t {
    unsigned_byte_parser(2, Endianness::Little)
}

#[export_name = "reml_std_parse_bytes_u32_be"]
pub extern "C" fn reml_parse_bytes_u32_be() -> *mut reml_parse_parser_t {
    unsigned_byte_parser(4, Endianness::Big)
}

#[export_name = "reml_std_parse_bytes_u32_le"]
pub extern "C" fn reml_parse_bytes_u32_le() -> *mut reml_parse_parser_t {
    unsigned_byte_parser(4, Endianness::Little)
}

#[export_name = "reml_std_parse_bytes_remaining"]
pub extern "C" fn reml_parse_bytes_remaining() -> *mut reml_parse_parser_t {
    byte_only_parser(PlanNode::RemainingBytes)
}

fn length_prefixed_byte_parser(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
    prefix_width: u8,
    endian: Endianness,
) -> *mut reml_parse_parser_t {
    let (Some(plan), Ok(max_length)) = (runtime_plan_from_ptr(parser), u64::try_from(max_length))
    else {
        return std::ptr::null_mut();
    };
    if max_length == 0 {
        return std::ptr::null_mut();
    }
    connect_length_prefixed_plan(plan, max_length, prefix_width, endian)
}

#[export_name = "reml_std_parse_bytes_length_prefixed_u8"]
pub extern "C" fn reml_parse_bytes_length_prefixed_u8(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
) -> *mut reml_parse_parser_t {
    length_prefixed_byte_parser(parser, max_length, 1, Endianness::Big)
}

#[export_name = "reml_std_parse_bytes_length_prefixed_u16_be"]
pub extern "C" fn reml_parse_bytes_length_prefixed_u16_be(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
) -> *mut reml_parse_parser_t {
    length_prefixed_byte_parser(parser, max_length, 2, Endianness::Big)
}

#[export_name = "reml_std_parse_bytes_length_prefixed_u16_le"]
pub extern "C" fn reml_parse_bytes_length_prefixed_u16_le(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
) -> *mut reml_parse_parser_t {
    length_prefixed_byte_parser(parser, max_length, 2, Endianness::Little)
}

fn connect_length_prefixed_plan(
    plan: RuntimePlanHandle,
    max_length: u64,
    prefix_width: u8,
    endian: Endianness,
) -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::fail("length-prefixed parser requires std.parse.run_bytes"),
        unary_runtime_plan(plan, |child| PlanNode::LengthPrefixed {
            prefix_width,
            endian,
            max_length,
            child,
        }),
    )
}
fn endian_spelling(spelling: &str) -> Option<Endianness> {
    match spelling {
        "big" | "be" => Some(Endianness::Big),
        "little" | "le" => Some(Endianness::Little),
        _ => None,
    }
}
fn bit_order_spelling(spelling: &str) -> Option<BitOrder> {
    match spelling {
        "msb_first" | "msb" => Some(BitOrder::MsbFirst),
        "lsb_first" | "lsb" => Some(BitOrder::LsbFirst),
        _ => None,
    }
}
fn decoded_binary_width(width: i64, endian: reml_string_t) -> Option<(u8, Endianness)> {
    let (Ok(width), Some(endian)) = (u8::try_from(width), binary_endian(endian)) else {
        return None;
    };
    if !matches!(width, 1 | 2 | 4 | 8) {
        return None;
    }
    Some((width, endian))
}
fn bounded_varint_max(max_bytes: i64) -> Option<u8> {
    let Ok(max_bytes) = u8::try_from(max_bytes) else {
        return None;
    };
    if !(1..=10).contains(&max_bytes) {
        return None;
    }
    Some(max_bytes)
}
#[cfg(test)]
#[path = "byte_parsers_tests.rs"]
mod tests;
