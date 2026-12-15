//! Collects source DSL export candidates and attributes and registers descriptors.
use crate::parser::ast::{
    Attribute, Decl, DeclKind, ExprKind, Literal, LiteralKind, Module, PatternKind, Visibility,
};
use crate::Span;
use reml_contracts::dsl_export::{
    DslExportDeclarationKind, DslExportDescriptor, DslExportStageBounds,
    DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION,
};
use std::collections::HashMap;

type DslExportKind = DslExportDeclarationKind;

/// Metadata for a DSL export target.
#[derive(Clone, Debug)]
pub struct DslExportTarget {
    pub binding_name: String,
    pub has_dsl_export: bool,
    pub descriptor: DslExportDescriptor,
    pub span: Span,
}

/// Result of extracting `@dsl_export` attributes.
#[derive(Clone, Debug)]
struct DslExportAttr {
    name: Option<String>,
    category: Option<String>,
    version: Option<String>,
    allows_effects: Vec<String>,
    requires_capabilities: Vec<String>,
    stage_bounds: Option<DslExportStageBounds>,
}

/// Collects DSL export candidates in a module.
pub fn collect_dsl_export_targets(module: &Module) -> HashMap<String, DslExportTarget> {
    let mut targets = HashMap::new();
    for function in &module.functions {
        insert_export_target(
            &mut targets,
            function.binding_key(),
            DslExportKind::Function,
            function.visibility.clone(),
            &function.attrs,
            function.name.span,
        );
    }
    for decl in &module.decls {
        collect_decl_export_targets(decl, &mut targets);
    }
    targets
}

/// Extracts DSL export candidates from a declaration node.
fn collect_decl_export_targets(decl: &Decl, targets: &mut HashMap<String, DslExportTarget>) {
    match &decl.kind {
        DeclKind::Let { pattern, .. } => {
            if let PatternKind::Var(ident) = &pattern.kind {
                insert_export_target(
                    targets,
                    ident.name.clone(),
                    DslExportKind::Value,
                    decl.visibility.clone(),
                    &decl.attrs,
                    ident.span,
                );
            }
        }
        DeclKind::Const { name, .. } => {
            insert_export_target(
                targets,
                name.name.clone(),
                DslExportKind::Value,
                decl.visibility.clone(),
                &decl.attrs,
                name.span,
            );
        }
        DeclKind::Fn { signature } => {
            insert_export_target(
                targets,
                signature.binding_key(),
                DslExportKind::Function,
                decl.visibility.clone(),
                &decl.attrs,
                signature.name.span,
            );
        }
        _ => {}
    }
}

/// Registers a new DSL export candidate.
fn insert_export_target(
    targets: &mut HashMap<String, DslExportTarget>,
    name: String,
    kind: DslExportKind,
    visibility: Visibility,
    attrs: &[Attribute],
    declaration: Span,
) {
    let dsl_export = extract_dsl_export_attr(attrs);
    let export_name = export_target_name(&name, dsl_export.as_ref());
    if targets.contains_key(&export_name) {
        return;
    }
    let descriptor = build_target_descriptor(&export_name, kind, &visibility, dsl_export.as_ref());
    targets.insert(
        export_name,
        DslExportTarget {
            binding_name: name,
            has_dsl_export: dsl_export.is_some(),
            descriptor,
            span: attrs
                .iter()
                .find(|attr| attr.name.name == "dsl_export")
                .map_or(declaration, |attr| attr.span),
        },
    );
}

/// Extracts `@dsl_export` attributes.
fn extract_dsl_export_attr(attrs: &[Attribute]) -> Option<DslExportAttr> {
    attrs.iter().find_map(|attr| {
        if attr.name.name != "dsl_export" {
            return None;
        }
        Some(DslExportAttr {
            name: extract_dsl_export_string(attr, "name"),
            category: extract_dsl_export_string(attr, "category"),
            version: extract_dsl_export_string(attr, "version"),
            allows_effects: extract_dsl_export_string_list(attr, "allows_effects"),
            requires_capabilities: attribute_capabilities(attr),
            stage_bounds: extract_dsl_export_stage_bounds(attr),
        })
    })
}

fn dsl_export_named_arg<'a>(
    attr: &'a Attribute,
    field: &str,
) -> Option<&'a crate::parser::ast::Expr> {
    for arg in &attr.args {
        if let ExprKind::Assign { target, value } = &arg.kind {
            if let ExprKind::Identifier(ident) = &target.kind {
                if ident.name == field {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn extract_dsl_export_string(attr: &Attribute, field: &str) -> Option<String> {
    let value = dsl_export_named_arg(attr, field)?;
    if let ExprKind::Literal(Literal {
        value: LiteralKind::String { value, .. },
    }) = &value.kind
    {
        Some(value.clone())
    } else {
        None
    }
}

fn extract_dsl_export_string_list(attr: &Attribute, field: &str) -> Vec<String> {
    let Some(value) = dsl_export_named_arg(attr, field) else {
        return Vec::new();
    };
    let ExprKind::Literal(Literal {
        value: LiteralKind::Array { elements },
    }) = &value.kind
    else {
        return Vec::new();
    };
    let mut values = elements
        .iter()
        .filter_map(|element| match &element.kind {
            ExprKind::Literal(Literal {
                value: LiteralKind::String { value, .. },
            }) => Some(value.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    values
}

fn extract_dsl_export_stage_bounds(attr: &Attribute) -> Option<DslExportStageBounds> {
    let value = dsl_export_named_arg(attr, "stage_bounds")?;
    let ExprKind::Literal(Literal {
        value: LiteralKind::Record { fields, .. },
    }) = &value.kind
    else {
        return None;
    };
    let stage = |field: &str| {
        fields
            .iter()
            .find(|candidate| candidate.key.name == field)
            .and_then(|candidate| dsl_stage_text(&candidate.value))
    };
    Some(DslExportStageBounds {
        minimum: stage("minimum"),
        current: stage("current"),
        maximum: stage("maximum"),
    })
}

fn dsl_stage_text(value: &crate::parser::ast::Expr) -> Option<String> {
    let text = match &value.kind {
        ExprKind::Identifier(ident) => ident.name.clone(),
        ExprKind::ModulePath(path) => path.render(),
        ExprKind::FieldAccess { target, field, .. } => {
            format!("{}.{}", dsl_stage_text(target)?, field.name)
        }
        ExprKind::Literal(Literal {
            value: LiteralKind::String { value, .. },
        }) => value.clone(),
        _ => return None,
    };
    Some(
        text.rsplit(['.', ':'])
            .find(|part| !part.is_empty())
            .unwrap_or(&text)
            .to_ascii_lowercase(),
    )
}

/// Returns canonical descriptor candidates for the source summary.
pub fn collect_dsl_export_descriptors(module: &Module) -> Vec<DslExportDescriptor> {
    let mut descriptors = collect_dsl_export_targets(module)
        .into_values()
        .filter(|target| {
            target.has_dsl_export && target.descriptor.validate_for_current_writer().is_ok()
        })
        .map(|target| target.descriptor)
        .collect::<Vec<_>>();
    descriptors.sort_by(|left, right| left.name.cmp(&right.name));
    descriptors
}

fn export_target_name(name: &str, dsl_export: Option<&DslExportAttr>) -> String {
    dsl_export
        .and_then(|attr| attr.name.clone())
        .unwrap_or_else(|| name.to_owned())
}

fn build_target_descriptor(
    export_name: &str,
    kind: DslExportKind,
    visibility: &Visibility,
    dsl_export: Option<&DslExportAttr>,
) -> DslExportDescriptor {
    let mut descriptor = DslExportDescriptor {
        schema_version: DSL_EXPORT_DESCRIPTOR_SCHEMA_VERSION.to_string(),
        name: export_name.to_owned(),
        declaration_kind: kind,
        public: *visibility == Visibility::Public,
        ty: None,
        category: dsl_export.and_then(|attr| attr.category.clone()),
        version: dsl_export.and_then(|attr| attr.version.clone()),
        allows_effects: dsl_export
            .map(|attr| attr.allows_effects.clone())
            .unwrap_or_default(),
        requires_capabilities: dsl_export
            .map(|attr| attr.requires_capabilities.clone())
            .unwrap_or_default(),
        stage_bounds: dsl_export.and_then(|attr| attr.stage_bounds.clone()),
    };
    descriptor.canonicalize();
    descriptor
}

fn attribute_capabilities(attr: &Attribute) -> Vec<String> {
    let values = extract_dsl_export_string_list(attr, "requires_capabilities");
    if values.is_empty() {
        extract_dsl_export_string_list(attr, "capabilities")
    } else {
        values
    }
}

#[cfg(test)]
#[path = "source_dsl_export_tests.rs"]
mod tests;
