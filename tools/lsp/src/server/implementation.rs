//! Finds implementations using borrowed documents and the verified dependency catalog.
use super::imports::{
    identifier_at, is_identifier, qualified_import_root, reference_tokens, source_imports,
};
use super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use super::symbol_lookup::{extract_identifier_at_position, trait_item_name_span};
use super::{DependencyTraitCatalogEntry, JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE};
use crate::lsp::protocol::{JsonRpcError, JsonRpcResponse};
use crate::lsp::session::{DefinitionParams, DocumentStore};
use crate::parser::ast::{DeclKind, ImplItem, Module};
use crate::parser::path_syntax::{dependency_use_declarations, ModulePathAnchorSyntax};
use crate::parser::ParseResult;
use crate::token::{Token, TokenKind};
use crate::Span;
use reml_contracts::trait_environment::TraitExport;
use serde_json::{json, Value};

/// Builds the `textDocument/implementation` response.
pub(super) fn build_implementation_response(
    id: crate::lsp::protocol::JsonRpcId,
    params: Option<Value>,
    documents: &DocumentStore,
    dependency_traits: &[DependencyTraitCatalogEntry],
) -> JsonRpcResponse {
    let Some(params) = params else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Ok(params) = serde_json::from_value::<DefinitionParams>(params) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(document) = documents.get(&params.text_document.uri) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let parsed = document.parse();
    if let Some(dependency) = dependency_implementation_at_position(
        dependency_traits,
        &document.text,
        &parsed,
        params.position.line,
        params.position.character,
    ) {
        return match dependency {
            DependencyImplementation::SourceUnavailable(data) => {
                JsonRpcResponse::failure(id, dependency_source_error(data))
            }
            DependencyImplementation::NoImplementation => JsonRpcResponse::success(id, json!([])),
        };
    }
    let Some(symbol) = extract_identifier_at_position(
        &document.text,
        params.position.line,
        params.position.character,
    ) else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let Some(origin_module) = parsed.value.as_ref() else {
        return JsonRpcResponse::success(id, json!([]));
    };
    let (targets, item_query) = resolve_trait_implementation_query(origin_module, &symbol);
    if targets.is_empty() {
        return JsonRpcResponse::success(id, json!([]));
    }

    let mut locations = Vec::new();
    append_document_implementations(documents, &targets, item_query, &symbol, &mut locations);
    locations.sort_by_key(|location| location.to_string());
    JsonRpcResponse::success(id, json!(locations))
}

pub(super) enum DependencyImplementation {
    SourceUnavailable(Value),
    NoImplementation,
}

/// パッケージから導入した参照を、現在のモジュールの同名トレイトと区別する。
pub(super) fn dependency_implementation_at_position(
    dependency_traits: &[DependencyTraitCatalogEntry],
    source: &str,
    parsed: &ParseResult<Module>,
    line: u32,
    character: u32,
) -> Option<DependencyImplementation> {
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let offset = lsp_position_to_byte_offset(source, line, character)?;
    let tokens = reference_tokens(parsed);
    let selected = identifier_at(&tokens, offset)?;
    let root = qualified_import_root(&tokens, selected).unwrap_or(selected);
    let module = parsed.value.as_ref()?;
    let imports = source_imports(module);
    let declaration = imports.iter().find(|binding| {
        selected.span == binding.local.span || selected.span == binding.definition.span
    });
    let mut path = Vec::new();
    let binding = if let Some(declaration) = declaration {
        declaration
    } else {
        if imports.iter().any(|binding| {
            binding.declaration.span.start <= selected.span.start
                && selected.span.end <= binding.declaration.span.end
        }) {
            return None;
        }
        let mut bindings = imports
            .iter()
            .filter(|binding| Some(binding.local.name.as_str()) == root.lexeme.as_deref());
        let binding = bindings.next()?;
        if bindings.next().is_some() {
            return None;
        }
        path = dot_members(&tokens, root);
        binding
    };
    let (_, syntax) = dependency_use_declarations(module, &parsed.path_syntax)
        .find(|(declaration, _)| std::ptr::eq(*declaration, binding.declaration))?;
    let ModulePathAnchorSyntax::Package { alias, .. } = &syntax.anchor else {
        return None;
    };
    let target = binding.target.strip_prefix(alias)?.strip_prefix('.')?;
    let dependency = resolve_dependency_implementation(dependency_traits, alias, target, &path)
        .map_or(
            DependencyImplementation::NoImplementation,
            DependencyImplementation::SourceUnavailable,
        );
    Some(dependency)
}

fn resolve_dependency_implementation(
    dependency_traits: &[DependencyTraitCatalogEntry],
    alias: &str,
    target: &str,
    path: &[&str],
) -> Option<Value> {
    let entry = dependency_traits
        .iter()
        .find(|entry| entry.alias == alias)?;
    let mut target = target.to_owned();
    for (index, member) in path.iter().enumerate() {
        if let Some((owner, exported_trait)) = dependency_trait(dependency_traits, entry, &target) {
            if path.len() == index + 1
                && exported_trait.items.iter().any(|item| item.name == *member)
            {
                return dependency_source_data(alias, owner, exported_trait);
            }
            return None;
        }
        target.push('.');
        target.push_str(member);
    }
    let (owner, exported_trait) = dependency_trait(dependency_traits, entry, &target)?;
    dependency_source_data(alias, owner, exported_trait)
}

fn dot_members<'a>(tokens: &'a [Token], root: &Token) -> Vec<&'a str> {
    let Ok(index) = tokens.binary_search_by_key(&root.span.start, |token| token.span.start) else {
        return Vec::new();
    };
    tokens[index + 1..]
        .chunks_exact(2)
        .take_while(|pair| pair[0].kind == TokenKind::Dot && is_identifier(&pair[1]))
        .filter_map(|pair| pair[1].lexeme.as_deref())
        .collect()
}

fn dependency_trait<'a>(
    catalog: &'a [DependencyTraitCatalogEntry],
    entry: &'a DependencyTraitCatalogEntry,
    target: &str,
) -> Option<(&'a DependencyTraitCatalogEntry, &'a TraitExport)> {
    let (module, name) = target.rsplit_once('.')?;
    if let Some(reexport) = entry
        .artifact
        .public_trait_aliases
        .iter()
        .find(|export| export.module_path == module && export.name == name)
    {
        let owner = match reexport.definition_package_id.as_deref() {
            Some(package) => catalog
                .iter()
                .find(|candidate| candidate.artifact.package.canonical_id() == package)?,
            None => entry,
        };
        return public_dependency_trait(
            owner,
            &reexport.definition_module_path,
            &reexport.definition_name,
        );
    }
    public_dependency_trait(entry, module, name)
}

fn public_dependency_trait<'a>(
    entry: &'a DependencyTraitCatalogEntry,
    module: &str,
    name: &str,
) -> Option<(&'a DependencyTraitCatalogEntry, &'a TraitExport)> {
    let definition = entry.artifact.traits.iter().find(|export| {
        export.visibility == "public"
            && export.identity.module_path == module
            && export.identity.declaration_name == name
    })?;
    Some((entry, definition))
}

fn dependency_source_data(
    alias: &str,
    owner: &DependencyTraitCatalogEntry,
    exported_trait: &TraitExport,
) -> Option<Value> {
    let mut impl_identities =
        dependency_impl_identities(&owner.artifact.impls, &exported_trait.identity);
    if impl_identities.is_empty() {
        return None;
    }
    impl_identities.sort();
    Some(json!({
        "code": "typeclass.lsp.source_unavailable",
        "reason": "dependency_source_not_attached",
        "alias": alias,
        "packageIdentity": owner.artifact.package.canonical_id(),
        "traitIdentity": exported_trait.identity.canonical_id(),
        "implIdentities": impl_identities,
    }))
}

pub(super) fn resolve_trait_implementation_query(
    module: &Module,
    symbol: &str,
) -> (std::collections::BTreeSet<String>, bool) {
    let mut targets = std::collections::BTreeSet::new();
    let mut item_query = false;
    for decl in &module.decls {
        let DeclKind::Trait(trait_decl) = &decl.kind else {
            continue;
        };
        collect_trait_query(trait_decl, symbol, &mut targets, &mut item_query);
    }
    (targets, item_query)
}

pub(super) fn find_trait_implementation_spans_for(
    module: &Module,
    targets: &std::collections::BTreeSet<String>,
    item_query: Option<&str>,
) -> Vec<Span> {
    let mut spans = Vec::new();
    for decl in &module.decls {
        let DeclKind::Impl(impl_decl) = &decl.kind else {
            continue;
        };
        append_trait_implementation_spans(impl_decl, targets, item_query, &mut spans);
    }
    spans.sort_by_key(|span| (span.start, span.end));
    spans.dedup();
    spans
}

pub(super) fn impl_item_name_span(item: &ImplItem) -> Option<(&str, Span)> {
    match item {
        ImplItem::Function(function) => Some((&function.name.name, function.name.span)),
        ImplItem::Decl(decl) => match &decl.kind {
            DeclKind::Fn { signature } => Some((&signature.name.name, signature.name.span)),
            DeclKind::Const { name, .. } => Some((&name.name, name.span)),
            DeclKind::Type { decl } => Some((&decl.name.name, decl.name.span)),
            _ => None,
        },
    }
}

fn append_document_implementations(
    documents: &DocumentStore,
    targets: &std::collections::BTreeSet<String>,
    item_query: bool,
    symbol: &str,
    locations: &mut Vec<Value>,
) {
    for (uri, open_document) in documents.iter() {
        let Some(module) = open_document.parse().value else {
            continue;
        };
        for span in
            find_trait_implementation_spans_for(&module, targets, item_query.then_some(symbol))
        {
            locations.push(json!({
                "uri": uri,
                "range": span_to_lsp_range(span, &open_document.text),
            }));
        }
    }
}

fn dependency_source_error(unavailable: Value) -> JsonRpcError {
    JsonRpcError::new(
        JSONRPC_DEPENDENCY_SOURCE_UNAVAILABLE,
        "Dependency implementation source is unavailable",
        Some(unavailable),
    )
}

fn dependency_impl_identities(
    implementations: &[reml_contracts::trait_environment::ImplExport],
    identity: &reml_contracts::trait_environment::TraitIdentity,
) -> Vec<String> {
    implementations
        .iter()
        .filter(|implementation| implementation.trait_identity == *identity)
        .map(|implementation| implementation.impl_identity.clone())
        .collect::<Vec<_>>()
}

fn collect_trait_query(
    trait_decl: &crate::parser::ast::TraitDecl,
    symbol: &str,
    targets: &mut std::collections::BTreeSet<String>,
    item_query: &mut bool,
) {
    if trait_decl.name.name == symbol {
        targets.insert(trait_decl.name.name.clone());
    }
    if trait_decl
        .items
        .iter()
        .any(|item| trait_item_name_span(item).0 == symbol)
    {
        targets.insert(trait_decl.name.name.clone());
        *item_query = true;
    }
}

fn append_trait_implementation_spans(
    impl_decl: &crate::parser::ast::ImplDecl,
    targets: &std::collections::BTreeSet<String>,
    item_query: Option<&str>,
    spans: &mut Vec<Span>,
) {
    let Some(trait_ref) = &impl_decl.trait_ref else {
        return;
    };
    if !targets.contains(&trait_ref.name.name) {
        return;
    }
    if let Some(item_name) = item_query {
        spans.extend(
            impl_decl
                .items
                .iter()
                .filter_map(impl_item_name_span)
                .filter_map(|(name, span)| (name == item_name).then_some(span)),
        );
    } else {
        spans.push(trait_ref.name.span);
    }
}
