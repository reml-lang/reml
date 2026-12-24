//! Preprocesses default trait methods and associated items in the AST independently of inference state.
use std::collections::{HashMap, HashSet};

use super::{
    collect_pattern_binding_names, is_self_param, package_defaults, DefaultArgInfo, TraitIdentity,
    TypeEnv,
};
use crate::parser::ast::{
    Decl, DeclKind, Expr, ExprKind, Function, FunctionSignature, Ident, ImplDecl, ImplItem,
    InterpolatedStringSegment, LiteralKind, Module, StmtKind, TraitDecl, TraitItem, TraitItemKind,
    TraitRef, TypeAnnot, TypeDecl, TypeDeclBody, TypeKind, TypeUnionVariant, Visibility,
    WherePredicate,
};
use crate::typeck::trait_artifact::portable_dependency_default;
use reml_contracts::trait_environment::package_default_code_name;

/// Expands default trait methods into methods on each implementation.
pub(super) fn expand_trait_default_methods(
    module: &Module,
    imported_traits: &[TraitDecl],
) -> Module {
    let mut expanded = module.clone();
    let mut trait_declarations = imported_traits
        .iter()
        .map(|trait_decl| (trait_decl.name.name.clone(), trait_decl.clone()))
        .collect::<HashMap<_, _>>();
    trait_declarations.extend(
        module
            .decls
            .iter()
            .filter_map(|decl| match &decl.kind {
                DeclKind::Trait(trait_decl) => {
                    Some((trait_decl.name.name.clone(), trait_decl.clone()))
                }
                _ => None,
            })
            .collect::<HashMap<_, _>>(),
    );
    for decl in &mut expanded.decls {
        let DeclKind::Impl(impl_decl) = &mut decl.kind else {
            continue;
        };
        let Some(trait_ref) = &impl_decl.trait_ref else {
            continue;
        };
        let Some(trait_decl) = trait_declarations.get(&trait_ref.name.name) else {
            continue;
        };
        TraitDefaultContext::new(trait_decl, trait_ref, impl_decl).expand(impl_decl);
    }
    expanded
        .functions
        .extend(parameter_default_functions(module, false));
    expanded
}

pub(in crate::typeck) fn parameter_default_name(
    trait_name: &str,
    method_name: &str,
    slot: usize,
) -> String {
    package_default_code_name(&format!("{trait_name}$method${method_name}"), slot)
}

pub(in crate::typeck) fn method_parameter_defaults(
    signature: &FunctionSignature,
) -> impl Iterator<Item = (usize, &Expr, Vec<usize>)> {
    signature
        .params
        .iter()
        .enumerate()
        .filter_map(|(slot, parameter)| {
            let body = parameter.default.as_ref()?;
            (!portable_dependency_default(body)).then(|| {
                (
                    slot,
                    body,
                    package_defaults::referenced_inputs(&signature.params, body),
                )
            })
        })
}

pub(in crate::typeck) fn parameter_default_functions(
    module: &Module,
    public_only: bool,
) -> impl Iterator<Item = Function> + '_ {
    module
        .decls
        .iter()
        .filter_map(move |decl| {
            let DeclKind::Trait(declaration) = &decl.kind else {
                return None;
            };
            (!public_only || decl.visibility == Visibility::Public).then_some(declaration)
        })
        .flat_map(|declaration| {
            declaration
                .items
                .iter()
                .filter_map(|item| {
                    let TraitItemKind::Function { signature, .. } = &item.kind else {
                        return None;
                    };
                    Some(signature)
                })
                .flat_map(move |signature| {
                    method_parameter_defaults(signature).map(move |(slot, body, inputs)| {
                        parameter_default_function(declaration, signature, slot, body, inputs)
                    })
                })
        })
}

fn parameter_default_function(
    declaration: &TraitDecl,
    signature: &FunctionSignature,
    slot: usize,
    body: &Expr,
    inputs: Vec<usize>,
) -> Function {
    let span = body.span;
    let mut generics = declaration.generics.clone();
    generics.extend(signature.generics.clone());
    let mut self_type_name = "__RemlDefaultSelf".to_owned();
    while generics
        .iter()
        .any(|generic| generic.name == self_type_name)
    {
        self_type_name.push('_');
    }
    let self_ident = Ident {
        name: self_type_name,
        span,
    };
    let annotation = |name: Ident| TypeAnnot {
        span: name.span,
        kind: TypeKind::Ident { name },
        annotation_kind: None,
    };
    let self_type = annotation(self_ident.clone());
    let substitutions = HashMap::from([("Self".into(), self_type.clone())]);
    let mut params = Vec::with_capacity(inputs.len());
    for position in inputs {
        let mut parameter = signature.params[position].clone();
        parameter.external_label = None;
        parameter.default = None;
        if parameter.type_annotation.is_none() && is_self_param(&parameter.pattern) {
            parameter.type_annotation = Some(self_type.clone());
        }
        if let Some(ty) = &mut parameter.type_annotation {
            substitute_type_annotation(ty, &substitutions);
        }
        params.push(parameter);
    }
    generics.push(self_ident);
    let mut where_clause = declaration.where_clause.clone();
    where_clause.extend(signature.where_clause.clone());
    for predicate in &mut where_clause {
        let bounds = match predicate {
            WherePredicate::TypeBound { target, bounds, .. } => {
                substitute_type_annotation(target, &substitutions);
                bounds.as_mut_slice()
            }
            WherePredicate::Trait { trait_ref } => std::slice::from_mut(trait_ref),
        };
        for bound in bounds {
            for ty in &mut bound.args {
                substitute_type_annotation(ty, &substitutions);
            }
        }
    }
    where_clause.push(WherePredicate::TypeBound {
        target: self_type,
        bounds: vec![TraitRef {
            name: declaration.name.clone(),
            args: declaration
                .generics
                .iter()
                .cloned()
                .map(annotation)
                .collect(),
            span,
        }],
        span,
    });
    let mut ret_type = signature.params[slot].type_annotation.clone();
    if let Some(ty) = &mut ret_type {
        substitute_type_annotation(ty, &substitutions);
    }
    Function {
        name: Ident {
            name: parameter_default_name(&declaration.name.name, &signature.name.name, slot),
            span,
        },
        qualified_name: None,
        visibility: Visibility::Private,
        generics,
        params,
        body: body.clone(),
        ret_type,
        where_clause,
        effect: None,
        is_async: false,
        is_unsafe: signature.is_unsafe,
        is_prop: false,
        span,
        attrs: Vec::new(),
    }
}

pub(super) fn declared_arguments(
    signature: &FunctionSignature,
    identity: &TraitIdentity,
    local: bool,
    source_trait: bool,
    env: &TypeEnv,
) -> DefaultArgInfo {
    let mut info = package_defaults::declared_arguments(&signature.params, local || source_trait);
    if !local && source_trait {
        info.label_module = Some(identity.module_path.clone());
    }
    for (slot, value, inputs) in method_parameter_defaults(signature) {
        let name = parameter_default_name(&identity.declaration_name, &signature.name.name, slot);
        let symbol = if local {
            name
        } else {
            format!("root.{}.{name}", identity.module_path)
        };
        if env.lookup(&symbol).is_some() {
            package_defaults::set_default_call(&mut info, slot, symbol, value.span, inputs);
        }
    }
    info
}

struct TraitDefaultContext<'a> {
    trait_decl: &'a TraitDecl,
    explicit: HashSet<String>,
    substitutions: HashMap<String, TypeAnnot>,
    method_names: HashSet<String>,
    const_names: HashSet<String>,
}

impl<'a> TraitDefaultContext<'a> {
    fn new(trait_decl: &'a TraitDecl, trait_ref: &TraitRef, impl_decl: &ImplDecl) -> Self {
        let explicit = impl_decl
            .items
            .iter()
            .filter_map(|item| match item {
                ImplItem::Function(function) => Some(function.name.name.clone()),
                ImplItem::Decl(decl) => match &decl.kind {
                    DeclKind::Fn { signature } => Some(signature.name.name.clone()),
                    DeclKind::Const { name, .. } => Some(name.name.clone()),
                    DeclKind::Type { decl } => Some(decl.name.name.clone()),
                    _ => None,
                },
            })
            .collect::<HashSet<_>>();
        let substitutions = trait_decl
            .generics
            .iter()
            .zip(&trait_ref.args)
            .map(|(generic, argument)| (generic.name.clone(), argument.clone()))
            .chain(std::iter::once((
                "Self".to_string(),
                impl_decl.target.clone(),
            )))
            .collect::<HashMap<_, _>>();
        let method_names = trait_decl
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                TraitItemKind::Function { signature, .. } => Some(signature.name.name.clone()),
                _ => None,
            })
            .collect::<HashSet<_>>();
        let const_names = trait_decl
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                TraitItemKind::AssociatedConst { name, .. } => Some(name.name.clone()),
                _ => None,
            })
            .collect::<HashSet<_>>();
        Self {
            trait_decl,
            explicit,
            substitutions,
            method_names,
            const_names,
        }
    }

    fn expand(&self, impl_decl: &mut ImplDecl) {
        for item in &mut impl_decl.items {
            if let ImplItem::Function(function) = item {
                let mut visible_consts = self.const_names.clone();
                let mut parameter_names = HashSet::new();
                for parameter in &function.params {
                    collect_pattern_binding_names(&parameter.pattern, &mut parameter_names);
                }
                visible_consts.retain(|name| !parameter_names.contains(name));
                qualify_trait_item_references(
                    &mut function.body,
                    self.trait_decl.name.name.as_str(),
                    &self.method_names,
                    &visible_consts,
                );
            }
        }
        let mut defaults = Vec::new();
        for item in &self.trait_decl.items {
            match &item.kind {
                TraitItemKind::Function {
                    signature,
                    default_body: Some(default_body),
                } if !self.explicit.contains(&signature.name.name) => {
                    defaults.push(ImplItem::Function(default_function_for_impl(
                        self,
                        item,
                        signature,
                        default_body,
                    )));
                }
                TraitItemKind::AssociatedConst {
                    comptime,
                    name,
                    type_annotation,
                    default: Some(default),
                } if !self.explicit.contains(&name.name) => {
                    let mut type_annotation = type_annotation.clone();
                    substitute_type_annotation(&mut type_annotation, &self.substitutions);
                    defaults.push(ImplItem::Decl(Decl {
                        attrs: item.attrs.clone(),
                        visibility: Visibility::Private,
                        span: item.span,
                        kind: DeclKind::Const {
                            comptime: *comptime,
                            name: name.clone(),
                            value: (**default).clone(),
                            type_annotation,
                        },
                    }));
                }
                TraitItemKind::AssociatedType {
                    name,
                    default: Some(default),
                    ..
                } if !self.explicit.contains(&name.name) => {
                    let mut ty = default.clone();
                    substitute_type_annotation(&mut ty, &self.substitutions);
                    defaults.push(ImplItem::Decl(Decl {
                        attrs: item.attrs.clone(),
                        visibility: Visibility::Private,
                        span: item.span,
                        kind: DeclKind::Type {
                            decl: TypeDecl {
                                name: name.clone(),
                                generics: Vec::new(),
                                body: Some(TypeDeclBody::Alias { ty }),
                                span: item.span,
                                body_span: Some(item.span),
                            },
                        },
                    }));
                }
                _ => {}
            }
        }
        impl_decl.items.extend(defaults);
    }
}

fn default_function_for_impl(
    context: &TraitDefaultContext<'_>,
    item: &TraitItem,
    signature: &FunctionSignature,
    default_body: &Expr,
) -> Function {
    let mut params = signature.params.clone();
    for param in &mut params {
        if let Some(annotation) = &mut param.type_annotation {
            substitute_type_annotation(annotation, &context.substitutions);
        }
    }
    let mut ret_type = signature.ret_type.clone();
    if let Some(annotation) = &mut ret_type {
        substitute_type_annotation(annotation, &context.substitutions);
    }
    let mut body = default_body.clone();
    let mut visible_consts = context.const_names.clone();
    let mut parameter_names = HashSet::new();
    for parameter in &params {
        collect_pattern_binding_names(&parameter.pattern, &mut parameter_names);
    }
    visible_consts.retain(|name| !parameter_names.contains(name));
    qualify_trait_item_references(
        &mut body,
        context.trait_decl.name.name.as_str(),
        &context.method_names,
        &visible_consts,
    );
    Function {
        name: signature.name.clone(),
        qualified_name: None,
        visibility: Visibility::Private,
        generics: signature.generics.clone(),
        params,
        body,
        ret_type,
        where_clause: signature.where_clause.clone(),
        effect: signature.effect.clone(),
        is_async: signature.is_async,
        is_unsafe: signature.is_unsafe,
        is_prop: signature.is_prop,
        span: item.span,
        attrs: item.attrs.clone(),
    }
}

pub(super) fn substitute_type_annotation(
    annotation: &mut TypeAnnot,
    substitutions: &HashMap<String, TypeAnnot>,
) {
    if let TypeKind::Ident { name } = &annotation.kind {
        if let Some(replacement) = substitutions.get(&name.name) {
            let annotation_kind = annotation.annotation_kind.clone();
            let span = annotation.span;
            *annotation = replacement.clone();
            annotation.annotation_kind = annotation_kind;
            annotation.span = span;
            return;
        }
    }
    match &mut annotation.kind {
        TypeKind::Array { element, .. } | TypeKind::Slice { element } => {
            substitute_type_annotation(element, substitutions)
        }
        TypeKind::App { args, .. } => {
            for argument in args {
                substitute_type_annotation(argument, substitutions);
            }
        }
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
            substitute_type_annotation(self_type, substitutions);
            for argument in &mut trait_ref.args {
                substitute_type_annotation(argument, substitutions);
            }
        }
        TypeKind::Tuple { elements } => {
            for element in elements {
                substitute_type_annotation(&mut element.ty, substitutions);
            }
        }
        TypeKind::Record { fields } => {
            for field in fields {
                substitute_type_annotation(&mut field.ty, substitutions);
            }
        }
        TypeKind::Ref { target, .. } => substitute_type_annotation(target, substitutions),
        TypeKind::Fn {
            generics,
            params,
            ret,
            ..
        } => {
            let scoped_substitutions;
            let substitutions = if generics.is_empty() {
                substitutions
            } else {
                scoped_substitutions = substitutions
                    .iter()
                    .filter(|(name, _)| !generics.iter().any(|parameter| &parameter.name == *name))
                    .map(|(name, ty)| (name.clone(), ty.clone()))
                    .collect();
                &scoped_substitutions
            };
            for parameter in params {
                substitute_type_annotation(parameter, substitutions);
            }
            substitute_type_annotation(ret, substitutions);
        }
        TypeKind::Union { variants } => {
            for variant in variants {
                if let TypeUnionVariant::Type { ty } = variant {
                    substitute_type_annotation(ty, substitutions);
                }
            }
        }
        TypeKind::Ident { .. } | TypeKind::Literal { .. } => {}
    }
}

/// Rewrites implicit sibling calls in a default body as canonical qualified calls.
fn qualify_trait_item_references(
    expr: &mut Expr,
    trait_name: &str,
    method_names: &HashSet<String>,
    const_names: &HashSet<String>,
) {
    if let ExprKind::Identifier(item) = &expr.kind {
        if const_names.contains(&item.name) {
            let item = item.clone();
            *expr = Expr::field_access(
                Expr::identifier(Ident {
                    name: trait_name.to_string(),
                    span: item.span,
                }),
                item,
                expr.span,
            );
            return;
        }
    }
    match &mut expr.kind {
        ExprKind::Call { callee, args } => {
            if let ExprKind::Identifier(method) = &callee.kind {
                if method_names.contains(&method.name) {
                    let method = method.clone();
                    **callee = Expr::field_access(
                        Expr::identifier(Ident {
                            name: trait_name.to_string(),
                            span: method.span,
                        }),
                        method,
                        callee.span,
                    );
                }
            }
            qualify_trait_item_references(callee, trait_name, method_names, const_names);
            for argument in args {
                qualify_trait_item_references(argument, trait_name, method_names, const_names);
            }
        }
        ExprKind::InterpolatedString { segments, .. } => {
            for segment in segments {
                if let InterpolatedStringSegment::Expr { expr } = segment {
                    qualify_trait_item_references(expr, trait_name, method_names, const_names);
                }
            }
        }
        ExprKind::Literal(literal) => match &mut literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => {
                for element in elements {
                    qualify_trait_item_references(element, trait_name, method_names, const_names);
                }
            }
            LiteralKind::Record { fields, .. } => {
                for field in fields {
                    qualify_trait_item_references(
                        &mut field.value,
                        trait_name,
                        method_names,
                        const_names,
                    );
                }
            }
            _ => {}
        },
        ExprKind::Lambda { params, body, .. } => {
            let mut visible_consts = const_names.clone();
            let mut bindings = HashSet::new();
            for parameter in params {
                collect_pattern_binding_names(&parameter.pattern, &mut bindings);
            }
            visible_consts.retain(|name| !bindings.contains(name));
            qualify_trait_item_references(body, trait_name, method_names, &visible_consts);
        }
        ExprKind::Rec { expr: body }
        | ExprKind::Unary { expr: body, .. }
        | ExprKind::AsCast { expr: body, .. }
        | ExprKind::Propagate { expr: body, .. }
        | ExprKind::Loop { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Async { body, .. }
        | ExprKind::Await { expr: body }
        | ExprKind::Yield { expr: body }
        | ExprKind::Spawn { expr: body }
        | ExprKind::Join { expr: body }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body } => {
            qualify_trait_item_references(body, trait_name, method_names, const_names)
        }
        ExprKind::PerformCall { call } => {
            qualify_trait_item_references(&mut call.argument, trait_name, method_names, const_names)
        }
        ExprKind::Resume { value } => {
            qualify_trait_item_references(value, trait_name, method_names, const_names)
        }
        ExprKind::Pipe { left, right, .. }
        | ExprKind::Binary { left, right, .. }
        | ExprKind::Assign {
            target: left,
            value: right,
        }
        | ExprKind::Index {
            target: left,
            index: right,
        } => {
            qualify_trait_item_references(left, trait_name, method_names, const_names);
            qualify_trait_item_references(right, trait_name, method_names, const_names);
        }
        ExprKind::RecordUpdate { target, fields } => {
            qualify_trait_item_references(target, trait_name, method_names, const_names);
            for field in fields {
                qualify_trait_item_references(
                    &mut field.value,
                    trait_name,
                    method_names,
                    const_names,
                );
            }
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            qualify_trait_item_references(target, trait_name, method_names, const_names)
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            qualify_trait_item_references(condition, trait_name, method_names, const_names);
            qualify_trait_item_references(then_branch, trait_name, method_names, const_names);
            if let Some(branch) = else_branch {
                qualify_trait_item_references(branch, trait_name, method_names, const_names);
            }
        }
        ExprKind::Match { target, arms } => {
            qualify_trait_item_references(target, trait_name, method_names, const_names);
            for arm in arms {
                let mut visible_consts = const_names.clone();
                let mut bindings = HashSet::new();
                collect_pattern_binding_names(&arm.pattern, &mut bindings);
                visible_consts.retain(|name| !bindings.contains(name));
                if let Some(guard) = &mut arm.guard {
                    qualify_trait_item_references(guard, trait_name, method_names, &visible_consts);
                }
                qualify_trait_item_references(
                    &mut arm.body,
                    trait_name,
                    method_names,
                    &visible_consts,
                );
            }
        }
        ExprKind::While {
            pattern,
            condition,
            body,
        } => {
            qualify_trait_item_references(condition, trait_name, method_names, const_names);
            if let Some(pattern) = pattern {
                let mut bindings = HashSet::new();
                collect_pattern_binding_names(pattern, &mut bindings);
                let mut visible_consts = const_names.clone();
                visible_consts.retain(|name| !bindings.contains(name));
                qualify_trait_item_references(body, trait_name, method_names, &visible_consts);
            } else {
                qualify_trait_item_references(body, trait_name, method_names, const_names);
            }
        }
        ExprKind::For { start, end, .. } => {
            qualify_trait_item_references(start, trait_name, method_names, const_names);
            qualify_trait_item_references(end, trait_name, method_names, const_names);
        }
        ExprKind::Break { value } | ExprKind::Return { value } => {
            if let Some(value) = value {
                qualify_trait_item_references(value, trait_name, method_names, const_names);
            }
        }
        ExprKind::Block {
            statements, defers, ..
        } => {
            let mut visible_consts = const_names.clone();
            for statement in statements {
                match &mut statement.kind {
                    StmtKind::Expr { expr } | StmtKind::Defer { expr } => {
                        qualify_trait_item_references(
                            expr,
                            trait_name,
                            method_names,
                            &visible_consts,
                        )
                    }
                    StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                        qualify_trait_item_references(
                            condition,
                            trait_name,
                            method_names,
                            &visible_consts,
                        )
                    }
                    StmtKind::Assign { target, value } => {
                        qualify_trait_item_references(
                            target,
                            trait_name,
                            method_names,
                            &visible_consts,
                        );
                        qualify_trait_item_references(
                            value,
                            trait_name,
                            method_names,
                            &visible_consts,
                        );
                    }
                    StmtKind::Decl { decl } => match &mut decl.kind {
                        DeclKind::Let { pattern, value, .. }
                        | DeclKind::Var { pattern, value, .. } => {
                            qualify_trait_item_references(
                                value,
                                trait_name,
                                method_names,
                                &visible_consts,
                            );
                            let mut bindings = HashSet::new();
                            collect_pattern_binding_names(pattern, &mut bindings);
                            visible_consts.retain(|name| !bindings.contains(name));
                        }
                        DeclKind::Const { name, value, .. } => {
                            qualify_trait_item_references(
                                value,
                                trait_name,
                                method_names,
                                &visible_consts,
                            );
                            visible_consts.remove(&name.name);
                        }
                        _ => {}
                    },
                }
            }
            for deferred in defers {
                qualify_trait_item_references(deferred, trait_name, method_names, &visible_consts);
            }
        }
        ExprKind::Handle { handle } => {
            qualify_trait_item_references(
                &mut handle.target,
                trait_name,
                method_names,
                const_names,
            );
        }
        ExprKind::InlineAsm(asm) => {
            for output in &mut asm.outputs {
                qualify_trait_item_references(
                    &mut output.target,
                    trait_name,
                    method_names,
                    const_names,
                );
            }
            for input in &mut asm.inputs {
                qualify_trait_item_references(
                    &mut input.expr,
                    trait_name,
                    method_names,
                    const_names,
                );
            }
        }
        ExprKind::LlvmIr(ir) => {
            for input in &mut ir.inputs {
                qualify_trait_item_references(input, trait_name, method_names, const_names);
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
