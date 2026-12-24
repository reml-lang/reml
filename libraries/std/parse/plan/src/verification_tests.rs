use super::*;
use crate::{IntegerOutput, ValueKind, VarintOutput};

mod before {
    use super::*;
    use crate::{lexer_engine, BitOrder, RecoveryStrategy, StringLiteralKind};
    pub(super) fn verify_impl(
        plan: &ParserPlan,
        limits: &VerifyLimits,
        allow_rule_refs: bool,
    ) -> Result<(), PlanDiagnostic> {
        if plan.version != PLAN_FORMAT_VERSION {
            return Err(PlanDiagnostic::verification(
                "parse.plan.version_unsupported",
            ));
        }
        if plan.nodes.is_empty() {
            return Err(PlanDiagnostic::verification("parse.plan.empty"));
        }
        if plan.nodes.len() > limits.max_nodes {
            return Err(PlanDiagnostic::verification(
                "parse.plan.node_budget_exceeded",
            ));
        }
        if plan.constants.len() > limits.max_constants {
            return Err(PlanDiagnostic::verification(
                "parse.plan.constant_budget_exceeded",
            ));
        }
        fn value_size(value: &PlanValue) -> usize {
            match value {
                PlanValue::Unit => 0,
                PlanValue::Bool(_) => 1,
                PlanValue::Char(_) => 4,
                PlanValue::Int(_) | PlanValue::Float(_) => 8,
                PlanValue::Text(value) => value.len(),
                PlanValue::Bytes(value) => value.len(),
                PlanValue::Tuple(values) | PlanValue::List(values) => {
                    values.iter().map(value_size).sum()
                }
                PlanValue::Record(values) => values
                    .iter()
                    .map(|(key, value)| key.len().saturating_add(value_size(value)))
                    .sum(),
                PlanValue::Variant { tag, values } => tag
                    .len()
                    .saturating_add(values.iter().map(value_size).sum()),
                PlanValue::Opaque {
                    identity,
                    capability,
                } => identity.len().saturating_add(capability.len()),
            }
        }
        fn verify_value(
            value: &PlanValue,
            capabilities: &BTreeSet<String>,
        ) -> Result<(), PlanDiagnostic> {
            match value {
                PlanValue::Float(value) if !value.is_finite() => {
                    Err(PlanDiagnostic::verification("parse.plan.value_non_finite"))
                }
                PlanValue::Opaque { capability, .. } if !capabilities.contains(capability) => Err(
                    PlanDiagnostic::verification("parse.plan.value_capability_required"),
                ),
                PlanValue::Tuple(values)
                | PlanValue::List(values)
                | PlanValue::Variant { values, .. } => {
                    for value in values {
                        verify_value(value, capabilities)?;
                    }
                    Ok(())
                }
                PlanValue::Record(values) => {
                    for value in values.values() {
                        verify_value(value, capabilities)?;
                    }
                    Ok(())
                }
                _ => Ok(()),
            }
        }
        for value in &plan.constants {
            verify_value(value, &limits.capabilities)?;
        }
        let constant_bytes = plan
            .constants
            .iter()
            .map(value_size)
            .try_fold(0usize, usize::checked_add)
            .ok_or_else(|| PlanDiagnostic::verification("parse.plan.constant_budget_exceeded"))?;
        if constant_bytes > limits.max_constant_bytes {
            return Err(PlanDiagnostic::verification(
                "parse.plan.constant_budget_exceeded",
            ));
        }
        if plan.source_map.len() > limits.max_source_mappings {
            return Err(PlanDiagnostic::verification(
                "parse.plan.source_map_budget_exceeded",
            ));
        }
        let mut mapped_nodes = BTreeSet::new();
        for mapping in &plan.source_map {
            if mapping
                .node
                .index()
                .is_none_or(|node| node >= plan.nodes.len())
            {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.source_map_node_out_of_bounds",
                ));
            }
            if mapping.start > mapping.end || mapping.source_id.is_empty() {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.source_map_invalid",
                ));
            }
            if !mapped_nodes.insert(mapping.node) {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.source_map_duplicate",
                ));
            }
        }
        if let Some(declared) = &plan.declared_limits {
            if declared.max_input_bytes == Some(0)
                || declared.max_steps == Some(0)
                || declared.max_call_depth == Some(0)
                || declared.max_diagnostics == Some(0)
                || declared.max_repeat_items == Some(0)
                || declared.max_expected_items == Some(0)
                || declared.max_context_depth == Some(0)
                || declared.max_recovery_scan == Some(0)
            {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.resource_limit_invalid",
                ));
            }
        }
        let root = plan
            .root
            .index()
            .filter(|root| *root < plan.nodes.len())
            .ok_or_else(|| PlanDiagnostic::verification("parse.plan.node_out_of_bounds"))?;
        let mut edges = 0usize;
        for node in &plan.nodes {
            if let PlanNode::Unknown = node {
                return Err(PlanDiagnostic::verification("parse.plan.unknown_operation"));
            }
            if matches!(node, PlanNode::RuleRef { .. }) && !allow_rule_refs {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.rule_context_required",
                ));
            }
            if let PlanNode::Integer { radix, .. } = node {
                if !(2..=36).contains(radix) {
                    return Err(PlanDiagnostic::verification("parse.plan.invalid_radix"));
                }
            }
            if let PlanNode::ByteRange { min, max } = node {
                if min > max {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_byte_range",
                    ));
                }
            }
            if let PlanNode::UnicodeClass {
                property,
                value,
                ranges,
            } = node
            {
                let canonical = lexer_engine::canonical_unicode_ranges(property, value)
                    .ok_or_else(|| {
                        PlanDiagnostic::verification("parse.plan.unicode_class_unknown")
                    })?;
                if canonical != *ranges {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.unicode_class_drift",
                    ));
                }
            }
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
            if let PlanNode::Unsigned { width, .. } = node {
                if !matches!(width, 1 | 2 | 4) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_integer_width",
                    ));
                }
            }
            if let PlanNode::Signed { width, .. } = node {
                if !matches!(width, 1 | 2 | 4 | 8) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_signed_width",
                    ));
                }
            }
            if let PlanNode::UnsignedWide { width, .. } = node {
                if !matches!(width, 1 | 2 | 4 | 8) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_wide_integer_width",
                    ));
                }
            }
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
            if let PlanNode::Varint { max_bytes, .. } | PlanNode::ZigZag { max_bytes } = node {
                if !(1..=10).contains(max_bytes) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_varint_max_bytes",
                    ));
                }
            }
            if let PlanNode::Magic { bytes } = node {
                if bytes.is_empty() {
                    return Err(PlanDiagnostic::verification("parse.plan.invalid_magic"));
                }
            }
            if let PlanNode::Crc32 { payload_length, .. } = node {
                if *payload_length == 0 {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_checksum_range",
                    ));
                }
            }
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
            if let PlanNode::Repeat { min, max, .. } = node {
                if max.is_some_and(|max| max < *min) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.invalid_repeat_bounds",
                    ));
                }
            }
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
            if let PlanNode::Constant { index } = node {
                if usize::try_from(*index)
                    .ok()
                    .is_none_or(|index| index >= plan.constants.len())
                {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.constant_out_of_bounds",
                    ));
                }
            }
            match node {
                PlanNode::Value { value } | PlanNode::RecoverDefault { value, .. } => {
                    verify_value(value, &limits.capabilities)?;
                }
                _ => {}
            }
            let callback = match node {
                PlanNode::Map { callback, .. }
                | PlanNode::TokenDecode { callback, .. }
                | PlanNode::Satisfy { callback, .. }
                | PlanNode::TakeWhile { callback, .. } => Some(callback),
                _ => None,
            };
            if let Some(CallbackRef::OpaqueClosure { capability, .. }) = callback {
                if !limits.capabilities.contains(capability) {
                    return Err(PlanDiagnostic::verification(
                        "parse.plan.callback_capability_required",
                    ));
                }
            }
            if matches!(
                node,
                PlanNode::Chain { .. }
                    | PlanNode::UnaryOperators { .. }
                    | PlanNode::TernaryOperators { .. }
            ) && !limits
                .capabilities
                .contains("parse.callback.dynamic_closure")
            {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.callback_capability_required",
                ));
            }
            let children = node.children();
            edges = edges.saturating_add(children.len());
            if edges > limits.max_edges {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.edge_budget_exceeded",
                ));
            }
            if children
                .iter()
                .any(|child| child.index().is_none_or(|index| index >= plan.nodes.len()))
            {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.node_out_of_bounds",
                ));
            }
        }

        fn visit(
            plan: &ParserPlan,
            node: usize,
            depth: usize,
            limits: &VerifyLimits,
            visiting: &mut BTreeSet<usize>,
            visited: &mut BTreeSet<usize>,
        ) -> Result<(), PlanDiagnostic> {
            if depth > limits.max_depth {
                return Err(PlanDiagnostic::verification(
                    "parse.plan.depth_budget_exceeded",
                ));
            }
            if visited.contains(&node) {
                return Ok(());
            }
            if !visiting.insert(node) {
                return Err(PlanDiagnostic::verification("parse.plan.cycle"));
            }
            for child in plan.nodes[node].children() {
                visit(
                    plan,
                    child.index().expect("bounds verified"),
                    depth + 1,
                    limits,
                    visiting,
                    visited,
                )?;
            }
            visiting.remove(&node);
            visited.insert(node);
            Ok(())
        }

        let mut visiting = BTreeSet::new();
        let mut visited = BTreeSet::new();
        visit(plan, root, 1, limits, &mut visiting, &mut visited)?;
        for node in 0..plan.nodes.len() {
            visit(plan, node, 1, limits, &mut visiting, &mut visited)?;
        }

        fn compatible(expected: ValueKind, actual: ValueKind) -> bool {
            expected == ValueKind::Any || actual == ValueKind::Any || expected == actual
        }
        fn infer(
            plan: &ParserPlan,
            node: usize,
            memo: &mut [Option<ValueKind>],
        ) -> Result<ValueKind, PlanDiagnostic> {
            if let Some(kind) = memo[node] {
                return Ok(kind);
            }
            let kind = match &plan.nodes[node] {
                PlanNode::RuleRef { .. } => ValueKind::Any,
                PlanNode::Literal { .. } | PlanNode::CaseInsensitiveLiteral { .. } => {
                    ValueKind::Text
                }
                PlanNode::NestedDelimited { .. }
                | PlanNode::LineComment { .. }
                | PlanNode::BlockComment { .. } => ValueKind::Unit,
                PlanNode::Identifier => ValueKind::Text,
                PlanNode::ByteAny | PlanNode::ByteLiteral { .. } | PlanNode::ByteRange { .. } => {
                    ValueKind::Int
                }
                PlanNode::TakeBytes { .. } => ValueKind::Bytes,
                PlanNode::Unsigned { .. }
                | PlanNode::Signed { .. }
                | PlanNode::ZigZag { .. }
                | PlanNode::RemainingBytes => ValueKind::Int,
                PlanNode::UnsignedWide { .. } => ValueKind::Record,
                PlanNode::BitFields { .. } => ValueKind::List,
                PlanNode::BitPattern { .. } => ValueKind::Unit,
                PlanNode::Varint { output, .. } => match output {
                    VarintOutput::Int => ValueKind::Int,
                    VarintOutput::Wide => ValueKind::Record,
                },
                PlanNode::Magic { .. } | PlanNode::Crc32 { .. } => ValueKind::Bytes,
                PlanNode::LengthPrefixed { child, .. } => {
                    infer(plan, child.index().expect("verified"), memo)?
                }
                PlanNode::Integer { output, .. } => match output {
                    IntegerOutput::Text => ValueKind::Text,
                    IntegerOutput::Int => ValueKind::Int,
                },
                PlanNode::Item | PlanNode::CharSet { .. } => ValueKind::Char,
                PlanNode::Satisfy { callback, .. } => {
                    let (input, output) = match callback {
                        CallbackRef::Named { input, output, .. }
                        | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
                    };
                    if !compatible(input, ValueKind::Char) || !compatible(ValueKind::Bool, output) {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                    ValueKind::Char
                }
                PlanNode::TakeText { .. } => ValueKind::Bytes,
                PlanNode::TakeCodepoints { .. } | PlanNode::Till { .. } => ValueKind::Text,
                PlanNode::SyncTo { .. } => ValueKind::Unit,
                PlanNode::Grapheme => ValueKind::Text,
                PlanNode::UnicodeClass { .. } => ValueKind::Char,
                PlanNode::ForbidBidiControls => ValueKind::Unit,
                PlanNode::Float | PlanNode::StringLiteral { .. } => ValueKind::Text,
                PlanNode::IntegerAuto => ValueKind::Tuple,
                PlanNode::CharLiteral => ValueKind::Char,
                PlanNode::TakeWhile { callback, .. } => {
                    let (input, output) = match callback {
                        CallbackRef::Named { input, output, .. }
                        | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
                    };
                    if !compatible(input, ValueKind::Char) || !compatible(ValueKind::Bool, output) {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                    ValueKind::Text
                }
                PlanNode::TokenAny | PlanNode::TokenKind { .. } | PlanNode::TokenLexeme { .. } => {
                    ValueKind::Text
                }
                PlanNode::TokenViewAny
                | PlanNode::TokenViewKind { .. }
                | PlanNode::TokenViewLexeme { .. } => ValueKind::Record,
                PlanNode::TokenDecode { child, callback } => {
                    let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                    let input = match callback {
                        CallbackRef::Named { input, .. }
                        | CallbackRef::OpaqueClosure { input, .. } => *input,
                    };
                    if !compatible(input, child_kind) || child_kind != ValueKind::Record {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                    ValueKind::Record
                }
                PlanNode::TokenPosition | PlanNode::Position => ValueKind::Record,
                PlanNode::Boundary { .. }
                | PlanNode::LineEnding
                | PlanNode::Indent { .. }
                | PlanNode::Layout { .. }
                | PlanNode::LayoutToken { .. }
                | PlanNode::Whitespace { .. } => ValueKind::Unit,
                PlanNode::Column => ValueKind::Int,
                PlanNode::Peek => ValueKind::Variant,
                PlanNode::Commit => ValueKind::Unit,
                PlanNode::Value { value } => value.kind(),
                PlanNode::Fail { .. } => ValueKind::Any,
                PlanNode::Constant { index } => plan.constants[*index as usize].kind(),
                PlanNode::Then { .. } => ValueKind::Tuple,
                PlanNode::SkipLeft { right, .. } => {
                    infer(plan, right.index().expect("verified"), memo)?
                }
                PlanNode::SkipRight { left, .. } => {
                    infer(plan, left.index().expect("verified"), memo)?
                }
                PlanNode::Choice { alternatives } => {
                    let mut selected = ValueKind::Any;
                    for alternative in alternatives {
                        let current = infer(plan, alternative.index().expect("verified"), memo)?;
                        if selected == ValueKind::Any {
                            selected = current;
                        } else if !compatible(selected, current) {
                            return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                        }
                    }
                    selected
                }
                PlanNode::Attempt { child }
                | PlanNode::Lookahead { child }
                | PlanNode::Cut { child }
                | PlanNode::Label { child, .. }
                | PlanNode::Context { child, .. } => {
                    infer(plan, child.index().expect("verified"), memo)?
                }
                PlanNode::Optional { .. } => ValueKind::Variant,
                PlanNode::NotFollowedBy { .. } => ValueKind::Unit,
                PlanNode::Map { child, callback } => {
                    let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                    let (input, output) = match callback {
                        CallbackRef::Named { input, output, .. }
                        | CallbackRef::OpaqueClosure { input, output, .. } => (*input, *output),
                    };
                    if !compatible(input, child_kind) {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                    output
                }
                PlanNode::Repeat { .. }
                | PlanNode::ManyTill { .. }
                | PlanNode::Separated { .. } => ValueKind::List,
                PlanNode::Chain { term, .. }
                | PlanNode::UnaryOperators { term, .. }
                | PlanNode::TernaryOperators { term, .. } => {
                    infer(plan, term.index().expect("verified"), memo)?
                }
                PlanNode::RecoverDefault { child, value, .. } => {
                    let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                    if !compatible(child_kind, value.kind()) {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                    child_kind
                }
                PlanNode::RecoverBlock { child, value, .. } => {
                    let child_kind = infer(plan, child.index().expect("verified"), memo)?;
                    if !compatible(child_kind, value.kind()) {
                        return Err(PlanDiagnostic::verification("parse.plan.type_mismatch"));
                    }
                    child_kind
                }
                PlanNode::Eof => ValueKind::Unit,
                PlanNode::Unknown => ValueKind::Any,
            };
            memo[node] = Some(kind);
            Ok(kind)
        }
        let mut inferred = vec![None; plan.nodes.len()];
        for node in 0..plan.nodes.len() {
            if let Err(mut diagnostic) = infer(plan, node, &mut inferred) {
                diagnostic
                    .context
                    .push(format!("node:{node}:{}", plan.nodes[node].operation_name()).into());
                return Err(diagnostic);
            }
        }
        Ok(())
    }
}

fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: crate::NodeId(0),
        nodes,
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: Default::default(),
    }
}

#[test]
fn every_node_shape_refusal_preserves_original_diagnostic() {
    use crate::{
        BitOrder, Endianness, NodeId, RecoveryStrategy, RuleId, StringLiteralKind, VarintOutput,
    };
    let nodes = vec![
        PlanNode::Unknown,
        PlanNode::RuleRef { rule: RuleId(0) },
        PlanNode::Integer {
            radix: 1,
            output: IntegerOutput::Int,
        },
        PlanNode::ByteRange { min: 2, max: 1 },
        PlanNode::UnicodeClass {
            property: "不明".into(),
            value: "不明".into(),
            ranges: vec![],
        },
        PlanNode::StringLiteral {
            kind: StringLiteralKind::Raw { hashes: 256 },
        },
        PlanNode::Unsigned {
            width: 3,
            endian: Endianness::Little,
        },
        PlanNode::Signed {
            width: 3,
            endian: Endianness::Little,
        },
        PlanNode::UnsignedWide {
            width: 3,
            endian: Endianness::Little,
        },
        PlanNode::BitFields {
            widths: vec![],
            order: BitOrder::MsbFirst,
            require_zero_padding: false,
        },
        PlanNode::BitPattern {
            bytes: vec![255],
            width: 3,
            order: BitOrder::MsbFirst,
        },
        PlanNode::Varint {
            max_bytes: 0,
            output: VarintOutput::Int,
        },
        PlanNode::Magic { bytes: vec![] },
        PlanNode::Crc32 {
            payload_length: 0,
            endian: Endianness::Little,
        },
        PlanNode::LengthPrefixed {
            prefix_width: 3,
            endian: Endianness::Little,
            max_length: 1,
            child: NodeId(1),
        },
        PlanNode::Repeat {
            child: NodeId(1),
            min: 2,
            max: Some(1),
            discard: false,
        },
        PlanNode::RecoverDefault {
            child: NodeId(1),
            until: NodeId(1),
            value: PlanValue::Unit,
            context: vec![],
            strategy: RecoveryStrategy::Delimiter {
                open: "same".into(),
                close: "same".into(),
            },
        },
        PlanNode::Constant { index: 1 },
        PlanNode::Value {
            value: PlanValue::Float(f64::NAN),
        },
        PlanNode::Value {
            value: PlanValue::Opaque {
                identity: "id".into(),
                capability: "missing".into(),
            },
        },
        PlanNode::Map {
            child: NodeId(1),
            callback: CallbackRef::OpaqueClosure {
                identity: "id".into(),
                capability: "missing".into(),
                input: ValueKind::Any,
                output: ValueKind::Any,
            },
        },
        PlanNode::Chain {
            term: NodeId(1),
            operator: NodeId(1),
            associativity: crate::ChainAssociativity::Left,
        },
        PlanNode::Then {
            left: NodeId(999),
            right: NodeId(1),
        },
        PlanNode::Then {
            left: NodeId(0),
            right: NodeId(1),
        },
    ];
    let limits = VerifyLimits::default();
    for node in nodes {
        let p = plan(vec![node, PlanNode::Eof]);
        let expected = before::verify_impl(&p, &limits, false);
        assert!(expected.is_err(), "{}", p.nodes[0].operation_name());
        assert_eq!(verify_impl(&p, &limits, false), expected);
    }
}

#[test]
fn header_constants_mappings_limits_graph_types_and_priority_match_original() {
    use crate::{NodeId, NodeSource};
    let base = plan(vec![PlanNode::Eof]);
    let mut cases = vec![base.clone(), plan(vec![])];
    for which in 0..8 {
        let mut p = base.clone();
        match which {
            0 => {
                p.version = 0;
                p.nodes[0] = PlanNode::Unknown;
            }
            1 => p.root = NodeId(99),
            2 => p.constants.push(PlanValue::Float(f64::INFINITY)),
            3 => p.source_map.push(NodeSource {
                node: NodeId(99),
                source_id: "s".into(),
                start: 0,
                end: 1,
            }),
            4 => p.source_map.push(NodeSource {
                node: NodeId(0),
                source_id: "s".into(),
                start: 2,
                end: 1,
            }),
            5 => {
                let m = NodeSource {
                    node: NodeId(0),
                    source_id: "s".into(),
                    start: 0,
                    end: 1,
                };
                p.source_map.extend([m.clone(), m]);
            }
            6 => {
                p.declared_limits = Some(PlanResourceLimits {
                    max_steps: Some(0),
                    ..Default::default()
                })
            }
            7 => p.nodes.push(PlanNode::Optional { child: NodeId(0) }),
            _ => unreachable!(),
        }
        cases.push(p);
    }
    for p in &cases {
        for allow in [false, true] {
            for which in 0..8 {
                let mut l = VerifyLimits::default();
                match which {
                    0 => {}
                    1 => l.max_nodes = 0,
                    2 => l.max_constants = 0,
                    3 => l.max_constant_bytes = 0,
                    4 => l.max_source_mappings = 0,
                    5 => l.max_edges = 0,
                    6 => l.max_depth = 0,
                    7 => {
                        l.capabilities.insert("missing".into());
                    }
                    _ => unreachable!(),
                }
                assert_eq!(verify_impl(p, &l, allow), before::verify_impl(p, &l, allow));
            }
        }
    }
}
