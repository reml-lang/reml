//! Preprocesses default trait methods and associated items in the AST independently of inference state.
use std::collections::{HashMap, HashSet};

use super::{
    collect_pattern_binding_names, is_self_param, package_defaults, DefaultArgInfo, TraitIdentity,
    TypeEnv,
};
use crate::parser::ast::{
    Decl, DeclKind, Expr, ExprKind, Function, FunctionSignature, Ident, ImplDecl, ImplItem,
    InterpolatedStringSegment, LiteralKind, Module, Param, Pattern, PatternKind, StmtKind, TraitDecl, TraitItem, TraitItemKind,
    TraitRef, TypeAnnot, TypeDecl, TypeDeclBody, TypeKind, TypeUnionVariant, Visibility,
    WherePredicate,
};
use crate::span::Span;
use crate::typeck::trait_artifact::portable_dependency_default;
use reml_contracts::trait_environment::package_default_code_name;

/// Expands default trait methods into methods on each implementation.
pub(super) fn expand_trait_default_methods(
    module: &Module,
    imported_traits: &[TraitDecl],
    bodies: MethodBodies,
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
            let self_type = impl_decl.target.clone();
            for item in &mut impl_decl.items {
                if let ImplItem::Function(function) = item {
                    select_self_items(&mut function.body, &self_type);
                }
            }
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
    match bodies {
        MethodBodies::Inline => {}
        MethodBodies::Private => expanded.functions.extend(private_body_functions(module)),
        MethodBodies::All => expanded.functions.extend(method_body_functions(module)),
    }
    expanded
}

/// 公開トレイトの既定の本体のうち、ほかの場所の実装から呼べる関数にするもの。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MethodBodies {
    /// 実装ごとに本体を写すだけで足りる。
    Inline,
    /// 同じパッケージの別のモジュールへ写すと、見えない名前を使う本体。
    Private,
    /// 別のパッケージが実装するトレイトの、すべての本体。
    All,
}

impl MethodBodies {
    pub(super) fn published_by(config: &super::TypecheckConfig, in_source_set: bool) -> Self {
        if config.publishes_package {
            Self::All
        } else if in_source_set {
            Self::Private
        } else {
            Self::Inline
        }
    }
}

const METHOD_BODY_SUFFIX: &str = "$body";

/// 既定の本体を、実装する型によらない1つの関数にしたときの名前。
pub(in crate::typeck) fn method_body_name(trait_name: &str, method_name: &str) -> String {
    format!("{trait_name}$method${method_name}{METHOD_BODY_SUFFIX}")
}

pub(super) fn is_method_body(name: &str) -> bool {
    name.strip_suffix(METHOD_BODY_SUFFIX)
        .is_some_and(|name| name.contains("$method$"))
}

/// `method_body_call` が作った呼び出しなら、その関数の名前。
fn method_body_symbol(body: &Expr) -> Option<&str> {
    let ExprKind::Call { callee, .. } = &body.kind else {
        return None;
    };
    match &callee.kind {
        ExprKind::Identifier(name) if is_method_body(&name.name) => Some(&name.name),
        _ => None,
    }
}

/// 公開トレイトの既定の本体を、別のパッケージの実装から呼べる関数にする。
///
/// 本体はこのパッケージで検査するので、非公開の関数も使える。
pub(in crate::typeck) fn method_body_functions(
    module: &Module,
) -> impl Iterator<Item = Function> + '_ {
    module
        .decls
        .iter()
        .filter(|decl| decl.visibility == Visibility::Public)
        .filter_map(|decl| match &decl.kind {
            DeclKind::Trait(declaration) => Some(declaration),
            _ => None,
        })
        .flat_map(|declaration| {
            declaration.items.iter().filter_map(move |item| {
                let TraitItemKind::Function {
                    signature,
                    default_body: Some(body),
                } = &item.kind
                else {
                    return None;
                };
                let named = signature
                    .params
                    .iter()
                    .all(|param| matches!(param.pattern.kind, PatternKind::Var(_)));
                (named && !signature.varargs)
                    .then(|| method_body_function(declaration, item, signature, body))
            })
        })
}

/// 公開していない関数や定数を使う、既定の本体の関数。
pub(super) fn private_body_functions(module: &Module) -> impl Iterator<Item = Function> + '_ {
    let private = private_names(module);
    method_body_functions(module).filter(move |function| uses_any(&function.body, &private))
}

/// モジュールの外から見えない、関数、定数、束縛の名前。
pub(super) fn private_names(module: &Module) -> HashSet<String> {
    let functions = module
        .functions
        .iter()
        .filter(|function| function.visibility != Visibility::Public)
        .map(|function| function.name.name.clone());
    let mut names = functions.collect::<HashSet<_>>();
    for decl in &module.decls {
        if decl.visibility == Visibility::Public {
            continue;
        }
        match &decl.kind {
            DeclKind::Const { name, .. } => {
                names.insert(name.name.clone());
            }
            DeclKind::Let { pattern, .. } => collect_pattern_binding_names(pattern, &mut names),
            _ => {}
        }
    }
    names
}

pub(super) fn uses_any(body: &Expr, names: &HashSet<String>) -> bool {
    if names.is_empty() {
        return false;
    }
    let mut found = false;
    super::visit_expr(body, &mut |expression| {
        found |=
            matches!(&expression.kind, ExprKind::Identifier(name) if names.contains(&name.name));
    });
    found
}

fn has_receiver(signature: &FunctionSignature) -> bool {
    signature
        .params
        .first()
        .is_some_and(|parameter| is_self_param(&parameter.pattern))
}

/// `Self` の項目を使うのに、`self` がなくて実装する型を決められない既定の引数。
pub(in crate::typeck) fn unresolvable_self_defaults(
    signature: &FunctionSignature,
) -> impl Iterator<Item = Span> + '_ {
    signature
        .params
        .iter()
        .filter(move |_| !has_receiver(signature))
        .filter_map(|parameter| parameter.default.as_ref())
        .filter(|body| uses_self_type(body))
        .map(|body| body.span)
}

/// 既定の引数が使う関連定数。実装ごとに違う値を、呼び出す側から渡せない。
pub(in crate::typeck) fn constants_in_defaults(
    declaration: &TraitDecl,
    signature: &FunctionSignature,
) -> Vec<(String, Span)> {
    let visible = visible_const_names(declaration, signature);
    let mut found = Vec::new();
    for body in signature
        .params
        .iter()
        .filter_map(|param| param.default.as_ref())
    {
        super::visit_expr(body, &mut |expression| {
            let name = match &expression.kind {
                ExprKind::Identifier(name) => name,
                ExprKind::FieldAccess { target, field, .. } if matches!(&target.kind, ExprKind::Identifier(name) if name.name == "Self") => {
                    field
                }
                _ => return,
            };
            if visible.contains(&name.name) {
                found.push((name.name.clone(), expression.span));
            }
        });
    }
    found
}

fn uses_self_type(body: &Expr) -> bool {
    let mut found = false;
    super::visit_expr(body, &mut |expression| {
        found |= match &expression.kind {
            ExprKind::Identifier(name) => name.name == "Self",
            ExprKind::TypeSelection { owner, .. } => super::type_annotation_mentions(owner, "Self"),
            _ => false,
        };
    });
    found
}

fn method_body_function(
    declaration: &TraitDecl,
    item: &TraitItem,
    signature: &FunctionSignature,
    body: &Expr,
) -> Function {
    let mut function = parameter_default_function(
        declaration,
        signature,
        method_body_name(&declaration.name.name, &signature.name.name),
        signature.ret_type.clone(),
        body,
        (0..signature.params.len()).collect(),
    );
    let self_type = default_self_type(&function);
    for (name, annotation) in trait_constants(declaration) {
        let mut annotation = annotation.clone();
        substitute_type_annotation(
            &mut annotation,
            &HashMap::from([("Self".to_owned(), self_type.clone())]),
        );
        function.params.push(Param {
            pattern: Pattern {
                span: name.span,
                kind: PatternKind::Var(constant_parameter(name, name.span)),
            },
            external_label: None,
            type_annotation: Some(annotation),
            default: None,
            span: name.span,
        });
    }
    qualify_trait_item_references(
        &mut function.body,
        ItemOwner {
            trait_name: &declaration.name.name,
            implemented: None,
            self_type: &self_type,
        },
        &trait_method_names(declaration),
        &visible_const_names(declaration, signature),
    );
    function.effect.clone_from(&signature.effect);
    function.attrs.clone_from(&item.attrs);
    function
}

/// トレイトの関連定数の名前と型。宣言の順は依存パッケージに伝わらないので、名前の順に並べる。
fn trait_constants(declaration: &TraitDecl) -> Vec<(&Ident, &TypeAnnot)> {
    let mut constants = declaration
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            TraitItemKind::AssociatedConst {
                name,
                type_annotation,
                ..
            } => Some((name, type_annotation)),
            _ => None,
        })
        .collect::<Vec<_>>();
    constants.sort_by(|(left, _), (right, _)| left.name.cmp(&right.name));
    constants
}

/// 1つにまとめた既定の本体が、実装ごとに違う定数の値を受け取る引数。
fn constant_parameter(name: &Ident, span: Span) -> Ident {
    Ident {
        name: format!("__const_{}", name.name),
        span,
    }
}

/// 既定の本体の代わりに、1つにまとめた関数を呼ぶ式。関連定数の値も渡す。
pub(in crate::typeck) fn method_body_call(
    symbol: String,
    declaration: &TraitDecl,
    signature: &FunctionSignature,
    span: Span,
) -> Expr {
    let identifier = |name| Expr::identifier(Ident { name, span });
    // 連結では、位置で局所の名前を見分ける。仮引数と同じ位置にすると、定数も局所の名前になる。
    let place = Span::new(span.start, span.start);
    let arguments = signature
        .params
        .iter()
        .map(|param| identifier(param.pattern.render()))
        .chain(trait_constants(declaration).into_iter().map(|(name, _)| {
            let identifier = |name: String| Ident { name, span: place };
            Expr::field_access(
                Expr::identifier(identifier("Self".to_owned())),
                identifier(name.name.clone()),
                place,
            )
        }))
        .collect();
    Expr::call(identifier(symbol), arguments, span)
}

/// 引数の名前に隠れていない関連定数。
fn visible_const_names(declaration: &TraitDecl, signature: &FunctionSignature) -> HashSet<String> {
    let mut constants = trait_const_names(declaration);
    for parameter in &signature.params {
        let mut names = HashSet::new();
        collect_pattern_binding_names(&parameter.pattern, &mut names);
        constants.retain(|name| !names.contains(name));
    }
    constants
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
                let mut inputs = package_defaults::referenced_inputs(&signature.params, body);
                // `Self.item` だけを使う既定値でも、呼び出しから実装する型を決められるようにする。
                if has_receiver(signature)
                    && slot > 0
                    && !inputs.contains(&0)
                    && uses_self_type(body)
                {
                    inputs.insert(0, 0);
                }
                (slot, body, inputs)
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
                        let mut function = parameter_default_function(
                            declaration,
                            signature,
                            parameter_default_name(
                                &declaration.name.name,
                                &signature.name.name,
                                slot,
                            ),
                            signature.params[slot].type_annotation.clone(),
                            body,
                            inputs,
                        );
                        let self_type = default_self_type(&function);
                        qualify_trait_item_references(
                            &mut function.body,
                            ItemOwner {
                                trait_name: &declaration.name.name,
                                implemented: None,
                                self_type: &self_type,
                            },
                            &HashSet::new(),
                            &HashSet::new(),
                        );
                        function
                    })
                })
        })
}

/// 既定の関数で `Self` の代わりに使う型。型引数の最後に置く。
fn default_self_type(function: &Function) -> TypeAnnot {
    let name = function.generics[function.generics.len() - 1].clone();
    TypeAnnot {
        span: name.span,
        kind: TypeKind::Ident { name },
        annotation_kind: None,
    }
}

fn parameter_default_function(
    declaration: &TraitDecl,
    signature: &FunctionSignature,
    name: String,
    mut ret_type: Option<TypeAnnot>,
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
    if let Some(ty) = &mut ret_type {
        substitute_type_annotation(ty, &substitutions);
    }
    Function {
        name: Ident {
            name,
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
    implemented: TypeAnnot,
    explicit: HashSet<String>,
    substitutions: HashMap<String, TypeAnnot>,
    method_names: HashSet<String>,
    const_names: HashSet<String>,
}

fn trait_method_names(trait_decl: &TraitDecl) -> HashSet<String> {
    trait_decl
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            TraitItemKind::Function { signature, .. } => Some(signature.name.name.clone()),
            _ => None,
        })
        .collect()
}

fn trait_const_names(trait_decl: &TraitDecl) -> HashSet<String> {
    trait_decl
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            TraitItemKind::AssociatedConst { name, .. } => Some(name.name.clone()),
            _ => None,
        })
        .collect()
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
        let name = trait_decl.name.clone();
        let implemented = TypeAnnot {
            kind: if trait_ref.args.is_empty() {
                TypeKind::Ident { name }
            } else {
                TypeKind::App {
                    callee: name,
                    args: trait_ref.args.clone(),
                }
            },
            annotation_kind: None,
            span: trait_ref.span,
        };
        Self {
            trait_decl,
            implemented,
            explicit,
            substitutions,
            method_names: trait_method_names(trait_decl),
            const_names: trait_const_names(trait_decl),
        }
    }

    fn owner(&self) -> ItemOwner<'_> {
        ItemOwner {
            trait_name: &self.trait_decl.name.name,
            implemented: Some(&self.implemented),
            self_type: &self.substitutions["Self"],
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
                    self.owner(),
                    &self.method_names,
                    &visible_consts,
                );
            }
        }
        let mut defaults = Vec::new();
        let place = impl_decl.span;
        for item in &self.trait_decl.items {
            match &item.kind {
                TraitItemKind::Function {
                    signature,
                    default_body: Some(default_body),
                } if !self.explicit.contains(&signature.name.name) => {
                    // 定義元の関数を呼ぶ本体の診断は、宣言のファイルではなく実装の位置に出す。
                    let call = method_body_symbol(default_body).map(|symbol| {
                        method_body_call(symbol.to_owned(), self.trait_decl, signature, place)
                    });
                    defaults.push(ImplItem::Function(default_function_for_impl(
                        self,
                        item,
                        signature,
                        call.as_ref().unwrap_or(default_body),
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
        context.owner(),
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

/// The names that a body can use for the items of its own trait and type.
#[derive(Clone, Copy)]
struct ItemOwner<'a> {
    trait_name: &'a str,
    /// The implemented trait with its arguments. A body shared by every implementation has none.
    implemented: Option<&'a TypeAnnot>,
    /// The type that `Self` stands for.
    self_type: &'a TypeAnnot,
}

impl ItemOwner<'_> {
    /// 型注釈の `Self` を、その型にする。
    fn annotate(self, annotation: &mut TypeAnnot) {
        let substitutions = HashMap::from([("Self".to_owned(), self.self_type.clone())]);
        substitute_type_annotation(annotation, &substitutions);
    }

    /// 関連定数の参照を、この実装の値を指すものにする。
    fn constant(self, item: &Ident, span: Span) -> Expr {
        let Some(implemented) = self.implemented else {
            return Expr {
                span,
                kind: ExprKind::Identifier(constant_parameter(item, item.span)),
            };
        };
        Expr {
            span,
            kind: ExprKind::WitnessSelection {
                trait_ref: Box::new(implemented.clone()),
                self_type: Box::new(self.self_type.clone()),
                item: item.clone(),
            },
        }
    }

    /// `Self.item` を、その型を指定した `Type.item` にする。
    fn select(self, item: &Ident, span: Span) -> Expr {
        match &self.self_type.kind {
            TypeKind::Ident { name } => Expr::field_access(
                Expr::identifier(Ident {
                    name: name.name.clone(),
                    span,
                }),
                item.clone(),
                span,
            ),
            _ => Expr {
                span,
                kind: ExprKind::TypeSelection {
                    owner: Box::new(self.self_type.clone()),
                    item: item.clone(),
                },
            },
        }
    }
}

/// Rewrites only `Self.item`, for a body outside a trait.
fn select_self_items(body: &mut Expr, self_type: &TypeAnnot) {
    let owner = ItemOwner {
        trait_name: "",
        implemented: None,
        self_type,
    };
    qualify_trait_item_references(body, owner, &HashSet::new(), &HashSet::new());
}

/// Rewrites implicit sibling calls and `Self.item` in a body as canonical qualified calls.
fn qualify_trait_item_references(
    expr: &mut Expr,
    owner: ItemOwner<'_>,
    method_names: &HashSet<String>,
    const_names: &HashSet<String>,
) {
    if let ExprKind::Identifier(item) = &expr.kind {
        if const_names.contains(&item.name) {
            *expr = owner.constant(item, expr.span);
            return;
        }
    }
    if let ExprKind::FieldAccess { target, field, .. } = &expr.kind {
        if matches!(&target.kind, ExprKind::Identifier(name) if name.name == "Self") {
            *expr = if const_names.contains(&field.name) {
                owner.constant(field, expr.span)
            } else {
                owner.select(field, expr.span)
            };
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
                            name: owner.trait_name.to_string(),
                            span: method.span,
                        }),
                        method,
                        callee.span,
                    );
                }
            }
            qualify_trait_item_references(callee, owner, method_names, const_names);
            for argument in args {
                qualify_trait_item_references(argument, owner, method_names, const_names);
            }
        }
        ExprKind::InterpolatedString { segments, .. } => {
            for segment in segments {
                if let InterpolatedStringSegment::Expr { expr } = segment {
                    qualify_trait_item_references(expr, owner, method_names, const_names);
                }
            }
        }
        ExprKind::Literal(literal) => match &mut literal.value {
            LiteralKind::Tuple { elements }
            | LiteralKind::Array { elements }
            | LiteralKind::Buffer { elements }
            | LiteralKind::Set { elements } => {
                for element in elements {
                    qualify_trait_item_references(element, owner, method_names, const_names);
                }
            }
            LiteralKind::Repeat { value, .. } => {
                qualify_trait_item_references(value, owner, method_names, const_names);
            }
            LiteralKind::Record { fields, .. } => {
                for field in fields {
                    qualify_trait_item_references(
                        &mut field.value,
                        owner,
                        method_names,
                        const_names,
                    );
                }
            }
            _ => {}
        },
        ExprKind::Lambda {
            params,
            ret_type,
            body,
            ..
        } => {
            params
                .iter_mut()
                .filter_map(|parameter| parameter.type_annotation.as_mut())
                .chain(ret_type)
                .for_each(|annotation| owner.annotate(annotation));
            let mut visible_consts = const_names.clone();
            let mut bindings = HashSet::new();
            for parameter in params {
                collect_pattern_binding_names(&parameter.pattern, &mut bindings);
            }
            visible_consts.retain(|name| !bindings.contains(name));
            qualify_trait_item_references(body, owner, method_names, &visible_consts);
        }
        ExprKind::Rec { expr: body }
        | ExprKind::Unary { expr: body, .. }
        | ExprKind::Propagate { expr: body, .. }
        | ExprKind::Loop { body }
        | ExprKind::EffectBlock { body, .. }
        | ExprKind::Yield { expr: body }
        | ExprKind::Spawn { expr: body }
        | ExprKind::Join { expr: body }
        | ExprKind::Unsafe { body }
        | ExprKind::Defer { body } => {
            qualify_trait_item_references(body, owner, method_names, const_names)
        }
        ExprKind::Scope { name, body } => {
            let mut visible_consts = const_names.clone();
            if let Some(name) = name {
                visible_consts.remove(&name.name);
            }
            qualify_trait_item_references(body, owner, method_names, &visible_consts)
        }
        ExprKind::Race { arms } => {
            for expr in arms.iter_mut().flat_map(|arm| arm.expressions_mut()) {
                qualify_trait_item_references(expr, owner, method_names, const_names);
            }
        }
        ExprKind::AsCast { expr: body, target } => {
            owner.annotate(target);
            qualify_trait_item_references(body, owner, method_names, const_names)
        }
        ExprKind::TypeSelection {
            owner: selected, ..
        } => owner.annotate(selected),
        ExprKind::WitnessSelection {
            trait_ref,
            self_type,
            ..
        } => {
            owner.annotate(trait_ref);
            owner.annotate(self_type);
        }
        ExprKind::PerformCall { call } => {
            qualify_trait_item_references(&mut call.argument, owner, method_names, const_names)
        }
        ExprKind::Resume { value } => {
            qualify_trait_item_references(value, owner, method_names, const_names)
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
            qualify_trait_item_references(left, owner, method_names, const_names);
            qualify_trait_item_references(right, owner, method_names, const_names);
        }
        ExprKind::RecordUpdate { target, fields } => {
            qualify_trait_item_references(target, owner, method_names, const_names);
            for field in fields {
                qualify_trait_item_references(
                    &mut field.value,
                    owner,
                    method_names,
                    const_names,
                );
            }
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            qualify_trait_item_references(target, owner, method_names, const_names)
        }
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            qualify_trait_item_references(condition, owner, method_names, const_names);
            qualify_trait_item_references(then_branch, owner, method_names, const_names);
            if let Some(branch) = else_branch {
                qualify_trait_item_references(branch, owner, method_names, const_names);
            }
        }
        ExprKind::Match { target, arms } => {
            qualify_trait_item_references(target, owner, method_names, const_names);
            for arm in arms {
                let mut visible_consts = const_names.clone();
                let mut bindings = HashSet::new();
                collect_pattern_binding_names(&arm.pattern, &mut bindings);
                visible_consts.retain(|name| !bindings.contains(name));
                if let Some(guard) = &mut arm.guard {
                    qualify_trait_item_references(guard, owner, method_names, &visible_consts);
                }
                qualify_trait_item_references(
                    &mut arm.body,
                    owner,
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
            qualify_trait_item_references(condition, owner, method_names, const_names);
            if let Some(pattern) = pattern {
                let mut bindings = HashSet::new();
                collect_pattern_binding_names(pattern, &mut bindings);
                let mut visible_consts = const_names.clone();
                visible_consts.retain(|name| !bindings.contains(name));
                qualify_trait_item_references(body, owner, method_names, &visible_consts);
            } else {
                qualify_trait_item_references(body, owner, method_names, const_names);
            }
        }
        ExprKind::For { start, end, .. } => {
            qualify_trait_item_references(start, owner, method_names, const_names);
            qualify_trait_item_references(end, owner, method_names, const_names);
        }
        ExprKind::Break { value } | ExprKind::Return { value } => {
            if let Some(value) = value {
                qualify_trait_item_references(value, owner, method_names, const_names);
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
                            owner,
                            method_names,
                            &visible_consts,
                        )
                    }
                    StmtKind::Expect { condition } | StmtKind::Require { condition } => {
                        qualify_trait_item_references(
                            condition,
                            owner,
                            method_names,
                            &visible_consts,
                        )
                    }
                    StmtKind::Assign { target, value } => {
                        qualify_trait_item_references(
                            target,
                            owner,
                            method_names,
                            &visible_consts,
                        );
                        qualify_trait_item_references(
                            value,
                            owner,
                            method_names,
                            &visible_consts,
                        );
                    }
                    StmtKind::Decl { decl } => match &mut decl.kind {
                        DeclKind::Let {
                            pattern,
                            value,
                            type_annotation,
                            ..
                        }
                        | DeclKind::Var {
                            pattern,
                            value,
                            type_annotation,
                            ..
                        } => {
                            if let Some(annotation) = type_annotation {
                                owner.annotate(annotation);
                            }
                            qualify_trait_item_references(
                                value,
                                owner,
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
                                owner,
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
                qualify_trait_item_references(deferred, owner, method_names, &visible_consts);
            }
        }
        ExprKind::Handle { handle } => {
            qualify_trait_item_references(
                &mut handle.target,
                owner,
                method_names,
                const_names,
            );
        }
        ExprKind::Asm(asm) => {
            for operand in &mut asm.operands {
                qualify_trait_item_references(&mut operand.value, owner, method_names, const_names);
            }
        }
        ExprKind::LlvmIr(ir) => {
            for input in &mut ir.inputs {
                qualify_trait_item_references(input, owner, method_names, const_names);
            }
        }
        ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::Continue => {}
    }
}
