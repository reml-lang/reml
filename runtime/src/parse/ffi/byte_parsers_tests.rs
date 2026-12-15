//! Compares byte parser constructors with the original for signed inputs, shared plans, native input ownership, and timing.
use super::super::{
    dec_ref, parse_error_ref_from_ptr, parser_into_ptr, reml_box_i64, reml_parse_observe_bytes,
    reml_parse_parser_release, reml_parse_result_release, reml_parse_run,
    reml_parse_string_release, string_from_ptr_checked, unit_value,
};
use super::*;
use crate::{
    parse::combinator::{Parser, Reply},
    run_config::RunConfig,
};
fn before_byte_only_parser(node: PlanNode) -> *mut reml_parse_parser_t {
    parser_into_ptr_with_plan(
        combinator::fail("byte parser requires std.parse.run_bytes"),
        primitive_runtime_plan(node),
    )
}

extern "C" fn before_reml_parse_bytes_any() -> *mut reml_parse_parser_t {
    before_byte_only_parser(PlanNode::ByteAny)
}

extern "C" fn before_reml_parse_bytes_byte(byte: i64) -> *mut reml_parse_parser_t {
    let Ok(byte) = u8::try_from(byte) else {
        return std::ptr::null_mut();
    };
    before_byte_only_parser(PlanNode::ByteLiteral { byte })
}

extern "C" fn before_reml_parse_bytes_byte_range(min: i64, max: i64) -> *mut reml_parse_parser_t {
    let (Ok(min), Ok(max)) = (u8::try_from(min), u8::try_from(max)) else {
        return std::ptr::null_mut();
    };
    if min > max {
        return std::ptr::null_mut();
    }
    before_byte_only_parser(PlanNode::ByteRange { min, max })
}

extern "C" fn before_reml_parse_bytes_take(length: i64) -> *mut reml_parse_parser_t {
    let Ok(length) = u32::try_from(length) else {
        return std::ptr::null_mut();
    };
    before_byte_only_parser(PlanNode::TakeBytes { length })
}

fn before_unsigned_byte_parser(width: u8, endian: Endianness) -> *mut reml_parse_parser_t {
    before_byte_only_parser(PlanNode::Unsigned { width, endian })
}

fn before_binary_endian(value: reml_string_t) -> Option<Endianness> {
    let input = AbiStrInput::new(value.data, value.length);
    match unsafe { input.decode_utf8() }.ok()? {
        "big" | "be" => Some(Endianness::Big),
        "little" | "le" => Some(Endianness::Little),
        _ => None,
    }
}

fn before_binary_bit_order(value: reml_string_t) -> Option<BitOrder> {
    let input = AbiStrInput::new(value.data, value.length);
    match unsafe { input.decode_utf8() }.ok()? {
        "msb_first" | "msb" => Some(BitOrder::MsbFirst),
        "lsb_first" | "lsb" => Some(BitOrder::LsbFirst),
        _ => None,
    }
}

extern "C" fn before_reml_parse_bytes_signed(
    width: i64,
    endian: reml_string_t,
) -> *mut reml_parse_parser_t {
    let (Ok(width), Some(endian)) = (u8::try_from(width), before_binary_endian(endian)) else {
        return std::ptr::null_mut();
    };
    if !matches!(width, 1 | 2 | 4 | 8) {
        return std::ptr::null_mut();
    }
    before_byte_only_parser(PlanNode::Signed { width, endian })
}

extern "C" fn before_reml_parse_bytes_unsigned_wide(
    width: i64,
    endian: reml_string_t,
) -> *mut reml_parse_parser_t {
    let (Ok(width), Some(endian)) = (u8::try_from(width), before_binary_endian(endian)) else {
        return std::ptr::null_mut();
    };
    if !matches!(width, 1 | 2 | 4 | 8) {
        return std::ptr::null_mut();
    }
    before_byte_only_parser(PlanNode::UnsignedWide { width, endian })
}

extern "C" fn before_reml_parse_bytes_bit_fields(
    widths: *mut c_void,
    order: reml_string_t,
    require_zero_padding: bool,
) -> *mut reml_parse_parser_t {
    let (Ok(widths), Some(order)) = (
        unsafe { crate::net_bytes_from_value(widths) },
        before_binary_bit_order(order),
    ) else {
        return std::ptr::null_mut();
    };
    before_byte_only_parser(PlanNode::BitFields {
        widths,
        order,
        require_zero_padding,
    })
}

extern "C" fn before_reml_parse_bytes_bit_pattern(
    bytes: *mut c_void,
    width: i64,
    order: reml_string_t,
) -> *mut reml_parse_parser_t {
    let (Ok(bytes), Ok(width), Some(order)) = (
        unsafe { crate::net_bytes_from_value(bytes) },
        u8::try_from(width),
        before_binary_bit_order(order),
    ) else {
        return std::ptr::null_mut();
    };
    before_byte_only_parser(PlanNode::BitPattern {
        bytes,
        width,
        order,
    })
}

fn before_varint_byte_parser(max_bytes: i64, output: VarintOutput) -> *mut reml_parse_parser_t {
    let Ok(max_bytes) = u8::try_from(max_bytes) else {
        return std::ptr::null_mut();
    };
    if !(1..=10).contains(&max_bytes) {
        return std::ptr::null_mut();
    }
    before_byte_only_parser(PlanNode::Varint { max_bytes, output })
}

extern "C" fn before_reml_parse_bytes_varint(max_bytes: i64) -> *mut reml_parse_parser_t {
    before_varint_byte_parser(max_bytes, VarintOutput::Int)
}

extern "C" fn before_reml_parse_bytes_varint_wide(max_bytes: i64) -> *mut reml_parse_parser_t {
    before_varint_byte_parser(max_bytes, VarintOutput::Wide)
}

extern "C" fn before_reml_parse_bytes_zigzag(max_bytes: i64) -> *mut reml_parse_parser_t {
    let Ok(max_bytes) = u8::try_from(max_bytes) else {
        return std::ptr::null_mut();
    };
    if !(1..=10).contains(&max_bytes) {
        return std::ptr::null_mut();
    }
    before_byte_only_parser(PlanNode::ZigZag { max_bytes })
}

extern "C" fn before_reml_parse_bytes_magic(bytes: *mut c_void) -> *mut reml_parse_parser_t {
    let Ok(bytes) = (unsafe { crate::net_bytes_from_value(bytes) }) else {
        return std::ptr::null_mut();
    };
    before_byte_only_parser(PlanNode::Magic { bytes })
}

extern "C" fn before_reml_parse_bytes_crc32(
    payload_length: i64,
    endian: reml_string_t,
) -> *mut reml_parse_parser_t {
    let (Ok(payload_length), Some(endian)) =
        (u32::try_from(payload_length), before_binary_endian(endian))
    else {
        return std::ptr::null_mut();
    };
    before_byte_only_parser(PlanNode::Crc32 {
        payload_length,
        endian,
    })
}

extern "C" fn before_reml_parse_bytes_u8() -> *mut reml_parse_parser_t {
    before_unsigned_byte_parser(1, Endianness::Big)
}

extern "C" fn before_reml_parse_bytes_u16_be() -> *mut reml_parse_parser_t {
    before_unsigned_byte_parser(2, Endianness::Big)
}

extern "C" fn before_reml_parse_bytes_u16_le() -> *mut reml_parse_parser_t {
    before_unsigned_byte_parser(2, Endianness::Little)
}

extern "C" fn before_reml_parse_bytes_u32_be() -> *mut reml_parse_parser_t {
    before_unsigned_byte_parser(4, Endianness::Big)
}

extern "C" fn before_reml_parse_bytes_u32_le() -> *mut reml_parse_parser_t {
    before_unsigned_byte_parser(4, Endianness::Little)
}

extern "C" fn before_reml_parse_bytes_remaining() -> *mut reml_parse_parser_t {
    before_byte_only_parser(PlanNode::RemainingBytes)
}

fn before_length_prefixed_byte_parser(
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

extern "C" fn before_reml_parse_bytes_length_prefixed_u8(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
) -> *mut reml_parse_parser_t {
    before_length_prefixed_byte_parser(parser, max_length, 1, Endianness::Big)
}

extern "C" fn before_reml_parse_bytes_length_prefixed_u16_be(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
) -> *mut reml_parse_parser_t {
    before_length_prefixed_byte_parser(parser, max_length, 2, Endianness::Big)
}

extern "C" fn before_reml_parse_bytes_length_prefixed_u16_le(
    parser: *mut reml_parse_parser_t,
    max_length: i64,
) -> *mut reml_parse_parser_t {
    before_length_prefixed_byte_parser(parser, max_length, 2, Endianness::Little)
}

fn arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    }
}
fn cfg(mode: usize) -> RunConfig {
    let mut config = RunConfig {
        require_eof: mode & 1 != 0,
        packrat: mode & 2 != 0,
        ..RunConfig::default()
    };
    if mode & 4 != 0 {
        config.extensions.insert(
            "limits".into(),
            serde_json::json!({"max_input_bytes":0,"max_depth":0,"max_steps":0,"max_ast_nodes":0})
                .as_object()
                .unwrap()
                .clone(),
        );
    }
    config
}
fn report(p: *mut reml_parse_parser_t, bytes: *mut c_void, c: &RunConfig) -> serde_json::Value {
    let raw = reml_parse_observe_bytes(p, bytes, (c as *const RunConfig).cast());
    let text = string_from_ptr_checked(&raw).unwrap();
    assert!(reml_parse_string_release(raw));
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    if let Some(map) = json.as_object_mut() {
        map.remove("elapsed_nanos");
        if let Some(timings) = map.get_mut("rule_timings").and_then(|v| v.as_object_mut()) {
            for timing in timings.values_mut() {
                let timing = timing.as_object_mut().unwrap();
                timing.remove("total_nanos");
                timing.remove("max_nanos");
            }
        }
    }
    json
}
fn pair(before: *mut reml_parse_parser_t, current: *mut reml_parse_parser_t) {
    assert_eq!(before.is_null(), current.is_null());
    if before.is_null() {
        return;
    }
    let before_plan = runtime_plan_from_ptr(before).unwrap();
    let current_plan = runtime_plan_from_ptr(current).unwrap();
    assert_eq!(
        serde_json::to_value(before_plan.plan()).unwrap(),
        serde_json::to_value(current_plan.plan()).unwrap()
    );
    drop(before_plan);
    drop(current_plan);
    let inputs: [&[u8]; 7] = [
        b"",
        b"\x00",
        b"\xff",
        b"\x01x",
        b"\x02xy",
        b"\x81\x01",
        b"\x00\x03xyz",
    ];
    for input in inputs {
        let bytes = unsafe { crate::net_box_bytes(input) };
        for mode in 0..8 {
            let c = cfg(mode);
            let saved = format!("{c:?}");
            assert_eq!(report(before, bytes, &c), report(current, bytes, &c));
            assert_eq!(saved, format!("{c:?}"));
        }
        unsafe { dec_ref(bytes) };
    }
    // A wrong kind passed to the text runner retains the legacy failure diagnostic.
    for p in [before, current] {
        let r = reml_parse_run(p, &arg("x"), std::ptr::null());
        assert!(r.value.is_null());
        assert!(parse_error_ref_from_ptr(r.diagnostics.cast()).is_some());
        assert!(reml_parse_result_release(r));
    }
    reml_parse_parser_release(before);
    reml_parse_parser_release(current);
}
#[test]
fn byte_parsers_match_legacy_scalar_bounds_endianness_rejection_and_shared_plans() {
    for (before, current) in [
        (before_reml_parse_bytes_any(), reml_parse_bytes_any()),
        (
            before_reml_parse_bytes_remaining(),
            reml_parse_bytes_remaining(),
        ),
        (before_reml_parse_bytes_u8(), reml_parse_bytes_u8()),
        (before_reml_parse_bytes_u16_be(), reml_parse_bytes_u16_be()),
        (before_reml_parse_bytes_u16_le(), reml_parse_bytes_u16_le()),
        (before_reml_parse_bytes_u32_be(), reml_parse_bytes_u32_be()),
        (before_reml_parse_bytes_u32_le(), reml_parse_bytes_u32_le()),
    ] {
        pair(before, current);
    }
    for n in [
        -1,
        0,
        1,
        2,
        4,
        8,
        10,
        11,
        255,
        256,
        u32::MAX as i64,
        u32::MAX as i64 + 1,
        i64::MAX,
    ] {
        for (before, current) in [
            (before_reml_parse_bytes_byte(n), reml_parse_bytes_byte(n)),
            (before_reml_parse_bytes_take(n), reml_parse_bytes_take(n)),
            (
                before_reml_parse_bytes_varint(n),
                reml_parse_bytes_varint(n),
            ),
            (
                before_reml_parse_bytes_varint_wide(n),
                reml_parse_bytes_varint_wide(n),
            ),
            (
                before_reml_parse_bytes_zigzag(n),
                reml_parse_bytes_zigzag(n),
            ),
        ] {
            pair(before, current);
        }
        for max in [-1, 0, 1, 255, 256] {
            pair(
                before_reml_parse_bytes_byte_range(n, max),
                reml_parse_bytes_byte_range(n, max),
            );
        }
        for endian in ["big", "be", "little", "le", "", "BIG", "unknown"] {
            for (before, current) in [
                (
                    before_reml_parse_bytes_signed(n, arg(endian)),
                    reml_parse_bytes_signed(n, arg(endian)),
                ),
                (
                    before_reml_parse_bytes_unsigned_wide(n, arg(endian)),
                    reml_parse_bytes_unsigned_wide(n, arg(endian)),
                ),
                (
                    before_reml_parse_bytes_crc32(n, arg(endian)),
                    reml_parse_bytes_crc32(n, arg(endian)),
                ),
            ] {
                pair(before, current);
            }
        }
    }
    let invalid = [0xffu8];
    for spelling in [
        reml_string_t {
            data: invalid.as_ptr(),
            length: 1,
        },
        reml_string_t {
            data: std::ptr::null(),
            length: 1,
        },
        reml_string_t {
            data: std::ptr::null(),
            length: -1,
        },
    ] {
        for n in [-1, 1, 8, 256] {
            pair(
                before_reml_parse_bytes_signed(n, spelling),
                reml_parse_bytes_signed(n, spelling),
            );
            pair(
                before_reml_parse_bytes_unsigned_wide(n, spelling),
                reml_parse_bytes_unsigned_wide(n, spelling),
            );
            pair(
                before_reml_parse_bytes_crc32(n, spelling),
                reml_parse_bytes_crc32(n, spelling),
            );
        }
    }
    assert!(reml_parse_bytes_signed(3, arg("big")).is_null());
    assert!(reml_parse_bytes_varint(0).is_null());
    assert!(reml_parse_bytes_byte_range(2, 1).is_null());
}
#[test]
fn native_bytes_and_bit_order_keep_plans_alive_and_reject_invalid_inputs() {
    let wrong = unsafe { reml_box_i64(9) };
    let inputs = [
        std::ptr::null_mut(),
        unsafe { crate::net_box_bytes(b"") },
        unsafe { crate::net_box_bytes(&[1, 7, 8]) },
        unsafe { crate::net_box_bytes(&[0, 64]) },
        wrong,
    ];
    for input in inputs {
        pair(
            before_reml_parse_bytes_magic(input),
            reml_parse_bytes_magic(input),
        );
        for order in ["msb_first", "msb", "lsb_first", "lsb", "", "unknown"] {
            for padding in [false, true] {
                pair(
                    before_reml_parse_bytes_bit_fields(input, arg(order), padding),
                    reml_parse_bytes_bit_fields(input, arg(order), padding),
                );
            }
            for width in [-1, 0, 1, 8, 64, 255, 256] {
                pair(
                    before_reml_parse_bytes_bit_pattern(input, width, arg(order)),
                    reml_parse_bytes_bit_pattern(input, width, arg(order)),
                );
            }
        }
        if !input.is_null() {
            unsafe { dec_ref(input) };
        }
    }
    let source = unsafe { crate::net_box_bytes(&vec![0xff; 65_536]) };
    let before = before_reml_parse_bytes_magic(source);
    let current = reml_parse_bytes_magic(source);
    unsafe { dec_ref(source) };
    pair(before, current);
    // Empty Bytes reach the existing shared plan verifier checks without constructor rejection.
    let empty = reml_parse_bytes_magic(std::ptr::null_mut());
    assert!(!empty.is_null());
    reml_parse_parser_release(empty);
    let invalid = reml_parse_bytes_bit_pattern(std::ptr::null_mut(), 0, arg("msb"));
    assert!(!invalid.is_null());
    reml_parse_parser_release(invalid);
}
#[test]
fn length_prefixed_borrows_child_checks_max_length_and_retains_plan() {
    let byte = reml_parse_bytes_take(3);
    let legacy = || {
        Parser::new(|state| {
            let input = state.input().clone();
            Reply::Ok {
                value: unit_value(),
                span: input.span_to(&input),
                consumed: false,
                committed: false,
                rest: input,
            }
        })
    };
    let no_plan = parser_into_ptr(legacy());
    let text = parser_into_ptr_with_plan(
        legacy(),
        primitive_runtime_plan(PlanNode::Literal { text: "x".into() }),
    );
    for child in [byte, no_plan, text, std::ptr::null_mut()] {
        for max in [-1, 0, 1, 2, 64, i64::MAX] {
            for (before, current) in [
                (
                    before_reml_parse_bytes_length_prefixed_u8(child, max),
                    reml_parse_bytes_length_prefixed_u8(child, max),
                ),
                (
                    before_reml_parse_bytes_length_prefixed_u16_be(child, max),
                    reml_parse_bytes_length_prefixed_u16_be(child, max),
                ),
                (
                    before_reml_parse_bytes_length_prefixed_u16_le(child, max),
                    reml_parse_bytes_length_prefixed_u16_le(child, max),
                ),
            ] {
                pair(before, current);
            }
        }
    }
    for child in [byte, no_plan, text] {
        reml_parse_parser_release(child);
    }
    let mut before = before_reml_parse_bytes_any();
    let mut current = reml_parse_bytes_any();
    for _ in 0..128 {
        let next_before = before_reml_parse_bytes_length_prefixed_u8(before, 64);
        let next_current = reml_parse_bytes_length_prefixed_u8(current, 64);
        reml_parse_parser_release(before);
        reml_parse_parser_release(current);
        before = next_before;
        current = next_current;
    }
    pair(before, current);
}
#[test]
fn byte_constructor_timing_comparison_preserves_rejections_and_owned_results() {
    use std::{hint::black_box, time::Instant};
    let child = reml_parse_bytes_any();
    for face in 0..3 {
        for round in 0..5 {
            let mut times = [0u128; 2];
            let mut counts = [0usize; 2];
            for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let start = Instant::now();
                for _ in 0..2000 {
                    let p = match (face, index) {
                        (0, 0) => before_reml_parse_bytes_signed(black_box(4), arg("big")),
                        (0, _) => reml_parse_bytes_signed(black_box(4), arg("big")),
                        (1, 0) => before_reml_parse_bytes_varint(black_box(10)),
                        (1, _) => reml_parse_bytes_varint(black_box(10)),
                        (_, 0) => {
                            before_reml_parse_bytes_length_prefixed_u16_be(black_box(child), 64)
                        }
                        (_, _) => reml_parse_bytes_length_prefixed_u16_be(black_box(child), 64),
                    };
                    counts[index] += usize::from(!p.is_null());
                    reml_parse_parser_release(p);
                }
                times[index] = start.elapsed().as_nanos();
            }
            assert_eq!(counts[0], counts[1]);
            println!("CMR_BYTE_CTOR_PERF face={face} round={round} before_ns={} current_ns={} success={}",times[0],times[1],counts[0]);
        }
    }
    reml_parse_parser_release(child);
}
