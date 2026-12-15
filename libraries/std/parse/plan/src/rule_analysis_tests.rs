use super::*;
use crate::{InputKind, ParserPlan, PlanValue, PLAN_FORMAT_VERSION, RULE_PLAN_FORMAT_VERSION};

mod before {
    use super::*;
    pub(super) fn node_nullable(
        plan: &ParserPlan,
        node: NodeId,
        nullable_rules: &BTreeMap<RuleId, bool>,
        memo: &mut BTreeMap<NodeId, bool>,
    ) -> bool {
        if let Some(nullable) = memo.get(&node) {
            return *nullable;
        }
        let nullable = match &plan.nodes[node.index().expect("verified node")] {
            PlanNode::RuleRef { rule } => nullable_rules.get(rule).copied().unwrap_or(false),
            PlanNode::Literal { text } | PlanNode::CaseInsensitiveLiteral { text } => {
                text.is_empty()
            }
            PlanNode::Then { left, right }
            | PlanNode::SkipLeft { left, right }
            | PlanNode::SkipRight { left, right } => {
                node_nullable(plan, *left, nullable_rules, memo)
                    && node_nullable(plan, *right, nullable_rules, memo)
            }
            PlanNode::Choice { alternatives } => alternatives
                .iter()
                .any(|child| node_nullable(plan, *child, nullable_rules, memo)),
            PlanNode::Attempt { child }
            | PlanNode::Lookahead { child }
            | PlanNode::Cut { child }
            | PlanNode::Label { child, .. }
            | PlanNode::Context { child, .. }
            | PlanNode::Map { child, .. }
            | PlanNode::TokenDecode { child, .. } => {
                node_nullable(plan, *child, nullable_rules, memo)
            }
            PlanNode::Optional { .. }
            | PlanNode::NotFollowedBy { .. }
            | PlanNode::Commit
            | PlanNode::Eof
            | PlanNode::Position
            | PlanNode::TokenPosition
            | PlanNode::Peek
            | PlanNode::Value { .. }
            | PlanNode::Constant { .. } => true,
            PlanNode::Repeat { child, min, .. } => {
                *min == 0 || node_nullable(plan, *child, nullable_rules, memo)
            }
            PlanNode::Separated { item, min, .. } => {
                *min == 0 || node_nullable(plan, *item, nullable_rules, memo)
            }
            PlanNode::Whitespace { min, .. } | PlanNode::TakeWhile { min, .. } => *min == 0,
            PlanNode::TakeText { bytes } => *bytes == 0,
            PlanNode::TakeCodepoints { count } => *count == 0,
            _ => false,
        };
        memo.insert(node, nullable);
        nullable
    }
    pub(super) fn collect_leading_rule_refs(
        plan: &ParserPlan,
        node: NodeId,
        nullable_rules: &BTreeMap<RuleId, bool>,
        output: &mut BTreeSet<RuleId>,
    ) {
        match &plan.nodes[node.index().expect("verified node")] {
            PlanNode::RuleRef { rule } => {
                output.insert(*rule);
            }
            PlanNode::Then { left, right }
            | PlanNode::SkipLeft { left, right }
            | PlanNode::SkipRight { left, right } => {
                collect_leading_rule_refs(plan, *left, nullable_rules, output);
                if node_nullable(plan, *left, nullable_rules, &mut BTreeMap::new()) {
                    collect_leading_rule_refs(plan, *right, nullable_rules, output);
                }
            }
            PlanNode::Choice { alternatives } => {
                for child in alternatives {
                    collect_leading_rule_refs(plan, *child, nullable_rules, output);
                }
            }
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
            | PlanNode::SyncTo { sync: child } => {
                collect_leading_rule_refs(plan, *child, nullable_rules, output);
            }
            PlanNode::ManyTill { item, end } => {
                collect_leading_rule_refs(plan, *end, nullable_rules, output);
                collect_leading_rule_refs(plan, *item, nullable_rules, output);
            }
            PlanNode::Chain { term, operator, .. } => {
                collect_leading_rule_refs(plan, *term, nullable_rules, output);
                if node_nullable(plan, *term, nullable_rules, &mut BTreeMap::new()) {
                    collect_leading_rule_refs(plan, *operator, nullable_rules, output);
                }
            }
            PlanNode::Separated {
                item, separator, ..
            } => {
                collect_leading_rule_refs(plan, *item, nullable_rules, output);
                if node_nullable(plan, *item, nullable_rules, &mut BTreeMap::new()) {
                    collect_leading_rule_refs(plan, *separator, nullable_rules, output);
                }
            }
            PlanNode::RecoverDefault { child, until, .. } => {
                collect_leading_rule_refs(plan, *child, nullable_rules, output);
                collect_leading_rule_refs(plan, *until, nullable_rules, output);
            }
            PlanNode::RecoverBlock {
                child, open, close, ..
            } => {
                collect_leading_rule_refs(plan, *child, nullable_rules, output);
                collect_leading_rule_refs(plan, *open, nullable_rules, output);
                collect_leading_rule_refs(plan, *close, nullable_rules, output);
            }
            _ => {}
        }
    }
    pub(super) fn analyze_rule_plan_fixed_point(
        rule_plan: &RuleParserPlan,
        limits: &VerifyLimits,
    ) -> Result<RulePlanAnalysisReport, PlanDiagnostic> {
        verify_rule_plan(rule_plan, limits)?;
        let mut nullable = rule_plan
            .rules
            .iter()
            .map(|rule| (rule.id, false))
            .collect::<BTreeMap<_, _>>();
        loop {
            let mut changed = false;
            for rule in &rule_plan.rules {
                let value = node_nullable(
                    &rule_plan.plan,
                    rule.root.expect("verified"),
                    &nullable,
                    &mut BTreeMap::new(),
                );
                if value && !nullable[&rule.id] {
                    nullable.insert(rule.id, true);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }

        let mut first = rule_plan
            .rules
            .iter()
            .map(|rule| (rule.id, (BTreeSet::<String>::new(), false)))
            .collect::<BTreeMap<_, _>>();
        loop {
            let previous = first.clone();
            for rule in &rule_plan.rules {
                let mut literals = BTreeSet::new();
                let mut unknown = false;
                collect_rule_first(
                    &rule_plan.plan,
                    rule.root.expect("verified"),
                    &nullable,
                    &previous,
                    &mut literals,
                    &mut unknown,
                );
                first.insert(rule.id, (literals, unknown));
            }
            if first == previous {
                break;
            }
        }

        let mut rules = Vec::with_capacity(rule_plan.rules.len());
        for rule in &rule_plan.rules {
            let mut leading = BTreeSet::new();
            collect_leading_rule_refs(
                &rule_plan.plan,
                rule.root.expect("verified"),
                &nullable,
                &mut leading,
            );
            let (literals, unknown) = &first[&rule.id];
            rules.push(RuleFixedPointAnalysis {
                rule: rule.id,
                name: rule.name.clone(),
                nullable: nullable[&rule.id],
                leading_rule_refs: leading.into_iter().collect(),
                first_text_literals: literals.iter().cloned().collect(),
                first_unknown: *unknown,
            });
        }
        Ok(RulePlanAnalysisReport {
            schema: "reml.std-parse-rule-analysis/1".into(),
            rules,
        })
    }
    pub(super) fn collect_rule_first(
        plan: &ParserPlan,
        node: NodeId,
        nullable_rules: &BTreeMap<RuleId, bool>,
        rule_first: &BTreeMap<RuleId, (BTreeSet<String>, bool)>,
        literals: &mut BTreeSet<String>,
        unknown: &mut bool,
    ) {
        match &plan.nodes[node.index().expect("verified node")] {
            PlanNode::RuleRef { rule } => {
                if let Some((values, value_unknown)) = rule_first.get(rule) {
                    literals.extend(values.iter().cloned());
                    *unknown |= *value_unknown;
                }
            }
            PlanNode::Literal { text } | PlanNode::CaseInsensitiveLiteral { text } => {
                if !text.is_empty() {
                    literals.insert(text.clone());
                }
            }
            PlanNode::Then { left, right }
            | PlanNode::SkipLeft { left, right }
            | PlanNode::SkipRight { left, right } => {
                collect_rule_first(plan, *left, nullable_rules, rule_first, literals, unknown);
                if node_nullable(plan, *left, nullable_rules, &mut BTreeMap::new()) {
                    collect_rule_first(plan, *right, nullable_rules, rule_first, literals, unknown);
                }
            }
            PlanNode::Choice { alternatives } => {
                for child in alternatives {
                    collect_rule_first(plan, *child, nullable_rules, rule_first, literals, unknown);
                }
            }
            PlanNode::Attempt { child }
            | PlanNode::Optional { child }
            | PlanNode::Lookahead { child }
            | PlanNode::Cut { child }
            | PlanNode::Label { child, .. }
            | PlanNode::Context { child, .. }
            | PlanNode::Map { child, .. }
            | PlanNode::TokenDecode { child, .. }
            | PlanNode::Repeat { child, .. } => {
                collect_rule_first(plan, *child, nullable_rules, rule_first, literals, unknown)
            }
            PlanNode::Value { .. }
            | PlanNode::Constant { .. }
            | PlanNode::Commit
            | PlanNode::Eof
            | PlanNode::Position
            | PlanNode::TokenPosition => {}
            _ => *unknown = true,
        }
    }
}

fn plan(nodes: Vec<PlanNode>) -> ParserPlan {
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(0),
        nodes,
        constants: vec![PlanValue::Unit],
        source_map: vec![],
        declared_limits: None,
        metadata: Default::default(),
    }
}
fn rule(id: u32, root: u32) -> ParserRule {
    ParserRule {
        id: RuleId(id),
        name: format!("規則{id}"),
        input_kind: InputKind::Text,
        root: Some(NodeId(root)),
        output: crate::ValueKind::Any,
        callback: None,
    }
}
fn compare_walkers(p: &ParserPlan, nullable: &BTreeMap<RuleId, bool>) {
    let first = BTreeMap::from([
        (RuleId(1), (BTreeSet::from(["Z".into(), "ß".into()]), true)),
        (RuleId(2), (BTreeSet::from(["A".into()]), false)),
    ]);
    for index in 0..p.nodes.len() {
        let mut old_memo = BTreeMap::from([(NodeId(99), true)]);
        let mut memo = old_memo.clone();
        assert_eq!(
            node_nullable(&p.nodes, NodeId(index as u32), nullable, &mut memo),
            before::node_nullable(p, NodeId(index as u32), nullable, &mut old_memo)
        );
        assert_eq!(memo, old_memo);
        let mut old_leading = BTreeSet::from([RuleId(99)]);
        let mut leading = old_leading.clone();
        collect_leading_rule_refs(&p.nodes, NodeId(index as u32), nullable, &mut leading);
        before::collect_leading_rule_refs(p, NodeId(index as u32), nullable, &mut old_leading);
        assert_eq!(leading, old_leading);
        let mut old_literals = BTreeSet::from(["既存".into()]);
        let mut literals = old_literals.clone();
        let mut old_unknown = false;
        let mut unknown = false;
        collect_rule_first(
            &p.nodes,
            NodeId(index as u32),
            nullable,
            &first,
            &mut literals,
            &mut unknown,
        );
        before::collect_rule_first(
            p,
            NodeId(index as u32),
            nullable,
            &first,
            &mut old_literals,
            &mut old_unknown,
        );
        assert_eq!((literals, unknown), (old_literals, old_unknown));
    }
}
#[test]
fn nullable_leading_and_first_keep_distinct_branch_tables_and_state() {
    use serde_json::json;
    let mut nodes = vec![
        PlanNode::Literal { text: "".into() },
        PlanNode::RuleRef { rule: RuleId(1) },
        PlanNode::RuleRef { rule: RuleId(2) },
        PlanNode::CaseInsensitiveLiteral { text: "ẞ".into() },
    ];
    let descriptors = vec![
        json!({"op":"then","left":1,"right":2}),
        json!({"op":"skip_left","left":1,"right":2}),
        json!({"op":"skip_right","left":1,"right":2}),
        json!({"op":"choice","alternatives":[1,2,3]}),
        json!({"op":"choice","alternatives":[]}),
        json!({"op":"attempt","child":1}),
        json!({"op":"optional","child":1}),
        json!({"op":"lookahead","child":1}),
        json!({"op":"not_followed_by","child":1,"expected":"x"}),
        json!({"op":"cut","child":1}),
        json!({"op":"label","child":1,"expected":"x"}),
        json!({"op":"context","child":1,"name":"x"}),
        json!({"op":"repeat","child":1,"min":0,"max":null,"discard":false}),
        json!({"op":"repeat","child":1,"min":1,"max":null,"discard":true}),
        json!({"op":"many_till","item":1,"end":2}),
        json!({"op":"chain","term":1,"operator":2,"associativity":"left"}),
        json!({"op":"separated","item":1,"separator":2,"min":0,"allow_trailing":false}),
        json!({"op":"separated","item":1,"separator":2,"min":1,"allow_trailing":true}),
        json!({"op":"length_prefixed","prefix_width":1,"endian":"big","max_length":10,"child":1}),
        json!({"op":"till","end":1}),
        json!({"op":"sync_to","sync":1}),
        json!({"op":"recover_default","child":1,"until":2,"value":{"kind":"unit"},"context":[]}),
        json!({"op":"recover_block","child":1,"open":2,"close":3,"value":{"kind":"unit"},"context":[]}),
        json!({"op":"whitespace","class":"any","min":0}),
        json!({"op":"whitespace","class":"any","min":1}),
        json!({"op":"take_text","bytes":0}),
        json!({"op":"take_text","bytes":1}),
        json!({"op":"take_codepoints","count":0}),
        json!({"op":"take_codepoints","count":1}),
        json!({"op":"value","value":{"kind":"unit"}}),
        json!({"op":"constant","index":0}),
        json!({"op":"commit"}),
        json!({"op":"eof"}),
        json!({"op":"position"}),
        json!({"op":"token_position"}),
        json!({"op":"peek"}),
        json!({"op":"item"}),
        json!({"op":"byte_any"}),
        json!({"op":"token_any"}),
        json!({"op":"unknown"}),
    ];
    nodes.extend(
        descriptors
            .into_iter()
            .map(|v| serde_json::from_value(v).expect("固定node fixture")),
    );
    let callback = crate::CallbackRef::Named {
        symbol: "probe".into(),
        input: crate::ValueKind::Any,
        output: crate::ValueKind::Any,
    };
    nodes.push(PlanNode::Map {
        child: NodeId(1),
        callback: callback.clone(),
    });
    nodes.push(PlanNode::TokenDecode {
        child: NodeId(1),
        callback: callback.clone(),
    });
    nodes.push(PlanNode::TakeWhile { callback, min: 0 });
    for left in [false, true] {
        for right in [false, true] {
            compare_walkers(
                &plan(nodes.clone()),
                &BTreeMap::from([(RuleId(1), left), (RuleId(2), right)]),
            );
        }
    }
}
#[test]
fn fixed_point_snapshots_reports_and_rejections_match_original() {
    let nodes = vec![
        PlanNode::Literal { text: "".into() },
        PlanNode::Literal { text: "z".into() },
        PlanNode::RuleRef { rule: RuleId(2) },
        PlanNode::RuleRef { rule: RuleId(3) },
        PlanNode::SkipLeft {
            left: NodeId(1),
            right: NodeId(3),
        },
        PlanNode::Choice {
            alternatives: vec![NodeId(0), NodeId(4)],
        },
    ];
    for order in [
        vec![rule(1, 2), rule(2, 5), rule(3, 1)],
        vec![rule(3, 1), rule(2, 5), rule(1, 2)],
    ] {
        let base = RuleParserPlan {
            version: RULE_PLAN_FORMAT_VERSION,
            entry_rule: RuleId(1),
            input_kind: InputKind::Text,
            plan: plan(nodes.clone()),
            rules: order,
        };
        for variant in 0..7 {
            let mut p = base.clone();
            match variant {
                0 => {}
                1 => p.version = 0,
                2 => p.rules[0].root = None,
                3 => p.rules[0].root = Some(NodeId(99)),
                4 => p.entry_rule = RuleId(99),
                5 => p.plan.nodes[1] = PlanNode::RuleRef { rule: RuleId(1) },
                _ => p.plan.version = 0,
            }
            let actual = analyze_rule_plan_fixed_point(&p, &VerifyLimits::default());
            let old = before::analyze_rule_plan_fixed_point(&p, &VerifyLimits::default());
            assert_eq!(
                serde_json::to_value(&actual).unwrap(),
                serde_json::to_value(&old).unwrap()
            );
            if variant == 0 {
                let report = actual.unwrap();
                assert_eq!(report.schema, "reml.std-parse-rule-analysis/1");
                assert_eq!(
                    report.rules.iter().map(|r| r.rule).collect::<Vec<_>>(),
                    p.rules.iter().map(|r| r.id).collect::<Vec<_>>()
                );
            }
        }
    }
}
#[test]
fn deep_graph_preserves_recursive_ports_and_success_scope() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            for depth in [1, 32, 128] {
                let mut nodes = vec![PlanNode::Literal { text: "".into() }];
                for i in 0..depth {
                    nodes.push(PlanNode::Attempt { child: NodeId(i) });
                }
                compare_walkers(&plan(nodes), &BTreeMap::new());
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
