#![allow(unnameable_test_items, dead_code)]

use reml_frontend::diagnostic::FrontendDiagnostic;
use reml_frontend::parser::ast::{
    Attribute, Decl, DeclKind, EffectCall, Expr, ExprKind, Function, Ident, ImplDecl, ImplItem,
    LiteralKind, Module, Param, Pattern, PatternKind, Stmt, StmtKind, TraitItemKind, TypeKind,
    UseTree, Visibility,
};
use reml_frontend::parser::{ParserDriver, ParserOptions, RunConfig};
use reml_frontend::span::Span;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

mod common;

use common::{parse_example_module, repo_root};

#[test]
fn checked_factory_result_is_generalized_without_repeating_the_call() {
    use reml_frontend::semantics::mir::MirExprKind;
    use reml_mir::MirFactoryLayout;

    for factory in [
        "fn factory<T>() -> fn(T) -> T = value => value",
        "fn factory<T>() -> fn(T) -> T { var ready = false; ready = true; let id = value => if ready then value else value; id }",
        "fn factory<T>(ready: bool = true) -> fn(T) -> T = if ready then value => value else value => value",
    ] {
        let call = if factory.contains("ready: Bool") { "factory(true)" } else { "factory()" };
        let source = format!(
            "fn main() -> int {{ let id = {call}; let another_id = id; \
             let as_int: fn(int) -> int = another_id; let number = as_int(40); \
             if another_id(true) then number + 2 else 0 }}\n{factory}"
        );
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(report.can_publish_mir(), "{source}: {:?}", report.violations);
        let main = report.mir.functions.iter().find(|function| function.name == "main").unwrap();
        let calls = main.exprs.iter().filter(|expr| {
            let MirExprKind::Call { callee, .. } = &expr.kind else { return false };
            main.exprs.iter().any(|expr| {
                expr.id == *callee
                    && matches!(&expr.kind, MirExprKind::Identifier { ident } if ident.name == "factory")
            })
        });
        let factories = calls.collect::<Vec<_>>();
        assert_eq!(factories.len(), 1, "{source}");
        assert_eq!(
            factories[0].factory_layout,
            Some(MirFactoryLayout::Deferred { slots: vec![0] }),
            "{source}"
        );
        let instantiations = main
            .exprs
            .iter()
            .filter_map(|expr| match &expr.factory_layout {
                Some(MirFactoryLayout::Instantiation { types }) => Some(types.as_slice()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            instantiations,
            [vec![Some("i64".to_owned())], vec![Some("Bool".to_owned())]],
            "{source}"
        );
    }
}

#[test]
fn factory_generalization_keeps_effects_and_shared_state_monomorphic() {
    for (setup, factory, binding) in [
        ("", "fn factory<T>() -> fn(T) -> T { println(\"creating\"); value => value }", "let id = factory()"),
        ("", "fn factory<T>() -> fn(T) -> T = value => value", "var id = factory()"),
        ("", "fn factory<T>() -> fn(T) -> T = value => value", "let id: fn(int) -> int = factory()"),
        ("", "fn factory<T>(ready: bool = { println(\"default\"); true }) -> fn(T) -> T = if ready then value => value else value => value", "let id = factory()"),
        (
            "",
            "fn factory<T>(state: Slot<Option<T>>) -> fn(T) -> T = value => { state.value = Some(value); value }",
            "let state = Slot(None); let id = factory(state)",
        ),
    ] {
        let source = format!("{setup}\n{factory}\nfn main() -> int {{ {binding}; let _ = id(40); let _ = id(true); 42 }}");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(has_violation(&report, "type.mismatch"), "{source}: {:?}", report.violations);
        assert!(!report.can_publish_mir(), "{source}");
    }
}

#[test]
fn explicitly_quantified_factory_results_are_instantiated_at_each_call() {
    use reml_frontend::semantics::mir::MirExprKind;

    for source in [
        "fn same<T>(value: T) -> T = value
         fn factory() -> fn<T>(T) -> T = value => same(value)
         fn main() -> int { let id = factory(); let number = id(40); if id(true) then number + 2 else 0 }",
        "fn factory<T>(base: T) -> fn<U>(U) -> (T, U) = value => (base, value)
         fn main() -> int { let pair = factory(40); let (_, flag) = pair(true); let (base, offset) = pair(2); if flag then base + offset else 0 }",
        "fn factory<T>(base: T) -> fn<T>(T) -> T = value => value
         fn main() -> int { let id = factory(false); if id(true) then id(42) else 0 }",
        "fn factory() -> fn<T>(T) -> T { return value => value }
         fn apply(id: fn<U>(U) -> U) -> int { if id(true) then id(42) else 0 }
         fn main() -> int = apply(factory())",
        "type alias Identity = fn<U>(U) -> U
         fn main() -> int { let id: Identity = value => value; if id(true) then id(42) else 0 }",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(report.can_publish_mir(), "{source}: {:?}", report.violations);
        let exprs = || report.mir.functions.iter().flat_map(|function| &function.exprs);
        assert!(exprs().any(|expr| matches!(
            &expr.kind,
            MirExprKind::Lambda { params, .. }
                if expr.callable_layout_types == [params[0].ty.as_str()]
        )), "{source}");
        assert_eq!(
            exprs()
                .filter(|expr| matches!(expr.kind, MirExprKind::Call { .. })
                    && !expr.callable_layout_types.is_empty())
                .count(),
            2,
            "{source}"
        );
    }
}

#[test]
fn explicitly_quantified_factory_results_reject_fixed_types_and_shared_state() {
    for source in [
        "fn factory() -> fn<T>(T) -> T = value => 42",
        "fn factory<T>(base: T) -> fn<T>(T) -> T = value => base",
        "fn factory(ready: bool) -> fn<T>(T) -> T {
             if ready then { return value => 42 }
             value => value
         }",
        "fn factory() -> fn<T>(T) -> T {
             let state = Slot(None)
             value => { state.value = Some(value); value }
         }",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            has_violation(&report, "type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir(), "{source}");
    }
}

#[test]
fn returned_callable_effects_distinguish_creation_and_invocation() {
    for (factory, body, bound, diagnostic) in [
        (
            "fn factory() -> fn<T>(T) -> T !{} = value => value",
            "let id = factory(); let number = id(40); if id(true) then number + 2 else 0",
            "",
            None,
        ),
        (
            "fn factory<T>() -> fn(T) -> T !{} = value => { println(\"called\"); value }",
            "let id = factory(); let number = id(40); if id(true) then number + 2 else 0",
            "io",
            None,
        ),
        (
            "fn factory() -> fn<T>(T) -> T !{} = value => { println(\"called\"); value }",
            "let _ = factory(); 42",
            "",
            None,
        ),
        (
            "fn factory() -> fn<T>(T) -> T !{} = value => { println(\"called\"); value }",
            "factory()(42)",
            "",
            Some("effects.contract.mismatch"),
        ),
        (
            "fn factory() -> fn<T>(T) -> T !{io} { println(\"creating\"); value => value }",
            "let _ = factory(); 42",
            "",
            Some("effects.contract.mismatch"),
        ),
    ] {
        let source = format!("{factory}\nfn main() -> i64 !{{{bound}}} {{ {body} }}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        if let Some(diagnostic) = diagnostic {
            assert!(
                has_violation(&report, diagnostic),
                "{source}: {:?}",
                report.violations
            );
            assert!(!report.can_publish_mir(), "{source}");
        } else {
            assert!(
                report.can_publish_mir(),
                "{source}: {:?}",
                report.violations
            );
        }
        assert!(
            !has_violation(&report, "effects.contract.unproven"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn returned_callable_effects_follow_alternative_returns_and_wrappers() {
    let factory = r#"
        fn log(value: i64) -> i64 { println("called"); value }
        fn factory(ready: bool) -> fn(i64) -> i64 !{} {
            if ready then { return log }
            let id = value => value
            id
        }
        fn forward() -> fn(i64) -> i64 !{} = factory(true)
        let module_callback = forward()
        fn invoke() -> i64 {
            let first = forward()
            let same = first
            same(42)
        }
    "#;
    for (main, allowed) in [
        ("!{io} = invoke()", true),
        ("!{} = invoke()", false),
        ("!{io} = module_callback(42)", true),
        ("!{} = module_callback(42)", false),
    ] {
        let source = format!("{factory}\nfn main() -> i64 {main}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            allowed,
            "{source}: {:?}",
            report.violations
        );
        if !allowed {
            assert!(
                has_violation(&report, "effects.contract.mismatch"),
                "{source}: {:?}",
                report.violations
            );
        }
        let invoke = report
            .typed_module
            .functions
            .iter()
            .find(|function| function.name == "invoke")
            .unwrap();
        assert_eq!(invoke.effects, ["io"], "{source}: {:?}", report.violations);
        assert!(
            !invoke.unresolved_effects,
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn returned_callable_effects_follow_captured_immutable_functions() {
    let source = r#"
        fn log(value: i64) -> i64 { println("called"); value }
        fn factory() -> fn(i64) -> i64 !{} {
            let captured = log
            value => captured(value)
        }
        fn main() -> i64 !{io} = factory()(42)
    "#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
}

#[test]
fn returned_callable_effects_remain_unproven_for_opaque_values() {
    for (factory, main) in [
        (
            "fn factory(source: fn(i64) -> i64) -> fn(i64) -> i64 !{} = value => source(value)",
            "let call = factory(value => value); call(42)",
        ),
        (
            "fn factory() -> fn(i64) -> i64 !{} = value => value",
            "var call = factory(); call = value => { println(\"dynamic\"); value }; call(42)",
        ),
    ] {
        let source = format!("{factory}\nfn main() -> i64 !{{}} {{ {main} }}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            has_violation(&report, "effects.contract.unproven"),
            "{source}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir(), "{source}");
    }
}

#[test]
fn tuple_and_record_destructuring_preserve_generalized_function_types() {
    for binding in [
        "let (id, _) = (value => value, 0)",
        "let { id, .. } = { id: value => value, ignored: 0 }",
    ] {
        let source = format!(
            "fn main() -> int !{{}} {{ {binding}; let number = id(40); if id(true) then number + 2 else 0 }}"
        );
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            report.can_publish_mir(),
            "{binding}: {:?}",
            report.violations
        );
    }
}

#[test]
fn effect_bounds_follow_functions_destructured_from_literals() {
    for binding in [
        "let (report, _) = (() => { println(\"called\"); 42 }, 0)",
        "let {report, ..} = {report: () => { println(\"called\"); 42 }, ignored: 0}",
    ] {
        let source = format!("fn main() -> int !{{}} {{ {binding}; report() }}");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(has_violation(&report, "effects.contract.mismatch"));
        assert!(!report.can_publish_mir());
    }
}

#[test]
fn destructuring_keeps_shared_slot_types_monomorphic() {
    for binding in [
        "let (store, _) = (value => { state.value = Some(value); value }, 0)",
        "let {store, ..} = {store: value => { state.value = Some(value); value }, ignored: 0}",
        "let store = value => { state.value = Some(value); value }",
    ] {
        for (call, can_publish) in [("store(42)", true), ("store(true)", false)] {
            let source = format!(
                "fn main() -> int {{ \
                 let state = Slot(None); let other = std.collections.slot.share(state); \
                 {binding}; other.value = Some(42); let _ = {call}; 42 }}"
            );
            let parsed = ParserDriver::parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let report =
                TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
            assert_eq!(
                report.can_publish_mir(),
                can_publish,
                "{binding}; {call}: {:?}",
                report.violations,
            );
            if !can_publish {
                assert!(has_violation(&report, "type.mismatch"));
            }
        }
    }
}

#[test]
fn record_update_and_record_match_survive_formatting() {
    for source in [
        "fn main()->int{let x=40;let a={x:0,y:1};let b=a.{ x,y:2, };b.x+b.y}",
        "fn main()->int{let x=42;match {x:0}.{ x } with | {x: value} -> value}",
        "fn main()->int{let original={x:0,y:2};var current=original;current=current.{ x:40, }; current.x+original.x+current.y}",
        "fn main() -> int = match {x: 0}.{ x: 42 } with | {x: value} as whole when value > 0 -> whole.x | _ -> 0",
        "fn main() -> int = (match {x: 42} with | {x: _, ..} -> 42)",
    ] {
        let formatted = reml_fmt::format_document_text(source);
        for input in [source, formatted.as_str()] {
            let parsed = ParserDriver::parse(input);
            assert!(parsed.diagnostics.is_empty(), "{input}: {:?}", parsed.diagnostics);
            let report = TypecheckDriver::infer_module(
                parsed.value.as_ref(),
                &TypecheckConfig::default(),
            );
            assert!(report.can_publish_mir(), "{input}: {:?}", report.violations);
        }
    }
}

#[test]
fn record_update_rejects_invalid_fields_and_hidden_representation() {
    for (source, code) in [
        (
            "fn main() = {x: 0}.{ x }",
            "language.scope.unresolved_ident",
        ),
        (
            "fn main() { let y = 1; {x: 0}.{ y } }",
            "type.record.update.unknown_field",
        ),
        (
            "fn main() { let x = 1; {x: 0}.{ x, x: 2 } }",
            "type.record.update.duplicate_field",
        ),
        ("fn main() { let x = true; {x: 0}.{ x } }", "type.mismatch"),
        (
            "fn main() { let nanos = 0; std.time.duration.from_millis(1).{ nanos } }",
            "type.record.update.not_record",
        ),
        (
            "fn main() -> int = (42).{ x: 1 }",
            "type.record.update.not_record",
        ),
        (
            "type Wrapped = new {x: int}\nfn update(value: Wrapped) -> Wrapped = value.{ x: 0 }",
            "type.record.update.not_record",
        ),
        (
            "fn main() = {x: 42}.{ unknown: 1 }",
            "type.record.update.unknown_field",
        ),
        (
            "fn main() = {x: 42}.{ x: 1, x: 2 }",
            "type.record.update.duplicate_field",
        ),
        ("fn main() = {x: 42}.{ x: true }", "type.mismatch"),
        (
            "fn main() -> {x: int} !{} = {x: 0}.{ x: { let _ = println(\"update\"); 42 } }",
            "effects.contract.mismatch",
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            has_violation(&report, code),
            "{source}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir(), "{source}");
    }
}

#[test]
fn pipe_placeholder_diagnostic_shows_an_explicit_lambda() {
    for call in ["add(_, 2)", "add(2, _)", "add(amount: _)"] {
        let source = format!("fn main() -> int = 40 |> {call}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| { diagnostic.message.contains("value |> (x => f(arg, x))") }),
            "{source}: {:?}",
            parsed.diagnostics
        );
    }
    let parsed = ParserDriver::parse("fn main() -> int = 0 |> (_ => 42)");
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
}

#[test]
fn statement_boundaries_and_tail_values_survive_formatting() {
    for (source, statement_count, has_tail, valid) in [
        ("fn main() -> int { 42 }", 1, true, true),
        ("fn main() -> int { 42\n}", 1, true, true),
        ("fn main() -> Unit { 42; }", 1, false, true),
        ("fn main() -> int { 42; }", 1, false, false),
        ("fn main() -> int { return 42; }", 1, false, true),
        ("fn main() -> int { 20\n(42)\n}", 2, true, true),
        ("fn main() -> int { 20\n[1,2]\n42\n}", 3, true, true),
        ("fn main() -> int { 20\n-2\n42\n}", 3, true, true),
        ("fn main() -> int { 20 /*\n*/ -2\n42\n}", 3, true, true),
        ("fn main() -> int { 20\r\n-2\r\n42\r\n}", 3, true, true),
        ("fn main() -> int { (44\n-2) }", 1, true, true),
        ("fn main() -> int { 20 +\n22 }", 1, true, true),
        ("fn main() -> int { 42\n|> (n => n) }", 1, true, true),
        ("fn main() -> int { (42, 0)\n.0 }", 1, true, true),
        ("fn main() -> Unit { 42; let value = 0 }", 2, false, true),
    ] {
        let formatted = reml_fmt::format_document_text(source);
        for input in [source, formatted.as_str()] {
            let parsed = ParserDriver::parse(input);
            assert!(
                parsed.diagnostics.is_empty(),
                "{input:?}: {:?}",
                parsed.diagnostics
            );
            let module = parsed.value.as_ref().unwrap();
            let function = &module.functions[0];
            let ExprKind::Block { statements, .. } = &function.body.kind else {
                panic!("関数のブロック本体が必要です");
            };
            assert_eq!(statements.len(), statement_count, "{input:?}");
            assert_eq!(
                statements.last().and_then(Stmt::tail_expr).is_some(),
                has_tail,
                "{input:?}"
            );
            let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
            assert_eq!(
                report.can_publish_mir(),
                valid,
                "{input:?}: {:?}",
                report.violations
            );
        }
    }

    for invalid in [
        "fn main() -> int { 20\n+22 }",
        "fn main() -> int { 42\n/2 }",
        "fn main() -> int { let value = 42 value }",
        "fn main() -> int { var value = 42\nvalue\n= 0\nvalue }",
    ] {
        let parsed = ParserDriver::parse(invalid);
        assert!(!parsed.diagnostics.is_empty(), "{invalid:?}");
    }
}

#[test]
fn yield_checks_the_generator_return_type_in_its_own_scope() {
    for (source, violation) in [
        ("fn numbers() -> Generator<int> { yield 40; yield 2 }", None),
        (
            "fn numbers() -> Generator<bool> { yield 42 }",
            Some("type.mismatch"),
        ),
        (
            "fn numbers() -> int { yield 42; 42 }",
            Some("type.mismatch"),
        ),
        (
            "fn main() -> int { let generate = () => { yield 42 }; 42 }",
            None,
        ),
        (
            "fn main() -> int { scope { let pending = spawn { yield 42 }; 42 } }",
            Some("effects.handler.invalid_yield_context"),
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        if let Some(code) = violation {
            assert!(
                has_violation(&report, code),
                "{source}: {:?}",
                report.violations
            );
        }
        assert_eq!(
            report.can_publish_mir(),
            violation.is_none(),
            "{source}: {:?}",
            report.violations
        );
        if let Some(main) = report
            .mir
            .functions
            .iter()
            .find(|function| function.name == "main")
        {
            assert_eq!(main.return_type, "i64");
        }
    }
}

#[test]
fn explicit_trait_arguments_select_the_receiver_convention() {
    let source = r#"
trait Measure<T> { fn measure(value: T) -> int }
impl Measure<int> for int { fn measure(value: int) -> int = value }
impl Measure<bool> for int { fn measure(value: bool) -> int = if value then 22 else 0 }
fn main() -> int = via(Measure<int> for int)::measure(20) + via(Measure<bool> for int)::measure(true)
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let selected = report
        .mir
        .qualified_calls
        .values()
        .filter(|call| call.witness_explicit && call.owner.as_deref() == Some("Measure"))
        .filter_map(|call| call.impl_id.as_deref())
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 2, "{selected:?}");
    assert_ne!(selected[0], selected[1], "{selected:?}");
    assert!(
        selected.iter().any(|id| id.contains("Measure<Bool>")),
        "{selected:?}"
    );
}

#[test]
fn explicit_generic_parameters_keep_their_identity_in_the_body() {
    for (source, valid) in [
        ("fn bad<T>(value: T) -> T = 42", false),
        ("fn bad<T>(value: T) -> T { return 42 }", false),
        ("fn bad<A, B>(first: A, second: B) -> A = second", false),
        (
            "fn id<T>(value: T) -> T = value\nfn main() -> int = if id(true) then id(42) else 0",
            true,
        ),
        (
            "fn id<T>(value: T) -> T = value\nfn forward<T>(value: T) -> T = id(value)",
            true,
        ),
        (
            "fn swap<A, B>(pair: (A, B)) -> (B, A) = (pair.1, pair.0)",
            true,
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            valid,
            "{source}: {:?}",
            report.violations
        );
        if !valid {
            assert!(
                has_violation(&report, "type.mismatch"),
                "{source}: {:?}",
                report.violations
            );
        }
    }
}

#[test]
fn match_arm_alias_uses_the_scrutinee_type() {
    for (body, valid) in [("whole + 41", false), ("if whole then 42 else 0", true)] {
        let source =
            format!("fn main() -> int = match true with | _ as whole when true -> {body} | _ -> 0");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            has_violation(&report, "type.mismatch"),
            !valid,
            "{:?}",
            report.violations
        );
        assert_eq!(report.can_publish_mir(), valid, "{:?}", report.violations);
    }
}

#[test]
fn value_bindings_require_patterns_that_cover_the_value_type() {
    for (source, refutable) in [
        ("let Some(value): Option<int> = None\nfn main() -> int = value", true),
        ("fn take(input: Option<int>) -> int { let Some(value) = input; value }", true),
        ("fn take(input: Option<int>) -> int { var Some(value) = input; value }", true),
        ("fn take(input: (int, Option<int>)) -> int { let (offset, Some(value)) = input; offset + value }", true),
        ("fn take(input: List<int>) -> int { let [value] = input; value }", true),
        ("fn take(input: [int; 1]) -> int { let [42] = input; 42 }", true),
        ("type Wrapped = | Wrapped(bool)\nfn take(input: Wrapped) -> int { let Wrapped(true) = input; 42 }", true),
        ("type Wrapped = | Wrapped(int)\nfn take(input: Wrapped) -> int { let Wrapped(value) = input; value }", false),
        ("fn take(input: [int; 1]) -> int { let [value] = input; value }", false),
        ("fn take(input: List<int>) -> int { let [..] = input; 42 }", false),
        ("fn take(input: (bool, int)) -> int { let (true | false, value) = input; value }", false),
        ("fn take(input: ({answer: int, unused: int}, int)) -> int { let ({answer, ..}, offset) = input; answer + offset }", false),
        ("fn take(input: Option<int>) -> int = match input with | Some(value) -> value | Option.None -> 42", false),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(has_violation(&report, "pattern.binding.refutable"), refutable, "{source}: {:?}", report.violations);
        assert_eq!(report.can_publish_mir(), !refutable, "{source}: {:?}", report.violations);
    }
}

#[test]
fn fixed_array_lengths_are_checked_when_the_value_changes_context() {
    for source in [
        "fn main() -> int { let xs: [int; 2] = [1, 2, 3]; xs[0] }",
        "fn main() -> int { let xs: [int; 2] = []; 42 }",
        "fn use_it(xs: [int; 2]) -> int = xs[0]\nfn main() -> int = use_it([1, 2, 3])",
        "fn use_it(xs: [int; 2]) -> int = xs[0]\nfn main() -> int { let ys: [int; 3] = [1, 2, 3]; use_it(ys) }",
        "fn use_it(xs: [int; 2]) -> int = xs[0]\nfn main() -> int { let ys = [1, 2, 3]; use_it(ys) }",
        "fn use_it(xs: List<int>) -> int = xs[0]\nfn main() -> int { let ys: [int; 2] = [1, 2]; use_it(ys) }",
        "fn wrong() -> [int; 2] = [1, 2, 3]\nfn main() -> int = 42",
        "fn wrong(flag: bool) -> [int; 2] = match flag with | true -> [1, 2] | false -> [3]\nfn main() -> int = 42",
        "fn main() -> int { var xs: [int; 2] = [1, 2]; xs =  [1, 2, 3]; xs[0] }",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{source}: {:?}", parsed.diagnostics);
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(has_violation(&report, "type.mismatch"), "{source}: {:?}", report.violations);
        assert!(!report.can_publish_mir());
    }
}

#[test]
fn fixed_array_context_accepts_exact_lengths_and_preserves_the_mir_type() {
    let source = r#"
type Pair = [int; 2]
fn second<T>(xs: [T; 2]) -> T = xs[1]
fn make() -> Pair = match true with | true -> [40, 2] | false -> [21, 21]
fn main() -> int {
  let empty: [int; 0] = []
  let matrix: [[int; 2]; 2] = [[1, 2], [3, 4]]
  let inferred = [1, 2]
  let _ = second(inferred)
  let pair = if true then make() else [40, 2]
  second([pair[0], 42])
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let make = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "make")
        .unwrap();
    assert_eq!(make.return_type, "[i64; 2]");
    let main = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    assert!(main.exprs.iter().any(|expr| expr.ty == "[[i64; 2]; 2]"));
    assert!(main.exprs.iter().any(|expr| expr.ty == "[i64; 0]"));
}

#[test]
fn if_without_else_checks_the_implicit_unit_branch() {
    for (source, mismatch) in [
        ("fn main() -> int = if false then 42", true),
        ("fn main() -> int { if false { 42 } }", true),
        ("fn main() -> int = if false then 42 else ()", true),
        ("fn main() -> int { if true then 3; 42 }", true),
        ("fn main() -> int { if true then (); 42 }", false),
        (
            "fn main(flag: bool) -> int { if flag then return 42; 41 }",
            false,
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            !mismatch,
            "{source}: {:?}",
            report.violations
        );
        assert_eq!(
            has_violation(&report, "language.inference.return_conflict"),
            mismatch
        );
    }
}

#[test]
fn no_panic_distinguishes_data_construction_from_effectful_calls() {
    for (body, rejects) in [
        ("fn make() -> Result<int, string> = Ok(42)", false),
        ("fn make() -> Result<int, string> = Err(\"bad\")", false),
        ("fn make() -> Option<int> = Some(42)", false),
        ("fn make() -> Choice = Value(42)", false),
        ("fn make() -> Option<int> = Some(panic(\"bad\"))", true),
        ("fn make(callable: int -> int) -> int = callable(42)", true),
    ] {
        let source = format!("type Choice = | Value(int)\n@no_panic\n{body}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{body}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            !rejects,
            "{body}: {:?}",
            report.violations
        );
        assert_eq!(
            has_violation(&report, "effects.contract.no_panic"),
            rejects,
            "{body}: {:?}",
            report.violations
        );
    }
}

#[test]
fn no_panic_checks_scalar_index_operations() {
    for (output, call, rejects) in [
        ("char", "Text.char_at(text, index)", true),
        ("char", "StringOps.char_at(text, index)", true),
        ("string", "StringOps.slice_by_scalar(text, index, 2)", true),
        ("string", "StringOps.slice_from_scalar(text, index)", true),
        (
            "Result<string, TextPositionError>",
            "Text.slice_by_byte(text, range)",
            false,
        ),
        (
            "Result<string, TextPositionError>",
            "Text.slice_from_byte(text, 1)",
            false,
        ),
    ] {
        let source = format!(
            "use std.text as Text\nuse std.text.string as StringOps\n@no_panic\nfn checked(text: string, index: int, range: Utf8ByteRange) -> {output} = {call}"
        );
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{call}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            !rejects,
            "{call}: {:?}",
            report.violations
        );
        assert_eq!(has_violation(&report, "effects.contract.no_panic"), rejects);
    }
}

#[test]
fn no_alloc_checks_text_growth_from_string_addition() {
    for (body, may_allocate) in [
        ("left + right", true),
        (r#""left" + "right""#, true),
        (r#""" + right"#, false),
        (r#"left + """#, false),
    ] {
        let source =
            format!("@no_alloc\nfn combine_parts(left: string, right: string) -> string = {body}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{body}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            !may_allocate,
            "{body}: {:?}",
            report.violations
        );
        assert_eq!(
            has_violation(&report, "effects.contract.no_alloc"),
            may_allocate
        );
    }
}

#[test]
fn no_alloc_distinguishes_original_text_comparison_and_explicit_normalization() {
    for (body, may_allocate) in [
        ("left == right", false),
        (r#""é" < "e\u{301}""#, false),
        (r#""left" != "right""#, false),
        (r#""é" == "é""#, false),
        ("Unicode.eq_canonical(left, right)", true),
    ] {
        let source = format!("use std.text.unicode as Unicode\n@no_alloc\nfn compare(left: string, right: string) -> bool = {body}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{body}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            !may_allocate,
            "{body}: {:?}",
            report.violations
        );
        assert_eq!(
            has_violation(&report, "effects.contract.no_alloc"),
            may_allocate
        );
    }
}

#[test]
fn active_pattern_calls_contribute_transitive_effects_to_pure_checks() {
    for (helper, pattern_attr, main_attr, expected) in [
        ("n", "", "@pure\n", None),
        ("{ println(\"pattern\"); n }", "", "", None),
        ("{ println(\"pattern\"); n }", "", "@pure\n", Some("main")),
        (
            "{ println(\"pattern\"); n }",
            "@pure\n",
            "",
            Some("Normalize"),
        ),
    ] {
        let text = format!("fn helper(n: int) -> int = {helper}\n{pattern_attr}pattern (|Normalize|)(n: int) = helper(n)\n{main_attr}fn main() -> int = match 42 with\n| (|Normalize|) n -> n\n");
        let parsed = ParserDriver::parse(&text);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            expected.is_none(),
            "{:?}",
            report.violations
        );
        if let Some(name) = expected {
            assert!(
                report.violations.iter().any(|violation| {
                    violation.code == "pattern.active.effect_violation"
                        && violation.function.as_deref() == Some(name)
                }),
                "{:?}",
                report.violations
            );
        }
    }
}

#[test]
fn dsl_export_checks_the_resolved_type_and_effectful_calls() {
    let prefix = "use std.parse as Parse\nfn factory() -> Parser<string> { println(\"factory\"); Parse.int10() }\n@dsl_export\n";
    for (declaration, violation) in [
        ("pub fn entry() -> Parser<string> = Parse.int10()", None),
        ("pub const entry: Parser<string> = Parse.int10()", None),
        (
            "pub fn entry() -> int = 42",
            Some("dsl.export.type_mismatch"),
        ),
        (
            "pub const entry: Int = 42",
            Some("dsl.export.type_mismatch"),
        ),
        (
            "pub fn entry() -> Parser<string> = factory()",
            Some("E1303"),
        ),
        ("pub const entry: Parser<string> = factory()", Some("E1303")),
    ] {
        let source = format!("{prefix}{declaration}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{declaration}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            violation.is_none(),
            "{declaration}: {:?}",
            report.violations
        );
        if let Some(code) = violation {
            assert!(
                has_violation(&report, code),
                "{declaration}: {:?}",
                report.violations
            );
        }
    }
}

#[test]
fn dsl_export_checks_inferred_effects_of_returned_graph_nodes() {
    let header = "use std.concurrency.plan as Plan\nfn pure_source() -> int = 42\nfn effect_source() -> int { println(\"node\"); 42 }\nfn factory() -> ExecutionGraph<Unit, int> = Plan.flow(effect_source)\n@dsl_export\n";
    for (body, allowed) in [
        ("Plan.flow(pure_source)", true),
        ("Plan.flow(effect_source)", false),
        ("factory()", false),
        (
            "{ let unused = Plan.flow(effect_source); Plan.flow(pure_source) }",
            true,
        ),
    ] {
        let source = format!("{header}pub fn entry() -> ExecutionGraph<Unit, int> = {body}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{body}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            allowed,
            "{body}: {:?}",
            report.violations
        );
        assert_eq!(
            has_violation(&report, "E1304"),
            !allowed,
            "{body}: {:?}",
            report.violations
        );
    }
}

#[test]
fn capability_attributes_require_matching_ids_and_mature_enough_grants() {
    use reml_frontend::typeck::{RuntimeCapability, StageId};

    let stages = ["experimental", "beta", "stable"];
    for (required_rank, required) in stages.into_iter().enumerate() {
        let source = format!(
            "@requires_capability(id: \"test.selected\", stage: \"{required}\")\nfn main() -> int = 42"
        );
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        for (actual_rank, actual) in stages.into_iter().enumerate() {
            for (compile_grant, runtime_grant, code) in [
                (
                    "stable",
                    actual,
                    "capability.attribute.grant_stage_insufficient",
                ),
                (
                    actual,
                    "stable",
                    "capability.attribute.compile_stage_insufficient",
                ),
            ] {
                let config = TypecheckConfig::builder()
                    .attribute_capability_grant(StageId::new(compile_grant))
                    .runtime_capabilities(vec![RuntimeCapability::new(
                        "test.selected",
                        StageId::new(runtime_grant),
                    )])
                    .build();
                let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
                assert_eq!(
                    report.can_publish_mir(),
                    actual_rank >= required_rank,
                    "{required}/{compile_grant}/{runtime_grant}: {:?}",
                    report.violations
                );
                assert_eq!(has_violation(&report, code), actual_rank < required_rank);
            }
        }
        let wrong_id = TypecheckConfig::builder()
            .runtime_capabilities(vec![RuntimeCapability::new(
                "test.other",
                StageId::stable(),
            )])
            .build();
        let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &wrong_id);
        assert!(has_violation(&report, "capability.attribute.grant_missing"));
    }
}

#[test]
fn integer_constant_overflow_prevents_mir_publication() {
    for (source, overflow) in [
        ("fn value() -> i8 = 120 + 7", false),
        ("fn value() -> i8 = 127 + 1", true),
        ("fn value() -> i8 = (127 + 1) - 1", true),
        ("fn value(x: i8) -> i8 = x + 1", false),
        ("fn value() -> u8 = 0 - 1", true),
        ("const value: Int8 = 127 + 1", true),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            !overflow,
            "{source}: {:?}",
            report.violations
        );
        assert_eq!(
            report
                .violations
                .iter()
                .filter(|violation| violation.code == "language.constant.integer_overflow")
                .count(),
            usize::from(overflow),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn line_initial_prefixes_preserve_statement_boundaries() {
    for (source, initializer_is_binary, statements_count) in [
        ("fn main() -> int { let a = 40\n-2\na + 2 }", false, 3),
        (
            "fn main() -> int { let a = 40 // value\r\n-2\r\na + 2 }",
            false,
            3,
        ),
        ("fn main() -> int { let a = 40\n*other\na + 2 }", false, 3),
        ("fn main() -> int { let a = 40 -\n2\na + 2 }", true, 2),
        ("fn main() -> int { let a = (40\n-2)\na + 2 }", true, 2),
    ] {
        let result = reml_fmt::format_document(source);
        assert!(result.semantic_preserved, "{source}: {:?}", result.plan);
        for text in [source, result.formatted.as_str()] {
            let parsed = ParserDriver::parse(text);
            assert!(
                parsed.diagnostics.is_empty(),
                "{text}: {:?}",
                parsed.diagnostics
            );
            let module = parsed.value.unwrap();
            let ExprKind::Block { statements, .. } = &module.functions[0].body.kind else {
                panic!("{text}");
            };
            assert_eq!(statements.len(), statements_count, "{text}");
            let StmtKind::Decl { decl } = &statements[0].kind else {
                panic!("{text}");
            };
            let DeclKind::Let { value, .. } = &decl.kind else {
                panic!("{text}");
            };
            assert_eq!(
                matches!(value.kind, ExprKind::Binary { .. }),
                initializer_is_binary,
                "{text}"
            );
        }
    }
}

#[test]
fn named_call_evaluates_each_argument_once_before_passing_parameter_slots() {
    use reml_frontend::semantics::mir::{MirExprKind, MirPatternKind, MirStmtKind};

    let parsed = ParserDriver::parse(
        "fn mark(n: int) -> int = n\nfn pair(a: int, b: int) -> int = a * 10 + b\nfn main() -> int = pair(b:mark(2), a:mark(1))",
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let main = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    let expr = |id| main.exprs.iter().find(|expr| expr.id == id).unwrap();
    let MirExprKind::Block {
        statements,
        tail: Some(call),
        ..
    } = &expr(main.body).kind
    else {
        panic!("{:?}", main.exprs);
    };
    let mut bindings = Vec::new();
    let mut evaluated = Vec::new();
    for statement in statements {
        let MirStmtKind::Let { pattern, value, .. } = &statement.kind else {
            panic!("{statement:?}");
        };
        let MirPatternKind::Var { name } = &pattern.kind else {
            panic!("{pattern:?}");
        };
        let MirExprKind::Call { args, .. } = &expr(*value).kind else {
            panic!("{:?}", expr(*value));
        };
        let MirExprKind::Literal(literal) = &expr(args[0]).kind else {
            panic!("{:?}", expr(args[0]));
        };
        let LiteralKind::Int { value, .. } = literal.value else {
            panic!("{literal:?}");
        };
        bindings.push(name);
        evaluated.push(value);
    }
    assert_eq!(evaluated, [2, 1]);
    let MirExprKind::Call { args, .. } = &expr(*call).kind else {
        panic!("{:?}", expr(*call));
    };
    let passed = args
        .iter()
        .map(|&arg| match &expr(arg).kind {
            MirExprKind::Identifier { ident } => &ident.name,
            other => panic!("{other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(passed, [bindings[1], bindings[0]]);
}

#[test]
fn ch1_mod_003_accepts_module_and_use_prefix() {
    let module = parse_example_module(
        "spec/source/cases/core/module_use/bnf-compilationunit-module-use-alias-ok.reml",
    );
    let header = module
        .header
        .as_ref()
        .expect("module header should be present");
    assert_eq!(header.path.render(), "spec_core.match_guard");
    assert_eq!(module.uses.len(), 2, "expected two use declarations");
    assert!(
        module
            .uses
            .iter()
            .any(|decl| matches!(decl.tree, UseTree::Brace { .. })),
        "expected a brace-style use tree to be parsed"
    );
}

#[test]
fn ch1_mod_004_reports_invalid_super_use() {
    let input_path =
        repo_root().join("spec/source/cases/core/module_use/bnf-usedecl-super-root-invalid.reml");
    let source = std::fs::read_to_string(&input_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", input_path.display()));
    let run_config = RunConfig::default();
    let parser_options = ParserOptions::from_run_config(&run_config);
    let result =
        ParserDriver::parse_with_options_and_run_config(&source, parser_options, run_config);
    let codes = result
        .diagnostics
        .iter()
        .filter_map(|diag| diag.code.as_deref())
        .collect::<Vec<_>>();
    assert!(
        codes.contains(&"language.use.invalid_super"),
        "expected language.use.invalid_super, got {:?}",
        codes
    );
}

#[test]
fn ch1_mod_005_accepts_std_iter_only_use() {
    let module = parse_example_module(
        "spec/source/cases/core/module_use/bnf-compilationunit-use-core-iter-only-ok.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "std.collections.iter 単独 import サンプルは型検査を通過する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_001_accepts_top_level_let_binding() {
    let module =
        parse_example_module("spec/control/cases/core/let_binding/bnf-valdecl-let-simple-ok.reml");
    let has_top_level_let = module.decls.iter().any(|decl| {
        matches!(
            decl.kind,
            DeclKind::Let {
                pattern: Pattern {
                    kind: PatternKind::Var(ref ident),
                    ..
                },
                ..
            } if ident.name == "greeting_prefix"
        )
    });
    assert!(
        has_top_level_let,
        "expected greeting_prefix to be recorded as a top-level let binding"
    );
}

#[test]
fn ch1_let_002_supports_tuple_pattern_bindings() {
    let module = parse_example_module(
        "spec/control/cases/core/let_binding/bnf-valdecl-let-pattern-tuple.reml",
    );
    let tuple_binding_present = module.functions.iter().any(|function| {
        function.name.name == "sum_pair"
            && matches!(
                function.body.kind,
                ExprKind::Block { ref statements, .. } if statements.iter().any(|stmt| {
                    matches!(
                        stmt.kind,
                        StmtKind::Decl {
                            ref decl,
                        } if matches!(
                            decl.kind,
                            DeclKind::Let {
                                pattern: Pattern {
                                    kind: PatternKind::Tuple { .. },
                                    ..
                                },
                                ..
                            }
                        )
                    )
                })
            )
    });
    assert!(
        tuple_binding_present,
        "expected sum_pair to contain a tuple-pattern let binding"
    );
}

#[test]
fn ch1_let_003_reports_unicode_shadowing_violation() {
    let module = parse_example_module(
        "spec/control/cases/core/let_binding/bnf-valdecl-let-shadow-unicode.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.shadowing.unicode"),
        "Unicode let shadowing should be rejected, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_audit_001_rejects_immutable_reassignment() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/failure/let_reassign.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.binding.immutable_assignment"),
        "let 再代入は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_audit_001b_rejects_immutable_reassignment_with_equals() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/failure/let_reassign_eq.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.binding.immutable_assignment"),
        "`let` への `=` 再代入も dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_audit_002_rejects_rebinding_imported_name() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/failure/use_shadow.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.use.rebinding_imported_name"),
        "use 導入名の再束縛は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_inf_602b_audit_var_equals_sample_stays_accepting() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/success/var_reassign_eq.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "`var` への `=` 再代入サンプルは受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn reassignment_checks_the_right_hand_side_in_statements_and_deferred_statements() {
    for (assignment, expected_diagnostic) in [
        ("x = true", Some("type.mismatch")),
        ("defer x = true", Some("type.mismatch")),
        ("x = 40", None),
        ("defer x = 40", None),
    ] {
        let source = format!("fn main() -> int {{ var x: i8 = 1; {assignment}; (x as int) + 2 }}");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.violations.first().map(|violation| violation.code),
            expected_diagnostic,
            "{assignment}: {:?}",
            report.violations
        );
    }
}

#[test]
fn reassignment_is_rejected_in_value_and_condition_positions() {
    for expression in ["let _ = (x = 40); x", "if x = 1 { 42 } else { 0 }"] {
        let source = format!("fn main() -> int {{ var x = 1; {expression} }}");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.iter().any(|diagnostic| {
                diagnostic.message.contains("再代入は文") && diagnostic.message.contains("`==`")
            }),
            "{expression}: {:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn ch1_scope_001_audit_block_shadowing_stays_accepting() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/success/block_shadowing.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "block shadowing サンプルは受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_scope_002_rejects_block_scope_escape() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/failure/block_scope_escape.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.scope.unresolved_ident"),
        "block 外への束縛漏れは dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_scope_003_rejects_block_scope_escape_tail() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/failure/block_scope_escape_tail.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.scope.unresolved_ident"),
        "tail expression の block 外束縛参照も dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_scope_004_defer_scope_exit_sample_stays_accepting() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/success/defer_scope_exit.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "defer scope exit サンプルは frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_001_parses_interpolated_string_basic() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/interpolated_string_basic.reml",
    );
    let main_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("main function should exist");
    assert!(
        matches!(
            &main_fn.body.kind,
            ExprKind::Block { statements, .. } if statements.iter().any(|stmt| match &stmt.kind {
                StmtKind::Decl { decl } => matches!(
                    &decl.kind,
                    DeclKind::Let { value, .. } if matches!(value.kind, ExprKind::InterpolatedString { .. })
                ),
                _ => false,
            })
        ),
        "補間文字列は AST 上で ExprKind::InterpolatedString として保持される必要があります"
    );
}

#[test]
fn ch1_text_002_interpolated_string_typechecks() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/interpolated_string_expr.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "補間文字列の式埋め込みは frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_003_raw_string_does_not_interpolate() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/interpolated_string_raw_literal.reml",
    );
    let main_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("main function should exist");
    let raw_literal_ok = match &main_fn.body.kind {
        ExprKind::Block { statements, .. } => statements
            .iter()
            .find_map(|stmt| match &stmt.kind {
                StmtKind::Decl { decl } => match &decl.kind {
                    DeclKind::Let {
                        pattern:
                            Pattern {
                                kind: PatternKind::Var(ident),
                                ..
                            },
                        value,
                        ..
                    } if ident.name == "s" => {
                        Some(!matches!(&value.kind, ExprKind::InterpolatedString { .. }))
                    }
                    _ => None,
                },
                _ => None,
            })
            .expect("raw string binding should exist"),
        other => panic!("unexpected main body: {other:?}"),
    };
    assert!(
        raw_literal_ok,
        "raw string は補間されず InterpolatedString へ正規化されない必要があります"
    );
}

#[test]
fn ch1_text_004_accepts_escaped_braces_in_interpolated_string() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/interpolated_string_escape_brace.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "`{{` / `}}` を含む補間文字列は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_005_rejects_unclosed_interpolation() {
    let result = ParserDriver::parse(
        r#"
module SpecAudit.TypeCastPrint.InterpolatedStringUnclosed

fn main() -> int {
  let s = "hello {name"
  0
}
"#,
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag_has_code(diag, "language.string.interpolation_unclosed")),
        "未閉鎖補間は language.string.interpolation_unclosed で拒否する必要があります: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| diag.code.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_006_rejects_empty_interpolation() {
    let result = ParserDriver::parse(
        r#"
module SpecAudit.TypeCastPrint.InterpolatedStringEmpty

fn main() -> int {
  let s = "hello {}"
  0
}
"#,
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diag| diag_has_code(diag, "language.string.interpolation_invalid_escape")),
        "空補間は language.string.interpolation_invalid_escape で拒否する必要があります: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| diag.code.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_007_format_basic_typechecks() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/format_basic.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "format の基本ケースは frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_008_format_hex_typechecks() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/format_hex.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "16 進 format は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_009_format_width_precision_typechecks() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/format_width_precision.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "width / precision 付き format は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_010_rejects_format_argument_count_mismatch() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/format_arg_mismatch.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.format.argument_count_mismatch"),
        "format の引数数不一致は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn printf_reuses_the_format_literal_and_argument_checks() {
    for (body, code) in [
        (
            r#"printf("{} {}", 42)"#,
            "language.format.argument_count_mismatch",
        ),
        (r#"printf("{:x}", "text")"#, "language.format.type_mismatch"),
        (
            r#"let template = r"{}"; printf(template, 42)"#,
            "language.format.literal_required",
        ),
    ] {
        let parsed = ParserDriver::parse(&format!("fn emit() {{ {body} }}"));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            has_violation(&report, code),
            "{body}: {:?}",
            report.violations
        );
    }
}

#[test]
fn ordinary_printf_and_print_bindings_shadow_the_builtins() {
    let parsed = ParserDriver::parse(
        r#"
fn printf(value: string) -> string = value
fn print(value: int) -> int = value
fn main() -> int {
  let value = print(42);
  if printf("値={value}") == "値=42" then 42 else 1
}
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &serde_json::to_vec(&report.mir).unwrap(),
    )
    .unwrap();
    let result = program.run(
        "main",
        vec![],
        reml_interpreter::InterpreterOptions::default(),
    );
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
    assert!(result.stdout.is_empty());
}

#[test]
fn ch1_text_011_rejects_format_invalid_placeholder() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/format_invalid_specifier.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.format.unsupported_specifier"),
        "未対応 format specifier は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_012_rejects_non_literal_format_template() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/format_non_literal_template.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.format.literal_required"),
        "非 literal template は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_013_rejects_format_type_mismatch() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/format_type_mismatch.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.format.type_mismatch"),
        "format と引数型の不一致は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_014_rejects_named_placeholder_in_format_literal() {
    let module = ParserDriver::parse(
        r#"
module SpecAudit.TypeCastPrint.FormatNamedPlaceholder

fn main() -> int {
  let name = "Reml"
  let s = format("hello {name}", name)
  0
}
"#,
    )
    .value
    .expect("AST を取得できるはず");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.format.invalid_placeholder"),
        "format literal 内の {{name}} は invalid placeholder として拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_text_015_accepts_format_with_inferred_lambda_parameter_types() {
    let module = ParserDriver::parse(
        r#"
module SpecAudit.TypeCastPrint.FormatInferredLambda

use std.collections.list as List

fn labels(names: List<string>) -> List<string> {
  List.map(names, name => format("name={}", name))
}
"#,
    )
    .value
    .expect("AST を取得できるはず");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "推論中のラムダ引数を format(\"{{}}\") へ渡しても false positive を出さない必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_001_accepts_int_to_i64() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/int_to_i64.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "Int -> i64 cast は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_002_accepts_bool_to_int() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/bool_to_int.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "Bool -> Int cast は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_003_accepts_char_to_u32() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/char_to_u32.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "Char -> u32 cast は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_004_accepts_float_to_i64() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-success/float_to_i64.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "Float -> i64 cast は frontend で受理される必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_005_rejects_string_to_int() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/string_to_int.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.cast.unsupported_conversion"),
        "String -> Int cast は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_006_rejects_record_to_int() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/record_to_int.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.cast.unsupported_conversion"),
        "Record -> Int cast は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_007_rejects_unit_to_bool() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/unit_to_bool.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.cast.unsupported_conversion"),
        "Unit -> Bool cast は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_cast_008_rejects_bytes_to_char() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-2-types-Inference/type-cast-print-audit/frontend-failure/bytes_to_char.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.cast.unsupported_conversion"),
        "Bytes -> Char cast は dedicated diagnostic で拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_audit_003_rejects_rebinding_explicitly_imported_std_function() {
    let module = ParserDriver::parse(
        r#"
module Spec.Syntax.LetVarAudit.Failure.UseShadowEnsure

use std.errors.{ensure}

fn main() -> int {
  let ensure = 1
  ensure
}
"#,
    )
    .value
    .expect("AST を取得できるはず");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.use.rebinding_imported_name"),
        "明示導入した標準関数の再束縛は拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_errors_module_and_explicit_item_imports_resolve_the_same_definitions() {
    let source = r#"
fn main() -> Result<int, string> {
  let first = ENSURE(true, () => "error")
  let second = ENSURE_NOT_NULL(Some(42), () => "missing")
  second
}
"#;
    for (import, ensure, ensure_not_null, allowed) in [
        ("use std.errors", "ensure", "ensure_not_null", false),
        (
            "use std.errors",
            "errors.ensure",
            "errors.ensure_not_null",
            true,
        ),
        (
            "use std.errors as Errors",
            "Errors::ensure",
            "Errors::ensure_not_null",
            true,
        ),
        (
            "use std.errors.{ensure, ensure_not_null}",
            "ensure",
            "ensure_not_null",
            true,
        ),
        (
            "use std.errors.{ensure as guard, ensure_not_null as present}",
            "guard",
            "present",
            true,
        ),
        (
            "use std.errors as Errors",
            "ensure",
            "ensure_not_null",
            false,
        ),
    ] {
        let source = format!(
            "{import}\n{}",
            source
                .replace("ENSURE_NOT_NULL", ensure_not_null)
                .replace("ENSURE", ensure)
        );
        let module = ParserDriver::parse(&source).value.expect("AST");
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        if allowed {
            assert!(
                report.can_publish_mir(),
                "{import}: {:?}",
                report.violations
            );
            for name in ["std.errors.ensure", "std.errors.ensure_not_null"] {
                let id = reml_api_ids::StdApiId::from_canonical_path(name);
                assert!(
                    report
                        .mir
                        .functions
                        .iter()
                        .flat_map(|function| &function.exprs)
                        .any(|expr| expr.std_api_id == Some(id)),
                    "{import}: {name}"
                );
            }
        } else {
            assert!(has_violation(&report, "language.scope.unresolved_ident"));
        }
    }
}

#[test]
fn ch1_let_audit_004_alias_import_only_protects_alias_name() {
    let module = ParserDriver::parse(
        r#"
module Spec.Syntax.LetVarAudit.Success.UseAliasShadowScope

use std.errors as Errors

fn main() -> int {
  let Option = 1
  Option
}
"#,
    )
    .value
    .expect("AST を取得できるはず");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !has_violation(&report, "language.use.rebinding_imported_name"),
        "alias import 単独では entry surface を暗黙展開しない必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_audit_005_rejects_rebinding_explicit_brace_import_name() {
    let module = ParserDriver::parse(
        r#"
module Spec.Syntax.LetVarAudit.Failure.UseBraceShadow

use std.errors.{ensure as Option}

fn main() -> int {
  let Option = 1
  Option
}
"#,
    )
    .value
    .expect("AST を取得できるはず");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.use.rebinding_imported_name"),
        "brace import の明示導入名は再束縛禁止の対象である必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_let_audit_006_rejects_rebinding_an_import_alias() {
    let module = ParserDriver::parse(
        r#"
module Spec.Syntax.LetVarAudit.Failure.UseAliasShadow

use std.errors.{ensure as check_guard}

fn main() -> int {
  let check_guard = 1
  check_guard
}
"#,
    )
    .value
    .expect("AST を取得できるはず");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "language.use.rebinding_imported_name"),
        "明示導入した別名の再束縛は拒否する必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_lit_202_parses_float_literal_forms() {
    let module =
        parse_example_module("spec/source/cases/core/literals/bnf-literal-float-forms.reml");
    let mut raws = Vec::new();
    for decl in &module.decls {
        if let DeclKind::Let { value, .. } = &decl.kind {
            if let ExprKind::Literal(literal) = &value.kind {
                if let LiteralKind::Float { raw } = &literal.value {
                    raws.push(raw.clone());
                }
            }
        }
    }
    assert!(
        raws.contains(&"3.141_592".to_string())
            && raws.contains(&"1.25e-3".to_string())
            && raws.contains(&"2E+2".to_string()),
        "expected float literals to be preserved, got {:?}",
        raws
    );
}

#[test]
fn ch1_if_001_accepts_rust_style_block_if_expr() {
    let module =
        parse_example_module("spec/values/cases/core/control_flow/bnf-ifexpr-rust-block-ok.reml");
    let compare_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "compare")
        .expect("compare function should exist");
    match &compare_fn.body.kind {
        ExprKind::Block { statements, .. } => {
            let has_if_expr = statements.iter().any(|stmt| match &stmt.kind {
                StmtKind::Expr { expr } => matches!(expr.kind, ExprKind::IfElse { .. }),
                _ => false,
            });
            assert!(
                has_if_expr,
                "compare の本体ブロックに IfElse 式が存在する必要があります"
            );
        }
        other => panic!("unexpected compare body: {other:?}"),
    }
}

#[test]
fn ch1_if_002_accepts_if_expr_without_else() {
    let module =
        parse_example_module("spec/values/cases/core/control_flow/bnf-ifexpr-else-omitted-ok.reml");
    let main_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("main function should exist");
    match &main_fn.body.kind {
        ExprKind::Block { statements, .. } => {
            let has_if_without_else = statements.iter().any(|stmt| match &stmt.kind {
                StmtKind::Expr { expr } => matches!(
                    expr.kind,
                    ExprKind::IfElse {
                        else_branch: None,
                        ..
                    }
                ),
                _ => false,
            });
            assert!(
                has_if_without_else,
                "else 省略の if 式がブロック内に存在する必要があります"
            );
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}

#[test]
fn ch1_if_003_reports_invalid_else_branch_for_block_style_if() {
    let input_path = repo_root()
        .join("spec/values/cases/core/control_flow/bnf-ifexpr-rust-block-else-branch-error.reml");
    let source = std::fs::read_to_string(&input_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", input_path.display()));
    let result = ParserDriver::parse(&source);
    let codes = result
        .diagnostics
        .iter()
        .filter_map(|diag| diag.code.as_deref())
        .collect::<Vec<_>>();
    assert!(
        codes.contains(&"parser.syntax.expected_tokens"),
        "expected parser.syntax.expected_tokens, got {:?}",
        codes
    );
}

#[test]
fn ch1_attr_102_prunes_cfg_unsatisfied_branch() {
    let input_path = repo_root()
        .join("spec/compile-time/cases/core/attributes/bnf-attr-cfg-missing-flag-error.reml");
    let source = std::fs::read_to_string(&input_path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", input_path.display()));
    let run_config = RunConfig::default()
        .insert_extension("cfg", serde_json::json!({"values": {"target": "cli"}}));
    let parser_options = ParserOptions::from_run_config(&run_config);
    let result =
        ParserDriver::parse_with_options_and_run_config(&source, parser_options, run_config);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let module = result.value.expect("cfg fixture should parse");
    assert!(module
        .functions
        .iter()
        .all(|function| function.name.name != "hidden"));
}

#[test]
fn ch2_op_401_reports_opbuilder_level_conflict() {
    let module = parse_example_module(
        "libraries/std/parse/tests/core/op_builder/core-opbuilder-level-conflict-error.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "parse.opbuilder.level_conflict"),
        "expected parse.opbuilder.level_conflict, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch2_stream_301_parses_streaming_example() {
    let module = parse_example_module(
        "libraries/std/parse/tests/core/streaming/core-parse-runstream-demandhint-ok.reml",
    );
    let digits = module
        .functions
        .iter()
        .find(|function| function.name.name == "digits")
        .expect("digits function should be parsed");
    let ret_type = digits
        .ret_type
        .as_ref()
        .expect("digits should retain an explicit return type");
    match &ret_type.kind {
        TypeKind::App { callee, args } => {
            assert_eq!(callee.name, "Parse::Parser");
            assert!(
                !args.is_empty(),
                "Parse::Parser should keep its payload type parameter"
            );
        }
        other => panic!("expected Parse::Parser return type, got {:?}", other),
    }
    let main_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("main function should exist");
    assert!(
        expr_contains_array(&main_fn.body),
        "stream chunks array literal should survive parsing"
    );
}

#[test]
fn ch1_match_002_accepts_tuple_literal_pattern() {
    let module = parse_example_module(
        "spec/values/cases/core/match_expr/bnf-matchexpr-tuple-alternate.reml",
    );
    let describe_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "describe")
        .expect("describe function should exist");
    let match_expr = match &describe_fn.body.kind {
        ExprKind::Block { statements, .. } => statements
            .iter()
            .find_map(|stmt| match &stmt.kind {
                StmtKind::Expr { expr } => Some(expr),
                _ => None,
            })
            .expect("match expression should exist in describe body"),
        other => panic!("expected describe body to be a block, got {:?}", other),
    };
    match &match_expr.kind {
        ExprKind::Match { arms, .. } => {
            let tuple_arm = arms
                .first()
                .expect("tuple match should contain at least one arm");
            match &tuple_arm.pattern.kind {
                PatternKind::Tuple { elements } => {
                    assert_eq!(
                        elements.len(),
                        2,
                        "tuple pattern should contain two elements"
                    );
                    match &elements[0].kind {
                        PatternKind::Literal(literal) => match &literal.value {
                            LiteralKind::Int { value, .. } => {
                                assert_eq!(*value, 0, "first element should be literal 0")
                            }
                            other => panic!("expected int literal in tuple pattern, got {other:?}"),
                        },
                        other => panic!("expected literal pattern, got {other:?}"),
                    }
                    match &elements[1].kind {
                        PatternKind::Var(ident) => assert_eq!(
                            ident.name, "y",
                            "second element should bind the `y` identifier"
                        ),
                        other => panic!("expected identifier binding, got {other:?}"),
                    }
                }
                other => panic!("expected tuple pattern, got {:?}", other),
            }
        }
        other => panic!("expected match expression, got {:?}", other),
    }
}

#[test]
fn match_rejects_bool_and_tuple_patterns_for_integer_targets() {
    for pattern in ["true", "(value, _)"] {
        let source = format!("fn main() -> int = match 42 with | {pattern} -> 1 | _ -> 0");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(!report.can_publish_mir());
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "{pattern}: {:?}",
            report.violations
        );
    }
}

#[test]
fn match_alternatives_require_the_same_bindings() {
    for (target, pattern, expected) in [
        (
            "2",
            "1 | 2 as whole",
            Some("pattern.alternative.binding_names"),
        ),
        ("2", "(1 | 2) as whole", None),
        (
            "(1, true)",
            "(item, _) | (_, item)",
            Some("pattern.alternative.binding_type"),
        ),
        ("(1, 2)", "(item, _) | (_, item) when item > 0", None),
    ] {
        let source = format!("fn main() -> int = match {target} with | {pattern} -> 42 | _ -> 0");
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            expected.is_none(),
            "{source}: {:?}",
            report.violations
        );
        if let Some(code) = expected {
            assert!(
                has_violation(&report, code),
                "{source}: {:?}",
                report.violations
            );
        }
    }
}

#[test]
fn ch1_match_003_accepts_guard_and_alias() {
    let module =
        parse_example_module("spec/values/cases/core/match_expr/bnf-matchexpr-when-guard-ok.reml");
    let describe_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "describe")
        .expect("describe function should be present");
    let match_expr = match &describe_fn.body.kind {
        ExprKind::Block { statements, .. } => statements
            .iter()
            .find_map(|stmt| match &stmt.kind {
                StmtKind::Expr { expr } => Some(expr),
                _ => None,
            })
            .expect("match expression should exist in describe body"),
        other => panic!("expected describe body to be a block, got {:?}", other),
    };
    match &match_expr.kind {
        ExprKind::Match { arms, .. } => {
            let guarded_arm = arms
                .first()
                .expect("match expression should contain at least one arm");
            assert!(
                guarded_arm.guard.is_some(),
                "match guard should be captured on the first arm"
            );
            let PatternKind::Binding { name, .. } = &guarded_arm.pattern.kind else {
                panic!("アームのパターンに別名を期待: {guarded_arm:?}");
            };
            assert_eq!(
                name.name, "large",
                "match arm alias should be parsed as `large`"
            );
        }
        other => panic!("expected match expression, got {:?}", other),
    }

    #[test]
    fn ch1_act_001_parses_partial_active_pattern_definition() {
        let module = parse_example_module(
            "spec/values/cases/core/active_patterns/bnf-activepattern-partial-ok.reml",
        );
        assert_eq!(
            module.active_patterns.len(),
            1,
            "expected one active pattern declaration"
        );
        let active = &module.active_patterns[0];
        assert!(active.is_partial, "active pattern should be partial");
        assert_eq!(active.name.name, "IsFoo");
        assert_eq!(active.params.len(), 1, "expected one parameter");

        let main_fn = module
            .functions
            .iter()
            .find(|function| function.name.name == "main")
            .expect("main function should exist");
        let match_expr = match &main_fn.body.kind {
            ExprKind::Block { statements, .. } => statements
                .iter()
                .find_map(|stmt| match &stmt.kind {
                    StmtKind::Expr { expr } => Some(expr),
                    _ => None,
                })
                .expect("match expression should be present"),
            other => panic!("expected block body, got {:?}", other),
        };
        match &match_expr.kind {
            ExprKind::Match { arms, .. } => {
                let first_arm = arms.first().expect("expected a match arm");
                match &first_arm.pattern.kind {
                    PatternKind::ActivePattern {
                        name,
                        is_partial,
                        argument,
                    } => {
                        assert_eq!(name.name, "IsFoo");
                        assert!(*is_partial, "match arm should treat pattern as partial");
                        assert!(
                            argument.is_some(),
                            "active pattern application should capture the argument"
                        );
                    }
                    other => panic!("expected active pattern application, got {:?}", other),
                }
            }
            other => panic!("expected match expression, got {:?}", other),
        }
    }

    #[test]
    fn match_guard_accepts_alias_before_guard() {
        let source = r#"
module Spec.Language.Chapter1.ActivePatterns.AliasOrder

fn demo(n: int) -> int = {
  match n with
  | _ as value when value > 0 -> value
  | _ -> 0
}
"#;
        let result = ParserDriver::parse(source);
        assert!(
            result.diagnostics.is_empty(),
            "expected parser diagnostics to be empty, got {:?}",
            result
                .diagnostics
                .iter()
                .map(|diag| diag.code.clone())
                .collect::<Vec<_>>()
        );
        let module = result.value.expect("module should parse");
        let demo_fn = module
            .functions
            .iter()
            .find(|function| function.name.name == "demo")
            .expect("demo function should exist");
        let match_expr = match &demo_fn.body.kind {
            ExprKind::Block { statements, .. } => statements
                .iter()
                .find_map(|stmt| match &stmt.kind {
                    StmtKind::Expr { expr } => Some(expr),
                    _ => None,
                })
                .expect("match expression should be present"),
            other => panic!("expected block body, got {:?}", other),
        };
        match &match_expr.kind {
            ExprKind::Match { arms, .. } => {
                let first_arm = arms.first().expect("expected a match arm");
                let alias = first_arm
                    .alias
                    .as_ref()
                    .map(|ident| ident.name.as_str())
                    .unwrap_or("missing");
                assert_eq!(
                    alias, "value",
                    "alias should be parsed from alias-first form"
                );
                assert!(
                    first_arm.guard.is_some(),
                    "guard should be preserved after alias"
                );
            }
            other => panic!("expected match expression, got {:?}", other),
        }
    }
}

#[test]
fn match_guard_requires_when_after_compatibility_window() {
    let source = r#"
module Spec.Language.Chapter1.ActivePatterns.IfGuard

fn demo(n: int) -> int = {
  match n with
  | _ if n > 0 -> n
  | _ -> 0
}
"#;
    let rejected = ParserDriver::parse(source);
    assert!(
        rejected.diagnostics.iter().any(|diagnostic| {
            diagnostic.code.as_deref() == Some("parser.syntax.expected_tokens")
        }),
        "{:?}",
        rejected.diagnostics
    );

    let accepted = ParserDriver::parse(&source.replace("if n > 0", "when n > 0"));
    assert!(accepted.value.is_some(), "{:?}", accepted.diagnostics);
    assert!(
        accepted.diagnostics.is_empty(),
        "{:?}",
        accepted.diagnostics
    );
}

#[test]
fn ch1_act_003_reports_return_contract_violation_from_typeck() {
    let module = parse_example_module(
        "spec/values/cases/core/active_patterns/bnf-activepattern-return-contract-error.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.active.return_contract_invalid"),
        "expected pattern.active.return_contract_invalid, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn active_pattern_perform_in_pure_context_reports_violation() {
    let source = r#"
module Spec.Language.Chapter1.ActivePatterns.PureEffect

use std.errors

@pure
pattern (|Logger|_|)(n: int) = perform Console("ping")

fn main() -> int = {
  match 1 with
  | (|Logger|_|) v -> v
  | _ -> 0
}
"#;
    let result = ParserDriver::parse(source);
    let module = result.value.expect("module should parse");
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = TypecheckDriver::infer_module(Some(&module), &config);
    assert!(
        has_violation(&report, "pattern.active.effect_violation"),
        "expected pattern.active.effect_violation, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn active_pattern_name_conflicts_with_function_symbol() {
    let source = r#"
module Spec.Language.Chapter1.ActivePatterns.NameConflict

pattern (|Demo|)(n: int) = n

fn Demo(n: int) -> int = n
"#;
    let module = ParserDriver::parse(source)
        .value
        .expect("module should parse");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.active.name_conflict"),
        "expected pattern.active.name_conflict, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn match_with_partial_active_pattern_requires_fallback() {
    let source = r#"
module Spec.Language.Chapter1.ActivePatterns.Exhaustiveness

use std.errors

pattern (|IsFoo|_|)(s: String) = if s == "foo" then Some(()) else None

fn main() -> int = {
  match "foo" with
  | (|IsFoo|_|) () -> 1
}
"#;
    let result = ParserDriver::parse(source);
    let module = result.value.expect("module should parse");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.exhaustiveness.missing"),
        "expected pattern.exhaustiveness.missing, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn typed_active_pattern_carries_miss_path_flag() {
    let module = parse_example_module(
        "spec/values/cases/core/active_patterns/bnf-activepattern-partial-ok.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    let partial = report
        .typed_module
        .active_patterns
        .iter()
        .find(|pattern| pattern.name == "IsFoo")
        .expect("partial active pattern should be present");
    assert!(
        partial.has_miss_path,
        "partial active pattern should require miss path (None -> next arm)"
    );

    let total_source = r#"
module Spec.Language.Chapter1.ActivePatterns.TotalCoverage

use std.errors

pattern (|Total|)(n: int) = n

fn main() -> int = {
  match 1 with
  | (|Total|) v -> v
}
"#;
    let total_module = ParserDriver::parse(total_source)
        .value
        .expect("total active pattern module should parse");
    let total_report =
        TypecheckDriver::infer_module(Some(&total_module), &TypecheckConfig::default());
    let total = total_report
        .typed_module
        .active_patterns
        .iter()
        .find(|pattern| pattern.name == "Total")
        .expect("total active pattern should be present");
    assert!(
        !total.has_miss_path,
        "total active pattern should not have a miss path"
    );
}

#[test]
fn active_pattern_with_guard_does_not_trigger_unreachable() {
    let source = r#"
module Spec.Language.Chapter1.ActivePatterns.GuardedTotal

use std.errors

pattern (|Always|)(n: int) = n

fn eval(n: int) -> int = {
  match n with
  | (|Always|) v when v > 0 -> v
  | (|Always|) v -> v + 1
}
"#;
    let module = ParserDriver::parse(source)
        .value
        .expect("guarded active pattern module should parse");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !has_violation(&report, "pattern.unreachable_arm"),
        "guarded total active pattern should not make following arms unreachable"
    );
}

#[test]
fn ch1_match_014_reports_binding_duplicate_name() {
    let module =
        parse_example_module("spec/values/cases/core/match_expr/bnf-match-binding-duplicate.reml");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    let codes = report.violations.iter().map(|v| v.code).collect::<Vec<_>>();
    assert!(
        has_violation(&report, "pattern.binding.duplicate_name"),
        "expected pattern.binding.duplicate_name, got {:?}",
        codes
    );
}

#[test]
fn ch1_match_016_reports_regex_unsupported_target() {
    let module = parse_example_module(
        "spec/values/cases/core/match_expr/bnf-match-regex-unsupported-target.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    let codes = report.violations.iter().map(|v| v.code).collect::<Vec<_>>();
    assert!(
        has_violation(&report, "pattern.regex.unsupported_target"),
        "expected pattern.regex.unsupported_target, got {:?}",
        codes
    );
}

#[test]
fn ch1_match_008_reports_unreachable_or_arm_after_wildcard() {
    let module = parse_example_module(
        "spec/values/cases/core/match_expr/bnf-match-or-pattern-unreachable.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.unreachable_arm"),
        "expected pattern.unreachable_arm for trailing or-pattern arm"
    );
}

#[test]
fn ch1_match_009_accepts_slice_head_tail() {
    let module =
        parse_example_module("spec/values/cases/core/match_expr/bnf-match-slice-head-tail-ok.reml");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "expected no diagnostics, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_match_010_reports_slice_multiple_rest() {
    let module = parse_example_module(
        "spec/values/cases/core/match_expr/bnf-match-slice-multiple-rest.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.slice.multiple_rest"),
        "expected pattern.slice.multiple_rest, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_match_011_accepts_range_inclusive() {
    let module =
        parse_example_module("spec/values/cases/core/match_expr/bnf-match-range-inclusive-ok.reml");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "expected no diagnostics, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_match_012_reports_range_bound_inverted() {
    let module = parse_example_module(
        "spec/values/cases/core/match_expr/bnf-match-range-bound-inverted.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.range.bound_inverted"),
        "expected pattern.range.bound_inverted, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_match_013_accepts_binding_alias() {
    let module =
        parse_example_module("spec/values/cases/core/match_expr/bnf-match-binding-as-ok.reml");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "expected no diagnostics, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_match_017_accepts_active_pattern_or_combination() {
    let module =
        parse_example_module("spec/values/cases/core/match_expr/bnf-match-active-or-combined.reml");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "expected no diagnostics, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn match_reports_unreachable_arm_after_wildcard() {
    let source = r#"
module Spec.Language.Chapter1.ActivePatterns.Unreachable

fn demo(n: int) -> int = {
  match n with
  | _ -> 0
  | 1 -> 1
}
"#;
    let result = ParserDriver::parse(source);
    let module = result.value.expect("module should parse");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.unreachable_arm"),
        "expected pattern.unreachable_arm, got {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_effects_201_parses_handle_expr_perform_counter() {
    let module = parse_example_module(
        "spec/control/cases/core/effect_handlers/bnf-handleexpr-perform-counter.reml",
    );
    let sum_pair = module
        .functions
        .iter()
        .find(|function| function.name.name == "sum_pair")
        .expect("sum_pair function should exist");
    let statements = match &sum_pair.body.kind {
        ExprKind::Block { statements, .. } => statements,
        other => panic!("sum_pair body should be a block, got {:?}", other),
    };
    let perform_units: Vec<String> = statements
        .iter()
        .filter_map(|stmt| match &stmt.kind {
            StmtKind::Decl { decl } => match &decl.kind {
                DeclKind::Let { value, .. } => match &value.kind {
                    ExprKind::PerformCall { call } => match &call.argument.kind {
                        ExprKind::Literal(literal) => match literal.value {
                            LiteralKind::Unit => Some(call.effect.name.clone()),
                            ref other => {
                                panic!("perform argument should be unit literal, got {:?}", other)
                            }
                        },
                        other => panic!(
                            "perform argument should remain a literal expression, got {:?}",
                            other
                        ),
                    },
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        perform_units.len(),
        2,
        "two perform calls should be captured in sum_pair"
    );
    assert!(
        perform_units.iter().all(|effect| effect == "Counter::next"),
        "perform targets should resolve to Counter::next: {:?}",
        perform_units
    );

    let main_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("main function should exist");
    let handle_present = match &main_fn.body.kind {
        ExprKind::Block { statements, .. } => statements.iter().any(|stmt| match &stmt.kind {
            StmtKind::Expr { expr } => matches!(expr.kind, ExprKind::Handle { .. }),
            _ => false,
        }),
        other => panic!("main body should be a block, got {:?}", other),
    };
    assert!(
        handle_present,
        "handle expression should survive parsing inside fn main"
    );
}

#[test]
fn ch1_effects_missing_with_reports_single_diagnostic() {
    let source_path = common::repo_root()
        .join("spec/control/cases/core/effect_handlers/bnf-handleexpr-missing-with.reml");
    let source =
        std::fs::read_to_string(&source_path).expect("failed to read missing_with scenario");
    let result = ParserDriver::parse(&source);
    let missing_with_count = result
        .diagnostics
        .iter()
        .filter(|diag| diag_has_code(diag, "effects.handler.missing_with"))
        .count();
    assert_eq!(
        missing_with_count, 1,
        "missing-with scenario should emit exactly one parser diagnostic"
    );
}

#[test]
fn ch1_inf_601_accepts_fn_lambda_in_let_binding() {
    let module = parse_example_module(
        "spec/values/cases/core/type_inference/bnf-inference-let-generalization-ok.reml",
    );
    let main_fn = module
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("main function should exist");
    let statements = match &main_fn.body.kind {
        ExprKind::Block { statements, .. } => statements,
        other => panic!("main body should be a block, got {:?}", other),
    };
    let lambda_expr = statements.iter().find_map(|stmt| match &stmt.kind {
        StmtKind::Decl { decl } => match &decl.kind {
            DeclKind::Let { pattern, value, .. } => match &pattern.kind {
                PatternKind::Var(ident) if ident.name == "id" => Some(value),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    });
    match lambda_expr.and_then(|expr| match &expr.kind {
        ExprKind::Lambda { .. } => Some(()),
        _ => None,
    }) {
        Some(()) => {}
        None => panic!("expected let id = fn (...) = ... to be parsed as a lambda expression"),
    }
}

#[test]
fn ch1_trait_decl_handles_generics_and_where_clause() {
    let module = parse_example_module(
        "spec/values/cases/core/trait_impl/bnf-traitdecl-default-where-ok.reml",
    );
    let trait_decl = module
        .decls
        .iter()
        .find_map(|decl| match &decl.kind {
            DeclKind::Trait(trait_decl) => Some(trait_decl),
            _ => None,
        })
        .expect("trait declaration should be parsed");
    assert_eq!(trait_decl.name.name, "Show");
    assert_eq!(trait_decl.generics.len(), 1);
    assert_eq!(
        trait_decl.where_clause.len(),
        1,
        "expected trait where clause to be collected"
    );
    assert_eq!(
        trait_decl.items.len(),
        2,
        "two trait methods should be recorded"
    );
    let first_item = &trait_decl.items[0];
    match &first_item.kind {
        TraitItemKind::Function {
            signature,
            default_body,
        } => {
            assert_eq!(signature.name.name, "show");
            assert!(
                default_body.is_none(),
                "trait method without body should not synthesize a block"
            );
        }
        other => panic!("expected function trait item, got {:?}", other),
    }
    let second_item = &trait_decl.items[1];
    match &second_item.kind {
        TraitItemKind::Function {
            signature,
            default_body,
        } => {
            assert_eq!(signature.name.name, "show_with_label");
            assert!(
                matches!(
                    default_body.as_ref().map(|expr| &expr.kind),
                    Some(ExprKind::Block { .. })
                ),
                "default implementation should be parsed as a block expression"
            );
        }
        other => panic!("expected function trait item, got {:?}", other),
    }
}

#[test]
fn ch1_impl_decl_supports_trait_impl_items() {
    let module =
        parse_example_module("spec/values/cases/core/trait_impl/bnf-impldecl-duplicate-error.reml");
    let impls = module
        .decls
        .iter()
        .filter_map(|decl| match &decl.kind {
            DeclKind::Impl(impl_decl) => Some(impl_decl),
            _ => None,
        })
        .collect::<Vec<&ImplDecl>>();
    assert_eq!(impls.len(), 2, "duplicate impls should both be parsed");
    let trait_impl = impls
        .iter()
        .find(|impl_decl| impl_decl.trait_ref.is_some())
        .expect("trait impl should exist in duplicate scenario");
    let trait_ref = trait_impl
        .trait_ref
        .as_ref()
        .expect("trait reference should be recorded");
    assert_eq!(trait_ref.name.name, "MiniDisplay");
    assert_eq!(
        trait_impl.items.len(),
        1,
        "impl block should retain the render method"
    );
    match &trait_impl.items[0] {
        ImplItem::Function(function) => assert_eq!(function.name.name, "render"),
        other => panic!("expected function impl item, got {:?}", other),
    }
}

fn expr_contains_array(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Literal(literal) => match &literal.value {
            LiteralKind::Array { .. } => true,
            LiteralKind::Tuple { elements } => elements.iter().any(expr_contains_array),
            LiteralKind::Record { fields, .. } => {
                fields.iter().any(|field| expr_contains_array(&field.value))
            }
            _ => false,
        },
        ExprKind::FixityLiteral(_)
        | ExprKind::Identifier(_)
        | ExprKind::ModulePath(_)
        | ExprKind::TypeSelection { .. }
        | ExprKind::WitnessSelection { .. }
        | ExprKind::Continue => false,
        ExprKind::InterpolatedString { segments, .. } => {
            segments.iter().any(|segment| match segment {
                reml_frontend::parser::ast::InterpolatedStringSegment::Text { .. } => false,
                reml_frontend::parser::ast::InterpolatedStringSegment::Expr { expr } => {
                    expr_contains_array(expr)
                }
            })
        }
        ExprKind::Call { callee, args } => {
            expr_contains_array(callee) || args.iter().any(expr_contains_array)
        }
        ExprKind::PerformCall { call } => expr_contains_array(&call.argument),
        ExprKind::Resume { value } => expr_contains_array(value),
        ExprKind::Pipe { left, right, .. } | ExprKind::Binary { left, right, .. } => {
            expr_contains_array(left) || expr_contains_array(right)
        }
        ExprKind::Unary { expr: inner, .. } => expr_contains_array(inner),
        ExprKind::AsCast { expr: inner, .. } => expr_contains_array(inner),
        ExprKind::Rec { expr: inner } => expr_contains_array(inner),
        ExprKind::RecordUpdate { target, fields } => {
            expr_contains_array(target)
                || fields.iter().any(|field| expr_contains_array(&field.value))
        }
        ExprKind::FieldAccess { target, .. } | ExprKind::TupleAccess { target, .. } => {
            expr_contains_array(target)
        }
        ExprKind::Index { target, index } => {
            expr_contains_array(target) || expr_contains_array(index)
        }
        ExprKind::Propagate { expr: inner, .. }
        | ExprKind::Loop { body: inner }
        | ExprKind::Unsafe { body: inner }
        | ExprKind::Defer { body: inner } => expr_contains_array(inner),
        ExprKind::Handle { handle } => expr_contains_array(&handle.target),
        ExprKind::EffectBlock { body, .. } => expr_contains_array(body),
        ExprKind::Yield { expr: inner }
        | ExprKind::Spawn { expr: inner }
        | ExprKind::Join { expr: inner } => expr_contains_array(inner),
        ExprKind::Lambda { body, .. } => expr_contains_array(body),
        ExprKind::Scope { body, .. } => expr_contains_array(body),
        ExprKind::Race { arms } => arms.iter().any(|arm| {
            expr_contains_array(&arm.work) || arm.body.as_ref().is_some_and(expr_contains_array)
        }),
        ExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_contains_array(condition)
                || expr_contains_array(then_branch)
                || else_branch
                    .as_ref()
                    .is_some_and(|branch| expr_contains_array(branch))
        }
        ExprKind::Match { target, arms } => {
            expr_contains_array(target) || arms.iter().any(|arm| expr_contains_array(&arm.body))
        }
        ExprKind::While {
            condition, body, ..
        } => expr_contains_array(condition) || expr_contains_array(body),
        ExprKind::For { start, end, .. } => expr_contains_array(start) || expr_contains_array(end),
        ExprKind::Block {
            statements, defers, ..
        } => statements.iter().any(stmt_contains_array) || defers.iter().any(expr_contains_array),
        ExprKind::Return { value } => value.as_ref().is_some_and(|expr| expr_contains_array(expr)),
        ExprKind::Assign { target, value } => {
            expr_contains_array(target) || expr_contains_array(value)
        }
        ExprKind::Break { value } => value.as_ref().is_some_and(|expr| expr_contains_array(expr)),
        ExprKind::Asm(_) | ExprKind::Asm(_) | ExprKind::LlvmIr(_) => false,
    }
}

fn has_violation(report: &TypecheckReport, code: &str) -> bool {
    report
        .violations
        .iter()
        .any(|violation| violation.code == code)
}

fn diag_has_code(diag: &FrontendDiagnostic, code: &str) -> bool {
    diag.code.as_deref() == Some(code) || diag.codes.iter().any(|existing| existing == code)
}

fn dummy_span() -> Span {
    Span::default()
}

fn make_ident(name: &str) -> Ident {
    Ident {
        name: name.to_string(),
        span: dummy_span(),
    }
}

fn make_pattern(name: &str) -> Pattern {
    Pattern {
        kind: PatternKind::Var(make_ident(name)),
        span: dummy_span(),
    }
}

fn make_let_decl(name: &str, value: Expr) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        kind: DeclKind::Let {
            comptime: false,
            pattern: make_pattern(name),
            value,
            type_annotation: None,
        },
        span: dummy_span(),
    }
}

fn make_var_decl(name: &str, value: Expr) -> Decl {
    Decl {
        attrs: Vec::new(),
        visibility: Visibility::Private,
        kind: DeclKind::Var {
            pattern: make_pattern(name),
            value,
            type_annotation: None,
        },
        span: dummy_span(),
    }
}

fn stmt_from_decl(decl: Decl) -> Stmt {
    Stmt {
        terminated_with_semicolon: false,
        kind: StmtKind::Decl {
            decl: Box::new(decl),
        },
        span: dummy_span(),
    }
}

fn stmt_expr(expr: Expr) -> Stmt {
    Stmt {
        terminated_with_semicolon: false,
        kind: StmtKind::Expr {
            expr: Box::new(expr),
        },
        span: dummy_span(),
    }
}

fn make_lambda(param: &str, body: Expr) -> Expr {
    let param = Param {
        external_label: None,
        pattern: make_pattern(param),
        type_annotation: None,
        default: None,
        span: dummy_span(),
    };
    Expr {
        span: dummy_span(),
        kind: ExprKind::Lambda {
            params: vec![param],
            ret_type: None,
            body: Box::new(body),
            arrow: false,
        },
    }
}

fn make_perform(effect: &str, argument: Expr) -> Expr {
    Expr {
        span: dummy_span(),
        kind: ExprKind::PerformCall {
            call: EffectCall {
                effect: make_ident(effect),
                argument: Box::new(argument),
            },
        },
    }
}

fn literal_int(value: i64) -> Expr {
    Expr::int(value, value.to_string(), dummy_span())
}

fn ident_expr(name: &str) -> Expr {
    Expr::identifier(make_ident(name))
}

fn block_expr(statements: Vec<Stmt>) -> Expr {
    Expr::block(statements, dummy_span())
}

fn build_function(body: Expr, attrs: Vec<Attribute>) -> Function {
    Function {
        name: make_ident("sample"),
        qualified_name: None,
        visibility: Visibility::Private,
        generics: Vec::new(),
        params: Vec::new(),
        body,
        ret_type: None,
        where_clause: Vec::new(),
        effect: None,
        is_unsafe: false,
        is_prop: false,
        span: dummy_span(),
        attrs,
    }
}

fn run_typecheck(function: Function) -> TypecheckReport {
    run_typecheck_with_config(function, &TypecheckConfig::default())
}

fn run_typecheck_with_config(function: Function, config: &TypecheckConfig) -> TypecheckReport {
    let module = Module {
        inserted_delimiters: Vec::new(),
        cfg_exclusions: Vec::new(),
        header: None,
        uses: Vec::new(),
        effects: Vec::new(),
        active_patterns: Vec::new(),
        functions: vec![function],
        decls: Vec::new(),
        exprs: Vec::new(),
    };
    TypecheckDriver::infer_module(Some(&module), config)
}

#[test]
fn ch1_inf_601_typecheck_runs_without_ast_abort() {
    let id_lambda = make_lambda("x", ident_expr("x"));
    let id_decl = stmt_from_decl(make_let_decl("id", id_lambda));
    let first_decl = stmt_from_decl(make_let_decl("first", ident_expr("id")));
    let statements = vec![id_decl, first_decl, stmt_expr(ident_expr("first"))];
    let body = block_expr(statements);
    let report = run_typecheck(build_function(body, Vec::new()));
    assert!(
        !has_violation(&report, "typeck.aborted.ast_unavailable"),
        "typeck.aborted.ast_unavailable should not appear for CH1-INF-601"
    );
    assert!(
        !report.functions.is_empty(),
        "typed functions should be recorded when type inference succeeds"
    );
}

#[test]
fn ch1_inf_602_allows_monomorphic_var_literal() {
    let cell_decl = stmt_from_decl(make_var_decl("cell", literal_int(0)));
    let statements = vec![cell_decl];
    let body = block_expr(statements);
    let report = run_typecheck(build_function(body, Vec::new()));
    assert!(
        !has_violation(&report, "language.inference.value_restriction"),
        "単相の var 初期化子は value restriction で拒否しない必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_inf_602_audit_var_sample_stays_accepting() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/success/var_reassign.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !has_violation(&report, "language.inference.value_restriction"),
        "監査用 var サンプルは推論付きでも通る必要があります: {:?}",
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_inf_603_accepts_pattern_destructure_audit_sample() {
    let module = parse_example_module(
        "tests/conformance/documents/spec/1-1-syntax/let-var-audit/success/pattern_destructure.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report.violations.is_empty(),
        "pattern destructure audit sample should typecheck cleanly: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn ch1_eff_701_reports_purity_violation() {
    let perform = stmt_expr(make_perform("Console::log", literal_int(1)));
    let body = block_expr(vec![perform]);
    let attrs = vec![Attribute {
        name: make_ident("pure"),
        args: Vec::new(),
        span: dummy_span(),
    }];
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = run_typecheck_with_config(build_function(body, attrs), &config);
    assert!(
        has_violation(&report, "effects.purity.violated"),
        "pure functions performing effects must emit purity violations"
    );
}

#[test]
fn assignment_effect_depends_on_whether_the_binding_can_be_observed_outside() {
    for (source, expected_mut, expected_purity_violation) in [
        (
            "@pure\nfn main() -> int { var x = 1; x =  40; x + 2 }",
            false,
            false,
        ),
        (
            "@pure\nfn main() -> int { var x = 1; let _ = { x = 40 }; x + 2 }",
            false,
            false,
        ),
        (
            "fn update() -> int { var x = 1; x =  40; x + 2 }\n@pure\nfn main() -> int = update()",
            false,
            false,
        ),
        (
            "fn main() -> int { var x = 1; x =  40; x + 2 }",
            false,
            false,
        ),
        (
            "@pure\nfn main() -> int { let _ = x => { var y = x; y =  40; y }; 42 }",
            false,
            false,
        ),
        (
            "@pure\nfn main() -> int { var x = 1; defer { x = 40 }; 42 }",
            false,
            false,
        ),
        (
            "var x = 1\n@pure\nfn main() -> int { let _ = { var x = 2; x = 3 }; x = 42; x }",
            true,
            true,
        ),
        (
            "var x = 1\n@pure\nfn main() -> int { var x = 2; x = 42; x }",
            false,
            false,
        ),
        (
            "@pure\nfn main() -> fn() -> int { var x = 1; x = 42; () => x }",
            false,
            false,
        ),
        (
            "@pure\nfn main() -> fn() -> int { var x = 1; x = 42; () => { x = 40; x } }",
            true,
            true,
        ),
        (
            "@pure\nfn main() -> int { var x = 1; x = 42; let _ = unsafe { std.interop.c.raw.addr_of(x) }; x }",
            true,
            true,
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert_eq!(
            has_violation(&report, "effects.purity.violated"),
            expected_purity_violation,
            "{source}: {:?}",
            report.violations
        );
        let main = report
            .typed_module
            .functions
            .iter()
            .find(|function| function.name == "main")
            .unwrap();
        assert_eq!(
            main.effects.iter().any(|effect| effect == "write"),
            expected_mut,
            "{source}"
        );
        if !expected_purity_violation {
            assert!(report.can_publish_mir(), "{source}: {:?}", report.violations);
        }
    }
}

#[test]
fn mutable_buffer_operations_contribute_their_stdlib_effect() {
    for signature in [
        "fn update(values: &write Buffer<int>) -> Unit = Work.push(values, 40)",
        "fn update(values: &write Buffer<int>) -> Unit { values[0] = 40; () }",
    ] {
        let source = format!("use std.collections.buffer as Work\n@pure\n{signature}\n");
        let parsed = ParserDriver::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        assert!(
            has_violation(&report, "effects.purity.violated"),
            "{signature}: {:?}",
            report.violations
        );
        assert!(
            report.typed_module.functions[0]
                .effects
                .iter()
                .any(|effect| effect == "write"),
            "{signature}"
        );
    }
}

#[test]
fn ch1_fn_103_reports_return_mismatch_before_condition_error() {
    let module = parse_example_module(
        "spec/values/cases/core/type_inference/bnf-fndecl-return-inference-error.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    let first_code = report
        .violations
        .first()
        .map(|violation| violation.code)
        .expect("戻り値型診断が最初に出力されるはずです");
    assert_eq!(
        first_code, "language.inference.return_conflict",
        "戻り値型診断が先頭に並ぶ必要があります"
    );
    if let Some(index) = report
        .violations
        .iter()
        .position(|violation| violation.code == "E7006")
    {
        assert!(
            index > 0,
            "Bool 条件診断は戻り値型診断より前へ出るべきではありません"
        );
    }
}

#[test]
fn ch1_impl_302_reports_duplicate_impl_violation() {
    let module =
        parse_example_module("spec/values/cases/core/trait_impl/bnf-impldecl-duplicate-error.reml");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    let has_duplicate = report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.duplicate");
    assert!(
        has_duplicate,
        "duplicate impl scenario should emit typeclass.impl.duplicate diagnostic"
    );
}

#[test]
fn ch2_parse_201_reports_parse_recover_branch() {
    let module = parse_example_module(
        "libraries/std/parse/tests/core/parser_core/core-parse-recover-diagnostic.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "parse.recover.branch"),
        "Parse.run_with_recovery scenario should emit parse.recover.branch diagnostic"
    );
}

#[test]
fn ch3_runtime_601_reports_runtime_bridge_stage_mismatch() {
    let module = parse_example_module(
        "tests/examples/practical/std_system_runtime/capability/stage_mismatch_regression.reml",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "runtime.bridge.stage_mismatch"),
        "RuntimeBridge.verify_stage mismatch should emit runtime.bridge.stage_mismatch diagnostic"
    );
}

fn stmt_contains_array(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Decl { decl } => decl_contains_array(decl),
        StmtKind::Expr { expr } | StmtKind::Defer { expr } => expr_contains_array(expr),
        StmtKind::Expect { condition } | StmtKind::Require { condition } => {
            expr_contains_array(condition)
        }
        StmtKind::Assign { target, value } => {
            expr_contains_array(target) || expr_contains_array(value)
        }
    }
}

fn decl_contains_array(decl: &Decl) -> bool {
    match &decl.kind {
        DeclKind::Let { value, .. } | DeclKind::Var { value, .. } => expr_contains_array(value),
        _ => false,
    }
}

#[test]
fn effect_limit_diagnostic_points_to_each_invocation_and_the_annotation() {
    let cases = [
        (
            "fn main() -> Unit !{} { let _ = println(\"first\"); let _ = println(\"second\"); () }",
            "!{}",
            "println(\"first\")",
            Some("println(\"second\")"),
            &["io"][..],
            &["io"][..],
        ),
        (
            "fn work() -> Unit { let _ = println(\"start\"); assert(true) }\nfn main() -> Unit !{io} = work()",
            "!{io}",
            "work()",
            None,
            &["io", "panic"][..],
            &["panic"][..],
        ),
        (
            "fn make() -> fn(int) -> int !{} = value => { let _ = println(\"called\"); value }\nfn main() -> int !{} = make()(42)",
            "!{}",
            "make()(42)",
            None,
            &["io"][..],
            &["io"][..],
        ),
        (
            "fn main() -> int !{} { let callback = value => { let _ = println(\"called\"); value }; let _ = callback(1); callback(42) }",
            "!{}",
            "callback(1)",
            Some("callback(42)"),
            &["io"][..],
            &["io"][..],
        ),
    ];
    for (source, annotation, first, second, required, excess) in cases {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        let (diagnostic, remaining) = report.violations.split_first().unwrap();
        assert!(remaining.is_empty(), "{source}: {:?}", report.violations);
        assert_eq!(diagnostic.code, "effects.contract.mismatch", "{source}");
        let source_text =
            |span: reml_frontend::Span| &source[span.start as usize..span.end as usize];
        assert_eq!(source_text(diagnostic.span.unwrap()), first, "{source}");
        let declaration = &diagnostic.notes[0];
        assert_eq!(
            source_text(declaration.span.unwrap()),
            annotation,
            "{source}"
        );
        let (_, limit) = declaration.diagnostic_extension.as_ref().unwrap();
        assert_eq!(
            limit["sites"][0]["required"],
            serde_json::json!(required),
            "{source}"
        );
        assert_eq!(
            limit["sites"][0]["excess"],
            serde_json::json!(excess),
            "{source}"
        );
        assert_eq!(
            limit["sites"].as_array().unwrap().len(),
            1 + usize::from(second.is_some()),
            "{source}",
        );
        if let Some(second) = second {
            assert_eq!(
                source_text(diagnostic.notes[1].span.unwrap()),
                second,
                "{source}"
            );
        }
    }
}
