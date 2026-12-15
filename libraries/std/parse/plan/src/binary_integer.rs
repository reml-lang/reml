//! Binary integer bounds checks, pure endian decoding, and conversion to signed or stored values.

use crate::{CallbackHost, Endianness, Evaluator, ExecutionInput, PlanValue, Reply};
use std::collections::BTreeMap;

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_unsigned(&self, width: u8, endian: Endianness, start: usize) -> Reply {
        let (value, end) = match self.read_unsigned_u64(width, endian, start) {
            Ok(value) => value,
            Err(reply) => return reply,
        };
        if value > i64::MAX as u64 {
            return self.binary_failure("parse.binary.integer_overflow", start);
        }
        Reply::success(PlanValue::Int(value as i64), start, end)
    }

    pub(super) fn read_unsigned_u64(
        &self,
        width: u8,
        endian: Endianness,
        start: usize,
    ) -> Result<(u64, usize), Reply> {
        let width = usize::from(width);
        let Some(end) = start.checked_add(width) else {
            return Err(self.binary_failure("parse.binary.offset_overflow", start));
        };
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return Err(self.resource("parse.plan.input_kind_mismatch", start));
        };
        if end > self.end_cursor() {
            return Err(self.binary_failure("parse.binary.incomplete", start));
        }
        let value = decode_unsigned(&bytes[start..end], endian);
        Ok((value, end))
    }

    pub(super) fn eval_signed(&self, width: u8, endian: Endianness, start: usize) -> Reply {
        let (value, end) = match self.read_unsigned_u64(width, endian, start) {
            Ok(value) => value,
            Err(reply) => return reply,
        };
        let signed = signed_value(value, width);
        Reply::success(PlanValue::Int(signed), start, end)
    }

    pub(super) fn eval_unsigned_wide(&self, width: u8, endian: Endianness, start: usize) -> Reply {
        let (value, end) = match self.read_unsigned_u64(width, endian, start) {
            Ok(value) => value,
            Err(reply) => return reply,
        };
        Reply::success(binary_uint_value(value), start, end)
    }
}

fn decode_unsigned(bytes: &[u8], endian: Endianness) -> u64 {
    let mut value = 0u64;
    match endian {
        Endianness::Big => {
            for byte in bytes {
                value = (value << 8) | u64::from(*byte);
            }
        }
        Endianness::Little => {
            for (shift, byte) in bytes.iter().enumerate() {
                value |= u64::from(*byte) << (shift * 8);
            }
        }
    }
    value
}

fn signed_value(value: u64, width: u8) -> i64 {
    let bits = u32::from(width) * 8;
    if bits == 64 {
        value as i64
    } else {
        let shift = 64 - bits;
        ((value << shift) as i64) >> shift
    }
}

pub(super) fn binary_uint_value(value: u64) -> PlanValue {
    let mut bytes = value.to_be_bytes().to_vec();
    if value == 0 {
        bytes = vec![0];
    } else {
        let first = bytes.iter().position(|byte| *byte != 0).unwrap_or(7);
        bytes.drain(..first);
    }
    let bit_width = if value == 0 {
        0
    } else {
        64 - i64::from(value.leading_zeros())
    };
    PlanValue::Record(BTreeMap::from([
        ("bit_width".into(), PlanValue::Int(bit_width)),
        ("bytes_be".into(), PlanValue::Bytes(bytes)),
    ]))
}

#[cfg(test)]
#[path = "binary_integer_tests.rs"]
mod tests;
