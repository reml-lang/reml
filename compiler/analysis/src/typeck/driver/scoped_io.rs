//! スコープ付きリソースの借用を、値・パターン・呼び出しを経由して追跡する。
use super::{
    push_typed_expr_children, typed, BTreeMap, BTreeSet, HashMap, HashSet, Span, StdApiId,
    TypecheckViolation,
};
use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;
use reml_contracts::trait_environment::{PackageScopedIoFunction, ScopedIoBorrowProjection};
use typed::{
    TypedExpr as Expr, TypedExprKind as Kind, TypedPattern, TypedPatternKind, TypedStmtKind,
};

const WITH_LINES: StdApiId = StdApiId::from_canonical_path("std.io.with_lines");
const WITH_STDIN_LINES: StdApiId = StdApiId::from_canonical_path("std.io.with_stdin_lines");
const WITH_READER: StdApiId = StdApiId::from_canonical_path("std.io.with_reader");
const WITH_WRITER: StdApiId = StdApiId::from_canonical_path("std.io.with_writer");
const WITH_ATOMIC_WRITER: StdApiId = StdApiId::from_canonical_path("std.io.fs.with_atomic_writer");
const WITH_LOCK: StdApiId = StdApiId::from_canonical_path("std.concurrency.sync.with_lock");
const WITH_PERMIT: StdApiId = StdApiId::from_canonical_path("std.concurrency.sync.with_permit");
const WITH_CHILD: StdApiId = StdApiId::from_canonical_path("std.os.process.with_child");
const BUFFERED: StdApiId = StdApiId::from_canonical_path("std.io.buffered");
const RESULT_OK: StdApiId = StdApiId::from_canonical_path("base.builtin.result.ok");
const RESULT_ERR: StdApiId = StdApiId::from_canonical_path("base.builtin.result.err");
const OPTION_SOME: StdApiId = StdApiId::from_canonical_path("base.builtin.option.some");
const RESULT_MAP: StdApiId = StdApiId::from_canonical_path("base.builtin.result.map");
const RESULT_MAP_ERROR: StdApiId = StdApiId::from_canonical_path("base.builtin.result.map_error");
const RESULT_AND_THEN: StdApiId = StdApiId::from_canonical_path("base.builtin.result.and_then");
const OPTION_MAP: StdApiId = StdApiId::from_canonical_path("base.builtin.option.map");
const OPTION_AND_THEN: StdApiId = StdApiId::from_canonical_path("base.builtin.option.and_then");

const STREAM_COPY: StdApiId = StdApiId::from_canonical_path("std.io.stream.copy");
const IO_TRAIT_DATA: &[StdApiId] = &[
    StdApiId::from_canonical_path("std.io.stream.read"),
    StdApiId::from_canonical_path("std.io.stream.read_exact"),
    StdApiId::from_canonical_path("std.io.stream.write"),
    StdApiId::from_canonical_path("std.io.stream.write_all"),
    StdApiId::from_canonical_path("std.io.stream.flush"),
    StdApiId::from_canonical_path("std.io.read_line"),
    StdApiId::from_canonical_path("std.io.csv.write_record"),
    StdApiId::from_canonical_path("std.io.json.read"),
    StdApiId::from_canonical_path("std.io.json.write"),
];
// 具象のネイティブ資源を借り、独立したデータを返す。
const IO_DATA: &[StdApiId] = &[
    StdApiId::from_canonical_path("std.io.decode_stream"),
    StdApiId::from_canonical_path("std.io.encode_stream"),
    StdApiId::from_canonical_path("std.os.process.kill"),
    StdApiId::from_canonical_path("std.os.process.try_wait"),
    StdApiId::from_canonical_path("std.os.process.wait"),
    StdApiId::from_canonical_path("std.os.process.terminate"),
    StdApiId::from_canonical_path("std.os.process.wait_output"),
];

pub(super) fn check<'a>(
    modules: &[&'a typed::TypedModule],
    names: &[HashMap<String, String>],
    imports: &[HashMap<&'a str, &'a PackageScopedIoFunction>],
    export_paths: Option<&[&str]>,
) -> (
    Vec<(usize, TypecheckViolation)>,
    Vec<PackageScopedIoFunction>,
) {
    let mut roots = Vec::new();
    let mut functions = HashMap::new();
    let mut definitions = HashMap::new();
    let mut globals = HashMap::new();
    for (module, items) in modules.iter().enumerate() {
        for function in &items.functions {
            let code = Code {
                module,
                body: &function.body,
                params: &function.params,
                recursive_name: None,
            };
            definitions.insert(definition_key(&function.definition), code);
            functions.insert((module, function.name.as_str()), code);
            roots.push(code);
        }
        for (params, body) in items.active_patterns.iter().map(|p| (&p.params, &p.body)) {
            roots.push(Code {
                module,
                body,
                params,
                recursive_name: None,
            });
        }
        for binding in &items.module_bindings {
            globals.insert((module, binding.name.as_str()), &binding.value);
            roots.push(Code {
                module,
                body: &binding.value,
                params: &[],
                recursive_name: None,
            });
        }
        for test in &items.tests {
            roots.push(Code {
                module,
                body: &test.body,
                params: &[],
                recursive_name: None,
            });
        }
    }
    let mut checker = Checker {
        functions,
        definitions,
        globals,
        modules,
        names,
        imports,
        imported_functions: HashMap::new(),
        imported_globals: HashMap::new(),
        global_values: HashMap::new(),
        active: Vec::new(),
        reported: HashSet::new(),
        violations: Vec::new(),
        summarizing: false,
    };
    if names.len() == modules.len() {
        for (&(module, name), &code) in &checker.functions {
            if let Some(linked) = names[module].get(name) {
                checker.imported_functions.insert(linked, code);
            }
        }
        for (&(module, name), &body) in &checker.globals {
            if let Some(linked) = names[module].get(name) {
                checker.imported_globals.insert(linked, (module, body));
            }
        }
    }
    if roots.iter().any(|root| mentions_scoped_io(root.body)) {
        for root in roots {
            checker.invoke_code(
                root,
                Environment::default(),
                vec![Value::unknown(); root.params.len()],
            );
        }
    }
    let violations = std::mem::take(&mut checker.violations);
    let summaries = export_paths.map_or_else(Vec::new, |paths| {
        checker.summarizing = true;
        modules
            .iter()
            .enumerate()
            .flat_map(|(module, typed)| {
                typed
                    .functions
                    .iter()
                    .filter(|function| function.is_public && function.name != "main")
                    .map(move |function| (module, function))
            })
            .filter_map(|(module, function)| checker.summarize(paths[module], module, function))
            .collect()
    });
    (violations, summaries)
}

fn definition_key(definition: &SemanticDefinitionIdentity) -> (&str, &str, &str) {
    (
        &definition.package_id,
        &definition.module_id,
        &definition.def_id,
    )
}

fn mentions_scoped_io(body: &Expr) -> bool {
    let mut pending = vec![body];
    while let Some(expr) = pending.pop() {
        if expr.std_api_id.and_then(scoped_callback_index).is_some() {
            return true;
        }
        push_typed_expr_children(expr, true, &mut pending);
    }
    false
}

fn scoped_callback_index(id: StdApiId) -> Option<usize> {
    match id {
        WITH_LINES | WITH_READER | WITH_WRITER | WITH_ATOMIC_WRITER => Some(1),
        WITH_STDIN_LINES => Some(0),
        WITH_LOCK => Some(2),
        WITH_PERMIT | WITH_CHILD => Some(3),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Site {
    module: usize,
    span: Span,
}

#[derive(Clone, Copy)]
struct Code<'a> {
    module: usize,
    body: &'a Expr,
    params: &'a [typed::TypedParam],
    recursive_name: Option<&'a str>,
}

impl PartialEq for Code<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.module == other.module && std::ptr::eq(self.body, other.body)
    }
}
impl Eq for Code<'_> {}

#[derive(Clone, PartialEq, Eq)]
struct Closure<'a> {
    code: Code<'a>,
    captures: HashMap<&'a str, Value<'a>>,
}

type Part = ScopedIoBorrowProjection;

/// A value can carry a borrow itself, carry one in an aggregate, or capture one in a callable.
#[derive(Clone, Default, PartialEq, Eq)]
struct Value<'a> {
    origins: HashSet<Site>,
    parts: BTreeMap<Part, Self>,
    functions: Vec<Closure<'a>>,
    standard: Vec<StdApiId>,
    package: Vec<&'a PackageScopedIoFunction>,
    unknown: bool,
}

impl<'a> Value<'a> {
    fn unknown() -> Self {
        Self {
            unknown: true,
            ..Self::default()
        }
    }

    fn borrowed(origin: Site) -> Self {
        Self {
            origins: HashSet::from([origin]),
            ..Self::default()
        }
    }

    fn callable(code: Code<'a>, captures: HashMap<&'a str, Self>) -> Self {
        Self {
            functions: vec![Closure { code, captures }],
            ..Self::default()
        }
    }

    fn standard(id: StdApiId) -> Self {
        Self {
            standard: vec![id],
            ..Self::default()
        }
    }

    fn package(contract: &'a PackageScopedIoFunction) -> Self {
        Self {
            package: vec![contract],
            ..Self::default()
        }
    }

    fn borrowed_result_paths(
        &self,
        origin: Site,
        path: &mut Vec<Part>,
        result: &mut BTreeSet<Vec<Part>>,
    ) {
        if self.origins.contains(&origin)
            || self.functions.iter().any(|function| {
                function
                    .captures
                    .values()
                    .any(|value| value.borrows().contains(&origin))
            })
        {
            result.insert(path.clone());
            return;
        }
        for (part, child) in &self.parts {
            path.push(part.clone());
            child.borrowed_result_paths(origin, path, result);
            path.pop();
        }
    }

    fn carry_result_borrow(&mut self, path: &[Part], origins: &HashSet<Site>) {
        let mut result = self;
        for part in path {
            result = result.parts.entry(part.clone()).or_default();
        }
        result.origins.extend(origins);
        result.unknown = true;
    }

    fn aggregate(parts: impl IntoIterator<Item = (Part, Self)>) -> Self {
        Self {
            parts: parts.into_iter().collect(),
            ..Self::default()
        }
    }

    fn project(&self, slot: Part) -> Self {
        let mut value = self.parts.get(&slot).cloned().unwrap_or_default();
        value.origins.extend(&self.origins);
        value.unknown |= self.unknown;
        value
    }

    fn all_origins(&self, output: &mut HashSet<Site>) {
        output.extend(&self.origins);
        for part in self.parts.values() {
            part.all_origins(output);
        }
        for closure in &self.functions {
            for capture in closure.captures.values() {
                capture.all_origins(output);
            }
        }
    }

    fn borrows(&self) -> HashSet<Site> {
        let mut origins = HashSet::new();
        self.all_origins(&mut origins);
        origins
    }

    fn merge(&mut self, other: Self) {
        self.origins.extend(other.origins);
        self.unknown |= other.unknown;
        for (key, value) in other.parts {
            self.parts.entry(key).or_default().merge(value);
        }
        for closure in other.functions {
            if !self.functions.contains(&closure) {
                self.functions.push(closure);
            }
        }
        for id in other.standard {
            if !self.standard.contains(&id) {
                self.standard.push(id);
            }
        }
        for contract in other.package {
            if !self.package.contains(&contract) {
                self.package.push(contract);
            }
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Environment<'a> {
    scopes: Vec<HashMap<&'a str, Value<'a>>>,
}

impl<'a> Environment<'a> {
    fn enter(&mut self) {
        self.scopes.push(HashMap::new());
    }
    fn leave(&mut self) {
        self.scopes.pop();
    }
    fn find(&self, name: &str) -> Option<&Value<'a>> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }
    fn insert(&mut self, name: &'a str, value: Value<'a>) {
        self.scopes.last_mut().unwrap().insert(name, value);
    }
    fn assign(&mut self, name: &str, value: Value<'a>) -> bool {
        if let Some(binding) = self
            .scopes
            .iter_mut()
            .rev()
            .find_map(|scope| scope.get_mut(name))
        {
            *binding = value;
            true
        } else {
            false
        }
    }
    fn join(&mut self, other: Self) {
        for (scope, update) in self.scopes.iter_mut().zip(other.scopes) {
            for (name, value) in update {
                if let Some(existing) = scope.get_mut(name) {
                    existing.merge(value);
                }
            }
        }
    }
    fn pattern(&mut self, pattern: &'a TypedPattern, value: &Value<'a>) {
        match &pattern.kind {
            TypedPatternKind::Var { name } => self.insert(name, value.clone()),
            TypedPatternKind::Binding { name, pattern, .. } => {
                self.insert(name, value.clone());
                self.pattern(pattern, value);
            }
            TypedPatternKind::Record { fields, .. } => {
                for field in fields {
                    let member = value.project(Part::Field(field.key.clone()));
                    if let Some(pattern) = &field.value {
                        self.pattern(pattern, &member);
                    } else {
                        self.insert(&field.key, member);
                    }
                }
            }
            TypedPatternKind::Tuple { elements } => {
                for (index, element) in elements.iter().enumerate() {
                    self.pattern(element, &value.project(Part::Element(index)));
                }
            }
            TypedPatternKind::Constructor { name, args } => {
                for (index, argument) in args.iter().enumerate() {
                    self.pattern(argument, &value.project(variant(name, index)));
                }
            }
            TypedPatternKind::Or { variants } => {
                let mut bindings: HashMap<&str, Value<'a>> = HashMap::new();
                for alternative in variants {
                    let mut branch = self.clone();
                    branch.enter();
                    branch.pattern(alternative, value);
                    for (name, item) in branch.scopes.pop().unwrap() {
                        bindings.entry(name).or_default().merge(item);
                    }
                }
                self.scopes.last_mut().unwrap().extend(bindings);
            }
            TypedPatternKind::Slice { elements } => {
                let members = collection_elements(value);
                for element in elements {
                    match element {
                        typed::TypedSlicePatternItem::Element(pattern) => {
                            self.pattern(pattern, &members)
                        }
                        typed::TypedSlicePatternItem::Rest { ident: Some(name) } => {
                            self.insert(name, value.clone())
                        }
                        typed::TypedSlicePatternItem::Rest { ident: None } => {}
                    }
                }
            }
            TypedPatternKind::ActivePattern {
                argument: Some(pattern),
                ..
            } => {
                self.pattern(
                    pattern,
                    &Value {
                        origins: value.borrows(),
                        unknown: true,
                        ..Value::default()
                    },
                );
            }
            _ => {}
        }
    }
}

fn variant(name: &str, index: usize) -> Part {
    let name = name.rsplit([':', '.']).next().unwrap_or(name);
    Part::Variant(name.into(), index)
}

fn collection_elements<'a>(value: &Value<'a>) -> Value<'a> {
    let mut element = Value {
        origins: value.origins.clone(),
        unknown: value.unknown,
        ..Value::default()
    };
    for (slot, member) in &value.parts {
        if matches!(slot, Part::Element(_) | Part::Variant(_, _)) {
            element.merge(member.clone());
        }
    }
    element
}

fn uses_active_pattern(pattern: &TypedPattern) -> bool {
    match &pattern.kind {
        TypedPatternKind::ActivePattern { .. } => true,
        TypedPatternKind::Tuple { elements: children }
        | TypedPatternKind::Or { variants: children }
        | TypedPatternKind::Constructor { args: children, .. } => {
            children.iter().any(uses_active_pattern)
        }
        TypedPatternKind::Binding { pattern, .. } => uses_active_pattern(pattern),
        TypedPatternKind::Record { fields, .. } => fields.iter().any(|field| {
            field.value.as_deref().is_some_and(uses_active_pattern)
        }),
        TypedPatternKind::Slice { elements } => elements.iter().any(|element| {
            matches!(element, typed::TypedSlicePatternItem::Element(pattern) if uses_active_pattern(pattern))
        }),
        _ => false,
    }
}

struct Checker<'a, 'names> {
    functions: HashMap<(usize, &'a str), Code<'a>>,
    definitions: HashMap<(&'a str, &'a str, &'a str), Code<'a>>,
    globals: HashMap<(usize, &'a str), &'a Expr>,
    modules: &'names [&'a typed::TypedModule],
    names: &'names [HashMap<String, String>],
    imports: &'names [HashMap<&'a str, &'a PackageScopedIoFunction>],
    imported_functions: HashMap<&'names str, Code<'a>>,
    imported_globals: HashMap<&'names str, (usize, &'a Expr)>,
    global_values: HashMap<Site, Value<'a>>,
    active: Vec<Closure<'a>>,
    reported: HashSet<(Site, &'static str)>,
    violations: Vec<(usize, TypecheckViolation)>,
    summarizing: bool,
}

impl<'a> Checker<'a, '_> {
    fn uses_only_native_stream_methods(&self, module: usize, expr: &Expr) -> bool {
        let Some(id) = expr.std_api_id else {
            return false;
        };
        let arity = if id == STREAM_COPY {
            2
        } else if IO_TRAIT_DATA.contains(&id) {
            1
        } else {
            return false;
        };
        // 呼び出しには、引数を準備するときに使ったwitnessも付く。
        expr.dict_ref_ids.len() >= arity
            && expr.dict_ref_ids.iter().all(|&index| {
                self.modules[module]
                    .dict_refs
                    .get(index)
                    .and_then(|dict| dict.witness.as_ref())
                    .is_some_and(typed::TraitWitness::is_native_io_resource)
            })
    }

    /// `std.io.binary` の関数は、標準の `Reader` か `Writer` を借り、独立したデータを返す。
    fn uses_native_io_resource(&self, module: usize, expr: &Expr) -> bool {
        expr.dict_ref_ids.iter().any(|&index| {
            self.modules[module]
                .dict_refs
                .get(index)
                .and_then(|dict| dict.witness.as_ref())
                .is_some_and(typed::TraitWitness::is_native_io_resource)
        })
    }

    fn summarize(
        &mut self,
        path: &str,
        module: usize,
        function: &'a typed::TypedFunction,
    ) -> Option<PackageScopedIoFunction> {
        let code = self.functions[&(module, function.name.as_str())];
        let mut arguments = BTreeMap::new();
        for (index, param) in code.params.iter().enumerate() {
            if matches!(
                param.ty.as_str(),
                "Unit"
                    | "Bool"
                    | "Char"
                    | "Str"
                    | "String"
                    | "Float"
                    | "Float32"
                    | "Float64"
                    | "Int"
                    | "Int8"
                    | "Int16"
                    | "Int32"
                    | "Int64"
                    | "UInt"
                    | "UInt8"
                    | "UInt16"
                    | "UInt32"
                    | "UInt64"
            ) {
                continue;
            }
            self.global_values.clear();
            self.reported.clear();
            self.violations.clear();
            let origin = Site {
                module,
                span: param.span,
            };
            let mut args = vec![Value::unknown(); code.params.len()];
            args[index].origins.insert(origin);
            let result = self.invoke_code(code, Environment::default(), args);
            if self.violations.is_empty() {
                let mut paths = BTreeSet::new();
                result.borrowed_result_paths(origin, &mut Vec::new(), &mut paths);
                arguments.insert(index, paths);
            }
        }
        (!arguments.is_empty()).then(|| PackageScopedIoFunction {
            module_path: path.trim_start_matches("::").to_owned(),
            name: function.name.clone(),
            arity: code.params.len(),
            arguments,
        })
    }

    fn violation(&mut self, site: Site, message: &'static str) {
        if self.reported.insert((site, message)) {
            self.violations.push((
                site.module,
                TypecheckViolation::scoped_io_borrow_escape(site.span, message),
            ));
        }
    }

    fn read(&mut self, module: usize, name: &str, env: &Environment<'a>) -> Value<'a> {
        if let Some(local) = env.find(name) {
            return local.clone();
        }
        let linked = self.names.get(module).and_then(|names| names.get(name));
        if let Some(&code) = self
            .functions
            .get(&(module, name))
            .or_else(|| linked.and_then(|name| self.imported_functions.get(name.as_str())))
        {
            return Value::callable(code, HashMap::new());
        }
        if let Some(contract) = self
            .imports
            .get(module)
            .and_then(|imports| imports.get(name))
        {
            return Value::package(contract);
        }
        let global = self
            .globals
            .get(&(module, name))
            .map(|&body| (module, body))
            .or_else(|| linked.and_then(|name| self.imported_globals.get(name.as_str()).copied()));
        if let Some((module, body)) = global {
            let site = Site {
                module,
                span: body.span,
            };
            if let Some(cached) = self.global_values.get(&site) {
                return cached.clone();
            }
            self.global_values.insert(site, Value::unknown());
            let mut global_env = Environment::default();
            global_env.enter();
            let value = self.expression(module, body, &mut global_env, &mut Value::default());
            self.global_values.insert(site, value.clone());
            return value;
        }
        Value::unknown()
    }

    fn invoke_code(
        &mut self,
        code: Code<'a>,
        mut env: Environment<'a>,
        args: Vec<Value<'a>>,
    ) -> Value<'a> {
        let captures = env.scopes.first().cloned().unwrap_or_default();
        env.enter();
        if let Some(name) = code.recursive_name {
            env.insert(name, Value::callable(code, captures));
        }
        for (param, actual) in code.params.iter().zip(args) {
            if let Some(pattern) = &param.pattern {
                self.bind_pattern(code.module, &mut env, pattern, &actual);
            }
            env.insert(&param.name, actual);
        }
        let invocation = Closure {
            code,
            captures: env
                .scopes
                .iter()
                .flatten()
                .map(|(name, value)| (*name, value.clone()))
                .collect(),
        };
        if self.active.contains(&invocation) {
            let mut result = Value::unknown();
            for value in invocation.captures.values() {
                value.all_origins(&mut result.origins);
            }
            return result;
        }
        // Recursive aggregates can grow without changing the source sites of the borrows.
        if self.active.iter().filter(|call| call.code == code).count() >= 12 {
            let mut borrows = HashSet::new();
            for value in invocation.captures.values() {
                value.all_origins(&mut borrows);
            }
            for origin in borrows {
                self.violation(
                    origin,
                    "再帰呼び出しを通じて リソースの借用がスコープ内に留まることを確認できません",
                );
            }
            return Value::unknown();
        }
        self.active.push(invocation);
        let mut returned = Value::default();
        let tail = self.expression(code.module, code.body, &mut env, &mut returned);
        returned.merge(tail);
        self.active.pop();
        returned
    }

    fn invoke(&mut self, site: Site, fun: Value<'a>, args: &[Value<'a>]) -> Value<'a> {
        let mut result = Value::default();
        for closure in &fun.functions {
            let env = Environment {
                scopes: vec![closure.captures.clone()],
            };
            result.merge(self.invoke_code(closure.code, env, args.to_vec()));
        }
        for id in &fun.standard {
            if let Some(index) = scoped_callback_index(*id) {
                let Some(callback) = args.get(index) else {
                    continue;
                };
                let mut argument = Value::borrowed(site);
                if matches!(*id, WITH_LINES | WITH_STDIN_LINES) {
                    argument = Value::aggregate([(Part::IteratorSource, argument)]);
                }
                let returned = self.invoke(site, callback.clone(), &[argument]);
                if returned.borrows().contains(&site) {
                    self.violation(
                        site,
                        "コールバックの戻り値はリソースの借用をスコープの外へ持ち出します",
                    );
                }
                result.merge(returned);
            } else {
                result.merge(self.invoke_standard(site, *id, args));
            }
        }
        for contract in &fun.package {
            result.unknown = true;
            if args.len() != contract.arity {
                self.check_unresolved_call(site, args);
                continue;
            }
            for (index, arg) in args.iter().enumerate() {
                let origins = arg.borrows();
                if origins.is_empty() {
                    continue;
                }
                if let Some(paths) = contract.arguments.get(&index) {
                    for path in paths {
                        result.carry_result_borrow(path, &origins);
                    }
                } else {
                    self.check_unresolved_call(site, std::slice::from_ref(arg));
                }
            }
        }
        if fun.unknown
            || (fun.functions.is_empty() && fun.standard.is_empty() && fun.package.is_empty())
        {
            self.check_unresolved_call(site, args);
            self.check_unresolved_call(site, std::slice::from_ref(&fun));
            result.unknown = true;
        }
        result
    }

    fn invoke_standard(&mut self, site: Site, id: StdApiId, args: &[Value<'a>]) -> Value<'a> {
        if id == BUFFERED {
            if let Some(reader) = args.first() {
                return Value::aggregate([
                    (variant("Ok", 0), reader.clone()),
                    (
                        variant("Err", 0),
                        Value::aggregate([(Part::Field("reader".into()), reader.clone())]),
                    ),
                ]);
            }
        }
        let constructor = match id {
            RESULT_OK => "Ok",
            RESULT_ERR => "Err",
            OPTION_SOME => "Some",
            _ => "",
        };
        if !constructor.is_empty() {
            if let Some(value) = args.first() {
                return Value::aggregate([(variant(constructor, 0), value.clone())]);
            }
        }
        let mapped_variant = match id {
            RESULT_MAP | RESULT_AND_THEN => "Ok",
            RESULT_MAP_ERROR => "Err",
            OPTION_MAP | OPTION_AND_THEN => "Some",
            _ => "",
        };
        if !mapped_variant.is_empty() {
            if let [container, callback] = args {
                let key = variant(mapped_variant, 0);
                let mut result = container.clone();
                result.parts.remove(&key);
                if container.unknown || container.parts.contains_key(&key) {
                    let value =
                        self.invoke(site, callback.clone(), &[container.project(key.clone())]);
                    if matches!(id, RESULT_AND_THEN | OPTION_AND_THEN) {
                        result.merge(value);
                    } else {
                        result.parts.insert(key, value);
                    }
                }
                return result;
            }
        }
        if !IO_DATA.contains(&id) {
            self.check_unresolved_call(site, args);
        }
        Value::unknown()
    }

    fn check_unresolved_call(&mut self, site: Site, args: &[Value<'a>]) {
        if args.iter().any(|arg| !arg.borrows().is_empty()) {
            self.violation(
                site,
                "呼び出し先で リソースの借用がスコープ内に留まることを確認できません",
            );
        }
    }

    fn bind_pattern(
        &mut self,
        module: usize,
        env: &mut Environment<'a>,
        pattern: &'a TypedPattern,
        value: &Value<'a>,
    ) {
        if uses_active_pattern(pattern) {
            self.check_unresolved_call(
                Site {
                    module,
                    span: pattern.span,
                },
                std::slice::from_ref(value),
            );
        }
        env.pattern(pattern, value);
    }

    fn expression(
        &mut self,
        module: usize,
        expr: &'a Expr,
        env: &mut Environment<'a>,
        returned: &mut Value<'a>,
    ) -> Value<'a> {
        let site = Site {
            module,
            span: expr.span,
        };
        if self.summarizing
            && matches!(
                expr.kind,
                Kind::Unknown
                    | Kind::Unsafe { .. }
                    | Kind::Handle { .. }
                    | Kind::Asm { .. }
                    | Kind::LlvmIr { .. }
            )
        {
            self.violation(
                site,
                "この式を経由する リソースの借用の流れを確認できません",
            );
        }
        match &expr.kind {
            Kind::Identifier { ident } => expr
                .std_api_id
                .map(Value::standard)
                .unwrap_or_else(|| self.read(module, &ident.name, env)),
            Kind::Call {
                callee,
                args,
                qualified,
                resolved_function,
                extern_binding,
                is_constructor,
                evaluation_order,
                ..
            } => {
                let mut fun = self.expression(module, callee, env, returned);
                if let Some(id) = expr.std_api_id {
                    fun = Value::standard(id);
                } else if args
                    .last()
                    .is_some_and(|callback| callback.span == expr.span)
                    && matches!(
                        &callee.kind,
                        Kind::Identifier { ident } if ident.name == "reml_std_io_buffered_with_reader_v2"
                    )
                {
                    // The buffered call has already been lowered to the internal callback ABI.
                    fun = Value::standard(BUFFERED);
                } else if extern_binding.is_some() {
                    fun = Value::unknown();
                } else if let Some(code) = resolved_function
                    .as_deref()
                    .and_then(|identity| self.definitions.get(&definition_key(identity)))
                {
                    fun = Value::callable(*code, HashMap::new());
                }
                let mut values = vec![Value::default(); args.len()];
                if evaluation_order.is_empty() {
                    for (value, arg) in values.iter_mut().zip(args) {
                        *value = self.expression(module, arg, env, returned);
                    }
                } else {
                    for &index in evaluation_order {
                        values[index] = self.expression(module, &args[index], env, returned);
                    }
                }
                if *is_constructor {
                    let name = match &callee.kind {
                        Kind::Identifier { ident } => ident.name.as_str(),
                        _ => "",
                    };
                    return Value::aggregate(
                        values
                            .into_iter()
                            .enumerate()
                            .map(|(index, value)| (variant(name, index), value)),
                    );
                }
                let binary_io = resolved_function
                    .as_deref()
                    .is_some_and(|function| function.module_id == "std.io.binary");
                if self.uses_only_native_stream_methods(module, expr)
                    || binary_io && self.uses_native_io_resource(module, expr)
                {
                    return Value::unknown();
                }
                if qualified
                    .as_ref()
                    .and_then(|call| call.identity.as_deref())
                    .is_some_and(|identity| {
                        identity.package_id == "stdlib"
                            && matches!(
                                identity.witness_id.as_deref(),
                                Some(
                                    "std.io.Reader.native_resource"
                                        | "std.io.Writer.native_resource"
                                )
                            )
                    })
                {
                    // The standard FILE methods borrow the handle for one operation and return data.
                    return Value::unknown();
                }
                // `&write` の仮引数は資源を借りるだけで、保存や返却は所有権の検査が拒否する。
                // 別の値に入れた資源は、自作の実装が取り出せるので、呼び出し先を調べる。
                if extern_binding.is_none() {
                    let parameters = super::callable_type_parts(&callee.ty)
                        .map(|(parameters, _)| parameters)
                        .unwrap_or_default();
                    for (value, ty) in values.iter_mut().zip(&parameters) {
                        if value.parts.is_empty()
                            && value.functions.is_empty()
                            && super::cursor_ownership::stream_borrow(ty)
                        {
                            *value = Value::unknown();
                        }
                    }
                }
                self.invoke(site, fun, &values)
            }
            Kind::Block {
                statements,
                tail,
                defers,
                ..
            } => {
                env.enter();
                let mut tail_reachable = true;
                for statement in statements {
                    let value = match &statement.kind {
                        TypedStmtKind::Let { pattern, value }
                        | TypedStmtKind::Var { pattern, value } => {
                            let result = self.expression(module, value, env, returned);
                            self.bind_pattern(module, env, pattern, &result);
                            value
                        }
                        TypedStmtKind::Assign { target, value, .. } => {
                            let assigned = self.expression(module, value, env, returned);
                            let has_borrow = !assigned.borrows().is_empty();
                            let local = match &target.kind {
                                Kind::Identifier { ident } => env.assign(&ident.name, assigned),
                                _ => false,
                            };
                            if !local && has_borrow {
                                self.violation(
                                    Site {
                                        module,
                                        span: value.span,
                                    },
                                    "リソースの借用をコールバック外の格納先へ代入できません",
                                );
                            }
                            value
                        }
                        TypedStmtKind::Expr { expr }
                        | TypedStmtKind::Expect { condition: expr }
                        | TypedStmtKind::Require { condition: expr } => {
                            self.expression(module, expr, env, returned);
                            expr
                        }
                        TypedStmtKind::Defer { .. } => continue,
                    };
                    if value.ty == "Never" {
                        tail_reachable = false;
                        break;
                    }
                }
                let result = if tail_reachable {
                    tail.as_ref()
                        .map(|tail| self.expression(module, tail, env, returned))
                        .unwrap_or_default()
                } else {
                    Value::default()
                };
                for deferred in defers.iter().rev() {
                    self.expression(module, deferred, env, returned);
                }
                env.leave();
                result
            }
            Kind::Return { value } => {
                if let Some(value) = value {
                    let value = self.expression(module, value, env, returned);
                    returned.merge(value);
                }
                Value::default()
            }
            Kind::Propagate { expr } => {
                let operand = self.expression(module, expr, env, returned);
                let err = operand.project(variant("Err", 0));
                returned.merge(Value::aggregate([(variant("Err", 0), err)]));
                let mut result = operand.project(variant("Ok", 0));
                result.merge(operand.project(variant("Some", 0)));
                result
            }
            Kind::Lambda {
                params,
                body,
                captures,
                ..
            } => self.closure(
                Code {
                    module,
                    body,
                    params,
                    recursive_name: None,
                },
                captures,
                env,
            ),
            Kind::Rec { target, ident } => {
                if let Kind::Lambda {
                    params,
                    body,
                    captures,
                    ..
                } = &target.kind
                {
                    return self.closure(
                        Code {
                            module,
                            body,
                            params,
                            recursive_name: ident.as_ref().map(|name| name.name.as_str()),
                        },
                        captures,
                        env,
                    );
                }
                self.expression(module, target, env, returned)
            }
            Kind::TaskBody { body, captures, .. } => self.closure(
                Code {
                    module,
                    body,
                    params: &[],
                    recursive_name: None,
                },
                captures,
                env,
            ),
            Kind::Join { expr } => {
                let task = self.expression(module, expr, env, returned);
                self.invoke(site, task, &[])
            }
            Kind::Spawn { expr } | Kind::Yield { expr } | Kind::Resume { value: expr } => {
                let operand = self.expression(module, expr, env, returned);
                if !operand.borrows().is_empty() {
                    self.violation(site, "タスク・ジェネレーター・継続を通じて リソースの借用をスコープの外へ持ち出せません");
                }
                Value::default()
            }
            Kind::PerformCall { call } => {
                let argument = self.expression(module, &call.argument, env, returned);
                self.check_unresolved_call(site, &[argument]);
                Value::unknown()
            }
            Kind::Record { fields, .. } => Value::aggregate(fields.iter().map(|(name, value)| {
                (
                    Part::Field(name.clone()),
                    self.expression(module, value, env, returned),
                )
            })),
            Kind::Tuple { elements } | Kind::Array { elements } => {
                Value::aggregate(elements.iter().enumerate().map(|(index, value)| {
                    (
                        Part::Element(index),
                        self.expression(module, value, env, returned),
                    )
                }))
            }
            Kind::FieldAccess { target, field } => self
                .expression(module, target, env, returned)
                .project(Part::Field(field.name.clone())),
            Kind::TupleAccess { target, index } => self
                .expression(module, target, env, returned)
                .project(Part::Element(*index as usize)),
            Kind::Index { target, index } => {
                let values = self.expression(module, target, env, returned);
                self.expression(module, index, env, returned);
                collection_elements(&values)
            }
            Kind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expression(module, condition, env, returned);
                let mut alternative = env.clone();
                let mut result = self.expression(module, then_branch, env, returned);
                result.merge(self.expression(module, else_branch, &mut alternative, returned));
                env.join(alternative);
                result
            }
            Kind::Match { target, arms, .. } => {
                let target = self.expression(module, target, env, returned);
                let mut result = Value::default();
                let original = env.clone();
                for arm in arms {
                    let mut branch = original.clone();
                    branch.enter();
                    self.bind_pattern(module, &mut branch, &arm.pattern, &target);
                    if let Some(alias) = &arm.alias {
                        branch.insert(alias, target.clone());
                    }
                    if let Some(guard) = &arm.guard {
                        self.expression(module, guard, &mut branch, returned);
                    }
                    result.merge(self.expression(module, &arm.body, &mut branch, returned));
                    branch.leave();
                    env.join(branch);
                }
                result
            }
            Kind::While {
                pattern,
                condition,
                body,
            } => {
                self.loop_body(env, |checker, iteration| {
                    let value = checker.expression(module, condition, iteration, returned);
                    iteration.enter();
                    if let Some(pattern) = pattern {
                        checker.bind_pattern(module, iteration, pattern, &value);
                    }
                    checker.expression(module, body, iteration, returned);
                    iteration.leave();
                });
                Value::default()
            }
            Kind::For {
                pattern,
                iterator,
                body,
                ..
            } => {
                let collection = self.expression(module, iterator, env, returned);
                let element = collection_elements(&collection);
                self.loop_body(env, |checker, iteration| {
                    iteration.enter();
                    checker.bind_pattern(module, iteration, pattern, &element);
                    checker.expression(module, body, iteration, returned);
                    iteration.leave();
                });
                Value::default()
            }
            Kind::EffectBlock { body, .. } | Kind::Unsafe { body } => {
                self.expression(module, body, env, returned)
            }
            _ => {
                let mut children = Vec::new();
                push_typed_expr_children(expr, false, &mut children);
                let mut result = Value::default();
                for child in children {
                    let value = self.expression(module, child, env, returned);
                    if matches!(expr.kind, Kind::Asm { .. } | Kind::LlvmIr { .. }) {
                        self.check_unresolved_call(site, std::slice::from_ref(&value));
                    } else if self.summarizing && !value.borrows().is_empty() {
                        self.check_unresolved_call(site, std::slice::from_ref(&value));
                    } else if matches!(expr.kind, Kind::Handle { .. }) {
                        result.merge(value);
                    }
                }
                result
            }
        }
    }

    fn closure(
        &mut self,
        code: Code<'a>,
        captures: &'a [typed::TypedLambdaCapture],
        env: &Environment<'a>,
    ) -> Value<'a> {
        let captured: HashMap<_, _> = captures
            .iter()
            .map(|capture| {
                (
                    capture.name.as_str(),
                    self.read(code.module, &capture.name, env),
                )
            })
            .collect();
        // This also checks scoped calls inside a closure which is only invoked by another module.
        if mentions_scoped_io(code.body) {
            self.invoke_code(
                code,
                Environment {
                    scopes: vec![captured.clone()],
                },
                vec![Value::unknown(); code.params.len()],
            );
        }
        Value::callable(code, captured)
    }

    fn loop_body(
        &mut self,
        env: &mut Environment<'a>,
        mut body: impl FnMut(&mut Self, &mut Environment<'a>),
    ) {
        for _ in 0..12 {
            let mut iteration = env.clone();
            body(self, &mut iteration);
            iteration.join(env.clone());
            if *env == iteration {
                return;
            }
            *env = iteration;
        }
        for value in env.scopes.iter_mut().flat_map(HashMap::values_mut) {
            // Once a loop builds values of unbounded depth, keep all their origins.
            value.origins = value.borrows();
        }
        body(self, env);
    }
}
