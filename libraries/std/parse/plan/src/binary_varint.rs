//! Varint scanning and zigzag or return-value projection. The pure scanner returns a code and offset, and the evaluator builds the input diagnostic.

use crate::binary_integer::binary_uint_value;
use crate::{CallbackHost, Evaluator, ExecutionInput, PlanValue, Reply, VarintOutput};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_varint(&self, max_bytes: u8, output: VarintOutput, start: usize) -> Reply {
        let (value, end) = match self.decode_varint(max_bytes, start) {
            Ok(value) => value,
            Err(reply) => return reply,
        };
        match output {
            VarintOutput::Int if value <= i64::MAX as u64 => {
                Reply::success(PlanValue::Int(value as i64), start, end)
            }
            VarintOutput::Int => self.binary_failure("parse.binary.integer_overflow", start),
            VarintOutput::Wide => Reply::success(binary_uint_value(value), start, end),
        }
    }

    pub(super) fn eval_zig_zag(&self, max_bytes: u8, start: usize) -> Reply {
        let (value, end) = match self.decode_varint(max_bytes, start) {
            Ok(value) => value,
            Err(reply) => return reply,
        };
        let signed = ((value >> 1) as i64) ^ -((value & 1) as i64);
        Reply::success(PlanValue::Int(signed), start, end)
    }

    pub(super) fn decode_varint(&self, max_bytes: u8, start: usize) -> Result<(u64, usize), Reply> {
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return Err(self.resource("parse.plan.input_kind_mismatch", start));
        };
        scan_varint(bytes, max_bytes, start, self.end_cursor())
            .map_err(|(code, offset)| self.binary_failure(code, offset))
    }
}

fn scan_varint(
    bytes: &[u8],
    max_bytes: u8,
    start: usize,
    end: usize,
) -> Result<(u64, usize), (&'static str, usize)> {
    let mut value = 0u64;
    for index in 0..usize::from(max_bytes) {
        let Some(offset) = start.checked_add(index) else {
            return Err(("parse.binary.offset_overflow", start));
        };
        if offset >= end {
            return Err(("parse.binary.varint_incomplete", offset));
        }
        let byte = bytes[offset];
        let payload = byte & 0x7f;
        if index == 9 && payload > 1 {
            return Err(("parse.binary.varint_overflow", offset));
        }
        value |= u64::from(payload) << (index * 7);
        if byte & 0x80 == 0 {
            if index > 0 && payload == 0 {
                return Err(("parse.binary.varint_non_canonical", offset));
            }
            return Ok((value, offset + 1));
        }
    }
    Err((
        "parse.binary.varint_too_long",
        start + usize::from(max_bytes) - 1,
    ))
}

#[cfg(test)]
#[path = "binary_varint_tests.rs"]
mod tests;
