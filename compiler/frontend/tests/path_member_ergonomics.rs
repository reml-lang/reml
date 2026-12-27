use reml_api_ids::StdApiId;
use reml_frontend::{
    parser::ParserDriver,
    semantics::mir::MirExprKind,
    semantics::typed::{TypedExpr, TypedExprKind, TypedStmtKind},
    typeck::{TypecheckConfig, TypecheckDriver},
};

fn calls(expr: &TypedExpr, out: &mut Vec<(String, Option<StdApiId>, usize)>) {
    match &expr.kind {
        TypedExprKind::Call { callee, args, .. } => {
            let name = match &callee.kind {
                TypedExprKind::Identifier { ident } => ident.name.clone(),
                _ => "<dynamic>".to_string(),
            };
            out.push((name, expr.std_api_id, args.len()));
            calls(callee, out);
            for arg in args {
                calls(arg, out);
            }
        }
        TypedExprKind::Block {
            statements, tail, ..
        } => {
            for statement in statements {
                match &statement.kind {
                    TypedStmtKind::Let { value, .. } => calls(value, out),
                    TypedStmtKind::Expr { expr } => calls(expr, out),
                    _ => {}
                }
            }
            if let Some(tail) = tail {
                calls(tail, out);
            }
        }
        _ => {}
    }
}

#[test]
fn single_and_grouped_callable_imports_preserve_std_api_identity_through_pipe() {
    let source = r#"
use std.collections.list.empty as empty_list
use std.collections.list.{push_back}
use std.collections.list as List

fn numbers() -> List<int> {
  let values: List<int> = empty_list()
  values |> push_back(1)
}

fn seed() -> List<int> = empty_list()

fn once() -> List<int> = seed() |> push_back(1)

fn direct(values: List<int>) -> List<int> = List.push_back(values, 1)

fn shortened(values: List<int>) -> List<int> = values |> push_back(1)
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let mut observed = Vec::new();
    calls(&report.typed_module.functions[0].body, &mut observed);
    assert!(observed.iter().any(|(name, id, args)| {
        name == "empty_list"
            && *id == Some(StdApiId::from_canonical_path("std.collections.list.empty"))
            && *args == 0
    }));
    assert!(observed.iter().any(|(name, id, args)| {
        name == "push_back"
            && *id
                == Some(StdApiId::from_canonical_path(
                    "std.collections.list.push_back",
                ))
            && *args == 2
    }));
    let mir_calls = report.mir.functions[0]
        .exprs
        .iter()
        .filter_map(|expr| match &expr.kind {
            MirExprKind::Call { args, .. } => Some((expr.std_api_id, args.len())),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(mir_calls.contains(&(
        Some(StdApiId::from_canonical_path("std.collections.list.empty")),
        0
    )));
    assert!(mir_calls.contains(&(
        Some(StdApiId::from_canonical_path(
            "std.collections.list.push_back"
        )),
        2
    )));

    let once = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "once")
        .expect("once function");
    let mut once_calls = Vec::new();
    calls(&once.body, &mut once_calls);
    assert_eq!(
        once_calls
            .iter()
            .filter(|(name, _, _)| name == "seed")
            .count(),
        1,
        "pipe receiver must be evaluated exactly once"
    );

    let direct = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "direct")
        .expect("direct function");
    let shortened = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "shortened")
        .expect("shortened function");
    assert_eq!(direct.effects, shortened.effects);
    let direct_call = direct
        .exprs
        .iter()
        .find(|expr| matches!(expr.kind, MirExprKind::Call { .. }))
        .expect("direct call");
    let shortened_call = shortened
        .exprs
        .iter()
        .find(|expr| matches!(expr.kind, MirExprKind::Call { .. }))
        .expect("shortened call");
    assert_eq!(direct_call.std_api_id, shortened_call.std_api_id);
    assert_eq!(
        direct_call.std_api_id,
        Some(StdApiId::from_canonical_path(
            "std.collections.list.push_back"
        ))
    );
    let (
        MirExprKind::Call { args, .. },
        MirExprKind::Call {
            args: short_args, ..
        },
    ) = (&direct_call.kind, &shortened_call.kind)
    else {
        unreachable!()
    };
    assert_eq!(args.len(), 2);
    assert_eq!(short_args.len(), 2);
}

#[test]
fn pipe_preserves_named_arguments_and_failure_propagation() {
    let source =
        include_str!("../../../docs/examples/basics/path_member_import_pipe/main.reml");
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    assert!(report
        .mir
        .functions
        .iter()
        .any(|function| function.name == "propagated"));
}

#[test]
fn dot_lookup_does_not_fall_back_from_a_value_to_a_namespace() {
    for (source, success) in [
        (
            "fn main() -> int { let std = { collections: { list: { len: 42 } } }; std.collections.list.len }",
            true,
        ),
        (
            "fn main() -> int { let std = 42; std.collections.list.len(std.collections.list.singleton(3)) }",
            false,
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(report.is_success(), success, "{:?}", report.violations);
        assert!(!report
            .violations
            .iter()
            .any(|violation| violation.message.contains("std.collections.list")));
        let main = report
            .mir
            .functions
            .iter()
            .find(|function| function.name == "main")
            .unwrap();
        assert!(main
            .exprs
            .iter()
            .all(|expression| expression.std_api_id.is_none()));
    }
}

#[test]
fn standard_module_import_binds_its_name_without_importing_members() {
    let cases = [
        (
            "use std.errors\nfn main() -> int { let ensure = 42; ensure }",
            true,
            false,
        ),
        (
            "use std.errors\nfn main() -> int { let _ = ensure(true, () => \"bad\"); 42 }",
            false,
            false,
        ),
        (
            "use std.errors\nfn main() -> int { let _ = errors.ensure(true, () => \"bad\"); 42 }",
            true,
            true,
        ),
        (
            "use std.errors.{ensure}\nfn main() -> int { let _ = ensure(true, () => \"bad\"); 42 }",
            true,
            true,
        ),
        (
            "fn answer() -> Result<int, string> = Ok(42)\nfn main() -> int = 42",
            true,
            false,
        ),
    ];
    let ensure = StdApiId::from_canonical_path("std.errors.ensure");
    for (source, should_check, calls_ensure) in cases {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            should_check,
            "{source}: {:?}",
            report.violations
        );
        assert_eq!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expression| expression.std_api_id == Some(ensure)),
            calls_ensure,
            "{source}",
        );
    }
}

#[test]
fn qualified_prelude_constructors_use_the_core_mir_identities() {
    let source = r#"
type Marker = | Some(string)

fn option(value: Option<int>) -> Result<int, string> = match value with
  | Option.Some(n) -> Result.Ok(n)
  | Option.None -> Result.Err("missing")

fn main() -> int {
  let make = Option.Some
  match option(make(42)) with
  | Result.Ok(n) -> n
  | Result.Err(_) -> 0
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let used = report
        .mir
        .functions
        .iter()
        .flat_map(|function| &function.exprs)
        .filter_map(|expression| match &expression.kind {
            MirExprKind::Identifier { ident } => Some((ident.name.as_str(), expression.std_api_id)),
            _ => None,
        })
        .collect::<Vec<_>>();
    for variant in ["Some", "Ok", "Err"] {
        assert!(used.contains(&(variant, None)), "{variant}: {used:?}");
    }
    let bytes = serde_json::to_vec(&report.mir).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let outcome = program.run("main", vec![], Default::default());
    assert!(outcome.diagnostic.is_none(), "{:?}", outcome.diagnostic);
    assert_eq!(outcome.value.as_deref(), Some("42"));
}

#[test]
fn qualified_prelude_constructor_errors_preserve_the_owner_and_arity() {
    for (source, code) in [
        (
            "fn f() = Option.Some(1, 2)",
            "type.sum.constructor_arity_mismatch",
        ),
        (
            "fn f(x: Option<int>) = match x with | Option.Some(_, _) -> 0 | _ -> 1",
            "type.sum.constructor_arity_mismatch",
        ),
        (
            "fn f(x: Option<int>) = match x with | Option.None(_) -> 0 | _ -> 1",
            "type.sum.constructor_arity_mismatch",
        ),
        (
            "fn f(x: Option<int>) = match x with | Result.Ok(_) -> 0 | _ -> 1",
            "type.mismatch",
        ),
        (
            "fn f(x: Option<int>) = match x with | Fake.Option.Some(_) -> 0 | _ -> 1",
            "language.scope.unresolved_ident",
        ),
        (
            "fn f() = Option.Missing(1)",
            "language.scope.unresolved_ident",
        ),
        (
            "use std.collections.list as Option\nfn f() = Option.Some(1)",
            "language.scope.unresolved_ident",
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(!report.can_publish_mir(), "{source}");
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}
