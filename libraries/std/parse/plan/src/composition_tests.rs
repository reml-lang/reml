use crate::*;
use std::collections::BTreeMap;

mod before {
    use super::*;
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
            | PlanNode::Identifier
            | PlanNode::LineComment { .. }
            | PlanNode::BlockComment { .. }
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
                    max_context_depth: minimum_option(
                        left.max_context_depth,
                        right.max_context_depth,
                    ),
                    max_recovery_scan: minimum_option(
                        left.max_recovery_scan,
                        right.max_recovery_scan,
                    ),
                })
            }
        }
    }

    pub fn compose_unary(
        mut child: ParserPlan,
        build: impl FnOnce(NodeId) -> PlanNode,
    ) -> ParserPlan {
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
        for mut plan in plans {
            let node_offset = output.nodes.len() as u32;
            let constant_offset = output.constants.len() as u32;
            roots.push(shifted_id(plan.root, node_offset));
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
                merge_declared_limits(output.declared_limits, plan.declared_limits);
            for (key, value) in plan.metadata {
                output.metadata.entry(key).or_insert(value);
            }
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
}

fn plan(nodes: Vec<PlanNode>, root: u32) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(root),
        nodes,
        constants: vec![PlanValue::Int(7)],
        source_map: vec![NodeSource {
            node: NodeId(root),
            source_id: "入力".into(),
            start: 2,
            end: 9,
        }],
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
}

fn merge(roots: Vec<NodeId>) -> PlanNode {
    PlanNode::Choice {
        alternatives: roots,
    }
}

#[test]
fn relocated_children_constants_sources_and_limits_match_original_bytes() {
    let nodes = serde_json::from_str::<Vec<PlanNode>>(
        r#"[
        {"op":"constant","index":0},
        {"op":"then","left":0,"right":1},
        {"op":"skip_left","left":0,"right":1},
        {"op":"skip_right","left":0,"right":1},
        {"op":"many_till","item":0,"end":1},
        {"op":"chain","term":0,"operator":1,"associativity":"left"},
        {"op":"choice","alternatives":[0,1]},
        {"op":"attempt","child":0},
        {"op":"optional","child":0},
        {"op":"lookahead","child":0},
        {"op":"cut","child":0},
        {"op":"till","end":0},
        {"op":"sync_to","sync":0},
        {"op":"recover_default","child":0,"until":1,"value":{"kind":"unit"},"context":[]},
        {"op":"recover_block","child":0,"open":1,"close":2,"context":[],"value":{"kind":"unit"}},
        {"op":"rule_ref","rule":6},
        {"op":"eof"},
        {"op":"unknown"}
    ]"#,
    )
    .expect("旧plan形式");
    let mut left = plan(nodes.clone(), 0);
    left.declared_limits = Some(PlanResourceLimits {
        max_steps: Some(3),
        max_input_bytes: Some(20),
        ..Default::default()
    });
    left.metadata.insert("same".into(), "first".into());
    let mut right = plan(nodes, 7);
    right.declared_limits = Some(PlanResourceLimits {
        max_steps: Some(9),
        max_call_depth: Some(2),
        ..Default::default()
    });
    right.metadata.insert("same".into(), "second".into());
    right.metadata.insert("other".into(), "retained".into());
    let plans = vec![left, right];
    let expected = before::compose_nary(plans.clone(), merge);
    let actual = compose_nary(plans, merge);
    assert_eq!(actual, expected);
    assert_eq!(
        canonical_plan_bytes(&actual).unwrap(),
        canonical_plan_bytes(&expected).unwrap()
    );
    assert_eq!(
        plan_cache_identity(&actual).unwrap(),
        plan_cache_identity(&expected).unwrap()
    );
    assert_eq!(actual.metadata["same"], "first");
    assert_eq!(actual.declared_limits.unwrap().max_steps, Some(3));
}

#[test]
fn empty_unary_binary_and_builder_order_match_original() {
    use std::cell::Cell;
    let calls = Cell::new(0);
    let empty = compose_nary(vec![], |roots| {
        calls.set(calls.get() + 1);
        assert!(roots.is_empty());
        merge(roots)
    });
    assert_eq!(calls.get(), 1);
    assert_eq!(empty, before::compose_nary(vec![], merge));
    let p = plan(vec![PlanNode::Eof], 0);
    assert_eq!(
        compose_unary(p.clone(), |child| PlanNode::Optional { child }),
        before::compose_unary(p.clone(), |child| PlanNode::Optional { child })
    );
    assert_eq!(
        compose_binary(p.clone(), p.clone(), |left, right| PlanNode::Then {
            left,
            right
        }),
        before::compose_binary(p.clone(), p, |left, right| PlanNode::Then { left, right })
    );
}

#[test]
fn malformed_saturating_ids_and_resource_presence_match_original() {
    let p = plan(
        vec![
            PlanNode::Constant { index: u32::MAX },
            PlanNode::Then {
                left: NodeId(u32::MAX),
                right: NodeId(u32::MAX),
            },
        ],
        u32::MAX,
    );
    let combinations = [
        None,
        Some(PlanResourceLimits::default()),
        Some(PlanResourceLimits {
            max_steps: Some(0),
            max_repeat_items: Some(0),
            ..Default::default()
        }),
    ];
    for left in &combinations {
        for right in &combinations {
            let mut a = p.clone();
            a.declared_limits = left.clone();
            let mut b = p.clone();
            b.declared_limits = right.clone();
            let expected = before::compose_binary(a.clone(), b.clone(), |left, right| {
                PlanNode::Then { left, right }
            });
            let actual = compose_binary(a, b, |left, right| PlanNode::Then { left, right });
            assert_eq!(actual, expected);
            assert_eq!(
                verify(&actual, &VerifyLimits::default()),
                verify(&expected, &VerifyLimits::default())
            );
        }
    }
}
