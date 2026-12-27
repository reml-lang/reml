use reml_frontend::parser::ast::ExprKind;
use reml_frontend::parser::ParserDriver;

#[test]
fn parses_async_await_effect_and_unsafe_fn() {
    let source = r#"
#[deprecated("use new_main")]
unsafe fn old_main() = 1

fn main() = async move { await old_main() }
"#;
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    let unsafe_fn = module
        .functions
        .iter()
        .find(|func| func.name.name == "old_main")
        .expect("old_main");
    assert!(unsafe_fn.is_unsafe, "unsafe fn が検出されていません");
    assert!(
        !unsafe_fn.attrs.is_empty(),
        "#[deprecated] 属性が取得できていません"
    );
    let main_fn = module
        .functions
        .iter()
        .find(|func| func.name.name == "main")
        .expect("main");
    match &main_fn.body.kind {
        ExprKind::Async { is_move, .. } => {
            assert!(*is_move, "async move が検出されていません");
        }
        other => panic!("unexpected main body: {other:?}"),
    }
}

#[test]
fn accepts_actor_spec_and_macro_as_names() {
    let source = r#"
type alias Job = { actor: int, spec: int, macro: int }

fn macro(spec: int) -> int { spec }

fn actor(job: Job) -> int {
  let spec = job.spec
  job.actor + macro(spec: spec) + job.macro
}
"#;
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    let names: Vec<_> = module
        .functions
        .iter()
        .map(|func| func.name.name.as_str())
        .collect();
    assert_eq!(names, ["macro", "actor"]);
}

#[test]
fn rejects_removed_macro_and_actor_spec_declarations() {
    for source in [
        "macro build(value) { value }\n",
        "actor spec Greeter(name) { name }\n",
        "module Sample.Core {\n  macro build(value) { value }\n}\n",
        "module Sample.Core {\n  actor spec Greeter(name) { name }\n}\n",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(!parsed.diagnostics.is_empty(), "accepted: {source}");
    }
}
