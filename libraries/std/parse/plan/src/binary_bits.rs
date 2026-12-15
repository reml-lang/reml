//! Bit fields, patterns, and padding. Separates input bounds from pure cursor and value operations.

use crate::{BitOrder, CallbackHost, Evaluator, ExecutionInput, PlanValue, Reply};

impl<H: CallbackHost> Evaluator<'_, H> {
    pub(super) fn eval_bit_fields(
        &self,
        widths: &[u8],
        order: BitOrder,
        require_zero_padding: bool,
        start: usize,
    ) -> Reply {
        let total_bits = widths
            .iter()
            .map(|width| usize::from(*width))
            .sum::<usize>();
        let byte_len = total_bits.div_ceil(8);
        let Some(end) = start.checked_add(byte_len) else {
            return self.binary_failure("parse.binary.offset_overflow", start);
        };
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if end > self.end_cursor() {
            return self.binary_failure("parse.binary.incomplete", start);
        }
        let input = &bytes[start..end];
        if require_zero_padding
            && (total_bits..byte_len * 8).any(|bit| bit_at(input, bit, order) != 0)
        {
            return self.binary_failure("parse.binary.non_zero_padding", start);
        }
        let values = decode_fields(input, widths, order);
        Reply::success(PlanValue::List(values), start, end)
    }

    pub(super) fn eval_bit_pattern(
        &self,
        pattern: &[u8],
        width: u8,
        order: BitOrder,
        start: usize,
    ) -> Reply {
        let byte_len = usize::from(width).div_ceil(8);
        let Some(end) = start.checked_add(byte_len) else {
            return self.binary_failure("parse.binary.offset_overflow", start);
        };
        let ExecutionInput::Bytes(bytes) = &self.input else {
            return self.resource("parse.plan.input_kind_mismatch", start);
        };
        if end > self.end_cursor() {
            return self.binary_failure("parse.binary.incomplete", start);
        }
        let input = &bytes[start..end];
        if bit_pattern_mismatches(input, pattern, width, order) {
            return self.binary_failure("parse.binary.bit_pattern_mismatch", start);
        }
        Reply::success(PlanValue::Unit, start, end)
    }
}

fn bit_at(bytes: &[u8], bit: usize, order: BitOrder) -> u8 {
    let byte = bytes[bit / 8];
    let shift = match order {
        BitOrder::MsbFirst => 7 - (bit % 8),
        BitOrder::LsbFirst => bit % 8,
    };
    (byte >> shift) & 1
}

fn decode_fields(input: &[u8], widths: &[u8], order: BitOrder) -> Vec<PlanValue> {
    let mut cursor = 0usize;
    let mut values = Vec::with_capacity(widths.len());
    for width in widths {
        let mut value = 0i64;
        for _ in 0..*width {
            value = (value << 1) | i64::from(bit_at(input, cursor, order));
            cursor += 1;
        }
        values.push(PlanValue::Int(value));
    }
    values
}

fn bit_pattern_mismatches(input: &[u8], pattern: &[u8], width: u8, order: BitOrder) -> bool {
    (0..usize::from(width)).any(|bit| bit_at(input, bit, order) != bit_at(pattern, bit, order))
}

#[cfg(test)]
#[path = "binary_bits_tests.rs"]
mod tests;
