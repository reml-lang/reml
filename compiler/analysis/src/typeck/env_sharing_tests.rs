//! `TypeEnv` shares its large tables copy-on-write between clones and scopes.
//! These tests pin the value semantics that sharing must keep.

use crate::typeck::env::{TypeDeclBinding, TypeDeclKind, TypeEnv};
use crate::typeck::scheme::Scheme;
use crate::typeck::types::{BuiltinType, Type};

fn int() -> Scheme {
    Scheme::simple(Type::builtin(BuiltinType::Int))
}

fn boolean() -> Scheme {
    Scheme::simple(Type::builtin(BuiltinType::Bool))
}

fn shape(scheme: Scheme) -> String {
    format!("{:?}", scheme.ty)
}

fn declaration(name: &str) -> TypeDeclBinding {
    TypeDeclBinding::new(
        name,
        Vec::new(),
        TypeDeclKind::Opaque,
        None,
        Default::default(),
        None,
    )
}

#[test]
fn writes_to_a_clone_do_not_reach_the_original() {
    let mut original = TypeEnv::new();
    original.insert("x", int());
    let mut copy = original.clone();
    copy.insert("y", boolean());
    copy.insert_type_decl(declaration("OnlyInCopy"));

    assert!(original.lookup("y").is_none());
    assert!(original
        .visible_type_declarations()
        .all(|(name, _)| name != "OnlyInCopy"));
    assert!(copy.lookup("x").is_some());
    assert!(copy.lookup("y").is_some());
}

#[test]
fn writes_to_the_original_do_not_reach_an_earlier_clone() {
    let mut original = TypeEnv::new();
    original.insert("x", int());
    let copy = original.clone();
    original.insert("x", boolean());
    original.insert("z", int());

    assert!(copy.lookup("z").is_none());
    assert_eq!(shape(copy.lookup("x").unwrap().scheme.clone()), shape(int()));
    assert_eq!(shape(original.lookup("x").unwrap().scheme.clone()), shape(boolean()));
}

#[test]
fn an_inner_scope_shadows_without_changing_the_outer_scope() {
    let mut outer = TypeEnv::new();
    outer.insert("x", int());
    outer.insert_type_decl(declaration("Shared"));

    let mut inner = outer.enter_scope();
    inner.insert("x", boolean());
    inner.insert_type_decl(declaration("Inner"));
    assert_eq!(shape(inner.lookup("x").unwrap().scheme.clone()), shape(boolean()));
    let visible = inner
        .visible_type_declarations()
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>();
    assert!(visible.contains(&"Shared".to_string()));
    assert!(visible.contains(&"Inner".to_string()));

    let outer = inner.exit_scope().expect("parent scope");
    assert_eq!(shape(outer.lookup("x").unwrap().scheme.clone()), shape(int()));
    assert!(outer
        .visible_type_declarations()
        .all(|(name, _)| name != "Inner"));
}

#[test]
fn shared_type_tables_resolve_innermost_first_and_stay_independent() {
    let mut outer = TypeEnv::new();
    outer.insert_type_decl(declaration("Outer"));
    let mut inner = outer.enter_scope();
    inner.insert_type_decl(declaration("Inner"));

    let tables = inner.type_decl_tables();
    assert_eq!(tables.len(), 2);
    assert!(tables[0].contains_key("Inner"));
    assert!(tables[1].contains_key("Outer"));

    // Writing after the tables were captured must not change the captured view.
    inner.insert_type_decl(declaration("Later"));
    assert!(tables.iter().all(|table| !table.contains_key("Later")));
}
