use reml_frontend::{
    parser::{path_syntax::PathSyntaxNode, ParserDriver},
    resolver::module_graph::{
        resolve_imports, resolve_module_path, DefIdentity, ModuleGraph, ModuleIdentity,
        ModuleResolutionError, ModuleResolverContext, ResolvedImportTarget, StaticItemKind,
    },
    typeck::{TypecheckConfig, TypecheckDriver},
};

fn module(package: &str, path: &[&str]) -> ModuleIdentity {
    ModuleIdentity::new(package, path.iter().copied())
}

fn graph() -> ModuleGraph {
    let mut graph = ModuleGraph::new();
    for identity in [
        module("app@1", &["app", "main"]),
        module("app@1", &["app", "config"]),
        module("app@1", &["app", "services", "http"]),
        module("app@1", &["app", "services", "shared"]),
        module("toolchain@1", &["std", "net"]),
        module("left@2", &["api"]),
        module("app@1", &["小文字", "型"]),
    ] {
        graph.insert_module(identity).unwrap();
    }
    graph
        .insert_static_item(DefIdentity {
            module: module("toolchain@1", &["std", "net"]),
            local_name: "request".into(),
            stable_id: "builtin:std.net:request".into(),
            kind: StaticItemKind::Function,
        })
        .unwrap();
    graph
        .insert_static_item(DefIdentity {
            module: module("toolchain@1", &["std", "net"]),
            local_name: "DEFAULT_PORT".into(),
            stable_id: "builtin:std.net:DEFAULT_PORT".into(),
            kind: StaticItemKind::Const,
        })
        .unwrap();
    graph
        .insert_static_item(DefIdentity {
            module: module("toolchain@1", &["std", "net"]),
            local_name: "listen".into(),
            stable_id: "builtin:std.net:listen".into(),
            kind: StaticItemKind::Function,
        })
        .unwrap();
    graph
}

fn context(current: ModuleIdentity) -> ModuleResolverContext {
    let mut context = ModuleResolverContext::new("app@1", "toolchain@1", current);
    context.add_locked_dependency("Left", "left@2").unwrap();
    context
}

fn module_paths(source: &str) -> Vec<reml_frontend::parser::path_syntax::ModulePathSyntax> {
    ParserDriver::parse(source)
        .path_syntax
        .into_iter()
        .filter_map(|node| match node {
            PathSyntaxNode::ModulePath(path) => Some(path),
            _ => None,
        })
        .collect()
}

#[test]
fn explicit_root_domains_resolve_to_distinct_stable_identities() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let paths =
        module_paths("use package.app.config\nuse std.net\nuse package(Left).api\nfn main() = 0");
    assert_eq!(paths.len(), 3);
    assert_eq!(
        resolve_module_path(&graph, &context, &paths[0]).unwrap(),
        module("app@1", &["app", "config"])
    );
    assert_eq!(
        resolve_module_path(&graph, &context, &paths[1]).unwrap(),
        module("toolchain@1", &["std", "net"])
    );
    assert_eq!(
        resolve_module_path(&graph, &context, &paths[2]).unwrap(),
        module("left@2", &["api"])
    );
}

#[test]
fn parent_traversal_uses_graph_segments_and_rejects_package_escape() {
    let graph = graph();
    let context = context(module("app@1", &["app", "services", "http"]));
    let path = module_paths("use super.shared\nfn main() = 0").remove(0);
    assert_eq!(
        resolve_module_path(&graph, &context, &path).unwrap(),
        module("app@1", &["app", "services", "shared"])
    );

    for (source, expected_depth) in [
        ("use super.super.super.outside\nfn main() = 0", 3),
        ("use super.super.super.super.outside\nfn main() = 0", 4),
    ] {
        let path = module_paths(source).remove(0);
        assert!(matches!(
            resolve_module_path(&graph, &context, &path),
            Err(ModuleResolutionError::InvalidSuper { depth, .. }) if depth == expected_depth
        ));
    }
}

#[test]
fn import_order_and_source_order_do_not_change_identity() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let first = ParserDriver::parse(
        "module app.main\nuse std.net.request as send\nuse package(Left).api as left\nfn main() = 0",
    );
    let second = ParserDriver::parse(
        "module app.main\nuse package(Left).api as left\nuse std.net.{request as send}\nfn main() = 0",
    );
    let first_table = resolve_imports(
        &graph,
        &context,
        first.value.as_ref().unwrap(),
        &first.path_syntax,
    )
    .unwrap();
    let second_table = resolve_imports(
        &graph,
        &context,
        second.value.as_ref().unwrap(),
        &second.path_syntax,
    )
    .unwrap();
    assert_eq!(first_table, second_table);
    assert!(matches!(
        first_table.bindings.get("send"),
        Some(ResolvedImportTarget::StaticItem(definition))
            if definition.stable_id == "builtin:std.net:request"
    ));
}

#[test]
fn duplicate_alias_is_rejected_instead_of_last_wins() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let parsed = ParserDriver::parse(
        "module app.main\nuse package.app.config as same\nuse package(Left).api as same\nfn main() = 0",
    );
    assert!(matches!(
        resolve_imports(
            &graph,
            &context,
            parsed.value.as_ref().unwrap(),
            &parsed.path_syntax,
        ),
        Err(ModuleResolutionError::DuplicateImportBinding(name)) if name == "same"
    ));
}

#[test]
fn grouped_import_resolves_every_leaf_to_a_fixed_identity() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let parsed = ParserDriver::parse(
        "module app.main\nuse std.net.{request as send, listen}\nfn main() = 0",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let table = resolve_imports(
        &graph,
        &context,
        parsed.value.as_ref().unwrap(),
        &parsed.path_syntax,
    )
    .unwrap();
    assert!(matches!(
        table.bindings.get("send"),
        Some(ResolvedImportTarget::StaticItem(definition))
            if definition.stable_id == "builtin:std.net:request"
    ));
    assert!(matches!(
        table.bindings.get("listen"),
        Some(ResolvedImportTarget::StaticItem(definition))
            if definition.stable_id == "builtin:std.net:listen"
    ));
}

#[test]
fn grouped_static_import_order_does_not_change_identity() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let first = ParserDriver::parse(
        "module app.main\nuse std.net.{request as send, listen}\nfn main() = 0",
    );
    let second = ParserDriver::parse(
        "module app.main\nuse std.net.{listen, request as send}\nfn main() = 0",
    );
    let first_table = resolve_imports(
        &graph,
        &context,
        first.value.as_ref().unwrap(),
        &first.path_syntax,
    )
    .unwrap();
    let second_table = resolve_imports(
        &graph,
        &context,
        second.value.as_ref().unwrap(),
        &second.path_syntax,
    )
    .unwrap();
    assert_eq!(first_table, second_table);
}

#[test]
fn grouped_static_import_rejects_duplicate_unknown_empty_nested_and_glob() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let cases = [
        (
            "use builtin.std.net::{request, listen as request}\nfn main() = 0",
            "duplicate",
        ),
        ("use builtin.std.net::{missing}\nfn main() = 0", "unknown"),
        ("use builtin.std.net::{}\nfn main() = 0", "empty"),
        (
            "use builtin.std.net::{request.{nested}}\nfn main() = 0",
            "nested",
        ),
        ("use builtin.std.net::{*}\nfn main() = 0", "glob"),
        (
            "use builtin.std.net::{DEFAULT_PORT}\nfn main() = 0",
            "non-callable",
        ),
    ];
    for (source, label) in cases {
        let parsed = ParserDriver::parse(source);
        let result = resolve_imports(
            &graph,
            &context,
            parsed.value.as_ref().expect(label),
            &parsed.path_syntax,
        );
        assert!(result.is_err(), "{label} static import must fail closed");
    }
}

#[test]
fn lowercase_and_unicode_modules_resolve_without_casing_heuristics() {
    let graph = graph();
    let context = context(module("app@1", &["app", "main"]));
    let path = module_paths("use root.小文字.型\nfn main() = 0").remove(0);
    assert_eq!(
        resolve_module_path(&graph, &context, &path).unwrap(),
        module("app@1", &["小文字", "型"])
    );
}

#[test]
fn implicit_path_is_rejected_without_cross_domain_fallback() {
    let mut graph = graph();
    graph
        .insert_module(module("toolchain@1", &["app", "config"]))
        .unwrap();
    let context = context(module("app@1", &["app", "main"]));
    let path = module_paths("use app.config\nfn main() = 0").remove(0);
    assert!(matches!(
        resolve_module_path(&graph, &context, &path),
        Err(ModuleResolutionError::ImplicitDomainForbidden(_))
    ));
}

#[test]
fn dot_resolves_static_owners_by_declaration_and_respects_value_shadowing() {
    for source in [
        r#"
type lower = new Int64
impl lower { fn make() -> Int64 = 42 }
fn main() -> Int64 { lower.make() }
"#,
        r#"
type 型 = new Int64
impl 型 { fn 作る() -> Int64 = 42 }
fn main() -> Int64 { 型.作る() }
"#,
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "parser diagnostics: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            report.is_success(),
            "typecheck violations: {:?}",
            report
                .violations
                .iter()
                .map(|violation| (&violation.code, &violation.message))
                .collect::<Vec<_>>()
        );
    }
    let parsed = ParserDriver::parse(
        r#"
type lower = new Int64
impl lower { fn make() -> Int64 = 42 }
fn main() -> Int64 { let lower = 0; lower.make() }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(!report.can_publish_mir());
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "{:?}",
        report.violations
    );
}
