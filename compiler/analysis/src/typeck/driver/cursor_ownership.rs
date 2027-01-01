//! 型解決後に、一意に所有する反復子、同期資源、解析の継続、ホストの値の移動を検査する。
use super::{
    package::PackageItemImports, push_typed_expr_children, split_top_level_type_list, typed,
    BTreeSet, HashMap, HashSet, Span, StdApiId, TypeDeclBody, TypeDeclVariantPayload, TypeEnv,
    TypecheckViolation,
};
use crate::typeck::env::TypeDeclBinding;
use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;
use reml_contracts::stdlib::{v3::graphics_parameter_ownership, Ownership};
use reml_contracts::trait_environment::PackageSyncOwnershipFunction;
use std::cell::RefCell;
use typed::{
    TypedExpr, TypedExprKind, TypedFunction, TypedParam, TypedPattern, TypedPatternKind,
    TypedStmtKind,
};

pub(super) fn check(
    module: &typed::TypedModule,
    env: &TypeEnv,
    host_profile_enabled: bool,
    imports: Option<&PackageItemImports>,
    export_path: Option<&str>,
) -> (Vec<TypecheckViolation>, Vec<PackageSyncOwnershipFunction>) {
    let context = ModuleContext::new(env, host_profile_enabled, imports);
    let paths = export_path.map(|path| [path]);
    let (violations, ownership) = check_modules(
        &[(0, module, &context)],
        &[],
        paths.as_ref().map(|paths| paths.as_slice()),
    );
    (
        violations
            .into_iter()
            .map(|(_, violation)| violation)
            .collect(),
        ownership,
    )
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct ImportedFunction {
    pub(super) definition: SemanticDefinitionIdentity,
    pub(super) parameter_types: Vec<String>,
    pub(super) copy_required: Vec<String>,
    /// 直接の値を2回以上使うため、ファイルを渡せない型変数。
    pub(super) file_reused: Vec<String>,
    pub(super) verified: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct ModuleContext {
    types: TypeDeclView,
    host_profile_enabled: bool,
    imports: HashMap<String, ImportedFunction>,
}

/// Keeps the type environment's declaration tables shared and resolves names innermost first.
#[derive(Debug, Clone)]
struct TypeDeclView(Vec<crate::typeck::env::Shared<indexmap::IndexMap<String, TypeDeclBinding>>>);

/// Stores only the declarations that differ from the standard types, which every module shares.
impl serde::Serialize for TypeDeclView {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let standard = standard_type_declarations();
        let mut own = std::collections::BTreeMap::new();
        for (name, declaration) in self.0.iter().rev().flatten() {
            own.insert(name, declaration);
        }
        for (name, declaration) in &standard {
            if own
                .get(name)
                .is_some_and(|own| format!("{own:?}") == format!("{declaration:?}"))
            {
                own.remove(name);
            }
        }
        own.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for TypeDeclView {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let own = indexmap::IndexMap::<String, TypeDeclBinding>::deserialize(deserializer)?;
        let mut tables = vec![own.into()];
        tables.extend(super::stdlib_surface::types::prelude_type_env().type_decl_tables());
        Ok(Self(tables))
    }
}

fn standard_type_declarations() -> indexmap::IndexMap<String, TypeDeclBinding> {
    let mut declarations = indexmap::IndexMap::new();
    for table in super::stdlib_surface::types::prelude_type_env()
        .type_decl_tables()
        .iter()
        .rev()
    {
        declarations.extend(
            table
                .iter()
                .map(|(name, declaration)| (name.clone(), declaration.clone())),
        );
    }
    declarations
}

impl TypeDeclView {
    fn get(&self, name: &str) -> Option<&TypeDeclBinding> {
        self.0.iter().find_map(|table| table.get(name))
    }
}

impl ModuleContext {
    pub(super) fn new(
        env: &TypeEnv,
        host_profile_enabled: bool,
        imports: Option<&PackageItemImports>,
    ) -> Self {
        Self {
            types: TypeDeclView(env.type_decl_tables()),
            host_profile_enabled,
            imports: imports.map_or_else(HashMap::new, PackageItemImports::sync_ownership_imports),
        }
    }
}

pub(super) fn check_modules(
    modules: &[(usize, &typed::TypedModule, &ModuleContext)],
    linked: &[HashMap<String, String>],
    export_paths: Option<&[&str]>,
) -> (
    Vec<(usize, TypecheckViolation)>,
    Vec<PackageSyncOwnershipFunction>,
) {
    let mut functions_by_name = modules
        .iter()
        .flat_map(|&(index, module, _)| {
            module
                .functions
                .iter()
                .map(move |function| ((index, function.name.as_str()), &function.definition))
        })
        .collect::<HashMap<_, _>>();
    let qualified = functions_by_name
        .iter()
        .filter_map(|(&(index, name), &definition)| {
            Some((linked.get(index)?.get(name)?.as_str(), definition))
        })
        .collect::<HashMap<_, _>>();
    for (index, names) in linked.iter().enumerate() {
        for (name, symbol) in names {
            if let Some(&definition) = qualified.get(symbol.as_str()) {
                functions_by_name
                    .entry((index, name.as_str()))
                    .or_insert(definition);
            }
        }
    }
    let mut checker = Checker {
        contexts: modules
            .iter()
            .map(|&(index, _, context)| (index, context))
            .collect(),
        module: 0,
        violations: Vec::new(),
        reported: HashSet::new(),
        sync_owners: RefCell::new(HashMap::new()),
        owned_type_parameters: HashMap::new(),
        functions_by_name,
        imported_functions: modules
            .iter()
            .flat_map(|&(_, _, context)| {
                context
                    .imports
                    .values()
                    .map(|function| (definition_key(&function.definition), function))
            })
            .collect(),
        generic_functions: modules
            .iter()
            .flat_map(|&(index, module, _)| {
                module.functions.iter().filter_map(move |function| {
                    let scheme = module
                        .schemes
                        .iter()
                        .find(|scheme| Some(scheme.id) == function.scheme_id)?;
                    (!scheme.quantifiers.is_empty()).then_some((
                        definition_key(&function.definition),
                        (index, function, scheme.quantifiers.as_slice()),
                    ))
                })
            })
            .collect(),
        checked_specializations: HashSet::new(),
        pending_specializations: Vec::new(),
    };
    for &(index, module, _) in modules {
        checker.enter_module(index);
        check_roots(module, &mut checker);
    }
    checker.run_specializations();
    let violations = std::mem::take(&mut checker.violations);
    let ownership = export_paths.map_or_else(Vec::new, |paths| {
        modules
            .iter()
            .flat_map(|&(index, module, _)| {
                module
                    .functions
                    .iter()
                    .filter(|function| function.is_public)
                    .map(move |function| (index, function))
            })
            .filter_map(|(index, function)| checker.export_function(index, paths[index], function))
            .collect()
    });
    (violations, ownership)
}

fn check_roots<'a>(module: &'a typed::TypedModule, checker: &mut Checker<'a>) {
    for (params, body) in module
        .functions
        .iter()
        .map(|function| (function.params.as_slice(), &function.body))
        .chain(
            module
                .active_patterns
                .iter()
                .map(|p| (p.params.as_slice(), &p.body)),
        )
        .chain(module.tests.iter().map(|test| ([].as_slice(), &test.body)))
        .chain(
            module
                .module_bindings
                .iter()
                .map(|binding| ([].as_slice(), &binding.value)),
        )
    {
        let mut bindings = checker.parameter_bindings(params);
        checker.expression(body, &mut bindings);
    }
}

fn definition_key(definition: &SemanticDefinitionIdentity) -> (&str, &str, &str) {
    (
        &definition.package_id,
        &definition.module_id,
        &definition.def_id,
    )
}

fn application(ty: &str) -> (&str, Vec<String>) {
    if let Some(args) = ty.strip_prefix('(').and_then(|args| args.strip_suffix(')')) {
        return ("Tuple", split_top_level_type_list(args));
    }
    if let Some(arg) = ty.strip_prefix('[').and_then(|arg| arg.strip_suffix(']')) {
        let element = arg
            .rsplit_once(';')
            .map_or(arg, |(element, _)| element.trim());
        return ("Array", vec![element.to_owned()]);
    }
    let Some((name, args)) = ty.split_once('<') else {
        return (ty, Vec::new());
    };
    match args.strip_suffix('>') {
        Some(args) => (name, split_top_level_type_list(args)),
        None => (ty, Vec::new()),
    }
}

pub(super) fn mir_sync_owner_types(module: &super::mir::MirModule, env: &TypeEnv) -> Vec<String> {
    let mut types = std::collections::BTreeSet::new();
    for function in &module.functions {
        types.insert(function.return_type.as_str());
        types.extend(function.params.iter().map(|param| param.ty.as_str()));
        types.extend(function.exprs.iter().map(|expr| expr.ty.as_str()));
    }
    let parameters = HashMap::new();
    let mut visiting = HashSet::new();
    types
        .into_iter()
        .filter(|ty| {
            let lookup_type = |name: &str| env.lookup_type_decl(name);
            let standard = !is_program_type(ty, &lookup_type);
            !(standard && (is_direct_sync_owner(ty) || is_parse_continuation(ty)))
                && !is_graphics_owner(ty, &|name| env.lookup_type_decl(name))
                // Client単体の解放は既存のversioned lifecycle ABIに委ねる。
                && !(standard && is_http_client(ty))
                && !is_crypto_owner(ty, &|name| env.lookup_type_decl(name))
                && contains_sync_owner(
                    ty,
                    &|name| env.lookup_type_decl(name),
                    &parameters,
                    &mut visiting,
                )
        })
        .map(str::to_owned)
        .collect()
}

/// プログラムが宣言した型か調べる。標準の型の宣言は位置を持たない。
fn is_program_type<'a>(
    ty: &str,
    lookup_type: &impl Fn(&str) -> Option<&'a TypeDeclBinding>,
) -> bool {
    let name = ty.split_once('<').map_or(ty, |(name, _)| name);
    lookup_type(name).is_some_and(|decl| decl.span != Span::default())
}

fn is_direct_sync_owner(ty: &str) -> bool {
    let ty = ty.strip_prefix("std.concurrency.").unwrap_or(ty);
    ty == "Permit"
        || ["MutexGuard<", "ReadGuard<", "WriteGuard<"]
            .iter()
            .any(|prefix| ty.starts_with(prefix))
}

fn reaches_following_code(expr: &TypedExpr) -> bool {
    if expr.ty == "Never" {
        return false;
    }
    match &expr.kind {
        TypedExprKind::Return { .. } => false,
        // 周囲が Unit を期待する場合も、ブロック内の return は関数を抜ける。
        TypedExprKind::Block {
            statements, tail, ..
        } => {
            statements.iter().all(|statement| match &statement.kind {
                TypedStmtKind::Expr { expr } => reaches_following_code(expr),
                TypedStmtKind::Let { value, .. } | TypedStmtKind::Var { value, .. } => {
                    reaches_following_code(value)
                }
                TypedStmtKind::Assign { value, .. } => reaches_following_code(value),
                _ => true,
            }) && tail.as_deref().is_none_or(reaches_following_code)
        }
        TypedExprKind::IfElse {
            then_branch,
            else_branch,
            ..
        } => reaches_following_code(then_branch) || reaches_following_code(else_branch),
        _ => true,
    }
}

fn is_parse_continuation(ty: &str) -> bool {
    let ty = ty.strip_prefix("std.parse.").unwrap_or(ty);
    ty.starts_with("Continuation<")
}

fn is_http_client(ty: &str) -> bool {
    matches!(ty, "Client" | "std.net.Client")
}

fn is_task_owner<'a>(ty: &str, lookup_type: &impl Fn(&str) -> Option<&'a TypeDeclBinding>) -> bool {
    let (name, arguments) = application(ty);
    arguments.len() == 1
        && (name == "std.concurrency.task.Task"
            || (name == "Task"
                && lookup_type(name).is_some_and(|decl| decl.span == Span::default())))
}

/// 関数へ渡すと所有権が移り、受け取った側で閉じる資源か調べる。別名は元の型で調べる。
/// 組やリストなどに入れた値は共有されるので、それらの型は含めない。
pub(super) fn is_file_owner<'a>(ty: &str, lookup_type: &impl Fn(&str) -> Option<&'a TypeDeclBinding>) -> bool {
    let mut name = ty.trim().to_owned();
    let mut seen = HashSet::new();
    loop {
        let Some(declaration) = lookup_type(&name).filter(|decl| decl.span != Span::default())
        else {
            return matches!(
                name.strip_prefix("std.io.").unwrap_or(&name),
                "File" | "TempDir"
            );
        };
        let Some(TypeDeclBody::Alias { ty }) = &declaration.body else {
            return false;
        };
        if !seen.insert(std::mem::replace(&mut name, ty.render())) {
            return false;
        }
    }
}

/// 読み書きする資源の書き込み借用か。格納領域、直和型、描画の借用はそれぞれの規則で調べる。
pub(super) fn stream_borrow(ty: &str) -> bool {
    ty.trim()
        .strip_prefix("&write ")
        .is_some_and(|target| !target.starts_with(['{', '[', '(']))
        && storage_borrow_mode(ty).is_none()
}

/// `Reader` と `Writer` のメソッドは受け手を借りる。モジュールをつなぐ前は、実装を選ぶ前の名前になる。
fn is_stream_method(name: &str) -> bool {
    reml_mir::native_io::NativeIoMethod::from_symbol(name).is_some()
        || crate::typeck::dictionary_link::DispatchTemplate::parse(name).is_some_and(|template| {
            let [package, module, name] = &template.identity;
            package == "stdlib"
                && module == "std.io"
                && matches!(name.as_str(), "Reader" | "Writer")
        })
}

fn is_crypto_owner<'a>(
    ty: &str,
    lookup_type: &impl Fn(&str) -> Option<&'a TypeDeclBinding>,
) -> bool {
    matches!(ty, "Hasher" | "Rng")
        && lookup_type(ty).is_some_and(|declaration| declaration.span == Span::default())
}

fn storage_name(ty: &str) -> Option<&str> {
    let (name, arguments) = ty.split_once('<')?;
    (matches!(name, "Slot" | "Buffer" | "Queue" | "ReadView" | "Table") && arguments.ends_with('>'))
        .then_some(name)
}

pub(super) fn storage_borrow_mode(ty: &str) -> Option<StorageBorrowMode> {
    if let Some(write) = reml_analysis_model::fixed_integer_semantics::array_borrow_write(ty) {
        return Some(if write { StorageBorrowMode::Write } else { StorageBorrowMode::Read });
    }
    if let Some(target) = ty.strip_prefix("&write ") {
        storage_name(target).map(|_| StorageBorrowMode::Write)
    } else {
        storage_name(ty.strip_prefix('&')?).map(|_| StorageBorrowMode::Read)
    }
}

/// 標準の格納型か固定長配列の借用か調べる。同じ名前の自作の型は含めない。
pub(super) fn borrows_standard_storage(ty: &str, env: &TypeEnv) -> bool {
    let target = ty.strip_prefix('&').unwrap_or(ty);
    let target = target.strip_prefix("write ").unwrap_or(target);
    storage_borrow_mode(ty).is_some()
        && !is_program_type(target, &|name| env.lookup_type_decl(name))
}

fn scoped_key_read_borrow(ty: &str) -> bool {
    ty.starts_with("&Buffer<")
        || reml_analysis_model::fixed_integer_semantics::FixedScalarArrayType::borrow_from_type_token(ty)
            .is_some_and(|(_, write)| !write)
}

fn contains_storage_borrow(ty: &str) -> bool {
    let ty = ty.trim();
    if ty.starts_with("&{") {
        return true;
    }
    if !ty.contains('&')
        || !["Slot<", "Buffer<", "ReadView<", "Table<", "["]
            .iter()
            .any(|name| ty.contains(name))
    {
        return false;
    }
    if storage_borrow_mode(ty).is_some() {
        return true;
    }
    if super::callable_type_parts(ty).is_some() {
        return false;
    }
    if let Some(fields) = ty.strip_prefix('{').and_then(|ty| ty.strip_suffix('}')) {
        return split_top_level_type_list(fields).iter().any(|field| {
            field
                .split_once(':')
                .is_some_and(|(_, ty)| contains_storage_borrow(ty))
        });
    }
    application(ty)
        .1
        .iter()
        .any(|ty| contains_storage_borrow(ty))
}

pub(super) fn is_graphics_owner<'a>(
    ty: &str,
    lookup_type: &impl Fn(&str) -> Option<&'a TypeDeclBinding>,
) -> bool {
    let (name, arguments) = application(ty);
    let is_owner = matches!(
        name,
        "GpuDevice" | "GpuBuffer" | "Canvas" | "Submission" | "Application" | "Window" | "Clipboard" | "MediaDecoder"
            | "AudioSession" | "AudioVoice"
    ) || name == "EventStream" && arguments == ["GuiEvent"];
    is_owner && lookup_type(name).is_some_and(|decl| decl.span == Span::default())
}

fn stream_borrows_first_argument(id: Option<StdApiId>) -> bool {
    [
        "std.parse.stream.resume",
        "std.parse.stream.resume_bytes",
        "std.parse.stream.resume_v2",
        "std.parse.stream.resume_bytes_v2",
    ]
    .iter()
    .any(|path| id == Some(StdApiId::from_canonical_path(path)))
}

fn resource_borrows_first_argument(id: Option<StdApiId>) -> bool {
    super::io_borrows_first_argument(id)
        || id
            .and_then(|id| graphics_parameter_ownership(id, 0))
            .is_some_and(|mode| matches!(mode, Ownership::Borrowed | Ownership::BorrowedMut))
        || [
            "base.builtin.list.is_empty",
            "base.builtin.list.get",
            "base.builtin.list.head",
            "base.builtin.list.len",
            "base.builtin.list.length",
            "std.crypto.digest.update",
            "std.io.stream.copy",
            "std.io.sync_all",
            "std.io.sync_data",
            "std.random.next_u64",
            "std.random.float",
            "std.random.int",
            reml_contracts::stdlib::v3::RANDOM_WEIGHTED_INDEX,
            "std.random.split",
            "std.random.sample",
            "std.random.shuffle",
            "std.concurrency.task.cancel",
            "std.concurrency.task.race",
            "std.concurrency.task.race_index",
            "std.concurrency.task.try_race",
            "std.concurrency.task.first_success",
            "std.net.http.request",
            "official.net.http.send",
            "official.net.http.get",
            "official.net.http.get_json",
            "std.system.process.wait",
            "std.system.process.try_wait",
            "std.system.process.terminate",
            "std.platform.system.process.collected_output",
            "std.platform.system.process.wait",
            "std.platform.system.process.wait_with_options",
            "std.platform.system.process.kill",
            "std.platform.posix.process.wait",
            "std.platform.posix.process.kill",
            "std.platform.system.memory.len",
            "std.platform.system.memory.read",
            "std.platform.system.memory.remap",
            "std.platform.system.memory.shared_read",
            "std.platform.system.memory.shared_write",
            "std.platform.system.memory.write",
        ]
        .iter()
        .any(|path| id == Some(StdApiId::from_canonical_path(path)))
}

fn host_borrows_first_argument(id: Option<StdApiId>) -> bool {
    [
        "profile.host.event.create_loop",
        "profile.host.event.post",
        "profile.host.event.receive",
        "profile.host.event.suspend",
        "profile.host.event.resume",
    ]
    .iter()
    .any(|path| id == Some(StdApiId::from_canonical_path(path)))
}

fn contains_sync_owner<'a>(
    ty: &str,
    lookup_type: &impl Fn(&str) -> Option<&'a TypeDeclBinding>,
    parameters: &HashMap<&str, bool>,
    visiting: &mut HashSet<(String, Vec<bool>)>,
) -> bool {
    let ty = ty.trim();
    if let Some(contains_owner) = parameters.get(ty) {
        return *contains_owner;
    }
    let platform_type = ty.strip_prefix("std.platform.").unwrap_or(ty);
    let standard = !is_program_type(ty, lookup_type);
    if standard
        && (is_direct_sync_owner(ty)
            || is_parse_continuation(ty)
            || matches!(platform_type, "MappedMemory" | "SharedMemory")
            || is_http_client(ty))
        || is_task_owner(ty, lookup_type)
        || is_crypto_owner(ty, lookup_type)
        || is_graphics_owner(ty, lookup_type)
        || storage_name(ty)
            .and_then(lookup_type)
            .is_some_and(|decl| decl.span == Span::default())
    {
        return true;
    }
    if let Some(elements) = ty.strip_prefix('(').and_then(|ty| ty.strip_suffix(')')) {
        return split_top_level_type_list(elements)
            .iter()
            .any(|element| contains_sync_owner(element, lookup_type, parameters, visiting));
    }
    if let Some(fields) = ty.strip_prefix('{').and_then(|ty| ty.strip_suffix('}')) {
        return split_top_level_type_list(fields).iter().any(|field| {
            field
                .split_once(':')
                .is_some_and(|(_, ty)| contains_sync_owner(ty, lookup_type, parameters, visiting))
        });
    }
    if let Some(element) = ty.strip_prefix('[').and_then(|ty| ty.strip_suffix(']')) {
        let element = element
            .rsplit_once(';')
            .map_or(element, |(ty, _)| ty.trim());
        return contains_sync_owner(element, lookup_type, parameters, visiting);
    }
    let (name, arguments) = application(ty);
    let short_name = name
        .strip_prefix("base.builtin.")
        .or_else(|| name.strip_prefix("std.collections."))
        .unwrap_or(name);
    if short_name == "Box" && lookup_type(name).is_some_and(|decl| decl.span == Span::default()) {
        return true;
    }
    if matches!(
        short_name,
        "Option" | "Result" | "Tuple" | "List" | "Array" | "Map" | "Table" | "Set" | "Box"
    ) {
        return arguments
            .iter()
            .any(|argument| contains_sync_owner(argument, lookup_type, parameters, visiting));
    }
    let Some(decl) = lookup_type(name) else {
        return false;
    };
    let arguments: Vec<_> = arguments
        .iter()
        .map(|argument| contains_sync_owner(argument, lookup_type, parameters, visiting))
        .collect();
    let form = (decl.name.clone(), arguments.clone());
    if !visiting.insert(form.clone()) {
        return false;
    }
    let parameters = decl
        .generics
        .iter()
        .map(String::as_str)
        .zip(arguments)
        .collect();
    let mut contains = |ty: &crate::parser::ast::TypeAnnot| {
        contains_sync_owner(&ty.render(), lookup_type, &parameters, visiting)
    };
    let owns_sync = decl.record_fields.iter().any(|field| contains(&field.ty))
        || match decl.body.as_ref() {
            Some(TypeDeclBody::Alias { ty } | TypeDeclBody::Newtype { ty }) => contains(ty),
            Some(TypeDeclBody::Sum { variants }) => {
                variants.iter().any(|variant| match &variant.payload {
                    Some(TypeDeclVariantPayload::Tuple { elements }) => {
                        elements.iter().any(|item| contains(&item.ty))
                    }
                    Some(TypeDeclVariantPayload::Record { fields, .. }) => {
                        fields.iter().any(|field| contains(&field.ty))
                    }
                    None => false,
                })
            }
            None => false,
        };
    visiting.remove(&form);
    owns_sync
}

#[derive(Clone, PartialEq, Eq)]
struct Bindings<'a> {
    scopes: Vec<HashMap<&'a str, Binding<'a>>>,
    storage_borrows: Vec<StorageBorrow<'a>>,
    storage_parameters: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StorageBorrowMode {
    Read,
    Write,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StorageBorrow<'a> {
    scope: usize,
    name: &'a str,
    mode: StorageBorrowMode,
    projected: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Binding<'a> {
    // 到達した経路の少なくとも一つで消費済みなら true。
    moved: bool,
    owns_capture: bool,
    function: Option<SemanticDefinitionIdentity>,
    borrows_resource: bool,
    captured: bool,
    // 束縛の型が型変数なら、その名前。総称関数の呼び出しは実装ごとの枝に分かれ、
    // 枝の中の識別子は実装の型を持つので、所有権は束縛の型で調べる。
    type_variable: Option<&'a str>,
    // `&write` の仮引数。借りるだけの操作には対象の型で渡すが、所有権は持たない。
    stream_borrow: bool,
}

impl<'a> Binding<'a> {
    fn of_type(ty: Option<&'a str>) -> Self {
        Self {
            type_variable: ty.filter(|ty| ty.starts_with('\'')),
            stream_borrow: ty.is_some_and(stream_borrow),
            ..Self::default()
        }
    }
}

impl<'a> Bindings<'a> {
    fn with_params(params: &'a [TypedParam]) -> Self {
        Self {
            scopes: vec![params
                .iter()
                .map(|param| (param.name.as_str(), Binding::of_type(Some(&param.ty))))
                .collect()],
            storage_borrows: Vec::new(),
            storage_parameters: params
                .iter()
                .any(|param| contains_storage_borrow(&param.ty)),
        }
    }

    fn enter_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn leave_scope(&mut self) {
        self.scopes.pop();
    }

    fn bind(&mut self, name: &'a str, ty: Option<&'a str>) {
        self.scopes
            .last_mut()
            .unwrap()
            .insert(name, Binding::of_type(ty));
    }

    fn lookup(&mut self, name: &str) -> Option<&mut Binding<'a>> {
        self.scopes
            .iter_mut()
            .rev()
            .find_map(|scope| scope.get_mut(name))
    }

    fn binding_scope(&self, name: &str) -> Option<usize> {
        self.scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
    }

    fn storage_is_borrowed(&self, name: &str) -> bool {
        self.storage_borrows
            .iter()
            .any(|borrow| borrow.name == name && Some(borrow.scope) == self.binding_scope(name))
    }

    fn owns_capture(&self, name: &str) -> bool {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .is_some_and(|binding| binding.owns_capture)
    }

    fn borrows_resource(&mut self, expr: &TypedExpr) -> bool {
        resource_borrows_first_argument(expr.std_api_id)
            || matches!(&expr.kind, TypedExprKind::Identifier { ident }
                if self.lookup(&ident.name).is_some_and(|binding| binding.borrows_resource))
    }

    fn join(&mut self, other: &Self) {
        for (scope, other_scope) in self.scopes.iter_mut().zip(&other.scopes) {
            for (name, binding) in scope {
                binding.moved |= other_scope[name].moved;
                binding.owns_capture |= other_scope[name].owns_capture;
                binding.borrows_resource &= other_scope[name].borrows_resource;
                if binding.function != other_scope[name].function {
                    binding.function = None;
                }
            }
        }
    }

    fn bind_pattern(
        &mut self,
        pattern: &'a TypedPattern,
        owns_sync: &impl Fn(&str) -> bool,
        overlaps: &mut Vec<Span>,
    ) -> bool {
        let owns_pattern = || pattern.ty.as_deref().is_some_and(owns_sync);
        match &pattern.kind {
            TypedPatternKind::Var { name } => {
                self.bind(name, pattern.ty.as_deref());
                owns_pattern()
            }
            TypedPatternKind::Binding {
                name,
                pattern: inner,
                ..
            } => {
                self.bind(name, pattern.ty.as_deref());
                let outer_owns = owns_pattern();
                let inner_owns = self.bind_pattern(inner, owns_sync, overlaps);
                if outer_owns && inner_owns {
                    overlaps.push(pattern.span);
                }
                outer_owns || inner_owns
            }
            TypedPatternKind::Tuple { elements }
            | TypedPatternKind::Constructor { args: elements, .. }
            | TypedPatternKind::Or { variants: elements } => {
                elements.iter().fold(false, |owned, element| {
                    self.bind_pattern(element, owns_sync, overlaps) | owned
                })
            }
            TypedPatternKind::Record { fields, .. } => fields.iter().fold(false, |owned, field| {
                if let Some(value) = &field.value {
                    self.bind_pattern(value, owns_sync, overlaps) | owned
                } else {
                    self.bind(&field.key, None);
                    owned
                }
            }),
            TypedPatternKind::Slice { elements } => {
                elements.iter().fold(false, |owned, element| match element {
                    typed::TypedSlicePatternItem::Element(pattern) => {
                        self.bind_pattern(pattern, owns_sync, overlaps) | owned
                    }
                    typed::TypedSlicePatternItem::Rest { ident: Some(name) } => {
                        self.bind(name, None);
                        owns_pattern() || owned
                    }
                    typed::TypedSlicePatternItem::Rest { ident: None } => owned,
                })
            }
            TypedPatternKind::ActivePattern {
                argument: Some(pattern),
                ..
            } => self.bind_pattern(pattern, owns_sync, overlaps),
            _ => false,
        }
    }
}

type DefinitionKey<'a> = (&'a str, &'a str, &'a str);
/// 一意に所有する値を受け取る型変数。その値を含む型も一意に所有するなら `true`、ファイルなら `false`。
type OwnershipSpecialization<'a> = Vec<(&'a str, bool)>;

struct Checker<'module> {
    contexts: HashMap<usize, &'module ModuleContext>,
    module: usize,
    violations: Vec<(usize, TypecheckViolation)>,
    reported: HashSet<(usize, Span)>,
    sync_owners: RefCell<HashMap<String, bool>>,
    owned_type_parameters: HashMap<&'module str, bool>,
    functions_by_name: HashMap<(usize, &'module str), &'module SemanticDefinitionIdentity>,
    imported_functions: HashMap<DefinitionKey<'module>, &'module ImportedFunction>,
    generic_functions:
        HashMap<DefinitionKey<'module>, (usize, &'module TypedFunction, &'module [String])>,
    checked_specializations: HashSet<(&'module str, OwnershipSpecialization<'module>)>,
    pending_specializations: Vec<(
        usize,
        &'module TypedFunction,
        OwnershipSpecialization<'module>,
    )>,
}

impl<'module> Checker<'module> {
    fn parameter_bindings<'a>(&self, params: &'a [TypedParam]) -> Bindings<'a> {
        let mut bindings = Bindings::with_params(params);
        bindings.storage_parameters |= params.iter().any(|param| self.contains_scoped_borrow(&param.ty));
        bindings
    }

    fn run_specializations(&mut self) {
        while let Some((index, function, owned_parameters)) = self.pending_specializations.pop() {
            self.enter_module(index);
            self.owned_type_parameters = owned_parameters.into_iter().collect();
            let mut bindings = self.parameter_bindings(&function.params);
            self.expression(&function.body, &mut bindings);
        }
    }

    fn export_function(
        &mut self,
        index: usize,
        path: &str,
        function: &'module TypedFunction,
    ) -> Option<PackageSyncOwnershipFunction> {
        let &(_, _, quantifiers) = self
            .generic_functions
            .get(&definition_key(&function.definition))?;
        let mut rejected_parameters = |contains_owner| {
            let mut rejected = BTreeSet::new();
            for quantifier in quantifiers {
                self.checked_specializations.clear();
                self.reported.clear();
                self.violations.clear();
                self.pending_specializations.push((
                    index,
                    function,
                    vec![(quantifier.as_str(), contains_owner)],
                ));
                self.run_specializations();
                if !self.violations.is_empty() {
                    rejected.insert(quantifier.clone());
                }
            }
            rejected
        };
        let copy_required = rejected_parameters(true);
        let file_reused = rejected_parameters(false);
        Some(PackageSyncOwnershipFunction {
            module_path: path.to_owned(),
            name: function.name.clone(),
            parameter_types: function
                .params
                .iter()
                .filter(|param| !param.name.starts_with("__dict__"))
                .map(|param| param.ty.clone())
                .collect(),
            copy_required,
            file_reused,
        })
    }

    fn enter_module(&mut self, index: usize) {
        self.module = index;
        self.owned_type_parameters.clear();
        self.sync_owners.get_mut().clear();
    }

    fn referenced_function(
        &self,
        expr: &TypedExpr,
        bindings: &mut Bindings<'_>,
    ) -> Option<SemanticDefinitionIdentity> {
        let TypedExprKind::Identifier { ident } = &expr.kind else {
            return None;
        };
        if expr.std_api_id.is_some() {
            return None;
        }
        if let Some(binding) = bindings.lookup(&ident.name) {
            return binding.function.clone();
        }
        if let Some(&definition) = self
            .functions_by_name
            .get(&(self.module, ident.name.as_str()))
        {
            return self
                .generic_functions
                .contains_key(&definition_key(definition))
                .then(|| definition.clone());
        }
        self.contexts[&self.module]
            .imports
            .get(&ident.name)
            .map(|function| function.definition.clone())
    }

    fn owns_sync(&self, ty: &str) -> bool {
        if let Some(owns_sync) = self.sync_owners.borrow().get(ty) {
            return *owns_sync;
        }
        let owns_sync = contains_sync_owner(
            ty,
            &|name| self.contexts[&self.module].types.get(name),
            &self.owned_type_parameters,
            &mut HashSet::new(),
        );
        self.sync_owners.borrow_mut().insert(ty.into(), owns_sync);
        owns_sync
    }

    fn bind_pattern<'a>(&mut self, pattern: &'a TypedPattern, bindings: &mut Bindings<'a>) -> bool {
        let mut overlaps = Vec::new();
        let owns = bindings.bind_pattern(pattern, &|ty| self.owns_sync(ty), &mut overlaps);
        for span in overlaps {
            self.overlapping_pattern(span);
        }
        owns
    }

    fn overlapping_pattern(&mut self, span: Span) {
        if self.reported.insert((self.module, span)) {
            self.violations.push((self.module, TypecheckViolation::unique_ownership(
                span,
                "ownership.unique.overlapping_pattern",
                "同じ一意所有値を外側と内側のパターンで束縛しています。所有権の移動先を一つ選んでください。",
                Vec::new(),
            )));
        }
    }

    fn check_specialization<'arg>(
        &mut self,
        definition: &SemanticDefinitionIdentity,
        args: impl IntoIterator<Item = (&'arg str, Span)>,
    ) {
        let Some(&(module, function, quantifiers)) =
            self.generic_functions.get(&definition_key(definition))
        else {
            if let Some(&function) = self.imported_functions.get(&definition_key(definition)) {
                self.check_imported(function, args);
            }
            return;
        };
        let mut owned = Vec::new();
        for (parameter, (argument, _)) in function.params.iter().zip(args) {
            self.infer_owned_parameters(&parameter.ty, argument, quantifiers, &mut owned);
        }
        owned.sort_unstable();
        owned.dedup();
        if !owned.is_empty()
            && self
                .checked_specializations
                .insert((&function.definition.def_id, owned.clone()))
        {
            self.pending_specializations.push((module, function, owned));
        }
    }

    fn check_imported<'arg>(
        &mut self,
        function: &ImportedFunction,
        args: impl IntoIterator<Item = (&'arg str, Span)>,
    ) {
        for (formal, (ty, span)) in function.parameter_types.iter().zip(args) {
            let mut required = Vec::new();
            self.infer_owned_parameters(formal, ty, &function.copy_required, &mut required);
            required.retain(|(_, contains_owner)| *contains_owner);
            let mut files = Vec::new();
            self.infer_owned_parameters(formal, ty, &function.file_reused, &mut files);
            required.extend(files.into_iter().filter(|(_, contains_owner)| !contains_owner));
            if required.is_empty() || !self.reported.insert((self.module, span)) {
                continue;
            }
            let (code, message) = if function.verified {
                (
                    "ownership.unique.copy_required",
                    format!(
                        "配布関数は引数の型を複製するため、一意所有値 `{}` を渡せません。",
                        ty
                    ),
                )
            } else {
                ("ownership.unique.package_contract_missing", format!("配布関数で一意所有値 `{}` の扱いを確認できません。依存パッケージを現在のコンパイラで再発行してください。", ty))
            };
            self.violations.push((
                self.module,
                TypecheckViolation::unique_ownership(span, code, message, Vec::new()),
            ));
        }
    }

    fn check_callable_value(&mut self, expr: &TypedExpr, bindings: &mut Bindings<'_>) {
        let Some(definition) = self.referenced_function(expr, bindings) else {
            return;
        };
        let Some((parameters, _)) = super::callable_type_parts(&expr.ty) else {
            return;
        };
        self.check_specialization(
            &definition,
            parameters.iter().map(|ty| (ty.as_str(), expr.span)),
        );
    }

    fn infer_owned_parameters<'a>(
        &self,
        parameter: &str,
        argument: &str,
        quantifiers: &'a [String],
        owned: &mut OwnershipSpecialization<'a>,
    ) {
        if let Some(quantifier) = quantifiers
            .iter()
            .find(|quantifier| *quantifier == parameter)
        {
            if self.owns_sync(argument) {
                owned.push((quantifier, true));
            } else if self.owns_file(argument) {
                owned.push((quantifier, false));
            }
            return;
        }
        let (parameter_head, parameters) = application(parameter);
        let (argument_head, arguments) = application(argument);
        if parameter_head.rsplit('.').next() == argument_head.rsplit('.').next() {
            for (parameter, argument) in parameters.into_iter().zip(arguments) {
                self.infer_owned_parameters(&parameter, &argument, quantifiers, owned);
            }
        } else if self.owns_sync(argument) {
            reml_mir::rewrite_type_identifiers(parameter, |name| {
                owned.extend(
                    quantifiers
                        .iter()
                        .filter(|variable| variable.as_str() == name)
                        .map(|variable| (variable.as_str(), true)),
                );
                None
            });
        }
    }

    fn carries_sync_capture(&self, expr: &TypedExpr, bindings: &Bindings<'_>) -> bool {
        match &expr.kind {
            TypedExprKind::Identifier { ident } => bindings.owns_capture(&ident.name),
            TypedExprKind::Lambda { captures, .. } | TypedExprKind::TaskBody { captures, .. } => {
                captures.iter().any(|capture| {
                    self.owns_sync(&capture.ty) || bindings.owns_capture(&capture.name)
                })
            }
            TypedExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            } => {
                self.carries_sync_capture(then_branch, bindings)
                    || self.carries_sync_capture(else_branch, bindings)
            }
            _ => false,
        }
    }

    fn owns_file(&self, ty: &str) -> bool {
        self.owned_type_parameters.get(ty) == Some(&false)
            || is_file_owner(ty, &|name| self.contexts[&self.module].types.get(name))
    }

    fn is_unique(&self, ty: &str) -> bool {
        let context = self.contexts[&self.module];
        let standard = !is_program_type(ty, &|name| context.types.get(name));
        self.owns_sync(ty)
            || self.owns_file(ty)
            || standard
                && (ty.starts_with("Iter<")
                    || ty.starts_with("Generator<")
                    || matches!(ty, "Child" | "ProcessHandle"))
            || standard
                && context.host_profile_enabled
                && matches!(
                    ty.strip_prefix("profile.host.").unwrap_or(ty),
                    "Host" | "CapabilityGrant" | "EventLoop" | "EventLoopOptions" | "SuspendToken"
                )
    }

    fn identifier(&mut self, expr: &TypedExpr, bindings: &mut Bindings<'_>, consume: bool) {
        self.use_identifier(expr, bindings, consume, false);
    }

    fn use_identifier(
        &mut self,
        expr: &TypedExpr,
        bindings: &mut Bindings<'_>,
        consume: bool,
        transfer: bool,
    ) {
        let TypedExprKind::Identifier { ident } = &expr.kind else {
            return;
        };
        let from_projection = bindings.storage_borrows.iter().any(|borrow| {
            borrow.projected && borrow.name == ident.name
                && Some(borrow.scope) == bindings.binding_scope(&ident.name)
        });
        if from_projection {
            self.storage_violation(
                ident.span,
                "ownership.storage.borrow_conflict",
                "子フィールドを借用している間は、元の直和型を使えません。",
            );
        } else if consume && bindings.storage_is_borrowed(&ident.name) {
            self.storage_violation(
                ident.span,
                "ownership.storage.borrow_conflict",
                "後続の引数を評価している間に、先に借用する格納位置を移動できません。",
            );
        }
        if consume
            && bindings.lookup(&ident.name).is_some_and(|binding| binding.stream_borrow)
            && self.is_unique(&expr.ty)
        {
            self.storage_violation(
                ident.span,
                "ownership.storage.borrow_escape",
                "借りた資源の所有権は、別の関数や変数へ渡せません。",
            );
        }
        if let Some(binding) = bindings.lookup(&ident.name) {
            let ty = binding.type_variable.unwrap_or(&expr.ty);
            if !transfer && !binding.moved && !binding.owns_capture && !self.is_unique(ty) {
                return;
            }
            if binding.moved && self.reported.insert((self.module, ident.span)) {
                self.violations.push((
                    self.module,
                    TypecheckViolation::unique_owned_use_after_move(
                        ident.span,
                        &ident.name,
                        if consume { "値の移動" } else { "借用" },
                    ),
                ));
            }
            binding.moved |= consume;
        }
    }

    fn storage_violation(&mut self, span: Span, code: &'static str, message: &str) {
        if self.reported.insert((self.module, span)) {
            self.violations.push((
                self.module,
                TypecheckViolation::unique_ownership(span, code, message, Vec::new()),
            ));
        }
    }

    fn borrow_storage_place<'a>(
        &mut self,
        expr: &'a TypedExpr,
        mode: StorageBorrowMode,
        current_call: usize,
        bindings: &mut Bindings<'a>,
    ) {
        if expr
            .std_api_id
            .is_some_and(reml_contracts::stdlib::v3::is_storage_projection)
        {
            if let TypedExprKind::Call { args, .. } = &expr.kind {
                if mode == StorageBorrowMode::Write {
                    self.storage_violation(
                        expr.span,
                        "ownership.storage.read_only",
                        "格納要素の読み取り借用から書き込み権限を取得できません。",
                    );
                    return;
                }
                if storage_borrow_mode(&expr.ty) != Some(StorageBorrowMode::Read) {
                    self.storage_violation(
                        expr.span,
                        "ownership.storage.element_borrow_type",
                        "格納要素の借用を使えるのは Slot、Buffer、ReadView、Table の読み取り借用引数です。",
                    );
                    return;
                }
                if let Some((container, indices)) = args.split_first() {
                    self.borrow_storage_place(
                        container,
                        StorageBorrowMode::Read,
                        current_call,
                        bindings,
                    );
                    for index in indices {
                        self.expression(index, bindings);
                    }
                }
                return;
            }
        }
        match &expr.kind {
            TypedExprKind::Identifier { ident } => {
                if mode == StorageBorrowMode::Write && self.algebraic_borrow(&expr.ty)
                    && bindings.lookup(&ident.name).is_some_and(|binding| binding.captured)
                {
                    self.storage_violation(expr.span, "ownership.storage.borrow_escape",
                        "捕捉した束縛から直和型の書き込み借用を作れません。");
                }
                self.identifier(expr, bindings, false);
                if let Some(scope) = bindings.binding_scope(&ident.name) {
                    let active_since = if reml_analysis_model::fixed_integer_semantics::array_borrow_write(&expr.ty).is_some()
                        || self.algebraic_borrow(&expr.ty) {
                        0
                    } else {
                        current_call
                    };
                    let conflicts = bindings.storage_borrows[active_since..]
                        .iter()
                        .any(|borrow| {
                            borrow.scope == scope
                                && borrow.name == ident.name
                                && (borrow.mode == StorageBorrowMode::Write
                                    || mode == StorageBorrowMode::Write)
                        });
                    if conflicts {
                        self.storage_violation(
                            expr.span,
                            "ownership.storage.borrow_conflict",
                            "同じ呼び出しの引数で、同じ格納位置の書き込み借用と別の借用が重なります。",
                        );
                    }
                    bindings.storage_borrows.push(StorageBorrow {
                        scope,
                        name: &ident.name,
                        mode,
                        projected: false,
                    });
                }
            }
            TypedExprKind::FieldAccess { target, .. }
            | TypedExprKind::TupleAccess { target, .. } => {
                self.borrow_storage_place(target, mode, current_call, bindings);
            }
            TypedExprKind::Index { target, index } => {
                self.borrow_storage_place(target, mode, current_call, bindings);
                self.expression(index, bindings);
            }
            TypedExprKind::Binary { operator, left, .. }
                if operator == reml_mir::SUM_PLACE_READ =>
            {
                self.borrow_storage_place(left, mode, current_call, bindings);
            }
            _ => self.expression_in_place(expr, bindings),
        }
    }

    fn move_sync_captures(
        &mut self,
        captures: &[typed::TypedLambdaCapture],
        bindings: &mut Bindings<'_>,
    ) {
        for capture in captures {
            if bindings.storage_is_borrowed(&capture.name) {
                self.storage_violation(
                    capture.span,
                    "ownership.storage.borrow_conflict",
                    "先に借用する格納位置の所有権をクロージャや非同期処理へ移せません。",
                );
            }
            if let Some(binding) = bindings.lookup(&capture.name) {
                if binding.owns_capture || self.owns_sync(&capture.ty) {
                    binding.moved = true;
                }
            }
        }
    }

    fn algebraic_borrow(&self, ty: &str) -> bool {
        let Some(target) = ty.trim().strip_prefix('&') else {
            return false;
        };
        let target = target.strip_prefix("write ").unwrap_or(target);
        target.starts_with('{')
            || self.contexts[&self.module]
                .types
                .get(application(target).0)
                .is_some_and(|decl| decl.kind == super::TypeDeclKind::Sum)
    }

    fn graphics_borrow(&self, ty: &str) -> bool {
        let Some(target) = ty.trim().strip_prefix('&') else {
            return false;
        };
        let target = target.strip_prefix("write ").unwrap_or(target);
        is_graphics_owner(target, &|name| self.contexts[&self.module].types.get(name))
    }

    fn contains_scoped_borrow(&self, ty: &str) -> bool {
        let ty = ty.trim();
        if !ty.contains('&') || super::callable_type_parts(ty).is_some() {
            return false;
        }
        if self.algebraic_borrow(ty) || self.graphics_borrow(ty) || stream_borrow(ty) {
            return true;
        }
        if let Some(fields) = ty.strip_prefix('{').and_then(|ty| ty.strip_suffix('}')) {
            return split_top_level_type_list(fields).iter().any(|field| {
                field.split_once(':').is_some_and(|(_, ty)| self.contains_scoped_borrow(ty))
            });
        }
        application(ty).1.iter().any(|ty| self.contains_scoped_borrow(ty))
    }

    fn expression<'a>(&mut self, expr: &'a TypedExpr, bindings: &mut Bindings<'a>) {
        if contains_storage_borrow(&expr.ty)
            || self.contains_scoped_borrow(&expr.ty)
            || expr
                .std_api_id
                .is_some_and(reml_contracts::stdlib::v3::is_storage_projection)
        {
            self.storage_violation(
                expr.span,
                "ownership.storage.borrow_escape",
                "この借用は呼び出しの受け手や借用引数として使ってください。",
            );
            return;
        }
        self.expression_in_place(expr, bindings);
    }

    fn expression_in_place<'a>(&mut self, expr: &'a TypedExpr, bindings: &mut Bindings<'a>) {
        match &expr.kind {
            TypedExprKind::Identifier { .. } => {
                self.check_callable_value(expr, bindings);
                self.identifier(expr, bindings, true);
            }
            TypedExprKind::Block {
                statements,
                tail,
                defers,
                ..
            } => {
                bindings.enter_scope();
                for statement in statements {
                    match &statement.kind {
                        TypedStmtKind::Let { pattern, value }
                        | TypedStmtKind::Var { pattern, value } => {
                            let owns_capture = self.carries_sync_capture(value, bindings);
                            let function = self.referenced_function(value, bindings);
                            let borrows_resource = bindings.borrows_resource(value);
                            self.expression(value, bindings);
                            self.bind_pattern(pattern, bindings);
                            if let TypedPatternKind::Var { name } = &pattern.kind {
                                let binding = bindings.lookup(name).unwrap();
                                binding.owns_capture = owns_capture;
                                binding.function = function;
                                binding.borrows_resource = borrows_resource;
                            }
                        }
                        TypedStmtKind::Assign { target, value, .. } => {
                            let owns_capture = self.carries_sync_capture(value, bindings);
                            let function = self.referenced_function(value, bindings);
                            let borrows_resource = bindings.borrows_resource(value);
                            self.expression(value, bindings);
                            if let TypedExprKind::Identifier { ident } = &target.kind {
                                if bindings.storage_is_borrowed(&ident.name) {
                                    self.storage_violation(
                                        target.span,
                                        "ownership.storage.borrow_conflict",
                                        "後続の引数を評価している間に、先に借用する束縛を再代入できません。",
                                    );
                                }
                                if let Some(binding) = bindings.lookup(&ident.name) {
                                    *binding = Binding {
                                        moved: false,
                                        owns_capture,
                                        function,
                                        borrows_resource,
                                        captured: binding.captured,
                                        type_variable: binding.type_variable,
                                        stream_borrow: binding.stream_borrow,
                                    };
                                }
                            } else {
                                self.expression(target, bindings);
                            }
                        }
                        TypedStmtKind::Expr { expr } => self.expression(expr, bindings),
                        TypedStmtKind::Expect { condition }
                        | TypedStmtKind::Require { condition } => {
                            self.expression(condition, bindings);
                        }
                        TypedStmtKind::Defer { .. } => {}
                    }
                }
                if let Some(tail) = tail {
                    self.expression(tail, bindings);
                }
                for deferred in defers.iter().rev() {
                    self.expression(deferred, bindings);
                }
                bindings.leave_scope();
            }
            TypedExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => {
                self.expression(condition, bindings);
                let mut then_bindings = bindings.clone();
                self.expression(then_branch, &mut then_bindings);
                self.expression(else_branch, bindings);
                if !reaches_following_code(else_branch) {
                    *bindings = then_bindings;
                } else if reaches_following_code(then_branch) {
                    bindings.join(&then_bindings);
                }
            }
            TypedExprKind::Match { target, arms, .. } => {
                if !target.ty.starts_with("&{") && self.algebraic_borrow(&target.ty) {
                    self.expression_in_place(target, bindings);
                } else {
                    self.expression(target, bindings);
                }
                let owns_target = self.owns_sync(&target.ty);
                let mut fallthrough = bindings.clone();
                let mut joined: Option<Bindings<'a>> = None;
                for arm in arms {
                    let mut current = fallthrough.clone();
                    let loans_before_arm = current.storage_borrows.len();
                    if target.ty.starts_with("&write ") && self.algebraic_borrow(&target.ty)
                        && matches!(&arm.pattern.kind, TypedPatternKind::Constructor { args, .. } if !args.is_empty())
                    {
                        if let TypedExprKind::Identifier { ident } = &target.kind {
                            if let Some(scope) = current.binding_scope(&ident.name) {
                                current.storage_borrows.push(StorageBorrow {
                                    scope,
                                    name: &ident.name,
                                    mode: StorageBorrowMode::Write,
                                    projected: true,
                                });
                            }
                        }
                    }
                    current.enter_scope();
                    let owns_pattern = self.bind_pattern(&arm.pattern, &mut current);
                    if let Some(alias) = &arm.alias {
                        if owns_target && owns_pattern {
                            self.overlapping_pattern(arm.pattern.span);
                        }
                        current.bind(alias, Some(&target.ty));
                    }
                    if let Some(guard) = &arm.guard {
                        self.expression(guard, &mut current);
                        if owns_target
                            && current
                                .scopes
                                .last()
                                .is_some_and(|scope| scope.values().any(|binding| binding.moved))
                            && self.reported.insert((self.module, guard.span))
                        {
                            self.violations.push((self.module, TypecheckViolation::unique_ownership(
                                guard.span,
                                "ownership.unique.pattern_guard_moves",
                                "パターンガードが成立するまで一意所有値の所有権は確定しません。移動はアームの本体で行ってください。",
                                Vec::new(),
                            )));
                        }
                        // ガードが失敗した場合も、外側の束縛にはその評価が反映される。
                        fallthrough.join(&current);
                    }
                    self.expression(&arm.body, &mut current);
                    current.leave_scope();
                    current.storage_borrows.truncate(loans_before_arm);
                    if reaches_following_code(&arm.body) {
                        if let Some(joined) = &mut joined {
                            joined.join(&current);
                        } else {
                            joined = Some(current);
                        }
                    }
                }
                if let Some(joined) = joined {
                    *bindings = joined;
                }
            }
            TypedExprKind::Index { target, index }
                if target.ty.starts_with("List<") && self.owns_sync(&expr.ty) =>
            {
                self.storage_violation(
                    expr.span,
                    "ownership.unique.list_element_requires_take",
                    "一意所有のリスト要素を取り出すには `List.pop_front`、分解パターン、または `for` を使ってください。",
                );
                self.expression(target, bindings);
                self.expression(index, bindings);
            }
            TypedExprKind::Index { target, index }
                if target.ty.starts_with('[') && self.owns_sync(&expr.ty) =>
            {
                self.storage_violation(
                    expr.span,
                    "ownership.unique.array_element_requires_destructure",
                    "一意所有の配列要素を取り出すには分解パターンを使ってください。",
                );
                self.expression(target, bindings);
                self.expression(index, bindings);
            }
            TypedExprKind::Index { target, index }
                if reml_analysis_model::fixed_integer_semantics::array_borrow_write(&target.ty).is_some() =>
            {
                self.expression_in_place(target, bindings);
                self.expression(index, bindings);
            }
            TypedExprKind::FieldAccess { target, field }
                if field.name == "len" && target.ty.ends_with(']')
                    && target.ty.trim_start_matches('&').trim_start_matches("write ").starts_with('[') =>
            {
                if matches!(target.kind, TypedExprKind::Identifier { .. }) {
                    self.identifier(target, bindings, false);
                } else {
                    self.expression_in_place(target, bindings);
                }
            }
            TypedExprKind::FieldAccess { target, .. } if target.ty.starts_with("&{") => {
                let current = bindings.storage_borrows.len();
                self.borrow_storage_place(target, StorageBorrowMode::Read, current, bindings);
                bindings.storage_borrows.truncate(current);
            }
            TypedExprKind::Call {
                callee,
                args,
                evaluation_order,
                resolved_function,
                is_constructor,
                ..
            } => {
                let arguments = args
                    .iter()
                    .map(|argument| (argument.ty.as_str(), argument.span));
                if let Some(definition) = resolved_function {
                    self.check_specialization(definition, arguments);
                } else if let Some(definition) = self.referenced_function(callee, bindings) {
                    self.check_specialization(&definition, arguments);
                }
                if matches!(callee.kind, TypedExprKind::Identifier { .. }) {
                    self.identifier(callee, bindings, true);
                } else {
                    self.expression(callee, bindings);
                }
                let api_id = expr.std_api_id.or(callee.std_api_id);
                const BUFFER_GENERATE: StdApiId =
                    StdApiId::from_canonical_path(reml_contracts::stdlib::v3::BUFFER_GENERATE);
                const BUFFER_MAX_BY_KEY: StdApiId =
                    StdApiId::from_canonical_path(reml_contracts::stdlib::v3::BUFFER_MAX_BY_KEY);
                const ITER_MAX_WITH_KEY: StdApiId =
                    StdApiId::from_canonical_path(reml_contracts::stdlib::v3::ITER_MAX_WITH_KEY);
                const TEXT_GENERATE: StdApiId =
                    StdApiId::from_canonical_path(reml_contracts::stdlib::v3::TEXT_GENERATE);
                const ARRAY_MAP: StdApiId =
                    StdApiId::from_canonical_path(reml_contracts::stdlib::v3::ARRAY_MAP);
                if matches!(api_id, Some(BUFFER_GENERATE | BUFFER_MAX_BY_KEY | ITER_MAX_WITH_KEY | TEXT_GENERATE | ARRAY_MAP))
                    && args.get(1).is_some_and(|init| self.carries_sync_capture(init, bindings))
                {
                    let message = match api_id {
                        Some(ARRAY_MAP) => "Array.map の変換関数には、繰り返し呼べる関数を渡してください。",
                        Some(TEXT_GENERATE) => "Text.generate の初期化関数には、繰り返し呼べる関数を渡してください。",
                        Some(ITER_MAX_WITH_KEY) => "Iter.max_with_key のキー関数には、繰り返し呼べる関数を渡してください。",
                        Some(BUFFER_MAX_BY_KEY) => "Buffer.max_by_key のキー関数には、繰り返し呼べる関数を渡してください。",
                        _ => "Buffer.generate の初期化関数には、繰り返し呼べる関数を渡してください。",
                    };
                    self.storage_violation(
                        args[1].span,
                        "ownership.unique.repeated_callback",
                        message,
                    );
                }
                let owns_reader = api_id == Some(StdApiId::from_canonical_path("std.io.buffered"))
                    || matches!(&callee.kind, TypedExprKind::Identifier { ident }
                        if ident.name == "reml_std_io_buffered_with_reader_v2");
                let borrows_first = stream_borrows_first_argument(api_id)
                    || resource_borrows_first_argument(api_id)
                    || bindings.borrows_resource(callee)
                    || matches!(&callee.kind, TypedExprKind::Identifier { ident }
                        if is_stream_method(&ident.name)
                            && bindings.lookup(&ident.name).is_none())
                    || (self.contexts[&self.module].host_profile_enabled
                        && host_borrows_first_argument(api_id));
                let formal_parameters = super::callable_type_parts(&callee.ty)
                    .map(|(parameters, _)| parameters)
                    .unwrap_or_default();
                // `std.io.binary` の関数は、標準の `Reader` か `Writer` を借りる。
                let binary_io = resolved_function
                    .as_ref()
                    .is_some_and(|function| function.module_id == "std.io.binary");
                let copies_stream =
                    api_id == Some(StdApiId::from_canonical_path("std.io.stream.copy"));
                let current_call = bindings.storage_borrows.len();
                let mut visit = |index: usize| {
                    let argument = &args[index];
                    if index == 1 && api_id == Some(ITER_MAX_WITH_KEY) {
                        if let TypedExprKind::Lambda { params, captures, body, .. } = &argument.kind {
                            self.check_lambda(params, captures, body, bindings, true);
                            return;
                        }
                    }
                    if let Some(mode) = formal_parameters
                        .get(index)
                        .and_then(|ty| storage_borrow_mode(ty).or_else(|| {
                            (self.algebraic_borrow(ty) || self.graphics_borrow(ty) || stream_borrow(ty)).then_some(if ty.starts_with("&write ") {
                                StorageBorrowMode::Write
                            } else {
                                StorageBorrowMode::Read
                            })
                        }))
                        .filter(|_| !is_constructor)
                    {
                        self.borrow_storage_place(argument, mode, current_call, bindings);
                        return;
                    }
                    let borrows_graphics = api_id
                        .and_then(|id| graphics_parameter_ownership(id, index))
                        .is_some_and(|mode| {
                            matches!(mode, Ownership::Borrowed | Ownership::BorrowedMut)
                        })
                        || formal_parameters
                            .get(index)
                            .is_some_and(|ty| {
                                self.graphics_borrow(ty)
                                    || ty.starts_with('&')
                                        && is_graphics_owner(&argument.ty, &|name| {
                                            self.contexts[&self.module].types.get(name)
                                        })
                            });
                    let borrows_file = index == 0 && binary_io
                        || index == 1 && copies_stream
                        || self.owns_file(&argument.ty)
                            && formal_parameters
                                .get(index)
                                .is_some_and(|ty| ty.starts_with('&'));
                    let borrows = borrows_graphics || borrows_file;
                    if (index == 0 && (owns_reader || borrows_first) || borrows)
                        && matches!(&argument.kind, TypedExprKind::Identifier { ident }
                            if borrows_first || borrows || ident.span == argument.span)
                    {
                        self.use_identifier(
                            argument,
                            bindings,
                            index == 0 && owns_reader,
                            index == 0 && owns_reader,
                        );
                    } else {
                        self.expression(argument, bindings);
                    }
                };
                if evaluation_order.is_empty() {
                    (0..args.len()).for_each(&mut visit);
                } else {
                    evaluation_order.iter().copied().for_each(visit);
                }
                bindings.storage_borrows.truncate(current_call);
            }
            TypedExprKind::Lambda {
                params,
                captures,
                body,
                ..
            } => {
                self.check_lambda(params, captures, body, bindings, false);
            }
            TypedExprKind::TaskBody { captures, body, .. } => {
                self.reject_storage_borrow_captures(captures, false);
                let mut inner = bindings.clone();
                for capture in captures {
                    if let Some(binding) = inner.lookup(&capture.name) {
                        binding.captured = true;
                    }
                }
                inner.storage_parameters = false;
                inner.storage_borrows.clear();
                self.expression(body, &mut inner);
                self.move_sync_captures(captures, bindings);
            }
            // `yield` で止まるのは生成器だけで、貸した側は動き続ける。
            TypedExprKind::Yield { expr: operand } => {
                if bindings.storage_parameters || !bindings.storage_borrows.is_empty() {
                    self.storage_violation(
                        expr.span,
                        "ownership.storage.borrow_suspends",
                        "この借用が有効な間は `yield` で中断できません。",
                    );
                }
                self.expression(operand, bindings);
            }
            TypedExprKind::While {
                pattern,
                condition,
                body,
            } => {
                self.loop_body(bindings, |checker, iteration| {
                    checker.expression(condition, iteration);
                    iteration.enter_scope();
                    if let Some(pattern) = pattern {
                        checker.bind_pattern(pattern, iteration);
                    }
                    checker.expression(body, iteration);
                    iteration.leave_scope();
                });
            }
            TypedExprKind::Loop { body } => {
                self.loop_body(bindings, |checker, iteration| {
                    checker.expression(body, iteration);
                });
            }
            TypedExprKind::For {
                iterator,
                pattern,
                body,
                witness,
                ..
            } => {
                let prior_borrows = bindings.storage_borrows.len();
                if witness.as_ref().is_some_and(|witness| witness.source_kind == "buffer")
                    || reml_analysis_model::fixed_integer_semantics::integer_slice_borrow(&iterator.ty).is_some()
                {
                    self.borrow_storage_place(iterator, StorageBorrowMode::Read, 0, bindings);
                } else {
                    self.expression(iterator, bindings);
                }
                self.loop_body(bindings, |checker, iteration| {
                    iteration.enter_scope();
                    checker.bind_pattern(pattern, iteration);
                    checker.expression(body, iteration);
                    iteration.leave_scope();
                });
                bindings.storage_borrows.truncate(prior_borrows);
            }
            TypedExprKind::Binary {
                operator,
                left,
                right,
            } if matches!(operator.as_str(), "&&" | "||") => {
                self.expression(left, bindings);
                let mut right_bindings = bindings.clone();
                self.expression(right, &mut right_bindings);
                bindings.join(&right_bindings);
            }
            _ => {
                let mut children = Vec::new();
                push_typed_expr_children(expr, true, &mut children);
                for child in children {
                    self.expression(child, bindings);
                }
            }
        }
    }

    fn check_lambda<'a>(
        &mut self,
        params: &'a [TypedParam],
        captures: &[typed::TypedLambdaCapture],
        body: &'a TypedExpr,
        bindings: &mut Bindings<'a>,
        scoped: bool,
    ) {
        self.reject_storage_borrow_captures(captures, scoped);
        let parameters = self.parameter_bindings(params);
        let mut inner = bindings.clone();
        for capture in captures {
            if let Some(binding) = inner.lookup(&capture.name) {
                binding.captured = true;
            }
        }
        inner.scopes.extend(parameters.scopes);
        inner.storage_parameters = parameters.storage_parameters
            || scoped && captures.iter().any(|capture| scoped_key_read_borrow(&capture.ty));
        inner.storage_borrows.clear();
        self.expression(body, &mut inner);
        self.move_sync_captures(captures, bindings);
    }

    fn reject_storage_borrow_captures(&mut self, captures: &[typed::TypedLambdaCapture], scoped: bool) {
        for capture in captures {
            if scoped && scoped_key_read_borrow(&capture.ty) {
                continue;
            }
            if contains_storage_borrow(&capture.ty) || self.contains_scoped_borrow(&capture.ty) {
                self.storage_violation(
                    capture.span,
                    "ownership.storage.borrow_escape",
                    "この借用をクロージャや非同期処理へ捕捉できません。",
                );
            }
        }
    }

    fn loop_body<'a>(
        &mut self,
        bindings: &mut Bindings<'a>,
        mut body: impl FnMut(&mut Self, &mut Bindings<'a>),
    ) {
        loop {
            let mut iteration = bindings.clone();
            body(self, &mut iteration);
            iteration.join(bindings);
            if iteration == *bindings {
                break;
            }
            *bindings = iteration;
        }
    }
}
