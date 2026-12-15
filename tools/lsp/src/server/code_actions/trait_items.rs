//! Suggests quick fixes for missing trait items and computes replacement and closing-brace edits.
use super::super::code_action_edits::build_single_text_workspace_edit;
use super::super::implementation::impl_item_name_span;
use super::super::positions::{lsp_position_to_byte_offset, span_to_lsp_range};
use crate::{
    lsp::session::{OpenDocument, Range},
    parser::ast::{DeclKind, ImplDecl, Module, TraitDecl, TraitItemKind},
    typeck::TypecheckReport,
    Span,
};
use serde_json::{json, Value};

pub(in super::super) fn build_missing_trait_item_code_actions(
    document: &OpenDocument,
    module: &Module,
    report: &TypecheckReport,
    requested_range: Range,
) -> Vec<Value> {
    if !report.violations.iter().any(|violation| {
        matches!(
            violation.code,
            "typeclass.impl.method_missing"
                | "typeclass.impl.associated_const_missing"
                | "typeclass.impl.associated_type_missing"
        )
    }) {
        return Vec::new();
    }
    let Some(request_start) = lsp_position_to_byte_offset(
        &document.text,
        requested_range.start.line,
        requested_range.start.character,
    ) else {
        return Vec::new();
    };
    let request_end = lsp_position_to_byte_offset(
        &document.text,
        requested_range.end.line,
        requested_range.end.character,
    )
    .unwrap_or(request_start);
    let traits = module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Trait(trait_decl) => Some((trait_decl.name.name.as_str(), trait_decl)),
            _ => None,
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut actions = Vec::new();
    for decl in &module.decls {
        let DeclKind::Impl(impl_decl) = &decl.kind else {
            continue;
        };
        let impl_start = impl_decl.span.start.min(impl_decl.span.end) as usize;
        let impl_end = impl_decl.span.start.max(impl_decl.span.end) as usize;
        if request_end < impl_start || impl_end < request_start {
            continue;
        }
        let Some(trait_ref) = &impl_decl.trait_ref else {
            continue;
        };
        let Some(trait_decl) = traits.get(trait_ref.name.name.as_str()) else {
            continue;
        };
        let present = impl_decl
            .items
            .iter()
            .filter_map(impl_item_name_span)
            .map(|(name, _)| name)
            .collect::<std::collections::BTreeSet<_>>();
        let Some(insert_offset) = impl_closing_brace_offset(&document.text, impl_decl) else {
            continue;
        };
        let replacements = trait_decl
            .generics
            .iter()
            .zip(&trait_ref.args)
            .map(|(generic, argument)| (generic.name.as_str(), argument.render()))
            .chain(std::iter::once(("Self", impl_decl.target.render())))
            .collect::<std::collections::BTreeMap<_, _>>();
        append_missing_trait_items(
            document,
            impl_decl,
            trait_decl,
            &present,
            &replacements,
            insert_offset,
            &mut actions,
        );
    }
    actions
}

fn impl_closing_brace_offset(source: &str, impl_decl: &ImplDecl) -> Option<u32> {
    let start = impl_decl.span.start.min(impl_decl.span.end) as usize;
    let end = (impl_decl.span.start.max(impl_decl.span.end) as usize).min(source.len());
    let relative = source.get(start..end)?.rfind('}')?;
    u32::try_from(start + relative).ok()
}

fn replace_identifier_tokens(
    text: &str,
    replacements: &std::collections::BTreeMap<&str, String>,
) -> String {
    let mut output = String::with_capacity(text.len());
    let mut token = String::new();

    for character in text.chars() {
        if character.is_alphanumeric() || character == '_' {
            token.push(character);
        } else {
            flush_identifier_token(&mut token, &mut output, replacements);
            output.push(character);
        }
    }
    flush_identifier_token(&mut token, &mut output, replacements);
    output
}

fn render_missing_trait_item(
    kind: &TraitItemKind,
    trait_decl: &TraitDecl,
    replacements: &std::collections::BTreeMap<&str, String>,
) -> Option<(String, &'static str, String)> {
    Some(match kind {
        TraitItemKind::Function {
            signature,
            default_body,
        } if default_body.is_none() => {
            let method_name = signature.name.name.clone();
            let rendered_signature = replace_identifier_tokens(&signature.render(), replacements);
            (
                method_name.clone(),
                "typeclass.impl.method_missing",
                format!(
                    "{rendered_signature} {{\n    panic(\"TODO: implement {}::{}\")\n  }}",
                    trait_decl.name.name, method_name
                ),
            )
        }
        TraitItemKind::AssociatedConst {
            comptime,
            name,
            type_annotation,
            default,
        } if default.is_none() => (
            name.name.clone(),
            "typeclass.impl.associated_const_missing",
            format!(
                "{} {}: {} = panic(\"TODO: implement {}::{}\")",
                if *comptime { "comptime let" } else { "const" },
                name.name,
                replace_identifier_tokens(&type_annotation.render(), replacements),
                trait_decl.name.name,
                name.name
            ),
        ),
        TraitItemKind::AssociatedType { name, default, .. } if default.is_none() => (
            name.name.clone(),
            "typeclass.impl.associated_type_missing",
            format!("type {} = ()", name.name),
        ),
        _ => return None,
    })
}

fn append_missing_trait_items(
    document: &OpenDocument,
    impl_decl: &ImplDecl,
    trait_decl: &TraitDecl,
    present: &std::collections::BTreeSet<&str>,
    replacements: &std::collections::BTreeMap<&str, String>,
    insert_offset: u32,
    actions: &mut Vec<Value>,
) {
    for item in &trait_decl.items {
        let Some((item_name, diagnostic_code, rendered_item)) =
            render_missing_trait_item(&item.kind, trait_decl, replacements)
        else {
            continue;
        };
        if present.contains(item_name.as_str()) {
            continue;
        }
        let new_text = format!("\n  {rendered_item}\n");
        actions.push(json!({
            "title": format!("Implement missing trait item `{}`", item_name),
            "kind": "quickfix.reml.trait.missingItem",
            "diagnostics": [{
                "code": diagnostic_code,
                "message": format!("missing {}::{}", trait_decl.name.name, item_name),
                "range": span_to_lsp_range(impl_decl.span, &document.text)
            }],
            "edit": build_single_text_workspace_edit(
                &document.uri,
                span_to_lsp_range(Span::new(insert_offset, insert_offset), &document.text),
                new_text,
            )
        }));
    }
}

fn flush_identifier_token(
    token: &mut String,
    output: &mut String,
    replacements: &std::collections::BTreeMap<&str, String>,
) {
    if token.is_empty() {
        return;
    }
    output.push_str(
        replacements
            .get(token.as_str())
            .map(String::as_str)
            .unwrap_or(token.as_str()),
    );
    token.clear();
}
