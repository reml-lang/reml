//! Non-executing grammar analysis for `ParserPlan`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{CallbackRef, NodeId, NodeSource, ParserPlan, PlanNode};

pub const GRAMMAR_ANALYSIS_SCHEMA: &str = "reml.std-parse-grammar-analysis/1";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisTruth {
    Yes,
    No,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "domain", rename_all = "snake_case")]
pub enum FirstAtom {
    TextLiteral { text: String },
    AnyText,
    Byte { byte: u8 },
    ByteRange { min: u8, max: u8 },
    AnyByte,
    TokenKind { kind: u32 },
    TokenLexeme { text: String },
    AnyToken,
    Eof,
    Unknown { reason: String },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct NodeAnalysis {
    pub node_id: NodeId,
    pub rule_id: String,
    pub operation: String,
    pub nullable: AnalysisTruth,
    pub consumes_at_least_one: AnalysisTruth,
    pub can_succeed: AnalysisTruth,
    pub first: Vec<FirstAtom>,
    pub unknown_reasons: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisSeverity {
    Error,
    Warning,
    PerformanceWarning,
    Information,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AnalysisFinding {
    pub code: String,
    pub severity: AnalysisSeverity,
    pub node_id: NodeId,
    pub rule_id: String,
    pub related_rule_ids: Vec<String>,
    pub source: Option<NodeSource>,
    pub detail: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ChoiceAnalysis {
    pub node_id: NodeId,
    pub rule_id: String,
    pub predictive_candidate: AnalysisTruth,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct GrammarAnalysisReport {
    pub schema: String,
    pub root_rule_id: String,
    pub nodes: Vec<NodeAnalysis>,
    pub choices: Vec<ChoiceAnalysis>,
    pub findings: Vec<AnalysisFinding>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct AnalysisLimits {
    pub max_nodes: usize,
    pub max_edges: usize,
    pub max_first_atoms: usize,
    pub max_findings: usize,
    pub max_cycle_path: usize,
}

impl Default for AnalysisLimits {
    fn default() -> Self {
        Self {
            max_nodes: 100_000,
            max_edges: 500_000,
            max_first_atoms: 4_096,
            max_findings: 10_000,
            max_cycle_path: 1_024,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalysisError {
    pub code: &'static str,
}

#[derive(Clone)]
struct Facts {
    nullable: AnalysisTruth,
    consumes: AnalysisTruth,
    can_succeed: AnalysisTruth,
    first: BTreeSet<FirstAtom>,
    reasons: BTreeSet<String>,
}

impl Facts {
    fn known(nullable: AnalysisTruth, consumes: AnalysisTruth) -> Self {
        Self {
            nullable,
            consumes,
            can_succeed: AnalysisTruth::Yes,
            first: BTreeSet::new(),
            reasons: BTreeSet::new(),
        }
    }

    fn unknown(reason: &str) -> Self {
        let mut facts = Self::known(AnalysisTruth::Unknown, AnalysisTruth::Unknown);
        facts.can_succeed = AnalysisTruth::Unknown;
        facts.reasons.insert(reason.into());
        facts.first.insert(FirstAtom::Unknown {
            reason: reason.into(),
        });
        facts
    }
}

pub fn analyze_grammar(
    plan: &ParserPlan,
    limits: AnalysisLimits,
) -> Result<GrammarAnalysisReport, AnalysisError> {
    if plan.nodes.len() > limits.max_nodes {
        return Err(AnalysisError {
            code: "parse.analysis.resource.node_limit",
        });
    }
    let edge_count = plan
        .nodes
        .iter()
        .try_fold(0usize, |count, node| {
            count.checked_add(node.children().len())
        })
        .ok_or(AnalysisError {
            code: "parse.analysis.resource.edge_limit",
        })?;
    if edge_count > limits.max_edges {
        return Err(AnalysisError {
            code: "parse.analysis.resource.edge_limit",
        });
    }
    if plan
        .root
        .index()
        .is_none_or(|root| root >= plan.nodes.len())
    {
        return Err(AnalysisError {
            code: "parse.analysis.invalid_root",
        });
    }
    for child in plan.nodes.iter().flat_map(PlanNode::children) {
        if child.index().is_none_or(|index| index >= plan.nodes.len()) {
            return Err(AnalysisError {
                code: "parse.analysis.invalid_node_reference",
            });
        }
    }

    let source_map = plan
        .source_map
        .iter()
        .map(|source| (source.node, source.clone()))
        .collect::<BTreeMap<_, _>>();
    let cycles = find_cycles(plan, limits.max_cycle_path)?;
    let mut memo = vec![None; plan.nodes.len()];
    let mut visiting = BTreeSet::new();
    let mut nodes = Vec::with_capacity(plan.nodes.len());
    for index in 0..plan.nodes.len() {
        let facts = infer(
            plan,
            index,
            &mut memo,
            &mut visiting,
            limits.max_first_atoms,
        )?;
        nodes.push(NodeAnalysis {
            node_id: NodeId(index as u32),
            rule_id: rule_id(plan, NodeId(index as u32)),
            operation: plan.nodes[index].operation_name().into(),
            nullable: facts.nullable,
            consumes_at_least_one: facts.consumes,
            can_succeed: facts.can_succeed,
            first: facts.first.into_iter().collect(),
            unknown_reasons: facts.reasons.into_iter().collect(),
        });
    }

    let mut findings = Vec::new();
    for cycle in cycles {
        let node = cycle[0];
        push_finding(
            &mut findings,
            limits,
            finding(
                plan,
                &source_map,
                node,
                "parse.analysis.invalid_cycle",
                AnalysisSeverity::Error,
                cycle
                    .iter()
                    .skip(1)
                    .map(|node| rule_id(plan, *node))
                    .collect(),
                cycle
                    .iter()
                    .map(|node| rule_id(plan, *node))
                    .collect::<Vec<_>>()
                    .join(" -> "),
            ),
        )?;
    }
    let mut choices = Vec::new();
    for (index, node) in plan.nodes.iter().enumerate() {
        let node_id = NodeId(index as u32);
        match node {
            PlanNode::Repeat { child, max, .. }
                if max.is_none() && nodes[child.0 as usize].nullable == AnalysisTruth::Yes =>
            {
                push_finding(
                    &mut findings,
                    limits,
                    finding(
                        plan,
                        &source_map,
                        node_id,
                        "parse.analysis.nullable_repeat",
                        AnalysisSeverity::Error,
                        vec![rule_id(plan, *child)],
                        "unbounded repeat child is definitely nullable".into(),
                    ),
                )?;
            }
            PlanNode::Attempt { child } if plan.nodes[child.0 as usize].children().len() > 1 => {
                push_finding(
                    &mut findings,
                    limits,
                    finding(
                        plan,
                        &source_map,
                        node_id,
                        "parse.analysis.attempt_hotspot",
                        AnalysisSeverity::PerformanceWarning,
                        vec![rule_id(plan, *child)],
                        "attempt wraps a composite parser".into(),
                    ),
                )?;
            }
            PlanNode::Choice { alternatives } => choices.push(analyze_choice(
                plan,
                node_id,
                alternatives,
                &nodes,
                &source_map,
                limits,
                &mut findings,
            )?),
            _ => {}
        }
    }
    for node in &nodes {
        for reason in &node.unknown_reasons {
            push_finding(
                &mut findings,
                limits,
                finding(
                    plan,
                    &source_map,
                    node.node_id,
                    "parse.analysis.unknown",
                    AnalysisSeverity::Information,
                    Vec::new(),
                    reason.clone(),
                ),
            )?;
        }
    }
    findings.sort_by(|left, right| {
        (left.severity, left.node_id, left.code.as_str()).cmp(&(
            right.severity,
            right.node_id,
            right.code.as_str(),
        ))
    });
    findings.dedup_by(|left, right| {
        left.code == right.code && left.rule_id == right.rule_id && left.detail == right.detail
    });
    Ok(GrammarAnalysisReport {
        schema: GRAMMAR_ANALYSIS_SCHEMA.into(),
        root_rule_id: rule_id(plan, plan.root),
        nodes,
        choices,
        findings,
    })
}

fn infer(
    plan: &ParserPlan,
    index: usize,
    memo: &mut [Option<Facts>],
    visiting: &mut BTreeSet<usize>,
    max_first_atoms: usize,
) -> Result<Facts, AnalysisError> {
    if let Some(facts) = &memo[index] {
        return Ok(facts.clone());
    }
    if !visiting.insert(index) {
        return Ok(Facts::unknown("parse.analysis.cycle"));
    }
    let child = |id: NodeId,
                 memo: &mut [Option<Facts>],
                 visiting: &mut BTreeSet<usize>|
     -> Result<Facts, AnalysisError> {
        infer(plan, id.0 as usize, memo, visiting, max_first_atoms)
    };
    let facts = match &plan.nodes[index] {
        PlanNode::Literal { text } | PlanNode::CaseInsensitiveLiteral { text } => {
            literal_facts(text, FirstAtom::TextLiteral { text: text.clone() })
        }
        PlanNode::NestedDelimited { open, .. } => {
            literal_facts(open, FirstAtom::TextLiteral { text: open.clone() })
        }
        PlanNode::Identifier => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::AnyText,
        ),
        PlanNode::LineComment { prefix } => {
            literal_facts(prefix, FirstAtom::TextLiteral { text: prefix.clone() })
        }
        PlanNode::BlockComment { open, .. } => {
            literal_facts(open, FirstAtom::TextLiteral { text: open.clone() })
        }
        PlanNode::ByteAny => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::AnyByte,
        ),
        PlanNode::ByteLiteral { byte } => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::Byte { byte: *byte },
        ),
        PlanNode::ByteRange { min, max } => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::ByteRange {
                min: *min,
                max: *max,
            },
        ),
        PlanNode::TakeBytes { length } => length_facts(*length, FirstAtom::AnyByte),
        PlanNode::TakeText { bytes } => length_facts(*bytes, FirstAtom::AnyText),
        PlanNode::Unsigned { width, .. }
        | PlanNode::Signed { width, .. }
        | PlanNode::UnsignedWide { width, .. } => {
            length_facts(u32::from(*width), FirstAtom::AnyByte)
        }
        PlanNode::BitFields { widths, .. } => length_facts(
            widths
                .iter()
                .map(|width| u32::from(*width))
                .sum::<u32>()
                .div_ceil(8),
            FirstAtom::AnyByte,
        ),
        PlanNode::BitPattern { width, .. } => {
            length_facts(u32::from(*width).div_ceil(8), FirstAtom::AnyByte)
        }
        PlanNode::Varint { .. } | PlanNode::ZigZag { .. } => length_facts(1, FirstAtom::AnyByte),
        PlanNode::Magic { bytes } => length_facts(
            u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            FirstAtom::AnyByte,
        ),
        PlanNode::Crc32 { payload_length, .. } => {
            length_facts(payload_length.saturating_add(4), FirstAtom::AnyByte)
        }
        PlanNode::RemainingBytes => first(
            Facts::known(AnalysisTruth::Yes, AnalysisTruth::No),
            FirstAtom::AnyByte,
        ),
        PlanNode::TokenAny | PlanNode::TokenViewAny => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::AnyToken,
        ),
        PlanNode::TokenKind { kind } | PlanNode::TokenViewKind { kind } => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::TokenKind { kind: *kind },
        ),
        PlanNode::TokenLexeme { text } | PlanNode::TokenViewLexeme { text } => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::TokenLexeme { text: text.clone() },
        ),
        PlanNode::TokenPosition
        | PlanNode::Position
        | PlanNode::Column
        | PlanNode::Peek
        | PlanNode::Commit
        | PlanNode::Value { .. }
        | PlanNode::Constant { .. }
        | PlanNode::Eof
        | PlanNode::Boundary { .. }
        | PlanNode::Indent { .. } => Facts::known(AnalysisTruth::Yes, AnalysisTruth::No),
        PlanNode::Fail { .. } => {
            let mut facts = Facts::known(AnalysisTruth::No, AnalysisTruth::No);
            facts.can_succeed = AnalysisTruth::No;
            facts
        }
        PlanNode::Item
        | PlanNode::Integer { .. }
        | PlanNode::CharSet { .. }
        | PlanNode::LineEnding
        | PlanNode::Whitespace { min: 1.., .. }
        | PlanNode::TakeCodepoints { count: 1.. }
        | PlanNode::Grapheme
        | PlanNode::UnicodeClass { .. }
        | PlanNode::ForbidBidiControls
        | PlanNode::Float
        | PlanNode::IntegerAuto
        | PlanNode::StringLiteral { .. }
        | PlanNode::CharLiteral => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::AnyText,
        ),
        PlanNode::Whitespace { min: 0, .. } | PlanNode::TakeCodepoints { count: 0 } => first(
            Facts::known(AnalysisTruth::Yes, AnalysisTruth::No),
            FirstAtom::AnyText,
        ),
        PlanNode::Satisfy { callback, .. } => predicate_facts(
            callback,
            AnalysisTruth::No,
            AnalysisTruth::Yes,
            AnalysisTruth::Unknown,
        ),
        PlanNode::TakeWhile { callback, min } => {
            if *min == 0 {
                predicate_facts(
                    callback,
                    AnalysisTruth::Yes,
                    AnalysisTruth::No,
                    AnalysisTruth::Yes,
                )
            } else {
                predicate_facts(
                    callback,
                    AnalysisTruth::No,
                    AnalysisTruth::Yes,
                    AnalysisTruth::Unknown,
                )
            }
        }
        PlanNode::Then { left, right }
        | PlanNode::SkipLeft { left, right }
        | PlanNode::SkipRight { left, right } => sequence(
            child(*left, memo, visiting)?,
            child(*right, memo, visiting)?,
        ),
        PlanNode::Choice { alternatives } => {
            let mut values = Vec::new();
            for alternative in alternatives {
                values.push(child(*alternative, memo, visiting)?);
            }
            choice(values)
        }
        PlanNode::Attempt { child: id }
        | PlanNode::Cut { child: id }
        | PlanNode::Label { child: id, .. }
        | PlanNode::Context { child: id, .. } => child(*id, memo, visiting)?,
        PlanNode::Map {
            child: id,
            callback,
        }
        | PlanNode::TokenDecode {
            child: id,
            callback,
        } => {
            let mut value = child(*id, memo, visiting)?;
            let reason = match callback {
                CallbackRef::Named { .. } => "parse.analysis.dynamic_callback",
                CallbackRef::OpaqueClosure { .. } => "parse.analysis.opaque_callback",
            };
            value.reasons.insert(reason.into());
            value.first.insert(FirstAtom::Unknown {
                reason: reason.into(),
            });
            if value.can_succeed != AnalysisTruth::No {
                value.can_succeed = AnalysisTruth::Unknown;
                value.nullable = if value.nullable == AnalysisTruth::No {
                    AnalysisTruth::No
                } else {
                    AnalysisTruth::Unknown
                };
            }
            value
        }
        PlanNode::Optional { child: id } => {
            let mut value = child(*id, memo, visiting)?;
            value.nullable = AnalysisTruth::Yes;
            value.consumes = AnalysisTruth::No;
            value.can_succeed = AnalysisTruth::Yes;
            value
        }
        PlanNode::Lookahead { child: id } => {
            let mut value = child(*id, memo, visiting)?;
            value.nullable = value.can_succeed;
            value.consumes = AnalysisTruth::No;
            value
        }
        PlanNode::NotFollowedBy { .. } => {
            let mut facts = Facts::known(AnalysisTruth::Unknown, AnalysisTruth::No);
            facts.can_succeed = AnalysisTruth::Unknown;
            facts
        }
        PlanNode::Repeat { child: id, min, .. } => {
            let mut value = child(*id, memo, visiting)?;
            if *min == 0 {
                value.nullable = AnalysisTruth::Yes;
                value.consumes = AnalysisTruth::No;
                value.can_succeed = AnalysisTruth::Yes;
            }
            value
        }
        PlanNode::Separated { item, min, .. } => {
            let mut value = child(*item, memo, visiting)?;
            if *min == 0 {
                value.nullable = AnalysisTruth::Yes;
                value.consumes = AnalysisTruth::No;
                value.can_succeed = AnalysisTruth::Yes;
            }
            value
        }
        PlanNode::ManyTill { item, end } => choice(vec![
            child(*end, memo, visiting)?,
            child(*item, memo, visiting)?,
        ]),
        PlanNode::Chain { term, .. } => child(*term, memo, visiting)?,
        PlanNode::TernaryOperators { term, head, .. } => {
            let mut operand = child(*term, memo, visiting)?;
            if operand.nullable != AnalysisTruth::No {
                let facts = child(*head, memo, visiting)?;
                operand.first.extend(facts.first);
                operand.reasons.extend(facts.reasons);
            }
            operand
        }
        PlanNode::UnaryOperators {
            term,
            prefix,
            postfix,
        } => {
            let mut operand = child(*term, memo, visiting)?;
            let can_start_with_postfix = operand.nullable != AnalysisTruth::No;
            for operator in prefix
                .iter()
                .chain(postfix.iter().filter(|_| can_start_with_postfix))
            {
                let facts = child(*operator, memo, visiting)?;
                operand.first.extend(facts.first);
                operand.reasons.extend(facts.reasons);
            }
            operand
        }
        PlanNode::LengthPrefixed { .. } => first(
            Facts::known(AnalysisTruth::No, AnalysisTruth::Yes),
            FirstAtom::AnyByte,
        ),
        PlanNode::RecoverDefault { child: id, .. } | PlanNode::RecoverBlock { child: id, .. } => {
            let mut value = child(*id, memo, visiting)?;
            value
                .reasons
                .insert("parse.analysis.recovery_success_unknown".into());
            value.nullable = AnalysisTruth::Unknown;
            value.consumes = AnalysisTruth::Unknown;
            value.can_succeed = AnalysisTruth::Unknown;
            value
        }
        PlanNode::RuleRef { .. }
        | PlanNode::Till { .. }
        | PlanNode::SyncTo { .. }
        | PlanNode::Layout { .. }
        | PlanNode::LayoutToken { .. }
        | PlanNode::Unknown => Facts::unknown("parse.analysis.unsupported_node"),
    };
    if facts.first.len() > max_first_atoms {
        return Err(AnalysisError {
            code: "parse.analysis.resource.first_atom_limit",
        });
    }
    visiting.remove(&index);
    memo[index] = Some(facts.clone());
    Ok(facts)
}

fn literal_facts(text: &str, atom: FirstAtom) -> Facts {
    if text.is_empty() {
        Facts::known(AnalysisTruth::Yes, AnalysisTruth::No)
    } else {
        first(Facts::known(AnalysisTruth::No, AnalysisTruth::Yes), atom)
    }
}
fn length_facts(length: u32, atom: FirstAtom) -> Facts {
    if length == 0 {
        Facts::known(AnalysisTruth::Yes, AnalysisTruth::No)
    } else {
        first(Facts::known(AnalysisTruth::No, AnalysisTruth::Yes), atom)
    }
}
fn first(mut facts: Facts, atom: FirstAtom) -> Facts {
    facts.first.insert(atom);
    facts
}
fn predicate_facts(
    callback: &CallbackRef,
    nullable: AnalysisTruth,
    consumes: AnalysisTruth,
    can_succeed: AnalysisTruth,
) -> Facts {
    let reason = match callback {
        CallbackRef::Named { .. } => "parse.analysis.dynamic_callback",
        CallbackRef::OpaqueClosure { .. } => "parse.analysis.opaque_callback",
    };
    let mut facts = Facts::known(nullable, consumes);
    facts.can_succeed = can_succeed;
    facts.reasons.insert(reason.into());
    facts.first.insert(FirstAtom::Unknown {
        reason: reason.into(),
    });
    facts
}

fn sequence(left: Facts, right: Facts) -> Facts {
    let nullable = and(left.nullable, right.nullable);
    let consumes = if left.consumes == AnalysisTruth::Yes
        || (left.nullable == AnalysisTruth::Yes && right.consumes == AnalysisTruth::Yes)
    {
        AnalysisTruth::Yes
    } else if left.consumes == AnalysisTruth::No && right.consumes == AnalysisTruth::No {
        AnalysisTruth::No
    } else {
        AnalysisTruth::Unknown
    };
    let can_succeed =
        if left.can_succeed == AnalysisTruth::No || right.can_succeed == AnalysisTruth::No {
            AnalysisTruth::No
        } else if (left.nullable == AnalysisTruth::Yes && right.can_succeed == AnalysisTruth::Yes)
            || (right.nullable == AnalysisTruth::Yes && left.can_succeed == AnalysisTruth::Yes)
        {
            AnalysisTruth::Yes
        } else {
            AnalysisTruth::Unknown
        };
    let mut first = left.first;
    if left.nullable != AnalysisTruth::No {
        first.extend(right.first);
    }
    let mut reasons = left.reasons;
    reasons.extend(right.reasons);
    Facts {
        nullable,
        consumes,
        can_succeed,
        first,
        reasons,
    }
}

fn choice(values: Vec<Facts>) -> Facts {
    let nullable = if values
        .iter()
        .any(|value| value.nullable == AnalysisTruth::Yes)
    {
        AnalysisTruth::Yes
    } else if values
        .iter()
        .all(|value| value.nullable == AnalysisTruth::No)
    {
        AnalysisTruth::No
    } else {
        AnalysisTruth::Unknown
    };
    let consumes = if values
        .iter()
        .all(|value| value.consumes == AnalysisTruth::Yes)
    {
        AnalysisTruth::Yes
    } else if values
        .iter()
        .any(|value| value.consumes == AnalysisTruth::No)
    {
        AnalysisTruth::No
    } else {
        AnalysisTruth::Unknown
    };
    let can_succeed = if values
        .iter()
        .any(|value| value.can_succeed == AnalysisTruth::Yes)
    {
        AnalysisTruth::Yes
    } else if values
        .iter()
        .all(|value| value.can_succeed == AnalysisTruth::No)
    {
        AnalysisTruth::No
    } else {
        AnalysisTruth::Unknown
    };
    let mut first = BTreeSet::new();
    let mut reasons = BTreeSet::new();
    for value in values {
        first.extend(value.first);
        reasons.extend(value.reasons);
    }
    Facts {
        nullable,
        consumes,
        can_succeed,
        first,
        reasons,
    }
}

fn and(left: AnalysisTruth, right: AnalysisTruth) -> AnalysisTruth {
    match (left, right) {
        (AnalysisTruth::No, _) | (_, AnalysisTruth::No) => AnalysisTruth::No,
        (AnalysisTruth::Yes, AnalysisTruth::Yes) => AnalysisTruth::Yes,
        _ => AnalysisTruth::Unknown,
    }
}

fn analyze_choice(
    plan: &ParserPlan,
    node_id: NodeId,
    alternatives: &[NodeId],
    nodes: &[NodeAnalysis],
    source_map: &BTreeMap<NodeId, NodeSource>,
    limits: AnalysisLimits,
    findings: &mut Vec<AnalysisFinding>,
) -> Result<ChoiceAnalysis, AnalysisError> {
    let mut predictive = AnalysisTruth::Yes;
    let mut reason = "disjoint_known_first".to_string();
    for (position, left) in alternatives.iter().enumerate() {
        if alternatives[..position].contains(left) {
            predictive = AnalysisTruth::No;
            reason = "duplicate_alternative".into();
            push_finding(
                findings,
                limits,
                finding(
                    plan,
                    source_map,
                    node_id,
                    "parse.analysis.duplicate_alternative",
                    AnalysisSeverity::Warning,
                    vec![rule_id(plan, *left)],
                    format!("alternative {position} duplicates an earlier node"),
                ),
            )?;
        }
        let facts = &nodes[left.0 as usize];
        if facts.nullable == AnalysisTruth::Yes {
            predictive = AnalysisTruth::No;
            reason = "nullable_alternative".into();
        }
        if facts.nullable == AnalysisTruth::Unknown
            || facts
                .first
                .iter()
                .any(|atom| matches!(atom, FirstAtom::Unknown { .. }))
        {
            predictive = AnalysisTruth::Unknown;
            reason = "unknown_first".into();
        }
        for right in alternatives.iter().skip(position + 1) {
            let right_facts = &nodes[right.0 as usize];
            if first_overlap(&facts.first, &right_facts.first) {
                predictive = AnalysisTruth::No;
                reason = "first_overlap".into();
                push_finding(
                    findings,
                    limits,
                    finding(
                        plan,
                        source_map,
                        node_id,
                        "parse.analysis.first_overlap",
                        AnalysisSeverity::Warning,
                        vec![rule_id(plan, *left), rule_id(plan, *right)],
                        "ordered alternatives have overlapping FIRST sets".into(),
                    ),
                )?;
            }
            if let (PlanNode::Literal { text: left_text }, PlanNode::Literal { text: right_text }) =
                (&plan.nodes[left.0 as usize], &plan.nodes[right.0 as usize])
            {
                if common_prefix(left_text, right_text) > 0 {
                    push_finding(
                        findings,
                        limits,
                        finding(
                            plan,
                            source_map,
                            node_id,
                            "parse.analysis.common_prefix",
                            AnalysisSeverity::PerformanceWarning,
                            vec![rule_id(plan, *left), rule_id(plan, *right)],
                            "literal alternatives share a prefix".into(),
                        ),
                    )?;
                }
            }
        }
    }
    Ok(ChoiceAnalysis {
        node_id,
        rule_id: rule_id(plan, node_id),
        predictive_candidate: predictive,
        reason,
    })
}

fn first_overlap(left: &[FirstAtom], right: &[FirstAtom]) -> bool {
    left.iter()
        .any(|left| right.iter().any(|right| atoms_overlap(left, right)))
}
fn atoms_overlap(left: &FirstAtom, right: &FirstAtom) -> bool {
    match (left, right) {
        (FirstAtom::AnyText, FirstAtom::AnyText | FirstAtom::TextLiteral { .. })
        | (FirstAtom::TextLiteral { .. }, FirstAtom::AnyText) => true,
        (FirstAtom::TextLiteral { text: left }, FirstAtom::TextLiteral { text: right }) => {
            left.starts_with(right) || right.starts_with(left)
        }
        (
            FirstAtom::AnyByte,
            FirstAtom::AnyByte | FirstAtom::Byte { .. } | FirstAtom::ByteRange { .. },
        )
        | (FirstAtom::Byte { .. } | FirstAtom::ByteRange { .. }, FirstAtom::AnyByte) => true,
        (FirstAtom::Byte { byte: left }, FirstAtom::Byte { byte: right }) => left == right,
        (FirstAtom::Byte { byte }, FirstAtom::ByteRange { min, max })
        | (FirstAtom::ByteRange { min, max }, FirstAtom::Byte { byte }) => {
            min <= byte && byte <= max
        }
        (
            FirstAtom::ByteRange {
                min: lmin,
                max: lmax,
            },
            FirstAtom::ByteRange {
                min: rmin,
                max: rmax,
            },
        ) => lmin <= rmax && rmin <= lmax,
        (
            FirstAtom::AnyToken,
            FirstAtom::AnyToken | FirstAtom::TokenKind { .. } | FirstAtom::TokenLexeme { .. },
        )
        | (FirstAtom::TokenKind { .. } | FirstAtom::TokenLexeme { .. }, FirstAtom::AnyToken) => {
            true
        }
        (FirstAtom::TokenKind { kind: left }, FirstAtom::TokenKind { kind: right }) => {
            left == right
        }
        (FirstAtom::TokenLexeme { text: left }, FirstAtom::TokenLexeme { text: right }) => {
            left == right
        }
        (FirstAtom::Eof, FirstAtom::Eof) => true,
        _ => false,
    }
}
fn common_prefix(left: &str, right: &str) -> usize {
    left.bytes()
        .zip(right.bytes())
        .take_while(|(left, right)| left == right)
        .count()
}

fn finding(
    plan: &ParserPlan,
    source_map: &BTreeMap<NodeId, NodeSource>,
    node: NodeId,
    code: &str,
    severity: AnalysisSeverity,
    related_rule_ids: Vec<String>,
    detail: String,
) -> AnalysisFinding {
    AnalysisFinding {
        code: code.into(),
        severity,
        node_id: node,
        rule_id: rule_id(plan, node),
        related_rule_ids,
        source: source_map.get(&node).cloned(),
        detail,
    }
}
fn push_finding(
    findings: &mut Vec<AnalysisFinding>,
    limits: AnalysisLimits,
    finding: AnalysisFinding,
) -> Result<(), AnalysisError> {
    if findings.len() >= limits.max_findings {
        return Err(AnalysisError {
            code: "parse.analysis.resource.finding_limit",
        });
    }
    findings.push(finding);
    Ok(())
}
fn rule_id(plan: &ParserPlan, node: NodeId) -> String {
    plan.nodes.get(node.0 as usize).map_or_else(
        || format!("node:{}:invalid", node.0),
        |value| format!("node:{}:{}", node.0, value.operation_name()),
    )
}

fn find_cycles(plan: &ParserPlan, max_path: usize) -> Result<Vec<Vec<NodeId>>, AnalysisError> {
    fn visit(
        plan: &ParserPlan,
        node: NodeId,
        colors: &mut [u8],
        stack: &mut Vec<NodeId>,
        cycles: &mut Vec<Vec<NodeId>>,
        max_path: usize,
    ) -> Result<(), AnalysisError> {
        let index = node.0 as usize;
        colors[index] = 1;
        stack.push(node);
        if stack.len() > max_path {
            return Err(AnalysisError {
                code: "parse.analysis.resource.cycle_path_limit",
            });
        }
        for child in plan.nodes[index].children() {
            let child_index = child.0 as usize;
            if colors[child_index] == 0 {
                visit(plan, child, colors, stack, cycles, max_path)?;
            } else if colors[child_index] == 1 {
                let start = stack
                    .iter()
                    .position(|candidate| *candidate == child)
                    .unwrap_or(0);
                let mut cycle = stack[start..].to_vec();
                cycle.push(child);
                cycles.push(cycle);
            }
        }
        stack.pop();
        colors[index] = 2;
        Ok(())
    }
    let mut colors = vec![0; plan.nodes.len()];
    let mut cycles = Vec::new();
    for index in 0..plan.nodes.len() {
        if colors[index] == 0 {
            visit(
                plan,
                NodeId(index as u32),
                &mut colors,
                &mut Vec::new(),
                &mut cycles,
                max_path,
            )?;
        }
    }
    Ok(cycles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PlanValue, ValueKind, PLAN_FORMAT_VERSION};

    fn plan(nodes: Vec<PlanNode>, root: u32) -> ParserPlan {
        ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(root),
            nodes,
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::new(),
        }
    }

    #[test]
    fn analysis_computes_nullable_first_and_disjoint_predictive_choices() {
        let grammar = plan(
            vec![
                PlanNode::Literal { text: "if".into() },
                PlanNode::Literal { text: "let".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1)],
                },
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
            ],
            2,
        );
        let report = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        assert_eq!(report.schema, GRAMMAR_ANALYSIS_SCHEMA);
        assert_eq!(report.nodes[0].nullable, AnalysisTruth::No);
        assert_eq!(report.nodes[0].consumes_at_least_one, AnalysisTruth::Yes);
        assert_eq!(report.nodes[0].can_succeed, AnalysisTruth::Yes);
        assert_eq!(
            report.nodes[0].first,
            vec![FirstAtom::TextLiteral { text: "if".into() }]
        );
        assert_eq!(report.choices[0].predictive_candidate, AnalysisTruth::Yes);
        assert!(report.findings.is_empty());
    }

    #[test]
    fn analysis_reports_nullable_unbounded_repetition_and_overlapping_choices() {
        let grammar = plan(
            vec![
                PlanNode::Literal {
                    text: String::new(),
                },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: None,
                    discard: false,
                },
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "ab".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(2), NodeId(3), NodeId(2)],
                },
            ],
            4,
        );
        let report = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        let codes = report
            .findings
            .iter()
            .map(|finding| finding.code.as_str())
            .collect::<BTreeSet<_>>();
        assert!(codes.contains("parse.analysis.nullable_repeat"));
        assert!(codes.contains("parse.analysis.first_overlap"));
        assert!(codes.contains("parse.analysis.common_prefix"));
        assert!(codes.contains("parse.analysis.duplicate_alternative"));
        assert_eq!(report.choices[0].predictive_candidate, AnalysisTruth::No);
    }

    #[test]
    fn analysis_marks_opaque_callbacks_unknown_and_reports_cycle_paths() {
        let callback = plan(
            vec![PlanNode::Satisfy {
                callback: CallbackRef::OpaqueClosure {
                    identity: "local".into(),
                    capability: "predicate".into(),
                    input: ValueKind::Char,
                    output: ValueKind::Bool,
                },
                expected: "dynamic".into(),
            }],
            0,
        );
        let report = analyze_grammar(&callback, AnalysisLimits::default()).unwrap();
        assert_eq!(report.nodes[0].nullable, AnalysisTruth::No);
        assert_eq!(report.nodes[0].consumes_at_least_one, AnalysisTruth::Yes);
        assert!(report
            .findings
            .iter()
            .any(|finding| finding.detail == "parse.analysis.opaque_callback"));

        let cyclic = plan(
            vec![
                PlanNode::Optional { child: NodeId(1) },
                PlanNode::Attempt { child: NodeId(0) },
            ],
            0,
        );
        let report = analyze_grammar(&cyclic, AnalysisLimits::default()).unwrap();
        let cycle = report
            .findings
            .iter()
            .find(|finding| finding.code == "parse.analysis.invalid_cycle")
            .unwrap();
        assert!(cycle.detail.contains("node:0:optional"));
        assert!(cycle.detail.contains("node:1:attempt"));
    }

    #[test]
    fn analysis_limits_and_source_projection_are_deterministic() {
        let mut grammar = plan(vec![PlanNode::Literal { text: "x".into() }], 0);
        grammar.source_map.push(NodeSource {
            node: NodeId(0),
            source_id: "grammar.reml".into(),
            start: 4,
            end: 5,
        });
        assert_eq!(
            analyze_grammar(
                &grammar,
                AnalysisLimits {
                    max_nodes: 0,
                    ..AnalysisLimits::default()
                }
            )
            .unwrap_err()
            .code,
            "parse.analysis.resource.node_limit"
        );
        let first = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        let second = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&second).unwrap()
        );
        assert_eq!(
            grammar.nodes.len(),
            1,
            "analysis must not mutate execution plan"
        );
    }

    #[test]
    fn analysis_lattice_distinguishes_positive_negative_and_unknown() {
        let failure = serde_json::from_value(serde_json::json!({"code":"fixture.fail"})).unwrap();
        let grammar = plan(
            vec![
                PlanNode::Literal {
                    text: String::new(),
                },
                PlanNode::Literal { text: "x".into() },
                PlanNode::Satisfy {
                    callback: CallbackRef::Named {
                        symbol: "accept".into(),
                        input: ValueKind::Char,
                        output: ValueKind::Bool,
                    },
                    expected: "predicate".into(),
                },
                PlanNode::Fail {
                    diagnostic: Box::new(failure),
                },
                PlanNode::Optional { child: NodeId(3) },
            ],
            4,
        );
        let report = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        assert_eq!(report.nodes[0].nullable, AnalysisTruth::Yes);
        assert_eq!(report.nodes[1].nullable, AnalysisTruth::No);
        assert_eq!(report.nodes[2].can_succeed, AnalysisTruth::Unknown);
        assert_eq!(report.nodes[3].can_succeed, AnalysisTruth::No);
        assert_eq!(report.nodes[4].can_succeed, AnalysisTruth::Yes);
        assert_eq!(report.nodes[4].nullable, AnalysisTruth::Yes);
    }

    #[test]
    fn first_sets_keep_text_byte_and_token_domains_separate() {
        let grammar = plan(
            vec![
                PlanNode::Literal { text: "x".into() },
                PlanNode::ByteLiteral { byte: b'x' },
                PlanNode::TokenKind { kind: 7 },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1), NodeId(2)],
                },
            ],
            3,
        );
        let report = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        assert!(report.nodes[3]
            .first
            .contains(&FirstAtom::TextLiteral { text: "x".into() }));
        assert!(report.nodes[3]
            .first
            .contains(&FirstAtom::Byte { byte: b'x' }));
        assert!(report.nodes[3]
            .first
            .contains(&FirstAtom::TokenKind { kind: 7 }));
        assert_eq!(report.choices[0].predictive_candidate, AnalysisTruth::Yes);
    }

    #[test]
    fn analysis_enforces_edge_first_set_finding_and_cycle_path_limits() {
        let optional = plan(vec![PlanNode::Optional { child: NodeId(0) }], 0);
        assert_eq!(
            analyze_grammar(
                &optional,
                AnalysisLimits {
                    max_edges: 0,
                    ..AnalysisLimits::default()
                }
            )
            .unwrap_err()
            .code,
            "parse.analysis.resource.edge_limit"
        );

        let choice = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::Choice {
                    alternatives: vec![NodeId(0), NodeId(1)],
                },
            ],
            2,
        );
        assert_eq!(
            analyze_grammar(
                &choice,
                AnalysisLimits {
                    max_first_atoms: 1,
                    ..AnalysisLimits::default()
                }
            )
            .unwrap_err()
            .code,
            "parse.analysis.resource.first_atom_limit"
        );

        let nullable_repeat = plan(
            vec![
                PlanNode::Value {
                    value: PlanValue::Unit,
                },
                PlanNode::Repeat {
                    child: NodeId(0),
                    min: 0,
                    max: None,
                    discard: false,
                },
            ],
            1,
        );
        assert_eq!(
            analyze_grammar(
                &nullable_repeat,
                AnalysisLimits {
                    max_findings: 0,
                    ..AnalysisLimits::default()
                }
            )
            .unwrap_err()
            .code,
            "parse.analysis.resource.finding_limit"
        );
        assert_eq!(
            analyze_grammar(
                &optional,
                AnalysisLimits {
                    max_cycle_path: 0,
                    ..AnalysisLimits::default()
                }
            )
            .unwrap_err()
            .code,
            "parse.analysis.resource.cycle_path_limit"
        );
    }

    #[test]
    fn analysis_reports_stable_errors_for_direct_cycles_and_malformed_references() {
        let direct = plan(vec![PlanNode::Optional { child: NodeId(0) }], 0);
        let report = analyze_grammar(&direct, AnalysisLimits::default()).unwrap();
        let finding = report
            .findings
            .iter()
            .find(|finding| finding.code == "parse.analysis.invalid_cycle")
            .unwrap();
        assert_eq!(finding.node_id, NodeId(0));
        assert_eq!(finding.detail, "node:0:optional -> node:0:optional");

        let malformed = plan(vec![PlanNode::Optional { child: NodeId(9) }], 0);
        assert_eq!(
            analyze_grammar(&malformed, AnalysisLimits::default())
                .unwrap_err()
                .code,
            "parse.analysis.invalid_node_reference"
        );
    }

    #[test]
    fn analysis_warns_about_attempt_hotspots_with_source_locations() {
        let mut grammar = plan(
            vec![
                PlanNode::Literal { text: "a".into() },
                PlanNode::Literal { text: "b".into() },
                PlanNode::Then {
                    left: NodeId(0),
                    right: NodeId(1),
                },
                PlanNode::Attempt { child: NodeId(2) },
            ],
            3,
        );
        grammar.source_map.push(NodeSource {
            node: NodeId(3),
            source_id: "grammar.reml".into(),
            start: 20,
            end: 32,
        });
        let report = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        let finding = report
            .findings
            .iter()
            .find(|finding| finding.code == "parse.analysis.attempt_hotspot")
            .unwrap();
        assert_eq!(finding.severity, AnalysisSeverity::PerformanceWarning);
        assert_eq!(finding.source, grammar.source_map.first().cloned());
    }

    #[test]
    fn enabling_analysis_preserves_observable_execution() {
        let grammar = plan(
            vec![PlanNode::Literal {
                text: "answer".into(),
            }],
            0,
        );
        let mut before_host = crate::RejectCallbacks;
        let before = crate::execute(
            &grammar,
            "answer",
            &crate::VerifyLimits::default(),
            &crate::ExecutionLimits::default(),
            &mut before_host,
        );
        let _report = analyze_grammar(&grammar, AnalysisLimits::default()).unwrap();
        let mut after_host = crate::RejectCallbacks;
        let after = crate::execute(
            &grammar,
            "answer",
            &crate::VerifyLimits::default(),
            &crate::ExecutionLimits::default(),
            &mut after_host,
        );
        assert_eq!(before, after);
    }
}
