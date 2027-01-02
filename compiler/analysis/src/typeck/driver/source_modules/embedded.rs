//! Reml で書いた標準モジュールを、導入したソースに加えて検査する。
//!
//! 契約データから作る標準 API と違い、利用者のソースと同じ仕組みで型検査とリンクを行う。

use super::super::{package::{rewrite_annotation, rewrite_declaration_types}, register_scoped_type_decls};
use super::{
    incremental_cache::ReportCache, traits, SourceModuleInput, SourceModuleTypecheckError,
    SourceReexports, SourceTypeDeclarations, TypeEnv, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};
use crate::parser::{
    ast::{
        Decl, DeclKind, FunctionSignature, Ident, ImplDecl, ImplItem, Module, ModulePath, Param,
        RelativeHead, TraitDecl, TraitItemKind, TypeAnnot, UseDecl, UseItem, UseTree, Visibility,
    },
    ParserDriver,
};
use crate::span::Span;
use reml_contracts::stdlib_api::is_library_layer;
use reml_contracts::trait_environment::{
    PackageIdentity, TraitEnvironmentArtifact, TypeConstructorIdentity,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::OnceLock,
};

mod derived;
pub(in crate::typeck::driver) mod derive_attribute;

/// 契約データではなく Reml のソースを持つ標準モジュール。
struct EmbeddedModule {
    path: &'static str,
    source: &'static str,
    /// このモジュールが使う、ほかの内蔵モジュール。
    requires: &'static [&'static str],
    parsed: OnceLock<Module>,
}

static MODULES: [EmbeddedModule; 8] = [
    EmbeddedModule {
        path: "std.math.linear",
        source: include_str!("../../../../../../libraries/std/math/linear.reml"),
        requires: &[],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.encode.data",
        source: include_str!("../../../../../../libraries/std/encode/data.reml"),
        requires: &[],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.encode.toml",
        source: include_str!("../../../../../../libraries/std/encode/toml.reml"),
        requires: &["std.encode.data"],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.io.binary",
        source: include_str!("../../../../../../libraries/std/io/binary.reml"),
        requires: &[],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.sys.macos",
        source: include_str!("../../../../../../libraries/std/sys/macos.reml"),
        requires: &[],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.gui.events",
        source: include_str!("../../../../../../libraries/std/gui/events.reml"),
        requires: &[],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.gui",
        source: include_str!("../../../../../../libraries/std/gui/gui.reml"),
        requires: &["std.gui.events"],
        parsed: OnceLock::new(),
    },
    EmbeddedModule {
        path: "std.draw",
        source: include_str!("../../../../../../libraries/std/draw/draw.reml"),
        requires: &[],
        parsed: OnceLock::new(),
    },
];

/// 内蔵モジュールの下にあり、契約データが宣言する名前空間。
const CONTRACT_NAMESPACES: [&str; 1] = ["std.gui.native"];

/// `name` が `module` 自身か、その下の名前か調べる。
fn is_within(name: &str, module: &str) -> bool {
    name.strip_prefix(module)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// `name` を持つ内蔵モジュール。入れ子のモジュールでは内側を返す。
fn owner(name: &str) -> Option<&'static EmbeddedModule> {
    if CONTRACT_NAMESPACES
        .iter()
        .any(|namespace| is_within(name, namespace))
    {
        return None;
    }
    MODULES
        .iter()
        .filter(|module| is_within(name, module.path))
        .max_by_key(|module| module.path.len())
}

impl EmbeddedModule {
    fn module(&self) -> &Module {
        self.parsed.get_or_init(|| self.parse())
    }

    /// 保存先があれば、構文木も使い回す。解析は、保存した検査結果を読むより長くかかる。
    fn module_from(&self, config: &TypecheckConfig) -> &Module {
        self.parsed.get_or_init(|| {
            match ReportCache::open(config, |key| key.debug("syntax", self.path)) {
                Some(cache) => cache.reuse_syntax(|| self.parse()),
                None => self.parse(),
            }
        })
    }

    fn parse(&self) -> Module {
        let parsed = ParserDriver::parse(self.source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{}: {:?}",
            self.path,
            parsed.diagnostics
        );
        parsed.value.expect("内蔵モジュールの構文木")
    }

    /// `name` がこのモジュール自身か、その項目を指すか調べる。
    fn owns(&self, name: &str) -> bool {
        owner(name).is_some_and(|module| std::ptr::eq(module, self))
    }

    /// `module` がこのモジュールの構文木そのものか調べる。まだ解析していなければ、解析せずに答える。
    fn is(&self, module: &Module) -> bool {
        self.parsed
            .get()
            .is_some_and(|own| std::ptr::eq(own, module))
    }

    /// ソースには書けない別名で、このモジュールを導入する。
    fn hidden_use(&self) -> UseDecl {
        let span = Span::new(0, 0);
        let ident = |name: &str| Ident {
            name: name.to_owned(),
            span,
        };
        let path = ModulePath::Relative {
            head: RelativeHead::PlainIdent(ident("package")),
            segments: self.path.split('.').map(ident).collect(),
        };
        UseDecl {
            is_pub: false,
            tree: UseTree::Path {
                path,
                alias: Some(ident(&format!("$embedded${}", self.path))),
            },
            span,
        }
    }

    fn input(&'static self) -> SourceModuleInput<'static> {
        SourceModuleInput {
            module_path: self.path,
            module: self.module(),
            source: Some(self.source),
        }
    }
}

/// `name` が内蔵モジュール自身か、その項目を指すか調べる。
pub fn owns(name: &str) -> bool {
    owner(name).is_some()
}

/// 検査に使った内蔵モジュールのどれかが、`name` という名前のトレイトを宣言しているか調べる。
///
/// 使わなかったモジュールは構文木を持たない。その宣言はプログラムに現れないので、解析しない。
pub fn embedded_module_declares_trait(name: &str) -> bool {
    MODULES
        .iter()
        .filter_map(|module| module.parsed.get())
        .flat_map(|module| &module.decls)
        .any(|declaration| matches!(&declaration.kind, DeclKind::Trait(decl) if decl.name.name == name))
}

/// 実装の識別子 `std.math.linear::Add<...>` が、内蔵モジュールの実装か調べる。
pub(in crate::typeck) fn owns_implementation(identity: &str) -> bool {
    identity
        .split_once("::")
        .is_some_and(|(path, _)| owns(path))
}

/// 成果物の型の同一性が内蔵モジュールの型なら、どのパッケージでも共通の型名を返す。
pub(in crate::typeck) fn type_path(identity: &TypeConstructorIdentity) -> Option<String> {
    (identity.definition_package == PackageIdentity::language() && owns(&identity.module_path))
        .then(|| format!("{}.{}", identity.module_path, identity.declaration_name))
}

/// 内蔵モジュールが公開する型の名前を、モジュール名を付けて返す。
pub(in crate::typeck) fn type_paths() -> impl Iterator<Item = String> {
    MODULES.iter().flat_map(|module| {
        module
            .module()
            .decls
            .iter()
            .filter(|declaration| declaration.visibility == Visibility::Public)
            .filter_map(|declaration| match &declaration.kind {
                DeclKind::Type { decl } => Some(&decl.name.name),
                DeclKind::Struct(decl) => Some(&decl.name.name),
                DeclKind::Enum(decl) => Some(&decl.name.name),
                _ => None,
            })
            .map(|name| format!("{}.{name}", module.path))
    })
}

/// トレイトのメソッドの引数と戻り値に書いた型名を、`resolve` が返す名前にする。
pub(in crate::typeck) fn qualify_trait_types(
    declaration: &mut TraitDecl,
    resolve: impl Fn(&str) -> Option<String>,
) {
    for item in &mut declaration.items {
        if let TraitItemKind::Function { signature, .. } = &mut item.kind {
            qualify_signature(signature, &declaration.generics, &resolve);
        }
    }
}

/// 実装のメソッドの引数と戻り値に書いた型名を、`resolve` が返す名前にする。
pub(in crate::typeck) fn qualify_impl_types(
    declaration: &mut ImplDecl,
    resolve: impl Fn(&str) -> Option<String>,
) {
    for item in &mut declaration.items {
        match item {
            ImplItem::Function(function) => qualify_types(
                &mut function.params,
                &mut function.ret_type,
                declaration.generics.iter().chain(&function.generics),
                &resolve,
            ),
            ImplItem::Decl(item) => {
                if let DeclKind::Fn { signature } = &mut item.kind {
                    qualify_signature(signature, &declaration.generics, &resolve);
                }
            }
        }
    }
}

fn qualify_signature(
    signature: &mut FunctionSignature,
    owner: &[Ident],
    resolve: &impl Fn(&str) -> Option<String>,
) {
    qualify_types(
        &mut signature.params,
        &mut signature.ret_type,
        owner.iter().chain(&signature.generics),
        resolve,
    );
}

fn qualify_types<'a>(
    params: &mut [Param],
    ret_type: &mut Option<TypeAnnot>,
    generics: impl Iterator<Item = &'a Ident>,
    resolve: &impl Fn(&str) -> Option<String>,
) {
    let generics = generics
        .map(|name| name.name.as_str())
        .collect::<HashSet<_>>();
    let annotations = params
        .iter_mut()
        .filter_map(|parameter| parameter.type_annotation.as_mut())
        .chain(ret_type);
    for annotation in annotations {
        rewrite_annotation(annotation, &mut |name| {
            if !generics.contains(name.name.as_str()) {
                if let Some(canonical) = resolve(&name.name) {
                    name.name = canonical;
                }
            }
        });
    }
}

/// 内蔵モジュールの型を、モジュール名を付けた名前で登録する。
/// 利用側の名前を入れない環境で、依存パッケージの公開した値の型を読むために使う。
pub(in crate::typeck::driver) fn register_types(env: &mut TypeEnv) {
    let paths = type_paths().collect::<HashSet<_>>();
    for module in &MODULES {
        let qualify = |name: &str| {
            let path = format!("{}.{name}", module.path);
            paths.contains(&path).then_some(path)
        };
        let declarations = module
            .module()
            .decls
            .iter()
            .filter_map(|declaration| {
                let mut declaration = declaration.clone();
                rewrite_declaration_types(&mut declaration, qualify);
                let name = match &mut declaration.kind {
                    DeclKind::Type { decl } => &mut decl.name.name,
                    DeclKind::Struct(decl) => &mut decl.name.name,
                    DeclKind::Enum(decl) => &mut decl.name.name,
                    _ => return None,
                };
                *name = qualify(name)?;
                Some(declaration)
            })
            .collect::<Vec<_>>();
        register_scoped_type_decls(&declarations, env);
    }
}

/// 依存パッケージの公開面に内蔵モジュールの型が現れるか調べる。
/// 現れるときは、利用側が `use` を書かなくても、同じ型を使えるようにする。
pub fn artifacts_use_embedded_modules(artifacts: &[TraitEnvironmentArtifact]) -> bool {
    !modules_in_artifacts(artifacts).is_empty()
}

/// 依存パッケージの公開面に現れる内蔵モジュールと、それが使う内蔵モジュールの名前を返す。
pub(in crate::typeck) fn modules_in_artifacts(
    artifacts: &[TraitEnvironmentArtifact],
) -> HashSet<&'static str> {
    let mut modules = HashSet::new();
    for artifact in artifacts {
        add_appearing(artifact, &mut modules);
    }
    modules
}

fn add_appearing(artifact: &TraitEnvironmentArtifact, modules: &mut HashSet<&'static str>) {
    let texts = artifact
        .public_functions
        .iter()
        .map(|function| function.signature.as_str())
        .chain(
            artifact
                .type_declarations
                .iter()
                .map(|declaration| declaration.declaration.as_str()),
        )
        .chain(
            artifact
                .public_type_aliases
                .iter()
                .map(|alias| alias.definition_module_path.as_str()),
        );
    let mut texts = texts.collect::<Vec<_>>();
    let contracts = [
        serde_json::to_string(&artifact.public_values),
        serde_json::to_string(&artifact.traits),
        serde_json::to_string(&artifact.impls),
    ];
    texts.extend(contracts.iter().flatten().map(String::as_str));
    for module in &MODULES {
        if texts.iter().any(|text| text.contains(module.path)) {
            modules.insert(module.path);
            modules.extend(module.requires);
        }
    }
}

#[cfg(test)]
pub(super) fn sources() -> impl Iterator<Item = &'static str> {
    MODULES.iter().map(|module| module.source)
}

/// 内蔵モジュールのソースか調べる。
pub(super) fn is_embedded(source: &SourceModuleInput<'_>) -> bool {
    find(source).is_some()
}

/// 構文木は、ほかの内蔵モジュールの名前を解決したときに写しへ替わるので、ソースの文字列で見分ける。
fn find(source: &SourceModuleInput<'_>) -> Option<&'static EmbeddedModule> {
    let text = source.source?;
    MODULES
        .iter()
        .find(|embedded| std::ptr::eq(embedded.source, text))
}

/// 集合に加えた内蔵モジュールの検査結果を、集合の中の位置ごとに返す。
///
/// 利用者のソースから切り離して検査するので、結果は処理系と設定だけで決まる。
/// 同じスレッドの次の検査ではメモリから、保存先があれば次の実行でもディスクから使う。
pub(super) fn reports(
    modules: &[SourceModuleInput<'_>],
    config: &TypecheckConfig,
) -> Result<HashMap<usize, TypecheckReport>, SourceModuleTypecheckError> {
    type Reports = Rc<Vec<TypecheckReport>>;
    /// 言語サーバーは、設定と導入の組み合わせが違う文書を交互に検査することがある。
    const REMEMBERED: usize = 8;
    thread_local! {
        static CHECKED: RefCell<VecDeque<(String, Reports)>> = const { RefCell::new(VecDeque::new()) };
    }
    let (indices, used): (Vec<_>, Vec<_>) = modules
        .iter()
        .enumerate()
        .filter_map(|(index, source)| Some((index, find(source)?)))
        .unzip();
    if used.is_empty() {
        return Ok(HashMap::new());
    }
    let paths = used.iter().map(|module| module.path).collect::<Vec<_>>();
    let key = settings_key(config, &paths);
    let remembered = CHECKED.with_borrow(|checked| {
        checked
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, reports)| Rc::clone(reports))
    });
    let reports = match remembered {
        Some(reports) => reports,
        None => {
            let infer = || check(&used, config);
            // ソースと契約は処理系の一部なので、処理系と設定のほかに要る入力は導入の組だけ。
            let cache = ReportCache::open(config, |key| key.debug("embedded", &paths));
            let reports = Rc::new(match &cache {
                Some(cache) => cache.reuse_all(infer)?,
                None => infer()?,
            });
            if let Some(cache) = &cache {
                cache.report_statistics("embedded");
            }
            CHECKED.with_borrow_mut(|checked| {
                checked.truncate(REMEMBERED - 1);
                checked.push_front((key, Rc::clone(&reports)));
            });
            reports
        }
    };
    Ok(indices.into_iter().zip(reports.iter().cloned()).collect())
}

/// 内蔵モジュールだけの集合を、利用者のソースと同じ仕組みで検査する。
fn check(
    used: &[&'static EmbeddedModule],
    config: &TypecheckConfig,
) -> Result<Vec<TypecheckReport>, SourceModuleTypecheckError> {
    let sources = used.iter().map(|module| module.input()).collect::<Vec<_>>();
    let graph = super::validate_source_set(&sources, 0)?;
    let reexports = SourceReexports::collect(&sources, &graph, &[]);
    let resolved = super::resolve_source_item_imports(&sources, &graph, &reexports, &[]);
    let modules = sources
        .iter()
        .zip(&resolved)
        .map(|(source, (module, _))| SourceModuleInput {
            module: module.as_ref().unwrap_or(source.module),
            ..*source
        })
        .collect::<Vec<_>>();
    let types = SourceTypeDeclarations::collect(&modules, &reexports, &[]);
    let trait_names = traits::scopes(&modules, &reexports, None, &types.definition_names, &[]);
    let schemes = super::collect_declaration_schemes(&modules, &types, &trait_names, &[]);
    let order = super::source_initialization_order(&modules, &reexports);
    let mut imports = super::collect_public_imports(
        &modules,
        config,
        None,
        HashMap::new(),
        &schemes,
        &order,
        &reexports,
        &types,
        &trait_names,
        &[],
    )?;
    Ok((0..modules.len())
        .filter_map(|index| imports.embedded_reports.remove(&index))
        .collect())
}

/// メモリに持つ結果の鍵。
fn settings_key(config: &TypecheckConfig, paths: &[&str]) -> String {
    let settings = serde_json::to_string(config).unwrap_or_else(|_| format!("{config:?}"));
    let evaluator = config
        .comptime_evaluator
        .as_ref()
        .map(|evaluator| evaluator.version);
    let target = config.comptime_cache.as_ref().map(|cache| &cache.target);
    format!("{settings} {evaluator:?} {target:?} {paths:?}")
}

/// `module` が内蔵モジュールを導入しているか調べる。
pub fn uses_embedded_module(module: &Module) -> bool {
    uses_name(module, owns)
}

fn uses_name(module: &Module, matches: impl Fn(&str) -> bool) -> bool {
    module.uses.iter().any(|declaration| {
        let mut found = false;
        visit(&declaration.tree, &mut |path| found |= matches(path));
        found
    })
}

/// 導入された内蔵モジュールをソースの集合に加え、その `use` を集合の中への参照にする。
/// 導入がなく、依存パッケージの公開面にも現れなければ `None`。
pub(super) struct ExpandedSources<'a> {
    names: Vec<&'a str>,
    texts: Vec<Option<&'a str>>,
    modules: Vec<std::borrow::Cow<'a, Module>>,
    /// `@derive` から作った実装の位置と、その属性の位置。
    pub(super) origins: Vec<derive_attribute::Origin>,
}

impl<'a> ExpandedSources<'a> {
    pub(super) fn new<'t>(
        sources: &[SourceModuleInput<'a>],
        config: &TypecheckConfig,
        required_by_dependencies: &HashSet<&str>,
        dependency_types: impl Iterator<Item = &'t Decl>,
    ) -> Option<Self> {
        let mut expanded = Self {
            names: Vec::new(),
            texts: Vec::new(),
            modules: Vec::new(),
            origins: Vec::new(),
        };
        let imported = |module: &EmbeddedModule| {
            sources
                .iter()
                .any(|source| uses_name(source.module, |name| module.owns(name)))
        };
        let used = MODULES
            .iter()
            .filter(|module| {
                // 既に加えた集合を、もう一度広げない。
                !sources.iter().any(|source| module.is(source.module))
                    && (required_by_dependencies.contains(module.path)
                        || imported(module)
                        || MODULES.iter().any(|user| {
                            user.requires.contains(&module.path) && imported(user)
                        }))
            })
            .collect::<Vec<_>>();
        if used.is_empty() {
            return None;
        }
        for source in sources {
            expanded.names.push(source.module_path);
            expanded.texts.push(source.source);
            let module = if uses_embedded_module(source.module) {
                    let mut module = Module {
                        uses: source.module.uses.iter().flat_map(link_use).collect(),
                        ..source.module.clone()
                    };
                    if derive_attribute::is_used(&module) {
                        derive_attribute::expand(&mut module, &mut expanded.origins);
                    }
                    std::borrow::Cow::Owned(module)
                } else if !required_by_dependencies.is_empty() {
                    // 依存から受け取った値のメソッドも使えるよう、名前を加えずに導入だけを補う。
                    let mut module = source.module.clone();
                    module.uses.extend(
                        used.iter()
                            .filter(|module| required_by_dependencies.contains(module.path))
                            .map(|module| module.hidden_use()),
                    );
                    std::borrow::Cow::Owned(module)
                } else {
                    std::borrow::Cow::Borrowed(source.module)
                };
            expanded.modules.push(module);
        }
        let derived = used
            .iter()
            .any(|module| module.path == "std.encode.data")
            .then(|| derived::module(expanded.modules.iter().map(AsRef::as_ref), dependency_types))
            .flatten();
        for module in used {
            module.module_from(config);
            let input = module.input();
            expanded.names.push(input.module_path);
            expanded.texts.push(input.source);
            expanded
                .modules
                .push(std::borrow::Cow::Borrowed(input.module));
        }
        if let Some(module) = derived {
            expanded.names.push(derived::PATH);
            expanded.texts.push(None);
            expanded.modules.push(std::borrow::Cow::Owned(module));
        }
        Some(expanded)
    }

    pub(super) fn inputs(&self) -> Vec<SourceModuleInput<'_>> {
        self.names
            .iter()
            .zip(&self.texts)
            .zip(&self.modules)
            .map(|((module_path, source), module)| SourceModuleInput {
                module_path,
                module: module.as_ref(),
                source: *source,
            })
            .collect()
    }
}

impl TypecheckDriver {
    /// 内蔵モジュールを導入した単独のソースを、ソースの集合として検査する。
    pub(in crate::typeck::driver) fn infer_with_embedded_modules(
        module: &Module,
        config: &TypecheckConfig,
    ) -> Option<TypecheckReport> {
        if !uses_embedded_module(module) {
            return None;
        }
        let path = module
            .header
            .as_ref()
            .map(|header| header.path.render().trim_start_matches("::").to_owned())
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| "main".into());
        let sources = [SourceModuleInput {
            module_path: &path,
            module,
            source: None,
        }];
        Some(
            Self::infer_source_modules(&sources, 0, config).unwrap_or_else(|error| {
                let mut report = TypecheckReport::default();
                report.status = super::TypecheckStatus::Failed;
                report.violations.push(super::TypecheckViolation::property(
                    module.uses[0].span,
                    "language.module.source_set_rejected",
                    error.to_string(),
                ));
                report
            }),
        )
    }
}

fn visit(tree: &UseTree, action: &mut impl FnMut(&str)) {
    fn items(owner: &str, group: &[UseItem], action: &mut impl FnMut(&str)) {
        for item in group {
            let Some(name) = &item.name else { continue };
            let path = format!("{owner}.{}", name.name);
            action(&path);
            items(&path, &item.nested, action);
        }
    }
    let path = match tree {
        UseTree::Path { path, .. }
        | UseTree::Item { path, .. }
        | UseTree::Brace { path, .. }
        | UseTree::StaticItems { path, .. } => path,
    };
    let owner = path.render();
    action(&owner);
    if let UseTree::Brace { items: group, .. } | UseTree::StaticItems { items: group, .. } = tree {
        items(&owner, group, action);
    }
}

/// 内蔵モジュールへの `use` を `package` からの参照にする。
/// `use std.math.{linear, abs}` のように混ざった導入は、契約データの項目と分ける。
fn link_use(declaration: &UseDecl) -> Vec<UseDecl> {
    let link = |tree| UseDecl {
        tree,
        ..declaration.clone()
    };
    let path = match &declaration.tree {
        UseTree::Path { path, .. }
        | UseTree::Item { path, .. }
        | UseTree::Brace { path, .. }
        | UseTree::StaticItems { path, .. } => path,
    };
    if owns(&path.render()) {
        let mut tree = declaration.tree.clone();
        match &mut tree {
            UseTree::Path { path, .. }
            | UseTree::Item { path, .. }
            | UseTree::Brace { path, .. }
            | UseTree::StaticItems { path, .. } => root_in_package(path),
        }
        return vec![link(tree)];
    }
    let UseTree::Brace { path, items } = &declaration.tree else {
        return vec![declaration.clone()];
    };
    let mut embedded = Vec::new();
    let rest = split_items(path, items, &mut embedded);
    let mut result = embedded.into_iter().map(link).collect::<Vec<_>>();
    if !rest.is_empty() {
        result.push(link(UseTree::Brace {
            path: path.clone(),
            items: rest,
        }));
    }
    result
}

/// 内蔵モジュールを指す項目を `embedded` へ移し、残りの項目を返す。
fn split_items(owner: &ModulePath, items: &[UseItem], embedded: &mut Vec<UseTree>) -> Vec<UseItem> {
    items
        .iter()
        .filter_map(|item| {
            let Some(name) = &item.name else {
                return Some(item.clone());
            };
            let mut path = owner.clone();
            match &mut path {
                ModulePath::Root { segments } | ModulePath::Relative { segments, .. } => {
                    segments.push(name.clone());
                }
            }
            if owns(&path.render()) {
                root_in_package(&mut path);
                embedded.push(if item.nested.is_empty() {
                    UseTree::Path {
                        path,
                        alias: item.alias.clone(),
                    }
                } else {
                    UseTree::Brace {
                        path,
                        items: item.nested.clone(),
                    }
                });
                return None;
            }
            if item.nested.is_empty() {
                return Some(item.clone());
            }
            let nested = split_items(&path, &item.nested, embedded);
            (!nested.is_empty()).then(|| UseItem {
                nested,
                ..item.clone()
            })
        })
        .collect()
}

/// 層の名前で始まるパスを、`std.math.linear` なら `package.std.math.linear` のように、パッケージの中のパスにする。
fn root_in_package(path: &mut ModulePath) {
    if let ModulePath::Relative {
        head: RelativeHead::PlainIdent(head),
        segments,
    } = path
    {
        if is_library_layer(&head.name) {
            segments.insert(0, head.clone());
            head.name = "package".into();
        }
    }
}
