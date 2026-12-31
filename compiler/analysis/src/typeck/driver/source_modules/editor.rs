//! 公開フロントエンドが解決した導入と、編集対象文書の参照を投影する。

use super::{source_visible_name, SourceLinkNames, SourceReexports};
use crate::{
    parser::{
        ast::Module,
        path_syntax::{ModulePathAnchorSyntax, PathSyntaxNode},
    },
    resolver::module_graph::{
        resolve_import, DefIdentity, ModuleGraph, ModuleIdentity, ModuleResolverContext,
        ResolvedImportTable, ResolvedImportTarget, StaticItemKind,
    },
    semantics::mir::MirExprKind,
    typeck::{
        env::{
            EditorArgumentLabelReference, EditorLocalReference, EditorLocalReferences,
            EditorPrimitiveReference, EditorTypeReference, EditorTypeReferences,
        },
        TypecheckReport,
    },
    Span,
};
use reml_api_ids::StdApiId;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

pub struct EditorLocalSymbols {
    pub type_references: HashSet<EditorTypeReference>,
    pub value_references: HashSet<EditorLocalReference>,
    pub argument_labels: HashSet<EditorArgumentLabelReference>,
    pub call_label_candidates: HashMap<Span, Vec<String>>,
    pub c_struct_field_candidates: HashMap<Span, Vec<String>>,
    /// C の関数ポインタに変えた関数の名前の位置と、変えた後の型。
    pub function_pointers: HashMap<Span, String>,
    pub primitive_references: HashSet<EditorPrimitiveReference>,
}

pub(super) struct LocalSymbolQuery {
    pub types: EditorTypeReferences,
    pub values: Rc<EditorLocalReferences>,
}

impl LocalSymbolQuery {
    pub fn new(spelling: &str) -> Self {
        Self {
            types: EditorTypeReferences::default(),
            values: Rc::new(EditorLocalReferences {
                name: spelling.to_owned(),
                occurrences: Default::default(),
                argument_labels: Default::default(),
                call_label_candidates: Default::default(),
                c_struct_field_candidates: Default::default(),
                function_pointers: Default::default(),
            }),
        }
    }

    pub fn symbols(self) -> EditorLocalSymbols {
        EditorLocalSymbols {
            type_references: self.types.named.take(),
            value_references: self.values.occurrences.take(),
            argument_labels: self.values.argument_labels.take(),
            call_label_candidates: self.values.call_label_candidates.take(),
            c_struct_field_candidates: self.values.c_struct_field_candidates.take(),
            function_pointers: self.values.function_pointers.take(),
            primitive_references: self.types.primitives.take(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::typeck) enum EditorValue {
    Linked(String),
    Api(StdApiId),
}

pub(in crate::typeck) struct EditorImportTarget {
    pub package: String,
    pub definition: String,
    pub namespace: bool,
    pub values: BTreeSet<EditorValue>,
    pub types: BTreeMap<String, String>,
}

pub enum EditorImportQuery<'a> {
    LocalName(&'a str),
    Standard {
        definition: &'a str,
        namespace: bool,
        api_ids: BTreeSet<StdApiId>,
        type_names: BTreeSet<String>,
    },
}

#[derive(Clone)]
pub struct EditorImport {
    pub package: String,
    pub definition: String,
    pub namespace: bool,
    pub can_rename: bool,
    pub api_id: Option<StdApiId>,
    pub referenced_expressions: Vec<Span>,
    pub referenced_types: Vec<Span>,
    pub constructor_members: Vec<EditorConstructorHover>,
    pub has_types: bool,
}

#[derive(Clone)]
pub struct EditorConstructorHover {
    pub span: Span,
    pub spelling: String,
    pub definition: String,
}

impl EditorImportTarget {
    pub(super) fn standard(
        definition: &str,
        namespace: bool,
        api_ids: BTreeSet<StdApiId>,
        types: BTreeSet<String>,
    ) -> Self {
        Self {
            package: "builtin".into(),
            definition: definition.into(),
            namespace,
            values: api_ids.into_iter().map(EditorValue::Api).collect(),
            types: types.into_iter().map(|name| (name.clone(), name)).collect(),
        }
    }

    pub(super) fn inspect(
        self,
        entry: &TypecheckReport,
        local_name: &str,
        type_references: &HashSet<EditorTypeReference>,
    ) -> EditorImport {
        let mut referenced_expressions = Vec::new();
        for function in &entry.mir.functions {
            for expression in &function.exprs {
                let matches = if let Some(id) = expression.std_api_id {
                    self.values.contains(&EditorValue::Api(id))
                } else if let MirExprKind::Identifier { ident } = &expression.kind {
                    self.values
                        .contains(&EditorValue::Linked(ident.name.clone()))
                } else {
                    false
                };
                if matches {
                    referenced_expressions.push(expression.span);
                }
            }
        }
        let mut referenced_types = Vec::new();
        let mut constructor_members = Vec::new();
        for reference in type_references {
            let Some(definition) = self.types.get(&reference.definition) else {
                continue;
            };
            let uses_alias = if self.namespace {
                reference
                    .spelling
                    .strip_prefix(local_name)
                    .is_some_and(|suffix| suffix.starts_with('.') || suffix.starts_with("::"))
            } else {
                reference.spelling == local_name
            };
            if uses_alias {
                referenced_types.push(reference.span);
                if let Some(member) = &reference.constructor {
                    constructor_members.push(EditorConstructorHover {
                        span: member.span,
                        spelling: member.spelling.clone(),
                        definition: member.variant.as_ref().map_or_else(
                            || definition.clone(),
                            |variant| format!("{definition}.{variant}"),
                        ),
                    });
                }
            }
        }
        let api_id = match self.values.first() {
            Some(EditorValue::Api(id)) if !self.namespace => Some(*id),
            _ => None,
        };
        EditorImport {
            package: self.package,
            definition: self.definition,
            namespace: self.namespace,
            can_rename: (!self.values.is_empty() || !self.types.is_empty()) && entry.is_success(),
            api_id,
            referenced_expressions,
            referenced_types,
            constructor_members,
            has_types: !self.types.is_empty(),
        }
    }
}

pub(super) fn resolve_source_editor_import(
    module: &Module,
    module_path: &str,
    path_syntax: &[PathSyntaxNode],
    graph: &ModuleGraph,
    reexports: &SourceReexports,
    linked: &SourceLinkNames,
    package: Option<&str>,
    local_name: &str,
) -> Option<EditorImportTarget> {
    let graph = project_public_aliases(graph, reexports);
    let context = ModuleResolverContext::new(
        "workspace",
        "builtin",
        ModuleIdentity::new("workspace", module_path.split('.')),
    );
    let mut imports = ResolvedImportTable::default();
    for declaration in &module.uses {
        let Some(path) = path_syntax.iter().find_map(|node| match node {
            PathSyntaxNode::ModulePath(path)
                if path.span.start >= declaration.span.start
                    && path.span.end <= declaration.span.end
                    && matches!(
                        path.anchor,
                        ModulePathAnchorSyntax::Root
                            | ModulePathAnchorSyntax::Self_
                            | ModulePathAnchorSyntax::Super { .. }
                    ) =>
            {
                Some(path)
            }
            _ => None,
        }) else {
            continue;
        };
        resolve_import(&graph, &context, &declaration.tree, path, &mut imports).ok()?;
    }
    let package = package.unwrap_or("workspace").to_owned();
    match imports.bindings.remove(local_name)? {
        ResolvedImportTarget::StaticItem(item) => {
            let visible = format!("{}.{}", item.module.segments.join("."), item.local_name);
            if let Some(builtin) = reexports.builtin_items.get(&visible) {
                let types = (builtin.kind == StaticItemKind::Type)
                    .then(|| (builtin.origin.clone(), builtin.origin.clone()))
                    .into_iter()
                    .collect();
                return Some(EditorImportTarget {
                    package: "builtin".into(),
                    definition: builtin.origin.clone(),
                    namespace: false,
                    values: builtin.api_id.map(EditorValue::Api).into_iter().collect(),
                    types,
                });
            }
            let definition = reexports
                .items
                .get(&visible)
                .cloned()
                .unwrap_or_else(|| visible.clone());
            let values = linked
                .public_names
                .get(&visible)
                .cloned()
                .into_iter()
                .map(EditorValue::Linked)
                .collect();
            let types = (item.kind == StaticItemKind::Type)
                .then(|| (source_visible_name(definition.clone()), definition.clone()))
                .into_iter()
                .collect();
            Some(EditorImportTarget {
                package,
                definition,
                namespace: false,
                values,
                types,
            })
        }
        ResolvedImportTarget::Module(owner) => {
            let definition = owner.segments.join(".");
            let prefix = format!("{definition}.");
            let values = linked
                .public_names
                .iter()
                .filter(|(name, _)| name.starts_with(&prefix))
                .map(|(_, symbol)| EditorValue::Linked(symbol.clone()))
                .chain(reexports.builtin_items.iter().filter_map(|(name, target)| {
                    name.starts_with(&prefix)
                        .then_some(target.api_id)
                        .flatten()
                        .map(EditorValue::Api)
                }))
                .collect();
            let types = reexports
                .types
                .iter()
                .filter(|(name, _)| name.starts_with(&prefix))
                .map(|(_, identity)| {
                    let definition = identity.strip_prefix("package.").unwrap_or(identity);
                    (identity.clone(), definition.to_owned())
                })
                .collect();
            Some(EditorImportTarget {
                package,
                definition,
                namespace: true,
                values,
                types,
            })
        }
    }
}

fn project_public_aliases(graph: &ModuleGraph, reexports: &SourceReexports) -> ModuleGraph {
    let mut projected = graph.clone();
    for (name, origin) in &reexports.items {
        let Some((origin_module, origin_name)) = origin.rsplit_once('.') else {
            continue;
        };
        let origin = ModuleIdentity::new("workspace", origin_module.split('.'));
        let Ok(definition) = graph.static_item(&origin, origin_name) else {
            continue;
        };
        project_public_item(&mut projected, name, definition.kind, &definition.stable_id);
    }
    for (name, origin) in &reexports.builtin_items {
        project_public_item(&mut projected, name, origin.kind, &origin.origin);
    }
    projected
}

fn project_public_item(graph: &mut ModuleGraph, name: &str, kind: StaticItemKind, id: &str) {
    let Some((module, local_name)) = name.rsplit_once('.') else {
        return;
    };
    let module = ModuleIdentity::new("workspace", module.split('.'));
    for end in 1..=module.segments.len() {
        let parent = ModuleIdentity::new("workspace", module.segments[..end].iter().cloned());
        if !graph.contains_module(&parent) {
            let _ = graph.insert_module(parent);
        }
    }
    if graph.static_item(&module, local_name).is_err() {
        let _ = graph.insert_static_item(DefIdentity {
            module,
            local_name: local_name.to_owned(),
            stable_id: id.to_owned(),
            kind,
        });
    }
}
