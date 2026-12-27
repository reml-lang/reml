//! 型位置を解決する前に、モジュールの段階付き宣言を依存順に評価する。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use super::super::ViolationNote;
use super::super::{
    collect_function_bindings, collect_pattern_binding_names, cursor_ownership, expression,
    finalize_typed_expr, infer_binding_with_value, insert_builtin_stdlib_trait_impls,
    seal_match_coverage_witnesses, validate_integer_constants, ConstraintSolver, Decl, DeclKind,
    Expr, FunctionContext, FunctionStats, Ident, InferState, LoopContextStack, Module, Pattern,
    PatternKind, Scheme, TraitImplIndex, TraitMethodImplIndex, Type, TypeAnnot, TypeEnv,
    TypeVarGen, TypecheckMetrics, TypecheckViolation, Visibility,
};
use super::{evaluate, typed};
use crate::typeck::env::ComptimeImplDependency;

#[derive(Clone, Copy)]
struct Declaration<'a> {
    decl: &'a Decl,
    name: &'a Ident,
    pattern: &'a Pattern,
    value: &'a Expr,
    annotation: Option<&'a TypeAnnot>,
}

#[derive(Clone, Copy)]
enum State {
    Resolving,
    Resolved,
    Failed,
}

struct Dependency<'a> {
    name: &'a str,
    through: Option<ComptimeImplDependency>,
}

pub(in crate::typeck::driver) fn resolve_declarations(
    module: &Module,
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    metrics: &mut TypecheckMetrics,
    violations: &mut Vec<TypecheckViolation>,
) {
    if !module
        .decls
        .iter()
        .any(|decl| matches!(decl.kind, DeclKind::Let { comptime: true, .. }))
    {
        return;
    }
    let names = HashSet::new();
    let methods = TraitMethodImplIndex::new();
    let mut implementations = TraitImplIndex::new();
    insert_builtin_stdlib_trait_impls(&mut implementations, env);
    let context = FunctionContext::module(&names, &methods, &implementations, None);
    resolve_in_context(
        &module.decls,
        runtime_bindings(module),
        context,
        env,
        var_gen,
        metrics,
        violations,
    );
}

pub(super) fn runtime_bindings(module: &Module) -> HashSet<String> {
    let mut names = module
        .functions
        .iter()
        .map(|function| function.name.name.clone())
        .collect::<HashSet<_>>();
    for declaration in &module.decls {
        match &declaration.kind {
            DeclKind::Let {
                comptime: false,
                pattern,
                ..
            }
            | DeclKind::Var { pattern, .. } => {
                collect_pattern_binding_names(pattern, &mut names);
            }
            DeclKind::Const {
                comptime: false,
                name,
                ..
            } => {
                names.insert(name.name.clone());
            }
            _ => {}
        }
    }
    names
}

pub(super) fn resolve_in_context(
    decls: &[Decl],
    runtime: HashSet<String>,
    context: FunctionContext<'_>,
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    metrics: &mut TypecheckMetrics,
    violations: &mut Vec<TypecheckViolation>,
) {
    let mut declarations = BTreeMap::new();
    for decl in decls {
        match &decl.kind {
            DeclKind::Let {
                comptime: true,
                pattern,
                value,
                type_annotation,
            } => {
                let PatternKind::Var(name) = &pattern.kind else {
                    continue;
                };
                let declaration = Declaration {
                    decl,
                    name,
                    pattern,
                    value,
                    annotation: type_annotation.as_ref(),
                };
                if declarations
                    .insert(name.name.as_str(), declaration)
                    .is_some()
                {
                    violations.push(duplicate(name));
                }
            }
            _ => {}
        }
    }
    let mut resolver = Resolver {
        names: declarations.keys().map(|name| (*name).to_owned()).collect(),
        declarations,
        runtime,
        states: HashMap::new(),
        stack: Vec::new(),
        env,
        var_gen,
        metrics,
        violations,
        context,
    };
    let roots = resolver.declarations.values().copied().collect::<Vec<_>>();
    for declaration in &roots {
        if resolver.runtime.contains(&declaration.name.name) {
            resolver.violations.push(duplicate(declaration.name));
            resolver
                .states
                .insert(&declaration.name.name, State::Failed);
        }
    }
    for declaration in roots {
        resolver.resolve(&declaration.name.name, None);
    }
}

fn duplicate(name: &Ident) -> TypecheckViolation {
    TypecheckViolation::record_field_error(
        name.span,
        "comptime.duplicate_declaration",
        format!(
            "同じモジュール内に名前 `{}` の宣言が重複しています。",
            name.name
        ),
    )
}

struct Resolver<'src, 'env> {
    declarations: BTreeMap<&'src str, Declaration<'src>>,
    names: HashSet<String>,
    runtime: HashSet<String>,
    states: HashMap<&'src str, State>,
    stack: Vec<Dependency<'src>>,
    env: &'env mut TypeEnv,
    var_gen: &'env mut TypeVarGen,
    metrics: &'env mut TypecheckMetrics,
    violations: &'env mut Vec<TypecheckViolation>,
    context: FunctionContext<'env>,
}

impl<'src> Resolver<'src, '_> {
    fn resolve(&mut self, name: &str, through: Option<ComptimeImplDependency>) -> bool {
        let declaration = self.declarations[name];
        let name = declaration.name.name.as_str();
        match self.states.get(name) {
            Some(State::Resolved) => return true,
            Some(State::Failed) => return false,
            Some(State::Resolving) => {
                let beginning = self
                    .stack
                    .iter()
                    .position(|part| part.name == name)
                    .unwrap_or_default();
                let path = &self.stack[beginning..];
                let mut notes = Vec::new();
                let mut cycle = vec![name];
                for (next, through) in path
                    .iter()
                    .skip(1)
                    .map(|node| (node.name, node.through.as_ref()))
                    .chain([(name, through.as_ref())])
                {
                    if let Some(implementation) = through {
                        cycle.push(&implementation.label);
                        let mut note = ViolationNote::plain(format!(
                            "`{}` の型を確定するために `{next}` を使います。",
                            implementation.label
                        ));
                        note.span = Some(implementation.span);
                        notes.push(note);
                    }
                    cycle.push(next);
                }
                let mut diagnostic = TypecheckViolation::record_field_error(
                    declaration.name.span,
                    "comptime.dependency_cycle",
                    format!(
                        "コンパイル時の宣言が循環参照しています（{}）。",
                        cycle.join(" → ")
                    ),
                );
                diagnostic.notes = notes;
                self.violations.push(diagnostic);
                return false;
            }
            None => {}
        }
        if self.stack.len() >= 128 {
            self.violations.push(TypecheckViolation::record_field_error(
                declaration.name.span,
                "comptime.resource_limit",
                "コンパイル時の宣言の依存が深さ128を超えています。".into(),
            ));
            self.states.insert(name, State::Failed);
            return false;
        }
        self.states.insert(name, State::Resolving);
        self.stack.push(Dependency { name, through });
        let resolved = self.resolve_initializer(declaration);
        self.stack.pop();
        self.states.insert(
            name,
            if resolved {
                State::Resolved
            } else {
                State::Failed
            },
        );
        resolved
    }

    fn resolve_initializer(&mut self, declaration: Declaration<'src>) -> bool {
        use expression::captures::referenced_parameters;
        let mut runtime = referenced_parameters(declaration.value, &self.runtime)
            .into_iter()
            .collect::<Vec<_>>();
        runtime.sort();
        if let Some(name) = runtime.first() {
            self.violations.push(TypecheckViolation::record_field_error(
                declaration.value.span,
                "comptime.runtime_dependency",
                format!("名前 `{name}` は実行時の宣言に解決されます。"),
            ));
            return false;
        }
        let mut dependencies = referenced_parameters(declaration.value, &self.names)
            .into_iter()
            .collect::<Vec<_>>();
        dependencies.sort();
        for name in dependencies {
            if !self.resolve(&name, None) {
                return false;
            }
        }
        loop {
            let mut scoped = self.env.enter_scope();
            let requests = scoped.track_comptime_length_requests();
            let mut diagnostics = Vec::new();
            let result = infer_initializer(
                declaration,
                &mut scoped,
                self.var_gen,
                self.metrics,
                &mut diagnostics,
                self.context,
            );
            let pending: Vec<_> = requests
                .borrow()
                .iter()
                .filter(|(name, _)| self.declarations.contains_key(name.as_str()))
                .filter(|(name, _)| {
                    !matches!(self.states.get(name.as_str()), Some(State::Resolved))
                })
                .map(|(name, through)| (name.clone(), through.clone()))
                .collect();
            if pending.is_empty() {
                self.violations.extend(diagnostics);
                if let Some((ty, value)) = result {
                    let name = &declaration.name.name;
                    self.env.insert(name, Scheme::simple(ty));
                    self.env.set_comptime_value(name, Arc::new(value));
                    return true;
                }
                return false;
            }
            for (dependency, through) in pending {
                if !self.resolve(&dependency, through) {
                    return false;
                }
            }
        }
    }
}

fn infer_initializer(
    declaration: Declaration<'_>,
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    metrics: &mut TypecheckMetrics,
    violations: &mut Vec<TypecheckViolation>,
    context: FunctionContext<'_>,
) -> Option<(Type, typed::TypedExpr)> {
    let mut solver = ConstraintSolver::new();
    let mut stats = FunctionStats::default();
    stats.local_bindings = collect_function_bindings(&[], declaration.value);
    let mut constraints = Vec::new();
    let mut dict_refs = super::super::DictRefDrafts::default();
    let mut loops = LoopContextStack::default();
    let mut state = InferState {
        env,
        var_gen,
        solver: &mut solver,
        constraints: &mut constraints,
        stats: &mut stats,
        metrics,
        violations,
        dict_refs: &mut dict_refs,
        context,
        loop_context: &mut loops,
    };
    let (mut draft, _) = infer_binding_with_value(
        declaration.pattern,
        declaration.value,
        &mut state,
        declaration.annotation,
        false,
    );
    expression::comparison::specialize_value_references(&mut draft, &mut state);
    let ty = env.lookup(&declaration.name.name)?.scheme.ty.clone();
    let value = finalize_typed_expr(draft, solver.substitution(), &env);
    validate_integer_constants(&value, violations);
    if violations.iter().any(|diagnostic| !diagnostic.is_warning()) {
        return None;
    }
    if !ty.free_type_variables().is_empty() {
        violations.push(TypecheckViolation::record_field_error(
            declaration.name.span,
            "comptime.unresolved_type",
            "コンパイル時の値には確定した型が必要です。".into(),
        ));
        return None;
    }
    let mut module = typed::TypedModule {
        module_bindings: vec![typed::TypedModuleBinding {
            name: declaration.name.name.clone(),
            span: declaration.decl.span,
            mutable: false,
            ty: value.ty.clone(),
            value,
        }],
        ..Default::default()
    };
    let (ownership_errors, _) = cursor_ownership::check(&module, env, false, None, None);
    violations.extend(ownership_errors);
    if let Err(reason) = seal_match_coverage_witnesses(&mut module) {
        violations.push(TypecheckViolation::record_field_error(
            declaration.decl.span,
            "comptime.evaluation_failed",
            reason,
        ));
    }
    if violations.iter().any(|diagnostic| !diagnostic.is_warning()) {
        return None;
    }
    match evaluate(&module.module_bindings[0].value, Some(&ty), env) {
        Ok(value) => {
            if declaration.decl.visibility == Visibility::Public
                && super::encode_package_value(&value)
                    .and_then(|value| {
                        super::decode_package_value(&value, &ty, declaration.name.span)
                    })
                    .is_none()
            {
                violations.push(TypecheckViolation::record_field_error(
                    declaration.name.span,
                    "comptime.result_not_embeddable",
                    "このコンパイル時の値はパッケージ成果物に埋め込めません。".into(),
                ));
                return None;
            }
            Some((ty, value))
        }
        Err(error) => {
            violations.push(error);
            None
        }
    }
}
