use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn result_context_reaches_generic_named_operands() {
    let declarations = r#"
type Msg = Fewer | More
type Other = Quit | Stay
type View<M> = { action: Option<M>, enabled: bool }
fn button<M>(on_press: M, enabled: bool = true) -> View<M> =
  { action: Some(on_press), enabled }
"#;
    let source = format!(
        "{declarations}
fn view(n: int) -> List<View<Msg>> = [
  button(on_press: .Fewer, enabled: n > 1),
  when n < 4 then button(on_press: .More),
]
fn other() -> View<Other> = button(on_press: .Quit)"
    );
    let report = check(&source);
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for wrong in [".Quit", "Other.Quit", "false"] {
        assert!(!check(&source.replace(".More", wrong)).violations.is_empty());
    }
    let partial = check(&format!(
        "{source}\nfn update(n: int, msg: Msg) -> int = match msg with | .More -> n + 1"
    ));
    assert!(
        partial
            .violations
            .iter()
            .any(|v| v.code == "pattern.exhaustiveness.missing"),
        "{:?}",
        partial.violations
    );
    for bad_call in [
        "button(on_press: .More, on_press: .Fewer)",
        "button(on_press: .More, unknown: true)",
    ] {
        assert!(!check(&source.replace("button(on_press: .More)", bad_call))
            .violations
            .is_empty());
    }
    let unknown = check(&format!("{declarations}\nfn f() = button(on_press: .More)"));
    assert!(unknown
        .violations
        .iter()
        .any(|v| v.code == "type.constructor.context_required"));
}

#[test]
fn contextual_items_and_nested_lists() {
    for source in [
        include_str!("../../../tests/conformance/documents/spec/1-1-syntax/list_items.reml"),
        "fn rows(xs: List<int>) -> List<List<int>> = [for x in xs -> [when true then x]]",
        "fn f() -> List<int> = [when false then 1]",
        "fn f() -> List<int> = [when true then for (x, y) in [(1, 2)] -> x + y]",
        "fn f() -> List<int> = [for x in [1,2] -> match x with | n when n > 0 -> n | _ -> 0]",
        "fn f() -> List<()> = [if false then (), for x in [1,2] do ()]",
        "fn f() -> List<int> = [for x in [1,2] -> { if x == 1 then continue\n x }]",
        "fn f() -> List<int> = [for x in [1,2] -> { if x == 1 then break\n x }]",
    ] {
        let report = check(source);
        assert!(
            report.violations.is_empty(),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn typecheck_even_when_no_items_are_emitted() {
    for (source, code) in [
        ("fn f() -> int[1] = [when true then 1]", "type.mismatch"),
        (
            "fn f() -> List<int> = [when false then true]",
            "type.mismatch",
        ),
        ("fn f() -> List<int> = [for x in [1] do x]", "type.mismatch"),
        (
            "fn f() -> List<int> = [for x in [1] -> x, x]",
            "language.scope.unresolved_ident",
        ),
        (
            "@pure fn f() -> List<int> = [when false then { let _ = println(\"x\")\n 1 }]",
            "effects.purity.violated",
        ),
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|v| v.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
    assert!(!check("fn f() -> List<int> = [when 1 then 2]")
        .violations
        .is_empty());
}

#[test]
fn generation_is_limited_to_list_items() {
    for source in [
        "fn f() = when true then 1",
        "fn f() = [when true then 1, *]",
        "fn f() = [for x in [1] -> x, *]",
        "fn f() = [when true then ]",
        "fn f() = [for x in [1] -> ]",
    ] {
        assert!(
            !ParserDriver::parse(source).diagnostics.is_empty(),
            "{source}"
        );
    }
}

#[test]
fn formatting_preserves_iteration_bindings() {
    use reml_fmt::format_document;
    let result = format_document("fn f(xs: List<int>) = [for x in xs->when x>0 then x+1]\n");
    assert!(result.semantic_preserved, "{}", result.formatted);
    assert!(result.formatted.contains("xs -> when x > 0 then x + 1"));
    assert_eq!(
        format_document(&result.formatted).formatted,
        result.formatted
    );
}

#[test]
fn variant_name_warning_only_for_nullary_bindings() {
    let source = "type Msg = Fewer | More(int)\nfn f(x: Msg) = match x with | Fewer -> 0";
    let report = check(source);
    let warning = report
        .violations
        .iter()
        .find(|v| v.code == "pattern.binding.variant_name")
        .expect("束縛名への警告");
    assert!(warning.message.contains(".Fewer"));
    assert_eq!(
        warning.span.unwrap().start as usize,
        source.rfind("Fewer").unwrap()
    );
    for arm in ["More -> 0", ".Fewer -> 0 | .More(_) -> 1", "Other -> 0"] {
        let other = check(&source.replace("Fewer -> 0", arm));
        assert!(other.violations.is_empty(), "{:?}", other.violations);
    }
}
