//! Distinguishes same-named types and constructors by their defining module when linking MIR.

use super::super::{
    enum_decl_to_sum_variants, evaluated_length, register_scoped_type_decls,
    rewrite_declaration_types_with_lengths,
};
use super::{
    embedded, mir, source_type_decl_name, source_type_name, visible_type_reexports, SourceModuleInput,
    SourcePackageImports,
    SourceReexports, TypeEnv, TypecheckReport,
};
use crate::parser::ast::{
    Decl, DeclKind, Ident, ImplItem, TypeArrayLength, TypeArrayLengthKind, TypeDecl, TypeDeclBody, Visibility,
};
use crate::typeck::trait_artifact::{
    normalize_declaration_array_lengths, rewrite_trait_array_lengths,
};
use reml_mir::{rewrite_type_identifiers, MirSumType};
use reml_contracts::target_layout::c_struct::{CStructDeclaration, CStructFieldType};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// 型宣言を定義元の名前空間で解決し、各ファイルに導入する公開名を保つ。
pub(in crate::typeck::driver) struct SourceTypeDeclarations {
    declarations: Vec<Decl>,
    named_lengths: Vec<usize>,
    length_names: Vec<BTreeSet<String>>,
    hidden_names: HashMap<String, String>,
    /// 公開された固有の `prop`。取り込み先で呼び出しと区別するために使う。
    props: Vec<(String, String)>,
    pub(super) visible: Vec<HashMap<String, String>>,
    pub(super) definition_names: Vec<HashMap<String, String>>,
}

impl SourceTypeDeclarations {
    /// 検査に渡す内容のすべてを、保存した結果の鍵に加える。
    pub(super) fn fingerprint(&self, key: &mut super::incremental_cache::Fingerprint) {
        let Self {
            declarations,
            named_lengths,
            length_names,
            hidden_names,
            props,
            visible,
            definition_names,
        } = self;
        key.debug("types", declarations);
        key.debug("named lengths", &(named_lengths, length_names));
        key.map("hidden types", Some(hidden_names));
        key.debug("properties", props);
        for names in visible.iter().chain(definition_names) {
            key.map("type names", Some(names));
        }
    }

    pub(super) fn collect(
        modules: &[SourceModuleInput<'_>],
        reexports: &SourceReexports,
        dependencies: &[SourcePackageImports<'_>],
    ) -> Self {
        let visible: Vec<_> = modules
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let mut names = visible_type_reexports(source, reexports);
                // 依存が再公開した標準の型は、この集合に加えた内蔵モジュールの宣言を指す。
                if let Some(imports) = dependencies.get(index) {
                    names.extend(
                        imports
                            .items
                            .surface_type_aliases()
                            .filter(|(_, origin)| embedded::owns(origin)),
                    );
                }
                names
            })
            .collect();
        let mut declarations = Vec::new();
        let mut named_lengths = Vec::new();
        let mut length_names = Vec::with_capacity(modules.len());
        let mut hidden_names = HashMap::new();
        let mut definition_names = Vec::with_capacity(modules.len());
        for (index, source) in modules.iter().enumerate() {
            let mut names = visible[index].clone();
            if let Some(imports) = dependencies.get(index) {
                let mut env = TypeEnv::new();
                imports.items.register_types(&mut env);
                names.extend(env.resolved_type_names());
            }
            for declaration in &source.module.decls {
                let Some(leaf) = source_type_decl_name(declaration) else {
                    continue;
                };
                let canonical = source_type_name(source.module_path, leaf);
                let name = if declaration.visibility == Visibility::Public {
                    canonical
                } else {
                    // 非公開の型は構築子の引数型を解決する内部参照にだけ使う。
                    let hidden = format!("$source${canonical}");
                    hidden_names.insert(hidden.clone(), canonical);
                    hidden
                };
                names.insert(leaf.to_owned(), name);
            }
            let mut referenced_lengths = BTreeSet::new();
            for declaration in &source.module.decls {
                if let DeclKind::Trait(decl) = &declaration.kind {
                    if declaration.visibility == Visibility::Public {
                        rewrite_trait_array_lengths(&mut decl.clone(), &mut |length| {
                            if let Some(name) = scope_array_length(source.module_path, length) {
                                referenced_lengths.insert(name);
                            }
                        });
                    }
                    continue;
                }
                let Some(leaf) = source_type_decl_name(declaration) else {
                    continue;
                };
                let original = declaration;
                let mut declaration = original.clone();
                match &mut declaration.kind {
                    DeclKind::Type { decl } => decl.name.name.clone_from(&names[leaf]),
                    DeclKind::Struct(decl) => decl.name.name.clone_from(&names[leaf]),
                    DeclKind::Enum(decl) => {
                        let variants = enum_decl_to_sum_variants(decl);
                        let mut name = decl.name.clone();
                        name.name.clone_from(&names[leaf]);
                        declaration.kind = DeclKind::Type {
                            decl: TypeDecl {
                                name,
                                generics: decl.generics.clone(),
                                body: Some(TypeDeclBody::Sum { variants }),
                                span: decl.span,
                                body_span: None,
                            },
                        };
                    }
                    _ => unreachable!("型宣言の種類は確認済み"),
                }
                let mut has_named_length = false;
                rewrite_declaration_types_with_lengths(
                    &mut declaration,
                    |name| {
                        names
                            .get(name)
                            .or_else(|| {
                                name.contains("::")
                                    .then(|| names.get(&name.replace("::", ".")))
                                    .flatten()
                            })
                            .cloned()
                    },
                    &mut |length| {
                        if let Some(name) = scope_array_length(source.module_path, length) {
                            referenced_lengths.insert(name);
                            has_named_length = true;
                        }
                    },
                );
                super::super::expression::variants::link_default_fields(
                    original,
                    &mut declaration,
                    source.module_path,
                );
                if has_named_length {
                    named_lengths.push(declarations.len());
                }
                declarations.push(declaration);
            }
            length_names.push(referenced_lengths);
            definition_names.push(names);
        }
        let props = modules
            .iter()
            .flat_map(|source| {
                source.module.decls.iter().filter_map(|decl| match &decl.kind {
                    DeclKind::Impl(implementation) if implementation.trait_ref.is_none() => {
                        Some((source.module_path, implementation))
                    }
                    _ => None,
                })
            })
            .flat_map(|(module_path, implementation)| {
                let target = implementation.target.render();
                let base = target.split('<').next().unwrap_or(&target);
                let owner = super::super::props::imported_key(&source_type_name(module_path, base));
                implementation.items.iter().filter_map(move |item| match item {
                    ImplItem::Function(function) if function.is_prop => {
                        Some((owner.clone(), function.name.name.clone()))
                    }
                    _ => None,
                })
            })
            .collect();
        Self {
            props,
            declarations,
            named_lengths,
            length_names,
            hidden_names,
            visible,
            definition_names,
        }
    }

    pub(in crate::typeck::driver) fn register(
        &self,
        env: &mut TypeEnv,
        resolved_lengths: Option<&HashMap<String, i64>>,
    ) {
        register_scoped_type_decls(&self.declarations, env);
        for (owner, name) in &self.props {
            env.insert_prop(owner, name);
        }
        if let Some(lengths) = resolved_lengths {
            for &index in &self.named_lengths {
                let mut declaration = self.declarations[index].clone();
                normalize_declaration_array_lengths(&mut declaration, &|name| {
                    lengths.get(name).copied()
                });
                register_scoped_type_decls(std::slice::from_ref(&declaration), env);
            }
        }
        env.set_hidden_source_type_identities(&self.hidden_names);
    }

    pub(super) fn update_array_lengths(
        &self,
        index: usize,
        module: &str,
        report: &TypecheckReport,
        lengths: &mut HashMap<String, i64>,
    ) -> bool {
        let mut changed = false;
        for name in &self.length_names[index] {
            let key = source_array_length_key(module, name);
            let value = report
                .source_comptime_values
                .get(name)
                .and_then(|value| evaluated_length(value))
                .or_else(|| {
                    report
                        .typed_module
                        .comptime_projection_lengths
                        .get(name)
                        .copied()
                });
            let previous = match value {
                Some(value) => lengths.insert(key, value),
                None => lengths.remove(&key),
            };
            changed |= previous != value;
        }
        changed
    }

    pub(in crate::typeck::driver) fn owns_type(&self, name: &str) -> bool {
        self.declarations.iter().any(|declaration| {
            source_type_decl_name(declaration).is_some_and(|canonical| {
                canonical == name
                    || self
                        .hidden_names
                        .get(canonical)
                        .is_some_and(|hidden| hidden == name)
            })
        })
    }
}

fn source_array_length_key(module: &str, name: &str) -> String {
    format!("$source-length${module}${name}")
}

pub(super) fn scope_array_length(module: &str, length: &mut TypeArrayLength) -> Option<String> {
    let name = match &length.kind {
        TypeArrayLengthKind::Literal { .. } => return None,
        TypeArrayLengthKind::Name { name } => name.name.clone(),
        TypeArrayLengthKind::Projection { .. } => length.raw.clone(),
    };
    // 利用側でも、宣言元で解決した配列長を使う。
    length.kind = TypeArrayLengthKind::Name {
        name: Ident {
            name: source_array_length_key(module, &name),
            span: length.span,
        },
    };
    Some(name)
}

pub(in crate::typeck) struct SourceTypes {
    names: BTreeMap<String, String>,
    variants: BTreeMap<String, BTreeSet<String>>,
}

impl SourceTypes {
    pub(super) fn link(source: &SourceModuleInput<'_>, sums: &mut [MirSumType]) -> Self {
        let names = source
            .module
            .decls
            .iter()
            .filter_map(source_type_decl_name)
            .map(|name| (name.to_string(), source_type_name(source.module_path, name)))
            .collect();
        let mut types = Self::with_names(names, sums);
        for declaration in &source.module.decls {
            if let Some(name) = source_type_decl_name(declaration) {
                types.add_variants(name, declaration);
            }
        }
        types
    }

    pub(in crate::typeck) fn add_variants(&mut self, local_name: &str, declaration: &Decl) {
        let Some(canonical) = self.names.get(local_name) else {
            return;
        };
        let names = self.variants.entry(canonical.clone()).or_default();
        match &declaration.kind {
            DeclKind::Type { decl } => {
                if let Some(TypeDeclBody::Sum { variants }) = &decl.body {
                    names.extend(variants.iter().map(|variant| variant.name.name.clone()));
                }
            }
            DeclKind::Enum(decl) => names.extend(
                decl.variants
                    .iter()
                    .map(|variant| variant.name.name.clone()),
            ),
            _ => {}
        }
    }

    pub(in crate::typeck) fn with_names(
        names: BTreeMap<String, String>,
        sums: &mut [MirSumType],
    ) -> Self {
        let mut types = Self {
            names,
            variants: BTreeMap::new(),
        };
        for sum in sums {
            types.rewrite(&mut sum.name);
            types.variants.insert(
                sum.name.clone(),
                sum.variants
                    .iter()
                    .map(|variant| variant.name.clone())
                    .collect(),
            );
            for variant in &mut sum.variants {
                for ty in &mut variant.parameters {
                    types.rewrite(ty);
                }
            }
        }
        types
    }

    pub(super) fn rewrite(&self, ty: &mut String) {
        if !self.names.is_empty() {
            *ty = rewrite_type_identifiers(ty, |name| self.names.get(name).cloned());
        }
    }

    fn constructor(&self, name: &mut String, ty: &str) {
        let ty = ty.split_once('<').map_or(ty, |(owner, _)| owner.trim_end());
        let (owner, leaf) = name.rsplit_once("::").unwrap_or(("", name.as_str()));
        if (owner.is_empty() || owner == ty || self.names.get(owner).is_some_and(|key| key == ty))
            && self
                .variants
                .get(ty)
                .is_some_and(|variants| variants.contains(leaf))
        {
            *name = format!("{ty}::{leaf}");
        }
    }

    pub(super) fn link_function(&self, function: &mut mir::MirFunction) {
        for param in &mut function.params {
            self.rewrite(&mut param.ty);
        }
        self.rewrite(&mut function.return_type);
        self.link_expressions(&mut function.exprs);
    }

    pub(in crate::typeck) fn link_module(&self, module: &mut mir::MirModule) {
        self.link_c_structs(&mut module.c_structs);
        for ty in &mut module.sync_owner_types {
            self.rewrite(ty);
        }
        for function in &mut module.functions {
            self.link_function(function);
        }
        for pattern in &mut module.active_patterns {
            for param in &mut pattern.params {
                self.rewrite(&mut param.ty);
            }
            self.link_expressions(&mut pattern.exprs);
        }
        for binding in &mut module.module_bindings {
            self.rewrite(&mut binding.ty);
        }
        for reference in &mut module.dict_refs {
            self.rewrite(&mut reference.ty);
        }
        for call in module.qualified_calls.values_mut() {
            if let Some(receiver) = &mut call.receiver_ty {
                self.rewrite(receiver);
            }
        }
    }

    pub(in crate::typeck) fn link_externs(&self, module: &mut mir::MirModule, prefix: &str) {
        let mut names = BTreeMap::new();
        for binding in &mut module.externs {
            let name = format!("{prefix}.{}", binding.name);
            names.insert(std::mem::replace(&mut binding.name, name), binding.name.clone());
            for parameter in &mut binding.params {
                self.rewrite(&mut parameter.ty);
            }
            self.rewrite(&mut binding.return_type);
            for owner in &mut binding.ownership_contracts {
                owner.extern_name.clone_from(&binding.name);
            }
        }
        for expression in module.functions.iter_mut().flat_map(|function| &mut function.exprs)
            .chain(module.active_patterns.iter_mut().flat_map(|pattern| &mut pattern.exprs))
        {
            let binding = match &mut expression.kind {
                mir::MirExprKind::Call { extern_binding: Some(binding), .. }
                | mir::MirExprKind::ExternAddress { binding } => binding,
                _ => continue,
            };
            if let Some(linked) = names.get(binding) {
                binding.clone_from(linked);
            }
        }
    }

    pub(super) fn link_c_structs(&self, declarations: &mut [CStructDeclaration]) {
        for declaration in declarations {
            self.rewrite(&mut declaration.name);
            for field in &mut declaration.fields {
                let mut ty = &mut field.ty;
                while let CStructFieldType::Array { element, .. } = ty {
                    ty = element;
                }
                match ty {
                    CStructFieldType::Struct { name } => self.rewrite(name),
                    CStructFieldType::Pointer { target, .. }
                    | CStructFieldType::FunctionPointer {
                        signature: target, ..
                    } => self.rewrite(target),
                    _ => {}
                }
            }
        }
    }

    fn link_expressions(&self, expressions: &mut [mir::MirExpr]) {
        for expr in expressions {
            self.rewrite(&mut expr.ty);
            for ty in &mut expr.callable_layout_types {
                self.rewrite(ty);
            }
            if let Some(reml_mir::MirFactoryLayout::Instantiation { types }) =
                &mut expr.factory_layout
            {
                for ty in types.iter_mut().flatten() {
                    self.rewrite(ty);
                }
            }
            match &mut expr.kind {
                mir::MirExprKind::Identifier { ident } if expr.std_api_id.is_none() => {
                    if let Some(target) = reml_contracts::target_layout::c_struct::description_target(&ident.name) {
                        let mut target = target.to_owned();
                        self.rewrite(&mut target);
                        ident.name = reml_contracts::target_layout::c_struct::description_name(&target);
                        continue;
                    }
                    if let Some(query) = reml_contracts::target_layout::MemoryLayoutQuery::parse(&ident.name) {
                        let mut token = query.type_token.to_owned();
                        self.rewrite(&mut token);
                        let (_, item) = ident.name.rsplit_once(">)::").expect("照合済みのレイアウト問い合わせ");
                        ident.name = format!("type(MemoryLayout<{token}>)::{item}");
                        continue;
                    }
                    let result_type = expr.ty.rsplit("->").next().unwrap_or(&expr.ty).trim();
                    self.constructor(&mut ident.name, result_type);
                }
                mir::MirExprKind::Lambda {
                    params, captures, ..
                } => {
                    for param in params {
                        self.rewrite(&mut param.ty);
                    }
                    for capture in captures {
                        self.rewrite(&mut capture.ty);
                    }
                }
                mir::MirExprKind::Record {
                    type_name: Some(name),
                    ..
                } => self.rewrite(name),
                mir::MirExprKind::Block { statements, .. } => {
                    for statement in statements {
                        if let mir::MirStmtKind::Let { pattern, .. } = &mut statement.kind {
                            self.pattern(pattern);
                        }
                    }
                }
                mir::MirExprKind::Match { arms, lowering, .. } => {
                    self.rewrite(&mut lowering.target_type);
                    for arm in arms {
                        self.pattern(&mut arm.pattern);
                    }
                }
                mir::MirExprKind::For { pattern, .. } => self.pattern(pattern),
                _ => {}
            }
        }
    }

    fn pattern(&self, pattern: &mut mir::MirPattern) {
        use mir::MirPatternKind;
        if let Some(ty) = &mut pattern.ty {
            self.rewrite(ty);
        }
        match &mut pattern.kind {
            MirPatternKind::Constructor { name, args } => {
                if let Some(ty) = &pattern.ty {
                    self.constructor(name, ty);
                }
                for child in args {
                    self.pattern(child);
                }
            }
            MirPatternKind::Tuple { elements } | MirPatternKind::Or { variants: elements } => {
                for child in elements {
                    self.pattern(child);
                }
            }
            MirPatternKind::Record { fields, .. } => {
                for child in fields.iter_mut().filter_map(|field| field.value.as_mut()) {
                    self.pattern(child);
                }
            }
            MirPatternKind::Binding { pattern, .. } => self.pattern(pattern),
            MirPatternKind::Slice(slice) => {
                for child in slice.head.iter_mut().chain(&mut slice.tail) {
                    self.pattern(child);
                }
            }
            MirPatternKind::Active(active) => {
                if let Some(child) = &mut active.argument {
                    self.pattern(child);
                }
            }
            _ => {}
        }
    }
}
