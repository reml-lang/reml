//! Plan registrations, shared identities, and collection of rules and owners during construction.
use super::{parser_into_ptr, reml_parse_parser_t, FfiParser, OwnedClosurePtr, OwnedValuePtr};
use reml_parse_plan::{
    compose_binary, compose_nary, compose_unary, InputKind, NodeId, ParserPlan, ParserRule,
    PlanNode, PlanValue, RuleId, ValueKind, PLAN_FORMAT_VERSION,
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

#[derive(Clone)]
pub(super) struct RuntimePlanHandle {
    plan: ParserPlan,
    callbacks: BTreeMap<String, OwnedClosurePtr>,
    values: BTreeMap<String, OwnedValuePtr>,
    rules: Vec<ParserRule>,
    entry_rule: Option<RuleId>,
}

static PARSER_PLANS: OnceLock<Mutex<HashMap<usize, RuntimePlanHandle>>> = OnceLock::new();
static PLAN_IDENTITY: AtomicU64 = AtomicU64::new(1);

fn parser_plans() -> &'static Mutex<HashMap<usize, RuntimePlanHandle>> {
    PARSER_PLANS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn next_plan_identity(prefix: &str) -> String {
    format!("{prefix}-{}", PLAN_IDENTITY.fetch_add(1, Ordering::Relaxed))
}

pub(super) fn next_rule_id() -> RuleId {
    RuleId(u32::try_from(PLAN_IDENTITY.fetch_add(1, Ordering::Relaxed)).unwrap_or(u32::MAX))
}

pub(super) fn primitive_runtime_plan(node: PlanNode) -> RuntimePlanHandle {
    RuntimePlanHandle {
        plan: ParserPlan {
            version: PLAN_FORMAT_VERSION,
            root: NodeId(0),
            nodes: vec![node],
            constants: Vec::new(),
            source_map: Vec::new(),
            declared_limits: None,
            metadata: BTreeMap::from([("adapter".into(), "native-runtime".into())]),
        },
        callbacks: BTreeMap::new(),
        values: BTreeMap::new(),
        rules: Vec::new(),
        entry_rule: None,
    }
}

pub(super) fn runtime_plan_from_ptr(ptr: *mut reml_parse_parser_t) -> Option<RuntimePlanHandle> {
    if ptr.is_null() {
        return None;
    }
    parser_plans()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .get(&(ptr as usize))
        .cloned()
}

pub(super) fn register_runtime_plan(ptr: *mut reml_parse_parser_t, plan: RuntimePlanHandle) {
    parser_plans()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .insert(ptr as usize, plan);
}

pub(super) fn release_runtime_plan(ptr: *mut reml_parse_parser_t) {
    parser_plans()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .remove(&(ptr as usize));
}

pub(super) fn parser_into_ptr_with_plan(
    parser: FfiParser,
    plan: RuntimePlanHandle,
) -> *mut reml_parse_parser_t {
    let ptr = parser_into_ptr(parser);
    register_runtime_plan(ptr, plan);
    ptr
}

pub(super) fn compose_runtime_plans(
    plans: Vec<RuntimePlanHandle>,
    build: impl FnOnce(Vec<NodeId>) -> PlanNode,
) -> RuntimePlanHandle {
    let mut callbacks = BTreeMap::new();
    let mut values = BTreeMap::new();
    let mut rules = Vec::new();
    let mut entry_rule = None;
    let mut parser_plans = Vec::with_capacity(plans.len());
    let mut composition = PlanComposition {
        callbacks: &mut callbacks,
        values: &mut values,
        rules: &mut rules,
        entry_rule: &mut entry_rule,
        plans: &mut parser_plans,
    };
    for plan in plans {
        composition.append(plan);
    }
    RuntimePlanHandle {
        plan: compose_nary(parser_plans, build),
        callbacks,
        values,
        rules,
        entry_rule,
    }
}

// Borrowed view that preserves the original local variables' placement and drop order without taking ownership.
struct PlanComposition<'a> {
    callbacks: &'a mut BTreeMap<String, OwnedClosurePtr>,
    values: &'a mut BTreeMap<String, OwnedValuePtr>,
    rules: &'a mut Vec<ParserRule>,
    entry_rule: &'a mut Option<RuleId>,
    plans: &'a mut Vec<ParserPlan>,
}
impl PlanComposition<'_> {
    fn append(&mut self, mut plan: RuntimePlanHandle) {
        let offset = self
            .plans
            .iter()
            .map(|plan: &ParserPlan| plan.nodes.len())
            .sum::<usize>();
        let offset = u32::try_from(offset).unwrap_or(u32::MAX);
        self.callbacks.extend(plan.callbacks);
        self.values.extend(plan.values);
        relocate_rule_roots(&mut plan.rules, offset);
        self.rules.extend(plan.rules);
        *self.entry_rule = plan.entry_rule.or(*self.entry_rule);
        self.plans.push(plan.plan);
    }
}
fn relocate_rule_roots(rules: &mut [ParserRule], offset: u32) {
    for rule in rules {
        if let Some(root) = &mut rule.root {
            root.0 = root.0.saturating_add(offset);
        }
    }
}

pub(super) fn unary_runtime_plan(
    plan: RuntimePlanHandle,
    build: impl FnOnce(NodeId) -> PlanNode,
) -> RuntimePlanHandle {
    RuntimePlanHandle {
        plan: compose_unary(plan.plan, build),
        callbacks: plan.callbacks,
        values: plan.values,
        rules: plan.rules,
        entry_rule: plan.entry_rule,
    }
}

pub(super) fn binary_runtime_plan(
    left: RuntimePlanHandle,
    right: RuntimePlanHandle,
    build: impl FnOnce(NodeId, NodeId) -> PlanNode,
) -> RuntimePlanHandle {
    compose_runtime_plans(vec![left, right], |roots| build(roots[0], roots[1]))
}

/// Converts an existing parser's public ABI result to unit while preserving consumption and diagnostics.
pub(super) fn unitize_runtime_plan(plan: RuntimePlanHandle) -> RuntimePlanHandle {
    binary_runtime_plan(
        plan,
        primitive_runtime_plan(PlanNode::Value {
            value: PlanValue::Unit,
        }),
        |left, right| PlanNode::SkipLeft { left, right },
    )
}

pub(super) fn prepare_recursive_rule(
    plan: RuntimePlanHandle,
    name: &str,
    placeholder_rule: Option<RuleId>,
) -> Option<RuntimePlanHandle> {
    let mut plan = unary_runtime_plan(plan, |child| PlanNode::Context {
        child,
        name: name.to_owned(),
    });
    let root = plan.plan.root;
    let current_rule = placeholder_rule.and_then(|id| {
        plan.rules
            .iter()
            .position(|rule| rule.id == id && rule.root.is_none())
    });
    if current_rule.is_none() && plan.rules.is_empty() {
        Some(plan)
    } else if current_rule.is_none() {
        None
    } else {
        let rule = &mut plan.rules[current_rule.expect("checked")];
        let rule_id = rule.id;
        rule.name = name.to_owned();
        rule.root = Some(root);
        plan.entry_rule = Some(rule_id);
        Some(plan)
    }
}

pub(super) fn recursive_placeholder_plan(rule: RuleId) -> RuntimePlanHandle {
    let mut handle = primitive_runtime_plan(PlanNode::RuleRef { rule });
    handle.rules.push(ParserRule {
        id: rule,
        name: format!("recursive.{}", rule.0),
        input_kind: InputKind::Text,
        root: None,
        output: ValueKind::Any,
        callback: None,
    });
    handle.entry_rule = Some(rule);
    handle
}

impl RuntimePlanHandle {
    pub(super) fn into_plan(self) -> ParserPlan {
        self.plan
    }
    pub(super) fn plan(&self) -> &ParserPlan {
        &self.plan
    }
    pub(super) fn rules(&self) -> &Vec<ParserRule> {
        &self.rules
    }
    pub(super) fn entry_rule(&self) -> Option<RuleId> {
        self.entry_rule
    }
    pub(super) fn callbacks(&self) -> &BTreeMap<String, OwnedClosurePtr> {
        &self.callbacks
    }
    pub(super) fn values(&self) -> &BTreeMap<String, OwnedValuePtr> {
        &self.values
    }
    pub(super) fn insert_callback(
        &mut self,
        identity: String,
        callback: OwnedClosurePtr,
    ) -> Option<OwnedClosurePtr> {
        self.callbacks.insert(identity, callback)
    }
    pub(super) fn insert_value(
        &mut self,
        identity: String,
        value: OwnedValuePtr,
    ) -> Option<OwnedValuePtr> {
        self.values.insert(identity, value)
    }
    pub(super) fn callback_tables(
        &mut self,
    ) -> (
        &BTreeMap<String, OwnedClosurePtr>,
        &mut BTreeMap<String, OwnedValuePtr>,
    ) {
        (&self.callbacks, &mut self.values)
    }
    pub(super) fn with_eof(self) -> Self {
        Self {
            plan: compose_binary(
                self.plan,
                primitive_runtime_plan(PlanNode::Eof).plan,
                |left, right| PlanNode::SkipRight { left, right },
            ),
            callbacks: self.callbacks,
            values: self.values,
            rules: self.rules,
            entry_rule: self.entry_rule,
        }
    }
    // Only the comparison fixture uses a borrowed view of the old fields. Runtime code uses typed operations.
    #[cfg(test)]
    pub(super) fn test_state_mut(&mut self) -> TestPlanState<'_> {
        TestPlanState {
            callbacks: &mut self.callbacks,
            values: &mut self.values,
            rules: &mut self.rules,
            entry_rule: &mut self.entry_rule,
        }
    }
}
#[cfg(test)]
pub(super) struct TestPlanState<'a> {
    pub(super) callbacks: &'a mut BTreeMap<String, OwnedClosurePtr>,
    pub(super) values: &'a mut BTreeMap<String, OwnedValuePtr>,
    pub(super) rules: &'a mut Vec<ParserRule>,
    pub(super) entry_rule: &'a mut Option<RuleId>,
}
#[cfg(test)]
#[path = "runtime_plans_tests.rs"]
mod tests;
