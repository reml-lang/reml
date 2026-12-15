//! Shared precedence and diagnostics for the public parsing runners.

use crate::{ExecutionLimits, PlanDiagnostic, PlanEnvelope, PlanStatus};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

pub const TYPED_LIMIT_KEYS: [&str; 5] = [
    "max_input_bytes",
    "max_depth",
    "max_backtracks",
    "max_memo_entries",
    "max_ast_nodes",
];

const LIMIT_KEYS: [&str; 10] = [
    TYPED_LIMIT_KEYS[0],
    TYPED_LIMIT_KEYS[1],
    TYPED_LIMIT_KEYS[2],
    TYPED_LIMIT_KEYS[3],
    TYPED_LIMIT_KEYS[4],
    "max_steps",
    "max_diagnostics",
    "max_expected_items",
    "max_context_depth",
    "max_recovery_scan",
];

pub fn public_limit_key(key: &str) -> Option<&'static str> {
    LIMIT_KEYS.into_iter().find(|candidate| *candidate == key)
}

/// A present entry with no integer records an invalid setting, rather than an omission.
pub type PublicLimitValues = BTreeMap<&'static str, Option<i128>>;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitSource {
    Typed,
    Compatibility,
    EngineDefault,
    EngineCeiling,
    RecoveryProfile,
    PlanCeiling,
}

impl LimitSource {
    fn label(self) -> &'static str {
        match self {
            Self::Typed => "ParseLimits",
            Self::Compatibility => "compatibility setting",
            Self::EngineDefault => "engine default",
            Self::EngineCeiling => "engine ceiling",
            Self::RecoveryProfile => "RecoveryProfile",
            Self::PlanCeiling => "plan ceiling",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ResolvedLimit {
    pub typed: Option<u64>,
    pub compatibility: Option<u64>,
    pub selected: Option<u64>,
    pub selected_source: LimitSource,
    pub engine_ceiling: u64,
    pub effective: u64,
    pub source: LimitSource,
}

impl ResolvedLimit {
    fn new(typed: Option<u64>, compatibility: Option<u64>, ceiling: u64) -> Self {
        let (selected, selected_source) = match (typed, compatibility) {
            (Some(value), _) => (Some(value), LimitSource::Typed),
            (_, Some(value)) => (Some(value), LimitSource::Compatibility),
            _ => (None, LimitSource::EngineDefault),
        };
        Self {
            typed,
            compatibility,
            selected,
            selected_source,
            engine_ceiling: ceiling,
            effective: selected.unwrap_or(ceiling).min(ceiling),
            source: if selected.is_some_and(|value| value > ceiling) {
                LimitSource::EngineCeiling
            } else {
                selected_source
            },
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PublicLimits {
    pub resolved: BTreeMap<&'static str, ResolvedLimit>,
    invalid: Option<InvalidLimit>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct InvalidLimit {
    key: &'static str,
    value: Option<i128>,
    source: LimitSource,
}

impl PublicLimits {
    /// Resolve each axis independently. Invalid entries are reported even when another source wins.
    pub fn apply(
        typed: &PublicLimitValues,
        compatibility: &PublicLimitValues,
        mut limits: ExecutionLimits,
    ) -> ExecutionLimits {
        let mut policy = Self::default();
        for key in LIMIT_KEYS {
            let mut setting = |values: &PublicLimitValues, source| {
                let value = values.get(key).copied()?;
                let valid = value.and_then(|raw| {
                    if key == "max_steps" {
                        u64::try_from(raw).ok()
                    } else {
                        usize::try_from(raw).ok().map(|value| value as u64)
                    }
                });
                if valid.is_none() && policy.invalid.is_none() {
                    policy.invalid = Some(InvalidLimit { key, value, source });
                }
                valid
            };
            let typed = setting(typed, LimitSource::Typed);
            let compatibility = setting(compatibility, LimitSource::Compatibility);
            let ceiling = limits.limit_for(key);
            policy
                .resolved
                .insert(key, ResolvedLimit::new(typed, compatibility, ceiling));
        }
        for (key, limit) in &policy.resolved {
            limits.set_limit(key, limit.effective);
        }
        limits.public_limits = Some(Arc::new(policy));
        limits
    }

    pub fn configuration_failure(&self) -> Option<PlanEnvelope> {
        let invalid = self.invalid.as_ref()?;
        let mut result = PlanEnvelope::verification_failure("parse.plan.resource_limit_invalid");
        let diagnostic = &mut result.diagnostics[0];
        let supplied = invalid
            .value
            .map_or_else(|| "non-integer".into(), |value| value.to_string());
        diagnostic.message = Some(format!(
            "{} must be a nonnegative integer ({} supplied {})",
            invalid.key,
            invalid.source.label(),
            supplied,
        ));
        diagnostic.stage = Some("configuration".into());
        diagnostic.extensions.insert(
            "limit".into(),
            json!({
                "resource": invalid.key,
                "supplied": invalid.value.and_then(|value| i64::try_from(value).ok()).map_or_else(|| json!(supplied), |value| json!(value)),
                "source": invalid.source,
            }),
        );
        Some(result)
    }
}

impl ExecutionLimits {
    pub fn limit_recovery_diagnostics(&mut self, limit: usize) {
        if limit >= self.max_diagnostics {
            return;
        }
        self.max_diagnostics = limit;
        if let Some(policy) = self.public_limits.as_mut() {
            if let Some(resolved) = Arc::make_mut(policy).resolved.get_mut("max_diagnostics") {
                resolved.effective = limit as u64;
                resolved.source = LimitSource::RecoveryProfile;
            }
        }
    }

    pub fn configuration_failure(&self) -> Option<PlanEnvelope> {
        self.public_limits.as_ref()?.configuration_failure()
    }

    pub fn input_failure(&self, input_bytes: usize) -> Option<PlanEnvelope> {
        if input_bytes <= self.max_input_bytes {
            return None;
        }
        let offset = self
            .public_limits
            .as_ref()
            .map_or(0, |_| self.max_input_bytes);
        Some(self.execution_failure(
            "parser.budget.input_bytes",
            "max_input_bytes",
            input_bytes as u64,
            offset,
        ))
    }

    pub fn execution_failure(
        &self,
        code: &str,
        key: &str,
        used: u64,
        offset: usize,
    ) -> PlanEnvelope {
        let mut result = PlanEnvelope::verification_failure(code);
        result.status = PlanStatus::ResourceLimit;
        result.offset = offset;
        result.diagnostics[0] = self.budget_diagnostic(code, key, used, offset);
        result
    }

    pub(super) fn public_limit_report(&self) -> BTreeMap<String, ResolvedLimit> {
        self.public_limits
            .as_ref()
            .map_or_else(BTreeMap::new, |policy| {
                policy
                    .resolved
                    .iter()
                    .map(|(key, limit)| {
                        let mut limit = limit.clone();
                        let effective = self.limit_for(key);
                        if effective < limit.effective {
                            limit.effective = effective;
                            limit.source = LimitSource::PlanCeiling;
                        }
                        ((*key).into(), limit)
                    })
                    .collect()
            })
    }

    pub fn budget_diagnostic(
        &self,
        code: &str,
        key: &str,
        used: u64,
        offset: usize,
    ) -> PlanDiagnostic {
        let mut diagnostic = PlanDiagnostic::resource(code, offset);
        if let Some(limit) = self
            .public_limits
            .as_ref()
            .and_then(|limits| limits.resolved.get(key))
        {
            let effective = self.limit_for(key);
            let source = if effective < limit.effective {
                LimitSource::PlanCeiling
            } else {
                limit.source
            };
            diagnostic.message = Some(format!(
                "{key} used {used}, effective limit {effective} ({})",
                source.label(),
            ));
            diagnostic.extensions.insert(
                "limit".into(),
                json!({
                    "resource": key,
                    "used": used,
                    "effective": effective,
                    "source": source,
                    "selection": limit,
                }),
            );
        }
        diagnostic
    }

    fn limit_for(&self, key: &str) -> u64 {
        match key {
            "max_input_bytes" => self.max_input_bytes as u64,
            "max_steps" => self.max_steps,
            "max_depth" => self.max_call_depth as u64,
            "max_backtracks" => self.max_backtracks,
            "max_memo_entries" => self.max_memo_entries as u64,
            "max_ast_nodes" => self.max_ast_nodes,
            "max_diagnostics" => self.max_diagnostics as u64,
            "max_expected_items" => self.max_expected_items as u64,
            "max_context_depth" => self.max_context_depth as u64,
            "max_recovery_scan" => self.max_recovery_scan as u64,
            _ => unreachable!("unknown parse budget: {key}"),
        }
    }

    fn set_limit(&mut self, key: &str, value: u64) {
        match key {
            "max_input_bytes" => self.max_input_bytes = value as usize,
            "max_steps" => self.max_steps = value,
            "max_depth" => self.max_call_depth = value as usize,
            "max_backtracks" => self.max_backtracks = value,
            "max_memo_entries" => self.max_memo_entries = value as usize,
            "max_ast_nodes" => self.max_ast_nodes = value,
            "max_diagnostics" => self.max_diagnostics = value as usize,
            "max_expected_items" => self.max_expected_items = value as usize,
            "max_context_depth" => self.max_context_depth = value as usize,
            "max_recovery_scan" => self.max_recovery_scan = value as usize,
            _ => unreachable!("unknown parse budget: {key}"),
        }
    }
}
