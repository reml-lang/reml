//! CRC32 bounds checks, payload return, and pure checksum calculation over input.

use crate::{CallbackHost, Endianness, Evaluator, ExecutionInput, PlanValue, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_crc32(
        &self,
        payload_length: u32,
        endian: Endianness,
        start: usize,
    ) -> Reply {
        let payload_length = payload_length as usize;
        let Some(payload_end) = start.checked_add(payload_length) else {
            return self.binary_failure("parse.binary.offset_overflow", start);
        };
        let Some(end) = payload_end.checked_add(4) else {
            return self.binary_failure("parse.binary.offset_overflow", start);
        };
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if end > self.end_cursor() {
            return self.binary_failure("parse.binary.incomplete", payload_end);
        }
        let crc = checksum_crc32(&bytes[start..payload_end]);
        let expected = match endian {
            Endianness::Big => u32::from_be_bytes(bytes[payload_end..end].try_into().unwrap()),
            Endianness::Little => u32::from_le_bytes(bytes[payload_end..end].try_into().unwrap()),
        };
        if crc != expected {
            return self.binary_failure("parse.binary.checksum_mismatch", payload_end);
        }
        Reply::success(
            PlanValue::Bytes(bytes[start..payload_end].to_vec()),
            start,
            end,
        )
    }
}

fn checksum_crc32(payload: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in payload {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
#[path = "binary_crc_tests.rs"]
mod tests;
