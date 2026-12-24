//! Resolves qualified Prelude constructors to their language-core identities.

use super::{
    make_typed, Expr, Ident, ParamBinding, Span, Type, TypeAnnot, TypeConstructorBinding,
    TypeDeclKind, TypeEnv, TypeKind, TypedExprDraft, TypedExprKindDraft,
};
use crate::parser::ast::{TypeDeclVariantPayload, TypeTupleElement};
use std::sync::LazyLock;

static BINDINGS: LazyLock<[TypeConstructorBinding; 4]> = LazyLock::new(|| {
    [
        binding("Option", "Some", &["T"], Some("T")),
        binding("Option", "None", &["T"], None),
        binding("Result", "Ok", &["T", "E"], Some("T")),
        binding("Result", "Err", &["T", "E"], Some("E")),
    ]
});

fn binding(
    owner: &str,
    name: &str,
    generics: &[&str],
    parameter: Option<&str>,
) -> TypeConstructorBinding {
    let span = Span::default();
    TypeConstructorBinding::new(
        name,
        owner,
        generics.iter().map(|generic| (*generic).into()).collect(),
        parameter.map(|name| TypeDeclVariantPayload::Tuple {
            elements: vec![TypeTupleElement {
                label: None,
                ty: TypeAnnot {
                    kind: TypeKind::Ident {
                        name: Ident {
                            name: name.into(),
                            span,
                        },
                    },
                    annotation_kind: None,
                    span,
                },
            }],
        }),
        span,
    )
}

fn written_binding(path: &str) -> Option<&'static TypeConstructorBinding> {
    let (owner, member) = path.split_once("::").or_else(|| path.split_once('.'))?;
    BINDINGS
        .iter()
        .find(|binding| binding.parent == owner && binding.name == member)
}

pub(super) fn is_core_owner(env: &TypeEnv, owner: &str) -> bool {
    matches!(owner, "Option" | "Result")
        && !env.is_imported_namespace_alias(owner)
        && env.lookup_type_decl(owner).is_some_and(|binding| {
            binding.kind == TypeDeclKind::Opaque && binding.span == Span::default()
        })
}

pub(super) fn lookup(env: &TypeEnv, path: &str) -> Option<&'static TypeConstructorBinding> {
    written_binding(path).filter(|binding| is_core_owner(env, &binding.parent))
}

pub(super) fn bare(name: &str) -> Option<&'static TypeConstructorBinding> {
    BINDINGS.iter().find(|binding| binding.name == name)
}

pub(super) fn written_leaf(path: &str) -> &str {
    written_binding(path).map_or_else(
        || path.strip_prefix("::").unwrap_or(path),
        |binding| binding.name.as_str(),
    )
}

/// Represents a constructor value as an ordinary captureless function.
/// A newtype constructor has no runtime wrapper, so its function returns the payload.
pub(super) fn value(
    expr: &Expr,
    binding: &TypeConstructorBinding,
    ty: Type,
    newtype: bool,
) -> TypedExprDraft {
    let identifier = |name: &str, ty: Type| {
        make_typed(
            expr,
            TypedExprKindDraft::Identifier {
                ident: Ident {
                    name: name.into(),
                    span: expr.span,
                },
            },
            ty,
            Vec::new(),
        )
    };
    let callee = identifier(&binding.name, ty.clone());
    let Type::Arrow {
        parameters, result, ..
    } = &ty
    else {
        return callee;
    };
    let params = parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| ParamBinding {
            display: format!("__reml_constructor_payload{index}"),
            pattern: None,
            span: expr.span,
            ty: parameter.clone(),
            annotation: None,
        })
        .collect::<Vec<_>>();
    let mut args = params
        .iter()
        .map(|param| identifier(&param.display, param.ty.clone()))
        .collect::<Vec<_>>();
    let body = if newtype && args.len() == 1 {
        args.remove(0)
    } else {
        make_typed(
            expr,
            TypedExprKindDraft::Call {
                callee: Box::new(callee),
                args,
                qualified: None,
                extern_binding: None,
                resolved_function: None,
                invoked_latent_effects: Vec::new(),
                invocation_types: Vec::new(),
                evaluation_order: Vec::new(),
                is_constructor: true,
            },
            result.as_ref().clone(),
            Vec::new(),
        )
    };
    make_typed(
        expr,
        TypedExprKindDraft::Lambda {
            layout_parameters: Vec::new(),
            params,
            return_annotation: None,
            body: Box::new(body),
            captures: Vec::new(),
        },
        ty,
        Vec::new(),
    )
}
