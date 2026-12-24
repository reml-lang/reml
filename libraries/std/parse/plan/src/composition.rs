//! Consuming composition of plans and relocation of nodes, constants, and source maps.

use crate::{
    NodeId, ParserPlan, ParserRule, PlanNode, PlanResourceLimits, RuleId, RuleParserPlan,
    ValueKind, PLAN_FORMAT_VERSION,
};
use std::collections::BTreeMap;

fn shifted_id(id: NodeId, offset: u32) -> NodeId {
    NodeId(id.0.saturating_add(offset))
}

fn shift_node(node: &mut PlanNode, node_offset: u32, constant_offset: u32) {
    let shift = |id: &mut NodeId| *id = shifted_id(*id, node_offset);
    match node {
        PlanNode::Constant { index } => *index = index.saturating_add(constant_offset),
        PlanNode::Then { left, right }
        | PlanNode::SkipLeft { left, right }
        | PlanNode::SkipRight { left, right } => {
            shift(left);
            shift(right);
        }
        PlanNode::ManyTill { item, end } => {
            shift(item);
            shift(end);
        }
        PlanNode::Chain { term, operator, .. } => {
            shift(term);
            shift(operator);
        }
        PlanNode::UnaryOperators {
            term,
            prefix,
            postfix,
        } => {
            shift(term);
            prefix.iter_mut().chain(postfix).for_each(shift);
        }
        PlanNode::TernaryOperators {
            term,
            head,
            branches,
        } => {
            shift(term);
            shift(head);
            for branch in branches {
                shift(&mut branch.middle);
                shift(&mut branch.build);
            }
        }
        PlanNode::Choice { alternatives } => alternatives.iter_mut().for_each(shift),
        PlanNode::Attempt { child }
        | PlanNode::Optional { child }
        | PlanNode::Lookahead { child }
        | PlanNode::NotFollowedBy { child, .. }
        | PlanNode::Cut { child }
        | PlanNode::Label { child, .. }
        | PlanNode::Context { child, .. }
        | PlanNode::Map { child, .. }
        | PlanNode::TokenDecode { child, .. }
        | PlanNode::Repeat { child, .. }
        | PlanNode::LengthPrefixed { child, .. }
        | PlanNode::Till { end: child }
        | PlanNode::SyncTo { sync: child } => shift(child),
        PlanNode::Separated {
            item, separator, ..
        } => {
            shift(item);
            shift(separator);
        }
        PlanNode::RecoverDefault { child, until, .. } => {
            shift(child);
            shift(until);
        }
        PlanNode::RecoverBlock {
            child, open, close, ..
        } => {
            shift(child);
            shift(open);
            shift(close);
        }
        PlanNode::RuleRef { .. }
        | PlanNode::Literal { .. }
        | PlanNode::NestedDelimited { .. }
        | PlanNode::Identifier
        | PlanNode::LineComment { .. }
        | PlanNode::BlockComment { .. }
        | PlanNode::CaseInsensitiveLiteral { .. }
        | PlanNode::ByteAny
        | PlanNode::ByteLiteral { .. }
        | PlanNode::ByteRange { .. }
        | PlanNode::TakeBytes { .. }
        | PlanNode::Unsigned { .. }
        | PlanNode::Signed { .. }
        | PlanNode::UnsignedWide { .. }
        | PlanNode::BitFields { .. }
        | PlanNode::BitPattern { .. }
        | PlanNode::Varint { .. }
        | PlanNode::ZigZag { .. }
        | PlanNode::Magic { .. }
        | PlanNode::Crc32 { .. }
        | PlanNode::RemainingBytes
        | PlanNode::Integer { .. }
        | PlanNode::Item
        | PlanNode::CharSet { .. }
        | PlanNode::Satisfy { .. }
        | PlanNode::TokenAny
        | PlanNode::TokenKind { .. }
        | PlanNode::TokenLexeme { .. }
        | PlanNode::TokenViewAny
        | PlanNode::TokenViewKind { .. }
        | PlanNode::TokenViewLexeme { .. }
        | PlanNode::TokenPosition
        | PlanNode::Boundary { .. }
        | PlanNode::LineEnding
        | PlanNode::Column
        | PlanNode::Indent { .. }
        | PlanNode::Layout { .. }
        | PlanNode::LayoutToken { .. }
        | PlanNode::Peek
        | PlanNode::Whitespace { .. }
        | PlanNode::TakeText { .. }
        | PlanNode::TakeCodepoints { .. }
        | PlanNode::TakeWhile { .. }
        | PlanNode::Grapheme
        | PlanNode::UnicodeClass { .. }
        | PlanNode::ForbidBidiControls
        | PlanNode::Float
        | PlanNode::IntegerAuto
        | PlanNode::StringLiteral { .. }
        | PlanNode::CharLiteral
        | PlanNode::Position
        | PlanNode::Commit
        | PlanNode::Value { .. }
        | PlanNode::Fail { .. }
        | PlanNode::Eof
        | PlanNode::Unknown => {}
    }
}

fn minimum_option<T: Ord + Copy>(left: Option<T>, right: Option<T>) -> Option<T> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

fn merge_declared_limits(
    left: Option<PlanResourceLimits>,
    right: Option<PlanResourceLimits>,
) -> Option<PlanResourceLimits> {
    match (left, right) {
        (None, None) => None,
        (left, right) => {
            let left = left.unwrap_or_default();
            let right = right.unwrap_or_default();
            Some(PlanResourceLimits {
                max_input_bytes: minimum_option(left.max_input_bytes, right.max_input_bytes),
                max_steps: minimum_option(left.max_steps, right.max_steps),
                max_call_depth: minimum_option(left.max_call_depth, right.max_call_depth),
                max_diagnostics: minimum_option(left.max_diagnostics, right.max_diagnostics),
                max_repeat_items: minimum_option(left.max_repeat_items, right.max_repeat_items),
                max_expected_items: minimum_option(
                    left.max_expected_items,
                    right.max_expected_items,
                ),
                max_context_depth: minimum_option(left.max_context_depth, right.max_context_depth),
                max_recovery_scan: minimum_option(left.max_recovery_scan, right.max_recovery_scan),
            })
        }
    }
}

// Only the destination owns the buffers, limits, and metadata. Each child plan is consumed once.
fn append_plan(output: &mut ParserPlan, mut plan: ParserPlan) -> NodeId {
    let node_offset = output.nodes.len() as u32;
    let constant_offset = output.constants.len() as u32;
    let root = shifted_id(plan.root, node_offset);
    for node in &mut plan.nodes {
        shift_node(node, node_offset, constant_offset);
    }
    for source in &mut plan.source_map {
        source.node = shifted_id(source.node, node_offset);
    }
    output.nodes.extend(plan.nodes);
    output.constants.extend(plan.constants);
    output.source_map.extend(plan.source_map);
    output.declared_limits =
        merge_declared_limits(output.declared_limits.take(), plan.declared_limits);
    for (key, value) in plan.metadata {
        output.metadata.entry(key).or_insert(value);
    }
    root
}

pub fn compose_unary(mut child: ParserPlan, build: impl FnOnce(NodeId) -> PlanNode) -> ParserPlan {
    let root = NodeId(child.nodes.len() as u32);
    child.nodes.push(build(child.root));
    child.root = root;
    child
}

pub fn compose_nary(
    plans: Vec<ParserPlan>,
    build: impl FnOnce(Vec<NodeId>) -> PlanNode,
) -> ParserPlan {
    let mut output = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes: Vec::new(),
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    };
    let mut roots = Vec::with_capacity(plans.len());
    for plan in plans {
        roots.push(append_plan(&mut output, plan));
    }
    output.root = NodeId(output.nodes.len() as u32);
    output.nodes.push(build(roots));
    output
}

pub fn compose_binary(
    left: ParserPlan,
    right: ParserPlan,
    build: impl FnOnce(NodeId, NodeId) -> PlanNode,
) -> ParserPlan {
    compose_nary(vec![left, right], |roots| build(roots[0], roots[1]))
}

impl ParserPlan {
    /// Requires end of input after the root succeeds, preserving the root's value.
    pub fn require_eof(&mut self) {
        self.root = append_eof_check(&mut self.nodes, self.root);
    }
}

impl RuleParserPlan {
    /// Requires end of input after the entry rule, without changing recursive calls to it.
    pub fn require_eof(&mut self) {
        let reference = NodeId(self.plan.nodes.len() as u32);
        self.plan.nodes.push(PlanNode::RuleRef {
            rule: self.entry_rule,
        });
        let root = append_eof_check(&mut self.plan.nodes, reference);
        let entry = RuleId(
            self.rules
                .iter()
                .map(|rule| rule.id.0)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
        );
        self.rules.push(ParserRule {
            id: entry,
            name: "@require_eof".into(),
            input_kind: self.input_kind,
            root: Some(root),
            output: ValueKind::Any,
            callback: None,
        });
        self.entry_rule = entry;
    }
}

fn append_eof_check(nodes: &mut Vec<PlanNode>, body: NodeId) -> NodeId {
    let eof = NodeId(nodes.len() as u32);
    nodes.push(PlanNode::Eof);
    let root = NodeId(nodes.len() as u32);
    nodes.push(PlanNode::SkipRight {
        left: body,
        right: eof,
    });
    root
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod tests;
