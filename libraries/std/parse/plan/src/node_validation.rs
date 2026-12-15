//! Validates serialized parameters for individual nodes. Only `verify_shape` determines their rejection order.

use crate::{
    lexer_engine, BitOrder, PlanDiagnostic, PlanNode, RecoveryStrategy, StringLiteralKind,
};

pub(super) fn verify_shape(node: &PlanNode, allow_rule_refs: bool) -> Result<(), PlanDiagnostic> {
    verify_known_operation(node)?;
    verify_rule_context(node, allow_rule_refs)?;
    verify_radix(node)?;
    verify_byte_range(node)?;
    verify_unicode_class(node)?;
    verify_literal_hashes(node)?;
    verify_unsigned_width(node)?;
    verify_signed_width(node)?;
    verify_wide_width(node)?;
    verify_bit_fields(node)?;
    verify_bit_pattern(node)?;
    verify_varint_width(node)?;
    verify_magic(node)?;
    verify_checksum_range(node)?;
    verify_length_prefix(node)?;
    verify_repeat_bounds(node)?;
    verify_recovery_delimiters(node)?;
    Ok(())
}

fn verify_known_operation(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Unknown = node {
        return Err(PlanDiagnostic::verification("parse.plan.unknown_operation"));
    }
    Ok(())
}

fn verify_rule_context(node: &PlanNode, allow_rule_refs: bool) -> Result<(), PlanDiagnostic> {
    if matches!(node, PlanNode::RuleRef { .. }) && !allow_rule_refs {
        return Err(PlanDiagnostic::verification(
            "parse.plan.rule_context_required",
        ));
    }
    Ok(())
}

fn verify_radix(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Integer { radix, .. } = node {
        if !(2..=36).contains(radix) {
            return Err(PlanDiagnostic::verification("parse.plan.invalid_radix"));
        }
    }
    Ok(())
}

fn verify_byte_range(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::ByteRange { min, max } = node {
        if min > max {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_byte_range",
            ));
        }
    }
    Ok(())
}

fn verify_unicode_class(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::UnicodeClass {
        property,
        value,
        ranges,
    } = node
    {
        let canonical = lexer_engine::canonical_unicode_ranges(property, value)
            .ok_or_else(|| PlanDiagnostic::verification("parse.plan.unicode_class_unknown"))?;
        if canonical != *ranges {
            return Err(PlanDiagnostic::verification(
                "parse.plan.unicode_class_drift",
            ));
        }
    }
    Ok(())
}

fn verify_literal_hashes(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::StringLiteral {
        kind: StringLiteralKind::Raw { hashes },
    } = node
    {
        if *hashes > 255 {
            return Err(PlanDiagnostic::verification(
                "parse.plan.literal_hash_limit_exceeded",
            ));
        }
    }
    Ok(())
}

fn verify_unsigned_width(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Unsigned { width, .. } = node {
        if !matches!(width, 1 | 2 | 4) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_integer_width",
            ));
        }
    }
    Ok(())
}

fn verify_signed_width(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Signed { width, .. } = node {
        if !matches!(width, 1 | 2 | 4 | 8) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_signed_width",
            ));
        }
    }
    Ok(())
}

fn verify_wide_width(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::UnsignedWide { width, .. } = node {
        if !matches!(width, 1 | 2 | 4 | 8) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_wide_integer_width",
            ));
        }
    }
    Ok(())
}

fn verify_bit_fields(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::BitFields { widths, .. } = node {
        let total = widths.iter().try_fold(0u16, |total, width| {
            if !(1..=63).contains(width) {
                None
            } else {
                total.checked_add(u16::from(*width))
            }
        });
        if widths.is_empty() || total.is_none_or(|total| total > 64) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_bit_fields",
            ));
        }
    }
    Ok(())
}

fn verify_bit_pattern(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::BitPattern {
        bytes,
        width,
        order,
    } = node
    {
        let expected_len = usize::from(*width).div_ceil(8);
        if *width == 0 || *width > 64 || bytes.len() != expected_len {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_bit_pattern",
            ));
        }
        let unused = expected_len * 8 - usize::from(*width);
        let padding_mask = if unused == 0 {
            0
        } else {
            match order {
                BitOrder::MsbFirst => (1u8 << unused) - 1,
                BitOrder::LsbFirst => u8::MAX << (8 - unused),
            }
        };
        if bytes.last().is_some_and(|byte| byte & padding_mask != 0) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_bit_pattern_padding",
            ));
        }
    }
    Ok(())
}

fn verify_varint_width(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Varint { max_bytes, .. } | PlanNode::ZigZag { max_bytes } = node {
        if !(1..=10).contains(max_bytes) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_varint_max_bytes",
            ));
        }
    }
    Ok(())
}

fn verify_magic(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Magic { bytes } = node {
        if bytes.is_empty() {
            return Err(PlanDiagnostic::verification("parse.plan.invalid_magic"));
        }
    }
    Ok(())
}

fn verify_checksum_range(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Crc32 { payload_length, .. } = node {
        if *payload_length == 0 {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_checksum_range",
            ));
        }
    }
    Ok(())
}

fn verify_length_prefix(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::LengthPrefixed {
        prefix_width,
        max_length,
        ..
    } = node
    {
        if !matches!(prefix_width, 1 | 2 | 4) || *max_length == 0 {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_length_prefix",
            ));
        }
    }
    Ok(())
}

fn verify_repeat_bounds(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::Repeat { min, max, .. } = node {
        if max.is_some_and(|max| max < *min) {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_repeat_bounds",
            ));
        }
    }
    Ok(())
}

fn verify_recovery_delimiters(node: &PlanNode) -> Result<(), PlanDiagnostic> {
    if let PlanNode::RecoverDefault {
        strategy: RecoveryStrategy::Delimiter { open, close },
        ..
    } = node
    {
        if open.is_empty() || close.is_empty() || open == close {
            return Err(PlanDiagnostic::verification(
                "parse.plan.invalid_recovery_strategy",
            ));
        }
    }
    Ok(())
}
