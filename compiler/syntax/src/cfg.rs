//! Shared `@cfg` predicate evaluation and pruning before type checking.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::parser::api::RunConfig;
use crate::parser::ast::*;
use crate::Span;

#[derive(Debug, Clone)]
pub struct CfgEnvironment {
    values: BTreeMap<String, String>,
    features: BTreeSet<String>,
    capabilities: BTreeSet<String>,
    check_compatibility: bool,
}

/// Configuration-pruning provenance for artifacts.
#[derive(Debug, Clone, Serialize)]
pub struct CfgProvenance {
    pub schema_version: &'static str,
    pub environment_sha256: String,
    pub environment: CfgEnvironmentSnapshot,
    pub decisions: Vec<CfgDecision>,
    #[serde(skip)]
    pub compatibility_requirements: BTreeMap<String, Span>,
    #[serde(skip)]
    exclusions: Vec<CfgExclusion>,
    #[serde(skip)]
    scope: ExclusionScope,
    #[serde(skip)]
    last_exclusion: Option<ExcludedCondition>,
}

/// 条件不成立で除去した宣言を診断から参照するための情報。
#[derive(Debug, Clone)]
pub struct CfgExclusion {
    pub name: String,
    pub qualified_name: Option<String>,
    pub visible_in: Option<Span>,
    pub public: bool,
    pub kind: CfgBindingKind,
    pub source_module: Option<String>,
    pub attribute_span: Span,
    pub predicate: String,
    pub uses_capability: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfgBindingKind {
    Value,
    Type,
    Effect,
    ActivePattern,
}

impl CfgBindingKind {
    pub fn is_value_or_type(self) -> bool {
        matches!(self, Self::Value | Self::Type)
    }
}

#[derive(Debug, Clone, Default)]
struct ExclusionScope {
    module: Option<String>,
    span: Option<Span>,
    block: bool,
    private_namespace: bool,
}

#[derive(Debug, Clone)]
struct ExcludedCondition {
    span: Span,
    predicate: String,
    uses_capability: bool,
}

impl CfgProvenance {
    fn record_excluded_decl(&mut self, decl: &Decl) {
        if let DeclKind::Effect(effect) = &decl.kind {
            self.record_excluded_effect(effect);
            return;
        }
        let after = (self.scope.block
            && matches!(
                decl.kind,
                DeclKind::Let { .. } | DeclKind::Var { .. } | DeclKind::Const { .. }
            ))
        .then_some(decl.span.end);
        let kind = match decl.kind {
            DeclKind::Type { .. }
            | DeclKind::Struct(_)
            | DeclKind::Enum(_)
            | DeclKind::Trait(_) => CfgBindingKind::Type,
            _ => CfgBindingKind::Value,
        };
        self.record_excluded(
            crate::parser::declaration_binding_names(decl),
            &decl.visibility,
            after,
            kind,
        );
    }

    fn record_excluded_effect(&mut self, effect: &EffectDecl) {
        let mut names = vec![effect.name.name.clone()];
        names.extend(
            effect
                .operations
                .iter()
                .map(|operation| format!("{}.{}", effect.name.name, operation.name.name)),
        );
        self.record_excluded(names, &Visibility::Private, None, CfgBindingKind::Effect);
    }

    fn record_excluded_active_pattern(&mut self, pattern: &ActivePatternDecl) {
        self.record_excluded(
            vec![pattern.name.name.clone()],
            &pattern.visibility,
            None,
            CfgBindingKind::ActivePattern,
        );
    }

    fn record_excluded(
        &mut self,
        names: Vec<String>,
        visibility: &Visibility,
        after: Option<u32>,
        kind: CfgBindingKind,
    ) {
        let condition = self
            .last_exclusion
            .as_ref()
            .expect("偽になった @cfg 条件が記録されている");
        let scope = &self.scope;
        let visible_in = scope
            .span
            .map(|span| Span::new(after.unwrap_or(span.start), span.end));
        self.exclusions.extend(names.into_iter().map(|name| {
            CfgExclusion {
                qualified_name: scope
                    .module
                    .as_ref()
                    .filter(|_| !scope.block)
                    .map(|module| format!("{module}.{name}")),
                name,
                visible_in,
                public: !scope.block
                    && !scope.private_namespace
                    && *visibility == Visibility::Public,
                kind,
                source_module: None,
                attribute_span: condition.span,
                predicate: condition.predicate.clone(),
                uses_capability: condition.uses_capability,
            }
        }));
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CfgEnvironmentSnapshot {
    pub values: BTreeMap<String, String>,
    pub features: BTreeSet<String>,
    pub capabilities: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CfgDecision {
    pub target: String,
    pub span: Span,
    pub predicate: String,
    pub adopted: bool,
    pub reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgError {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

/// Key accepted by `@cfg`. The evaluator only handles the keys defined here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CfgKey {
    Target,
    TargetOs,
    TargetFamily,
    TargetArch,
    TargetAbi,
    TargetProfile,
    Feature,
    Capability,
}

impl CfgKey {
    fn parse(name: &str, span: Span) -> Result<Self, CfgError> {
        match name {
            "target" => Ok(Self::Target),
            "target_os" => Ok(Self::TargetOs),
            "target_family" => Ok(Self::TargetFamily),
            "target_arch" => Ok(Self::TargetArch),
            "target_abi" => Ok(Self::TargetAbi),
            "target_profile" => Ok(Self::TargetProfile),
            "feature" => Ok(Self::Feature),
            "capability" => Ok(Self::Capability),
            _ => Err(CfgError {
                code: "language.cfg.unknown_key",
                message: format!("未知の @cfg key `{name}` です。"),
                span,
            }),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::TargetOs => "target_os",
            Self::TargetFamily => "target_family",
            Self::TargetArch => "target_arch",
            Self::TargetAbi => "target_abi",
            Self::TargetProfile => "target_profile",
            Self::Feature => "feature",
            Self::Capability => "capability",
        }
    }

    fn is_singleton_target_dimension(self) -> bool {
        !matches!(self, Self::Feature | Self::Capability)
    }
}

/// Typed predicate AST extracted from the validated configuration sublanguage of the general expression AST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgPredicate {
    Equals {
        key: CfgKey,
        value: String,
        span: Span,
    },
    All {
        predicates: Vec<Self>,
        span: Span,
    },
    Any {
        predicates: Vec<Self>,
        span: Span,
    },
    Not {
        predicate: Box<Self>,
        span: Span,
    },
    Invalid {
        error: CfgError,
    },
}

impl CfgPredicate {
    fn diagnostic_text(&self) -> String {
        match self {
            Self::Equals { key, value, .. } => format!("{}: {value:?}", key.name()),
            Self::All { predicates, .. } | Self::Any { predicates, .. } => {
                let name = if matches!(self, Self::All { .. }) {
                    "all"
                } else {
                    "any"
                };
                let arguments = predicates
                    .iter()
                    .map(Self::diagnostic_text)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{name}({arguments})")
            }
            Self::Not { predicate, .. } => format!("not({})", predicate.diagnostic_text()),
            Self::Invalid { .. } => "…".into(),
        }
    }

    fn uses_capability(&self) -> bool {
        match self {
            Self::Equals { key, .. } => *key == CfgKey::Capability,
            Self::All { predicates, .. } | Self::Any { predicates, .. } => {
                predicates.iter().any(Self::uses_capability)
            }
            Self::Not { predicate, .. } => predicate.uses_capability(),
            Self::Invalid { .. } => false,
        }
    }

    pub fn parse(expr: &Expr) -> Result<Self, CfgError> {
        match &expr.kind {
            ExprKind::Call { callee, args } => {
                let name = identifier(callee).ok_or_else(|| malformed(expr.span))?;
                let predicates = args
                    .iter()
                    .map(Self::parse)
                    .collect::<Result<Vec<_>, _>>()?;
                match name {
                    "all" => {
                        let mut equalities = BTreeMap::new();
                        for predicate in &predicates {
                            if let Self::Equals { key, value, .. } = predicate {
                                if key.is_singleton_target_dimension()
                                    && equalities
                                        .insert(*key, value.as_str())
                                        .is_some_and(|previous| previous != value)
                                {
                                    return Err(CfgError {
                                        code: "language.cfg.contradictory_predicate",
                                        message: format!(
                                            "@cfg all(...) 内で `{}` の条件が矛盾しています。",
                                            key.name()
                                        ),
                                        span: expr.span,
                                    });
                                }
                            }
                        }
                        Ok(Self::All {
                            predicates,
                            span: expr.span,
                        })
                    }
                    "any" => Ok(Self::Any {
                        predicates,
                        span: expr.span,
                    }),
                    "not" if predicates.len() == 1 => Ok(Self::Not {
                        predicate: Box::new(predicates.into_iter().next().expect("length checked")),
                        span: expr.span,
                    }),
                    "not" => Err(malformed(expr.span)),
                    _ => Err(CfgError {
                        code: "language.cfg.unknown_operator",
                        message: format!("未知の @cfg 論理演算子 `{name}` です。"),
                        span: expr.span,
                    }),
                }
            }
            ExprKind::Assign { target, value } => {
                let name = identifier(target).ok_or_else(|| malformed(expr.span))?;
                let value = string_literal(value).ok_or_else(|| malformed(expr.span))?;
                match CfgKey::parse(name, expr.span) {
                    Ok(key) => Ok(Self::Equals {
                        key,
                        value: value.to_string(),
                        span: expr.span,
                    }),
                    Err(error) => Ok(Self::Invalid { error }),
                }
            }
            _ => Err(malformed(expr.span)),
        }
    }

    fn evaluate(&self, env: &CfgEnvironment) -> Result<bool, CfgError> {
        match self {
            Self::Equals { key, value, span } => match key {
                CfgKey::Feature => Ok(env.features.contains(value)),
                CfgKey::Capability => Ok(env.capabilities.contains(value)),
                _ => env
                    .values
                    .get(key.name())
                    .map(|actual| actual == value)
                    .ok_or_else(|| CfgError {
                        code: "language.cfg.environment_missing",
                        message: format!("@cfg の評価環境に `{}` がありません。", key.name()),
                        span: *span,
                    }),
            },
            Self::All { predicates, .. } => {
                for predicate in predicates {
                    if !predicate.evaluate(env)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Self::Any { predicates, .. } => {
                for predicate in predicates {
                    if predicate.evaluate(env)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Self::Not { predicate, .. } => predicate.evaluate(env).map(|value| !value),
            Self::Invalid { error } => Err(error.clone()),
        }
    }

    /// 肯定形で、その条件が成立するために必要なfeatureを集める。
    fn required_features(&self) -> BTreeSet<String> {
        match self {
            Self::Equals {
                key: CfgKey::Feature,
                value,
                ..
            } => BTreeSet::from([value.clone()]),
            Self::All { predicates, .. } => predicates
                .iter()
                .flat_map(Self::required_features)
                .collect(),
            Self::Any { predicates, .. } => predicates
                .iter()
                .map(Self::required_features)
                .reduce(|left, right| left.intersection(&right).cloned().collect())
                .unwrap_or_default(),
            _ => BTreeSet::new(),
        }
    }
}

impl CfgEnvironment {
    /// Builds an evaluation environment only when an explicit target or configuration extension is present.
    pub fn from_run_config(config: &RunConfig) -> Option<Self> {
        let target = config.extension("target");
        let cfg = config.extension("cfg");
        if target.is_none() && cfg.is_none() {
            return None;
        }
        let mut env = Self {
            values: BTreeMap::new(),
            features: BTreeSet::new(),
            capabilities: BTreeSet::new(),
            check_compatibility: config.config_compat().is_some_and(|resolved| {
                resolved.sources.feature_guard
                    != reml_runtime_core::config::ConfigCompatibilitySource::Default
            }),
        };
        if let Some(target) = target {
            insert_object_strings(&mut env.values, target);
            if let Some(extra) = target.get("extra") {
                insert_object_strings(&mut env.values, extra);
            }
            if let Some(requested) = target.get("requested") {
                insert_object_strings(&mut env.values, requested);
            }
            if let Some(profile) = target.get("profile_id").and_then(Value::as_str) {
                env.values.insert("target".into(), profile.into());
            }
            for (source, canonical) in [
                ("os", "target_os"),
                ("family", "target_family"),
                ("arch", "target_arch"),
                ("abi", "target_abi"),
                ("profile_id", "target_profile"),
            ] {
                if let Some(value) = env.values.get(source).cloned() {
                    env.values.insert(canonical.to_string(), value);
                }
            }
            insert_string_set(&mut env.features, target.get("features"));
            insert_string_set(&mut env.capabilities, target.get("capabilities"));
        }
        if let Some(cfg) = cfg {
            if let Some(values) = cfg.get("values") {
                insert_object_strings(&mut env.values, values);
            } else {
                insert_object_strings(&mut env.values, cfg);
            }
            insert_string_set(&mut env.features, cfg.get("features"));
            insert_string_set(&mut env.capabilities, cfg.get("capabilities"));
        }
        Some(env)
    }

    fn provenance(&self) -> CfgProvenance {
        let environment = CfgEnvironmentSnapshot {
            values: self.values.clone(),
            features: self.features.clone(),
            capabilities: self.capabilities.clone(),
        };
        let canonical = serde_json::to_vec(&environment)
            .expect("CfgEnvironmentSnapshot must serialize deterministically");
        CfgProvenance {
            schema_version: "reml.cfg-provenance/1",
            environment_sha256: format!("{:x}", Sha256::digest(canonical)),
            environment,
            decisions: Vec::new(),
            compatibility_requirements: BTreeMap::new(),
            exclusions: Vec::new(),
            scope: ExclusionScope::default(),
            last_exclusion: None,
        }
    }
}

fn insert_object_strings(values: &mut BTreeMap<String, String>, value: &Value) {
    if let Some(object) = value.as_object() {
        for (key, value) in object {
            if let Some(value) = value.as_str() {
                values.insert(key.clone(), value.to_string());
            }
        }
    }
}

fn insert_string_set(set: &mut BTreeSet<String>, value: Option<&Value>) {
    if let Some(values) = value.and_then(Value::as_array) {
        set.extend(values.iter().filter_map(Value::as_str).map(str::to_string));
    }
}

fn identifier(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(ident) => Some(&ident.name),
        _ => None,
    }
}

fn string_literal(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => Some(value),
        _ => None,
    }
}

fn malformed(span: Span) -> CfgError {
    CfgError {
        code: "language.cfg.malformed_predicate",
        message: "@cfg は key: \"value\" または all/any/not(...) で指定してください。".into(),
        span,
    }
}

fn render_condition(predicate: &Expr) -> String {
    match &predicate.kind {
        ExprKind::Assign { target, value } => {
            let key = identifier(target).map_or_else(|| target.render(), str::to_owned);
            let value =
                string_literal(value).map_or_else(|| value.render(), |value| format!("{value:?}"));
            format!("{key}: {value}")
        }
        ExprKind::Call { callee, args } => {
            let name = identifier(callee).map_or_else(|| callee.render(), str::to_owned);
            let arguments = args
                .iter()
                .map(render_condition)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{name}({arguments})")
        }
        _ => predicate.render(),
    }
}

fn enabled(
    attrs: &[Attribute],
    target: &str,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) -> bool {
    let conditions = attrs
        .iter()
        .filter(|attr| attr.name.name == "cfg")
        .flat_map(|attr| {
            attr.args
                .iter()
                .map(move |predicate| (attr.span, predicate, CfgPredicate::parse(predicate)))
        })
        .collect::<Vec<_>>();
    if env.check_compatibility {
        let requirements = conditions
            .iter()
            .filter_map(|(_, predicate, condition)| {
                condition
                    .as_ref()
                    .ok()
                    .map(|condition| (predicate.span, condition.required_features()))
            })
            .flat_map(|(span, features)| features.into_iter().map(move |feature| (feature, span)))
            .collect::<BTreeMap<_, _>>();
        if !requirements.is_empty() {
            let mut probe = env.clone();
            probe.features.extend(requirements.keys().cloned());
            if conditions.iter().all(|(_, _, condition)| {
                condition
                    .as_ref()
                    .is_ok_and(|condition| condition.evaluate(&probe) == Ok(true))
            }) {
                provenance.compatibility_requirements.extend(requirements);
            }
        }
    }
    for (attribute_span, predicate, parsed) in conditions {
        match parsed.and_then(|condition| condition.evaluate(env).map(|value| (value, condition))) {
            Ok((value, condition)) => {
                provenance.decisions.push(CfgDecision {
                    target: target.to_string(),
                    span: predicate.span,
                    predicate: render_condition(predicate),
                    adopted: value,
                    reason: if value {
                        "predicate_true"
                    } else {
                        "predicate_false_removed"
                    },
                });
                if !value {
                    provenance.last_exclusion = Some(ExcludedCondition {
                        span: attribute_span,
                        predicate: condition.diagnostic_text(),
                        uses_capability: condition.uses_capability(),
                    });
                    return false;
                }
            }
            Err(error) => {
                provenance.decisions.push(CfgDecision {
                    target: target.to_string(),
                    span: predicate.span,
                    predicate: render_condition(predicate),
                    adopted: false,
                    reason: "evaluation_error",
                });
                errors.push(error);
            }
        }
    }
    true
}

fn retain_function(
    function: &Function,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) -> bool {
    if enabled(&function.attrs, "function", env, errors, provenance) {
        return true;
    }
    provenance.record_excluded(
        vec![function.binding_key()],
        &function.visibility,
        None,
        CfgBindingKind::Value,
    );
    false
}

fn retain_effect(
    effect: &EffectDecl,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) -> bool {
    if enabled(&effect.attrs, "effect", env, errors, provenance) {
        return true;
    }
    provenance.record_excluded_effect(effect);
    false
}

fn retain_active_pattern(
    pattern: &ActivePatternDecl,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) -> bool {
    if enabled(&pattern.attrs, "active_pattern", env, errors, provenance) {
        return true;
    }
    provenance.record_excluded_active_pattern(pattern);
    false
}

/// Removes excluded declarations from a module before type checking.
pub fn prune_module(module: &mut Module, env: &CfgEnvironment) -> Vec<CfgError> {
    prune_module_with_provenance(module, env).0
}

/// Prunes a module and returns the evaluated conditions and the environment digest.
pub fn prune_module_with_provenance(
    module: &mut Module,
    env: &CfgEnvironment,
) -> (Vec<CfgError>, CfgProvenance) {
    let mut errors = Vec::new();
    let mut provenance = env.provenance();
    module.cfg_exclusions.clear();
    if module
        .header
        .as_ref()
        .is_some_and(|header| !enabled(&header.attrs, "module", env, &mut errors, &mut provenance))
    {
        for function in &module.functions {
            provenance.record_excluded(
                vec![function.binding_key()],
                &function.visibility,
                None,
                CfgBindingKind::Value,
            );
        }
        for effect in &module.effects {
            provenance.record_excluded_effect(effect);
        }
        for pattern in &module.active_patterns {
            provenance.record_excluded_active_pattern(pattern);
        }
        for declaration in &module.decls {
            provenance.record_excluded_decl(declaration);
        }
        module.cfg_exclusions = std::mem::take(&mut provenance.exclusions);
        module.effects.clear();
        module.functions.clear();
        module.active_patterns.clear();
        module.decls.clear();
        module.exprs.clear();
        return (errors, provenance);
    }
    module
        .effects
        .retain(|decl| retain_effect(decl, env, &mut errors, &mut provenance));
    module
        .functions
        .retain(|decl| retain_function(decl, env, &mut errors, &mut provenance));
    module
        .active_patterns
        .retain(|decl| retain_active_pattern(decl, env, &mut errors, &mut provenance));
    module
        .decls
        .retain_mut(|decl| prune_decl(decl, env, &mut errors, &mut provenance));
    for function in &mut module.functions {
        prune_expr(&mut function.body, env, &mut errors, &mut provenance);
    }
    for pattern in &mut module.active_patterns {
        prune_expr(&mut pattern.body, env, &mut errors, &mut provenance);
    }
    for expression in &mut module.exprs {
        prune_expr(expression, env, &mut errors, &mut provenance);
    }
    module.cfg_exclusions = std::mem::take(&mut provenance.exclusions);
    (errors, provenance)
}

fn prune_body(
    body: &mut ModuleBody,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) {
    body.effects
        .retain(|decl| retain_effect(decl, env, errors, provenance));
    body.functions
        .retain(|decl| retain_function(decl, env, errors, provenance));
    body.active_patterns
        .retain(|decl| retain_active_pattern(decl, env, errors, provenance));
    body.decls
        .retain_mut(|decl| prune_decl(decl, env, errors, provenance));
    for function in &mut body.functions {
        prune_expr(&mut function.body, env, errors, provenance);
    }
    for pattern in &mut body.active_patterns {
        prune_expr(&mut pattern.body, env, errors, provenance);
    }
    for expression in &mut body.exprs {
        prune_expr(expression, env, errors, provenance);
    }
}

fn prune_decl(
    decl: &mut Decl,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) -> bool {
    if !enabled(&decl.attrs, "declaration", env, errors, provenance) {
        provenance.record_excluded_decl(decl);
        return false;
    }
    match &mut decl.kind {
        DeclKind::Let { value, .. }
        | DeclKind::Var { value, .. }
        | DeclKind::Const { value, .. } => prune_expr(value, env, errors, provenance),
        DeclKind::Module(module) => {
            let name = module.path.render();
            let path = provenance
                .scope
                .module
                .as_ref()
                .map_or_else(|| name.clone(), |parent| format!("{parent}.{name}"));
            let private_namespace = provenance.scope.private_namespace
                || provenance.scope.block
                || decl.visibility != Visibility::Public;
            let scope = std::mem::replace(
                &mut provenance.scope,
                ExclusionScope {
                    module: Some(path),
                    span: Some(module.span),
                    block: false,
                    private_namespace,
                },
            );
            prune_body(&mut module.body, env, errors, provenance);
            provenance.scope = scope;
        }
        DeclKind::Test(test) => prune_expr(&mut test.body, env, errors, provenance),
        DeclKind::Macro(macro_decl) => prune_expr(&mut macro_decl.body, env, errors, provenance),
        DeclKind::ActorSpec(actor_spec) => {
            prune_expr(&mut actor_spec.body, env, errors, provenance)
        }
        DeclKind::Handler(handler) => {
            for entry in &mut handler.entries {
                match entry {
                    HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                        prune_expr(body, env, errors, provenance);
                    }
                }
            }
        }
        DeclKind::Impl(impl_decl) => {
            for item in &mut impl_decl.items {
                match item {
                    ImplItem::Function(function) => {
                        prune_expr(&mut function.body, env, errors, provenance)
                    }
                    ImplItem::Decl(decl) => {
                        let _ = prune_decl(decl, env, errors, provenance);
                    }
                }
            }
        }
        _ => {}
    }
    true
}

fn prune_expr(
    expr: &mut Expr,
    env: &CfgEnvironment,
    errors: &mut Vec<CfgError>,
    provenance: &mut CfgProvenance,
) {
    match &mut expr.kind {
        ExprKind::InterpolatedString { segments, .. } => {
            for segment in segments {
                if let InterpolatedStringSegment::Expr { expr } = segment {
                    prune_expr(expr, env, errors, provenance);
                }
            }
        }
        ExprKind::Block {
            attrs,
            statements,
            defers,
            ..
        } => {
            if !enabled(attrs, "block", env, errors, provenance) {
                statements.clear();
                defers.clear();
                return;
            }
            let scope = std::mem::replace(
                &mut provenance.scope,
                ExclusionScope {
                    module: None,
                    span: Some(expr.span),
                    block: true,
                    private_namespace: true,
                },
            );
            statements.retain_mut(|statement| match &mut statement.kind {
                StmtKind::Decl { decl } => prune_decl(decl, env, errors, provenance),
                StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
                    prune_expr(expr, env, errors, provenance);
                    true
                }
                StmtKind::Assign { target, value } => {
                    prune_expr(target, env, errors, provenance);
                    prune_expr(value, env, errors, provenance);
                    true
                }
                StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                    prune_expr(condition, env, errors, provenance);
                    true
                }
            });
            for deferred in defers {
                prune_expr(deferred, env, errors, provenance);
            }
            provenance.scope = scope;
        }
        ExprKind::Lambda { body, .. }
        | ExprKind::Unsafe { body }
        | ExprKind::Loop { body }
        | ExprKind::Defer { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Async { body, .. } => prune_expr(body, env, errors, provenance),
        ExprKind::Call { callee, args } => {
            prune_expr(callee, env, errors, provenance);
            for arg in args {
                prune_expr(arg, env, errors, provenance);
            }
        }
        ExprKind::PerformCall { call } => prune_expr(&mut call.argument, env, errors, provenance),
        ExprKind::Resume { value } => prune_expr(value, env, errors, provenance),
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            prune_expr(left, env, errors, provenance);
            prune_expr(right, env, errors, provenance);
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            prune_expr(condition, env, errors, provenance);
            prune_expr(then_branch, env, errors, provenance);
            if let Some(branch) = else_branch {
                prune_expr(branch, env, errors, provenance);
            }
        }
        ExprKind::Match { target, arms } => {
            prune_expr(target, env, errors, provenance);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    prune_expr(guard, env, errors, provenance);
                }
                prune_expr(&mut arm.body, env, errors, provenance);
            }
        }
        ExprKind::While {
            condition, body, ..
        } => {
            prune_expr(condition, env, errors, provenance);
            prune_expr(body, env, errors, provenance);
        }
        ExprKind::For { start, end, .. } => {
            prune_expr(start, env, errors, provenance);
            prune_expr(end, env, errors, provenance);
        }
        ExprKind::Handle { handle } => {
            prune_expr(&mut handle.target, env, errors, provenance);
            for entry in &mut handle.handler.entries {
                match entry {
                    HandlerEntry::Operation { body, .. } | HandlerEntry::Return { body, .. } => {
                        prune_expr(body, env, errors, provenance);
                    }
                }
            }
        }
        ExprKind::InlineAsm(asm) => {
            for output in &mut asm.outputs {
                prune_expr(&mut output.target, env, errors, provenance);
            }
            for input in &mut asm.inputs {
                prune_expr(&mut input.expr, env, errors, provenance);
            }
        }
        ExprKind::LlvmIr(ir) => {
            for input in &mut ir.inputs {
                prune_expr(input, env, errors, provenance);
            }
        }
        ExprKind::Unary { expr, .. }
        | ExprKind::AsCast { expr, .. }
        | ExprKind::Rec { expr }
        | ExprKind::Propagate { expr, .. }
        | ExprKind::Await { expr }
        | ExprKind::Spawn { expr }
        | ExprKind::Join { expr }
        | ExprKind::Yield { expr } => prune_expr(expr, env, errors, provenance),
        ExprKind::RecordUpdate { target, fields } => {
            prune_expr(target, env, errors, provenance);
            for field in fields {
                prune_expr(&mut field.value, env, errors, provenance);
            }
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            prune_expr(target, env, errors, provenance);
        }
        ExprKind::Index { target, index } => {
            prune_expr(target, env, errors, provenance);
            prune_expr(index, env, errors, provenance);
        }
        ExprKind::Break { value: Some(value) } | ExprKind::Return { value: Some(value) } => {
            prune_expr(value, env, errors, provenance);
        }
        ExprKind::Break { value: None } | ExprKind::Return { value: None } => {}
        ExprKind::Assign { target, value } => {
            prune_expr(target, env, errors, provenance);
            prune_expr(value, env, errors, provenance);
        }
        _ => {}
    }
}
