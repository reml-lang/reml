//! Compatibility syntax provenance and profile-specific diagnostics for RCLP-2.
//!
//! Determines a spelling's role from its token sequence and maps it to an alias in the shared profile.
//! Incomplete input, including input that required error recovery, produces no FixIt.

use reml_contracts::canonical_language_profile::{DiagnosticLifecycle, FixKind, SemanticRole};
use serde::Serialize;
use serde_json::{json, to_value};

use crate::{
    attribute_registry::canonical_attribute_name,
    diagnostic::{DiagnosticDomain, DiagnosticFixIt, DiagnosticSeverity, FrontendDiagnostic},
    error::Recoverability,
    span::Span,
    token::{Token, TokenKind},
};

use super::ast::{
    Attribute, Decl, DeclKind, Expr, ExprKind, Function, FunctionSignature, HandlerEntry, Ident,
    ImplItem, InterpolatedStringSegment, LiteralKind, Module, Param, Stmt, StmtKind, TraitItemKind,
    TraitRef, TypeAnnot, TypeDeclBody, TypeDeclVariantPayload, TypeKind, TypeRecordField,
    TypeUnionVariant, VariantPayload, WherePredicate,
};
use super::canonical_profile;
use super::path_syntax::{
    PathSyntaxNode, PathSyntaxProvenance, LEGACY_IMPLICIT_USE, LEGACY_MODULE_COLONS,
    LEGACY_MODULE_IMPORT_ANCHOR, LEGACY_SELECTION_SEPARATOR, LEGACY_TYPE_OWNER_SEPARATOR,
};

mod imports;
pub(super) use imports::index_import_compatibility;

pub(super) fn index_path_compatibility<'a>(
    paths: &'a [PathSyntaxNode],
    source: &'a str,
    parse_complete: bool,
) -> impl Iterator<Item = CompatibilitySyntaxOccurrence> + 'a {
    paths.iter().filter_map(move |node| {
        let (provenance, span) = match node {
            PathSyntaxNode::ModulePath(path) => (&path.provenance, path.compatibility_span()),
            PathSyntaxNode::TypeOwner(selection) | PathSyntaxNode::StaticSelect(selection) => {
                (&selection.provenance, selection.separator_span)
            }
            _ => return None,
        };
        let PathSyntaxProvenance::Compatibility {
            compatibility_entry_id,
            ..
        } = provenance
        else {
            return None;
        };
        if !matches!(
            compatibility_entry_id.as_str(),
            LEGACY_IMPLICIT_USE
                | LEGACY_MODULE_COLONS
                | LEGACY_MODULE_IMPORT_ANCHOR
                | LEGACY_SELECTION_SEPARATOR
                | LEGACY_TYPE_OWNER_SEPARATOR
        ) {
            return None;
        }
        let mut found = occurrence(compatibility_entry_id, span, source, parse_complete)?;
        if matches!(
            compatibility_entry_id.as_str(),
            LEGACY_TYPE_OWNER_SEPARATOR | LEGACY_MODULE_COLONS
        ) {
            let replacement = if compatibility_entry_id == LEGACY_MODULE_COLONS {
                ""
            } else {
                "."
            };
            found.canonical_replacement = Some(replacement.into());
            found.fix_kind = FixKind::TokenRewrite;
            found.fixit_safe = parse_complete;
        }
        Some(found)
    })
}

/// A lossless record of compatibility syntax recognized by the parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilitySyntaxOccurrence {
    pub compatibility_entry_id: String,
    pub canonical_entry_id: Option<String>,
    pub role: SemanticRole,
    pub spelling: String,
    pub canonical_replacement: Option<String>,
    pub fix_kind: FixKind,
    pub span: Span,
    /// True only if the parse is complete and the registry permits a token rewrite.
    pub fixit_safe: bool,
}

/// Indexes non-path compatibility spellings whose roles the parser can identify unambiguously.
pub fn index_compatibility_syntax(
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    module: Option<&Module>,
) -> Vec<CompatibilitySyntaxOccurrence> {
    let mut occurrences = Vec::new();

    for (index, token) in tokens.iter().enumerate() {
        let spelling = source
            .get(token.span.start as usize..token.span.end as usize)
            .unwrap_or_default();
        let declaration_shape = matches!(token.kind, TokenKind::Identifier)
            && spelling == "conductor"
            && tokens.get(index + 1).is_some_and(|next| {
                matches!(
                    next.kind,
                    TokenKind::Identifier | TokenKind::UpperIdentifier
                )
            })
            && tokens
                .get(index + 2)
                .is_some_and(|next| next.kind == TokenKind::LBrace);
        if declaration_shape {
            if let Some(occurrence) = occurrence(
                "compat.declaration.conductor",
                token.span,
                source,
                parse_complete,
            ) {
                occurrences.push(occurrence);
            }
        }
    }

    if let Some(module) = module {
        index_ast_roles(module, tokens, source, parse_complete, &mut occurrences);
    }

    occurrences.sort_by_key(|occurrence| occurrence.span.start);
    occurrences.dedup_by(|left, right| {
        left.span == right.span && left.compatibility_entry_id == right.compatibility_entry_id
    });
    occurrences
}

fn index_ast_roles(
    module: &Module,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    if let Some(header) = &module.header {
        visit_attributes(&header.attrs, source, parse_complete, occurrences);
    }
    for function in &module.functions {
        visit_function_types(function, source, parse_complete, occurrences);
        for param in &function.params {
            if let Some(default) = &param.default {
                visit_expr(default, tokens, source, parse_complete, occurrences);
            }
        }
        visit_expr(&function.body, tokens, source, parse_complete, occurrences);
    }
    for active in &module.active_patterns {
        visit_attributes(&active.attrs, source, parse_complete, occurrences);
        for param in &active.params {
            visit_param_type(param, source, parse_complete, occurrences);
        }
        visit_expr(&active.body, tokens, source, parse_complete, occurrences);
    }
    for effect in &module.effects {
        visit_attributes(&effect.attrs, source, parse_complete, occurrences);
        for operation in &effect.operations {
            visit_attributes(&operation.attrs, source, parse_complete, occurrences);
            if let Some(signature) = &operation.signature {
                visit_type(signature, source, parse_complete, occurrences);
            }
        }
    }
    for decl in &module.decls {
        visit_decl(decl, tokens, source, parse_complete, occurrences);
    }
    for expr in &module.exprs {
        visit_expr(expr, tokens, source, parse_complete, occurrences);
    }
}

fn visit_decl(
    decl: &Decl,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    visit_attributes(&decl.attrs, source, parse_complete, occurrences);
    macro_rules! visit {
        ($expr:expr) => {
            visit_expr($expr, tokens, source, parse_complete, occurrences)
        };
    }
    match &decl.kind {
        DeclKind::Let {
            value,
            type_annotation,
            ..
        }
        | DeclKind::Var {
            value,
            type_annotation,
            ..
        } => {
            if let Some(ty) = type_annotation {
                visit_type(ty, source, parse_complete, occurrences);
            }
            visit!(value);
        }
        DeclKind::Const {
            value,
            type_annotation,
            ..
        } => {
            visit_type(type_annotation, source, parse_complete, occurrences);
            visit!(value);
        }
        DeclKind::Fn { signature } => {
            visit_signature_types(signature, source, parse_complete, occurrences)
        }
        DeclKind::Test(test) => visit!(&test.body),
        DeclKind::Trait(trait_decl) => {
            for item in &trait_decl.items {
                visit_attributes(&item.attrs, source, parse_complete, occurrences);
                match &item.kind {
                    TraitItemKind::Function {
                        signature,
                        default_body,
                    } => {
                        visit_signature_types(signature, source, parse_complete, occurrences);
                        if let Some(body) = default_body {
                            visit!(body);
                        }
                    }
                    TraitItemKind::AssociatedConst {
                        type_annotation,
                        default,
                        ..
                    } => {
                        visit_type(type_annotation, source, parse_complete, occurrences);
                        if let Some(default) = default {
                            visit!(default);
                        }
                    }
                    TraitItemKind::AssociatedType {
                        bounds, default, ..
                    } => {
                        for bound in bounds {
                            visit_trait_ref(bound, source, parse_complete, occurrences);
                        }
                        if let Some(default) = default {
                            visit_type(default, source, parse_complete, occurrences);
                        }
                    }
                }
            }
        }
        DeclKind::Impl(impl_decl) => {
            if let Some(trait_ref) = &impl_decl.trait_ref {
                visit_trait_ref(trait_ref, source, parse_complete, occurrences);
            }
            visit_type(&impl_decl.target, source, parse_complete, occurrences);
            visit_where_predicates(&impl_decl.where_clause, source, parse_complete, occurrences);
            for item in &impl_decl.items {
                match item {
                    ImplItem::Function(function) => {
                        visit_function_types(function, source, parse_complete, occurrences);
                        visit!(&function.body);
                    }
                    ImplItem::Decl(decl) => {
                        visit_decl(decl, tokens, source, parse_complete, occurrences)
                    }
                }
            }
        }
        DeclKind::Handler(handler) => {
            for entry in &handler.entries {
                match entry {
                    HandlerEntry::Operation {
                        attrs,
                        params,
                        body,
                        ..
                    } => {
                        visit_attributes(attrs, source, parse_complete, occurrences);
                        for param in params {
                            visit_param_type(param, source, parse_complete, occurrences);
                        }
                        visit!(body);
                    }
                    HandlerEntry::Return { body, .. } => visit!(body),
                }
            }
        }
        DeclKind::Module(module_decl) => {
            for effect in &module_decl.body.effects {
                visit_effect(effect, source, parse_complete, occurrences);
            }
            for function in &module_decl.body.functions {
                visit_function_types(function, source, parse_complete, occurrences);
                visit!(&function.body);
            }
            for active in &module_decl.body.active_patterns {
                visit_attributes(&active.attrs, source, parse_complete, occurrences);
                for param in &active.params {
                    visit_param_type(param, source, parse_complete, occurrences);
                }
                visit!(&active.body);
            }
            for decl in &module_decl.body.decls {
                visit_decl(decl, tokens, source, parse_complete, occurrences);
            }
            for expr in &module_decl.body.exprs {
                visit!(expr);
            }
        }
        DeclKind::Type { decl } => {
            if let Some(body) = &decl.body {
                visit_type_decl_body(body, source, parse_complete, occurrences);
            }
        }
        DeclKind::Struct(struct_decl) => {
            visit_type_fields(&struct_decl.fields, source, parse_complete, occurrences)
        }
        DeclKind::Enum(enum_decl) => {
            for variant in &enum_decl.variants {
                if let Some(payload) = &variant.payload {
                    visit_variant_payload(payload, source, parse_complete, occurrences);
                }
            }
        }
        DeclKind::Extern { functions, .. } => {
            for function in functions {
                visit_attributes(&function.attrs, source, parse_complete, occurrences);
                visit_signature_types(&function.signature, source, parse_complete, occurrences);
            }
        }
        DeclKind::Effect(effect) => {
            visit_effect(effect, source, parse_complete, occurrences);
        }
        DeclKind::Macro(macro_decl) => {
            for param in &macro_decl.params {
                visit_param_type(param, source, parse_complete, occurrences);
            }
            visit!(&macro_decl.body);
        }
        DeclKind::ActorSpec(actor_spec) => {
            for param in &actor_spec.params {
                visit_param_type(param, source, parse_complete, occurrences);
            }
            visit!(&actor_spec.body);
        }
    }
}

fn visit_effect(
    effect: &super::ast::EffectDecl,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    visit_attributes(&effect.attrs, source, parse_complete, occurrences);
    for operation in &effect.operations {
        visit_attributes(&operation.attrs, source, parse_complete, occurrences);
        if let Some(signature) = &operation.signature {
            visit_type(signature, source, parse_complete, occurrences);
        }
    }
}

fn visit_stmt(
    stmt: &Stmt,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    match &stmt.kind {
        StmtKind::Decl { decl } => visit_decl(decl, tokens, source, parse_complete, occurrences),
        StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
            visit_expr(expr, tokens, source, parse_complete, occurrences)
        }
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            visit_expr(condition, tokens, source, parse_complete, occurrences)
        }
        StmtKind::Assign { target, value } => {
            visit_expr(target, tokens, source, parse_complete, occurrences);
            visit_expr(value, tokens, source, parse_complete, occurrences);
        }
    }
}

fn visit_function_types(
    function: &Function,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    visit_attributes(&function.attrs, source, parse_complete, occurrences);
    for param in &function.params {
        visit_param_type(param, source, parse_complete, occurrences);
    }
    if let Some(ret_type) = &function.ret_type {
        visit_type(ret_type, source, parse_complete, occurrences);
    }
    visit_where_predicates(&function.where_clause, source, parse_complete, occurrences);
}

fn visit_signature_types(
    signature: &FunctionSignature,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    for param in &signature.params {
        visit_param_type(param, source, parse_complete, occurrences);
    }
    if let Some(ret_type) = &signature.ret_type {
        visit_type(ret_type, source, parse_complete, occurrences);
    }
    visit_where_predicates(&signature.where_clause, source, parse_complete, occurrences);
}

fn visit_param_type(
    param: &Param,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    if let Some(ty) = &param.type_annotation {
        visit_type(ty, source, parse_complete, occurrences);
    }
}

fn visit_where_predicates(
    predicates: &[WherePredicate],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    for predicate in predicates {
        match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                visit_type(target, source, parse_complete, occurrences);
                for bound in bounds {
                    visit_trait_ref(bound, source, parse_complete, occurrences);
                }
            }
            WherePredicate::Trait { trait_ref } => {
                visit_trait_ref(trait_ref, source, parse_complete, occurrences)
            }
        }
    }
}

fn visit_trait_ref(
    trait_ref: &TraitRef,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    for argument in &trait_ref.args {
        visit_type(argument, source, parse_complete, occurrences);
    }
}

fn visit_type_decl_body(
    body: &TypeDeclBody,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    match body {
        TypeDeclBody::Alias { ty } | TypeDeclBody::Newtype { ty } => {
            visit_type(ty, source, parse_complete, occurrences)
        }
        TypeDeclBody::Sum { variants } => {
            for variant in variants {
                if let Some(payload) = &variant.payload {
                    match payload {
                        TypeDeclVariantPayload::Record { fields, .. } => {
                            visit_type_fields(fields, source, parse_complete, occurrences)
                        }
                        TypeDeclVariantPayload::Tuple { elements } => {
                            for element in elements {
                                visit_type(&element.ty, source, parse_complete, occurrences);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn visit_variant_payload(
    payload: &VariantPayload,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    match payload {
        VariantPayload::Record { fields } => {
            visit_type_fields(fields, source, parse_complete, occurrences)
        }
        VariantPayload::Tuple { elements } => {
            for element in elements {
                visit_type(&element.ty, source, parse_complete, occurrences);
            }
        }
    }
}

fn visit_type_fields(
    fields: &[TypeRecordField],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    for field in fields {
        visit_type(&field.ty, source, parse_complete, occurrences);
    }
}

fn visit_type(
    ty: &TypeAnnot,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    match &ty.kind {
        TypeKind::Ident { name } => {
            index_builtin_type_name(name, source, parse_complete, occurrences)
        }
        TypeKind::App { callee, args } => {
            index_builtin_type_name(callee, source, parse_complete, occurrences);
            for argument in args {
                visit_type(argument, source, parse_complete, occurrences);
            }
        }
        TypeKind::Array { element, .. }
        | TypeKind::Slice { element }
        | TypeKind::Ref {
            target: element, ..
        } => visit_type(element, source, parse_complete, occurrences),
        TypeKind::Projection {
            self_type,
            trait_ref,
            ..
        }
        | TypeKind::WitnessProjection {
            self_type,
            trait_ref,
            ..
        } => {
            visit_type(self_type, source, parse_complete, occurrences);
            visit_trait_ref(trait_ref, source, parse_complete, occurrences);
        }
        TypeKind::Tuple { elements } => {
            for element in elements {
                visit_type(&element.ty, source, parse_complete, occurrences);
            }
        }
        TypeKind::Record { fields } => {
            visit_type_fields(fields, source, parse_complete, occurrences)
        }
        TypeKind::Fn { params, ret, .. } => {
            for param in params {
                visit_type(param, source, parse_complete, occurrences);
            }
            visit_type(ret, source, parse_complete, occurrences);
        }
        TypeKind::Union { variants } => {
            for variant in variants {
                match variant {
                    TypeUnionVariant::Type { ty } => {
                        visit_type(ty, source, parse_complete, occurrences)
                    }
                    TypeUnionVariant::Variant { payload, .. } => {
                        if let Some(payload) = payload {
                            visit_variant_payload(payload, source, parse_complete, occurrences);
                        }
                    }
                }
            }
        }
        TypeKind::Literal { .. } => {}
    }
}

fn index_builtin_type_name(
    name: &Ident,
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    let Some(alias) =
        canonical_profile().compatibility_alias(SemanticRole::BuiltinTypeName, &name.name)
    else {
        return;
    };
    if let Some(occurrence) = occurrence(&alias.id, name.span, source, parse_complete) {
        occurrences.push(occurrence);
    }
}

fn visit_expr(
    expr: &Expr,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    macro_rules! visit {
        ($expr:expr) => {
            visit_expr($expr, tokens, source, parse_complete, occurrences)
        };
    }
    match &expr.kind {
        ExprKind::Literal(literal) => match &literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => {
                for element in elements {
                    visit!(element);
                }
            }
            LiteralKind::Record { fields, .. } => {
                for field in fields {
                    index_equal_between(
                        "compat.record.literal-equal",
                        field.key.span.end,
                        field.value.span().start,
                        tokens,
                        source,
                        parse_complete,
                        occurrences,
                    );
                    visit!(&field.value);
                }
            }
            LiteralKind::Int { .. }
            | LiteralKind::Bool { .. }
            | LiteralKind::String { .. }
            | LiteralKind::Bytes { .. }
            | LiteralKind::Char { .. }
            | LiteralKind::Float { .. }
            | LiteralKind::Unit => {}
        },
        ExprKind::InterpolatedString { segments, .. } => {
            for segment in segments {
                if let InterpolatedStringSegment::Expr { expr } = segment {
                    visit!(expr);
                }
            }
        }
        ExprKind::Call { callee, args } => {
            visit!(callee);
            for arg in args {
                visit_call_argument(arg, tokens, source, parse_complete, occurrences);
            }
        }
        ExprKind::PerformCall { call } => visit!(&call.argument),
        ExprKind::Resume { value } => visit!(value),
        ExprKind::Lambda {
            params,
            ret_type,
            body,
        } => {
            for param in params {
                visit_param_type(param, source, parse_complete, occurrences);
                if let Some(default) = &param.default {
                    visit!(default);
                }
            }
            if let Some(ret_type) = ret_type {
                visit_type(ret_type, source, parse_complete, occurrences);
            }
            visit!(body);
        }
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            visit!(left);
            visit!(right);
        }
        ExprKind::Unary { expr, .. }
        | ExprKind::Rec { expr }
        | ExprKind::Propagate { expr, .. }
        | ExprKind::Await { expr }
        | ExprKind::Yield { expr }
        | ExprKind::Spawn { expr }
        | ExprKind::Join { expr } => visit!(expr),
        ExprKind::AsCast { expr, target } => {
            visit!(expr);
            visit_type(target, source, parse_complete, occurrences);
        }
        ExprKind::RecordUpdate { target, fields } => {
            visit!(target);
            for field in fields {
                visit!(&field.value);
            }
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            visit!(target)
        }
        ExprKind::Index { target, index } => {
            visit!(target);
            visit!(index);
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            visit!(condition);
            visit!(then_branch);
            if let Some(else_branch) = else_branch {
                visit!(else_branch);
            }
        }
        ExprKind::Match { target, arms } => {
            visit!(target);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    if arm.guard_used_if {
                        index_token_between(
                            "compat.match.if",
                            TokenKind::KeywordIf,
                            arm.pattern.span.end,
                            guard.span().start,
                            tokens,
                            source,
                            parse_complete,
                            occurrences,
                        );
                    }
                    visit!(guard);
                }
                visit!(&arm.body);
            }
        }
        ExprKind::While {
            condition, body, ..
        } => {
            visit!(condition);
            visit!(body);
        }
        ExprKind::For { start, end, .. } => {
            visit!(start);
            visit!(end);
        }
        ExprKind::Loop { body }
        | ExprKind::EffectBlock { body }
        | ExprKind::Async { body, .. }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body } => visit!(body),
        ExprKind::Break { value } | ExprKind::Return { value } => {
            if let Some(value) = value {
                visit!(value);
            }
        }
        ExprKind::Handle { handle } => {
            visit!(&handle.target);
            for entry in &handle.handler.entries {
                match entry {
                    HandlerEntry::Operation {
                        attrs,
                        params,
                        body,
                        ..
                    } => {
                        visit_attributes(attrs, source, parse_complete, occurrences);
                        for param in params {
                            visit_param_type(param, source, parse_complete, occurrences);
                        }
                        visit!(body);
                    }
                    HandlerEntry::Return { body, .. } => visit!(body),
                }
            }
        }
        ExprKind::Block {
            attrs,
            statements,
            defers,
            ..
        } => {
            visit_attributes(attrs, source, parse_complete, occurrences);
            for statement in statements {
                visit_stmt(statement, tokens, source, parse_complete, occurrences);
            }
            for defer in defers {
                visit!(defer);
            }
        }
        ExprKind::Assign { target, value } => {
            visit!(target);
            visit!(value);
        }
        ExprKind::InlineAsm(asm) => {
            for output in &asm.outputs {
                visit!(&output.target);
            }
            for input in &asm.inputs {
                visit!(&input.expr);
            }
        }
        ExprKind::LlvmIr(ir) => {
            for input in &ir.inputs {
                visit!(input);
            }
        }
        ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. }
        | ExprKind::Continue => {}
    }
}

fn visit_attributes(
    attributes: &[Attribute],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    for attribute in attributes {
        if let Some(alias) = canonical_profile()
            .compatibility_alias(SemanticRole::AttributeName, &attribute.name.name)
        {
            if let Some(occurrence) =
                occurrence(&alias.id, attribute.name.span, source, parse_complete)
            {
                occurrences.push(occurrence);
            }
        }

        if canonical_attribute_name(&attribute.name.name) != Some("dsl_export") {
            continue;
        }
        for argument in &attribute.args {
            let ExprKind::Assign { target, .. } = &argument.kind else {
                continue;
            };
            let ExprKind::Identifier(name) = &target.kind else {
                continue;
            };
            let Some(alias) = canonical_profile()
                .compatibility_alias(SemanticRole::AttributeArgumentName, &name.name)
            else {
                continue;
            };
            if let Some(occurrence) = occurrence(&alias.id, name.span, source, parse_complete) {
                occurrences.push(occurrence);
            }
        }
    }
}

/// A `name: value` pair directly inside a call is a named argument.
fn visit_call_argument(
    expr: &Expr,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    if let ExprKind::Assign { target, value } = &expr.kind {
        visit_expr(target, tokens, source, parse_complete, occurrences);
        visit_expr(value, tokens, source, parse_complete, occurrences);
    } else {
        visit_expr(expr, tokens, source, parse_complete, occurrences);
    }
}

#[allow(clippy::too_many_arguments)]
fn index_equal_between(
    alias_id: &str,
    start: u32,
    end: u32,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    index_token_between(
        alias_id,
        TokenKind::Assign,
        start,
        end,
        tokens,
        source,
        parse_complete,
        occurrences,
    );
}

#[allow(clippy::too_many_arguments)]
fn index_token_between(
    alias_id: &str,
    kind: TokenKind,
    start: u32,
    end: u32,
    tokens: &[Token],
    source: &str,
    parse_complete: bool,
    occurrences: &mut Vec<CompatibilitySyntaxOccurrence>,
) {
    if let Some(token) = tokens
        .iter()
        .find(|token| token.kind == kind && token.span.start >= start && token.span.end <= end)
    {
        if let Some(occurrence) = occurrence(alias_id, token.span, source, parse_complete) {
            occurrences.push(occurrence);
        }
    }
}

/// Builds a structured diagnostic for the occurrence and active profile.
pub fn compatibility_syntax_diagnostics(
    occurrences: &[CompatibilitySyntaxOccurrence],
) -> Vec<FrontendDiagnostic> {
    occurrences
        .iter()
        .filter_map(|occurrence| {
            if !diagnostic_lifecycle_ready(&occurrence.compatibility_entry_id) {
                return None;
            }
            let alias = canonical_profile()
                .compatibility_alias_by_id(&occurrence.compatibility_entry_id)?;
            let replacement = occurrence.canonical_replacement.as_deref();
            let message = if occurrence.compatibility_entry_id == LEGACY_MODULE_COLONS {
                "`module` の宣言名はパッケージ内の名前を表します。先頭の `::` を削除してください。".to_string()
            } else { replacement.map_or_else(
                || match occurrence.compatibility_entry_id.as_str() {
                    "compat.declaration.conductor" => "`conductor` 宣言は廃止されました。型付き実行計画を返す通常の `pub fn` / `pub let` へ移行してください。".to_string(),
                    "compat.path.root-anchor" | "compat.path.builtin-anchor"
                    | "compat.path.leading-colons" => format!(
                        "旧 `use` の起点 `{}` は使えません。参照先に応じて `std`、`package`、`package(Alias)` を指定してください。",
                        occurrence.spelling
                    ),
                    LEGACY_IMPLICIT_USE => format!(
                        "`use {}` には参照の起点がありません。参照先に応じて `std`、`package`、`package(Alias)`、`self`、`super` のいずれかを先頭に指定してください。依存パッケージを導入する場合、`Alias` には依存ロックの別名を指定します。",
                        occurrence.spelling
                    ),
                    LEGACY_MODULE_IMPORT_ANCHOR => "`module` には現在のパッケージ内で宣言する名前を指定してください。`self`、`super`、`package(Alias)` は導入の起点です。".to_string(),
                    _ => format!("互換表記 `{}` は正準構文ではありません。", occurrence.spelling),
                },
                |replacement| {
                    format!(
                        "互換表記 `{}` は正準形 `{replacement}` へ移行してください。",
                        occurrence.spelling
                    )
                },
            ) };
            let mut diagnostic = FrontendDiagnostic::new(message)
                .with_code(alias.diagnostic_code.clone())
                .with_severity(DiagnosticSeverity::Error)
                .with_domain(DiagnosticDomain::Parser)
                .with_recoverability(Recoverability::Recoverable)
                .with_span(occurrence.span);
            diagnostic.extensions_mut().insert(
                "canonicalSyntax".into(),
                json!({
                    "profileMode": "default",
                    "profileVersion": canonical_profile().profile().version,
                    "compatibilityEntryId": occurrence.compatibility_entry_id,
                    "canonicalEntryId": occurrence.canonical_entry_id,
                    "role": to_value(occurrence.role).expect("SemanticRole must serialize"),
                    "spelling": occurrence.spelling,
                    "canonicalReplacement": occurrence.canonical_replacement,
                    "fixKind": to_value(occurrence.fix_kind).expect("FixKind must serialize"),
                    "fixitSafe": occurrence.fixit_safe,
                }),
            );
            if occurrence.fixit_safe {
                if let Some(replacement) = replacement {
                    diagnostic.add_fixit(DiagnosticFixIt::replace(occurrence.span, replacement));
                }
            }
            Some(diagnostic)
        })
        .collect()
}

fn occurrence(
    alias_id: &str,
    span: Span,
    source: &str,
    parse_complete: bool,
) -> Option<CompatibilitySyntaxOccurrence> {
    let profile = canonical_profile();
    let alias = profile.compatibility_alias_by_id(alias_id)?;
    let canonical = alias
        .redirect_id
        .as_deref()
        .and_then(|id| profile.canonical_entry(id));
    let spelling = source
        .get(span.start as usize..span.end as usize)?
        .to_string();
    // 型名の差し替えには、置換先がスコープ内で隠されていないことの確認が必要。
    let canonical_replacement = canonical
        .filter(|_| alias.role != SemanticRole::BuiltinTypeName)
        .map(|entry| entry.canonical_spelling.clone());
    Some(CompatibilitySyntaxOccurrence {
        compatibility_entry_id: alias.id.clone(),
        canonical_entry_id: alias.redirect_id.clone(),
        role: alias.role,
        spelling,
        canonical_replacement,
        fix_kind: alias.fix_kind,
        span,
        fixit_safe: diagnostic_lifecycle_ready(alias_id)
            && parse_complete
            && alias.fix_kind == FixKind::TokenRewrite
            && canonical.is_some(),
    })
}

/// Only emits diagnostics for aliases whose registry lifecycle has reached the warning stage.
///
/// An unspecified lifecycle or `provenance_only` stays below error level even in the strict profile.
fn diagnostic_lifecycle_ready(alias_id: &str) -> bool {
    canonical_profile()
        .compatibility_alias_by_id(alias_id)
        .is_some_and(|alias| alias.diagnostic_lifecycle == DiagnosticLifecycle::Warning)
}
