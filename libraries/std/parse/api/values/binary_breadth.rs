use super::*;

pub(super) fn contract() -> StdlibContractV3 {
    unit_contract(
        "12-binary-breadth",
        &[
            "std.parse.bytes.bit_fields",
            "std.parse.bytes.bit_pattern",
            "std.parse.bytes.crc32",
            "std.parse.bytes.magic",
            "std.parse.bytes.signed",
            "std.parse.bytes.unsigned_wide",
            "std.parse.bytes.varint",
            "std.parse.bytes.varint_wide",
            "std.parse.bytes.zigzag",
        ],
    )
}
