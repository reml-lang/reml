use super::*;
use crate::lsp::session::Position;
use crate::parser::ParserDriver;

fn inspect(source: &str, needle: &str) -> (String, Vec<Value>) {
    let module = ParserDriver::parse(source);
    assert!(module.diagnostics.is_empty(), "{:?}", module.diagnostics);
    let report = TypecheckDriver::infer_module(module.value.as_ref(), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let offset = source.rfind(needle).unwrap();
    let (line, character) =
        super::super::positions::byte_offset_to_lsp_position(source, offset).unwrap();
    let hover = hover(&report, source, line, character).expect(needle);
    let start = Position { line, character };
    let range = Range { start, end: start };
    let document = OpenDocument {
        text: source.to_string(),
        uri: "file:///demo.reml".into(),
        version: 1,
        language_id: Some("reml".into()),
        last_saved_version: None,
        syntax_limits: Default::default(),
    };
    (
        hover["contents"]["value"].as_str().unwrap().into(),
        actions(&document, range, &report),
    )
}

#[test]
fn automatic_sites_and_expansion() {
    let source = "fn read() -> Result<int, int> = Ok(42)\nfn number() -> Result<int, int> = Ok(try { keep let old = read(); let n = read(); n })";
    let (detail, _) = inspect(source, "read()");
    assert!(
        detail.contains("自動伝播") && detail.contains("number") && detail.contains("Result"),
        "{detail}"
    );
    let (_, edits) = inspect(source, "try {");
    let text = edits[0]["edit"]["changes"]["file:///demo.reml"][0]["newText"]
        .as_str()
        .unwrap();
    assert!(
        text.contains("let n = try (read())") && !text.contains("keep let"),
        "{text}"
    );
    let partial = "fn f() { try { ke";
    let labels = completions(partial, 0, partial.len() as u32);
    assert!(labels.iter().any(|v| v["label"] == "keep var"));
    for scope in ["async", "async move", "defer", "x =>", "with run() as x"] {
        let partial = format!("fn f() {{ try {{ {scope} {{ ke");
        assert!(
            !completions(&partial, 0, partial.len() as u32)
                .iter()
                .any(|v| v["label"] == "keep let"),
            "{scope}"
        );
    }
    let partial = "fn f() { try { async { 1 }; unsafe { ke";
    assert!(completions(partial, 0, partial.len() as u32)
        .iter()
        .any(|v| v["label"] == "keep let"));
    let partial = "fn f() { tr";
    assert!(completions(partial, 0, partial.len() as u32)
        .iter()
        .any(|v| v["label"] == "try let"));
}

#[test]
fn nested_callbacks_identify_the_innermost_parameter() {
    let source = include_str!("../../../../../spec/control/cases/try/related-check.reml");
    let (detail, _) = inspect(source, "try read(b)");
    assert!(
        detail.contains("`b =>`") && detail.contains("scope") && detail.contains("Result"),
        "{detail}"
    );
}

#[test]
fn callback_boundary_and_delayed_work() {
    let source = "fn run(f: (int) -> Result<int, int>) -> Result<int, int> = f(1)\nfn f() -> Result<int, int> = run() <| v => { return Ok(v) }";
    let (detail, _) = inspect(source, "return");
    assert!(
        detail.contains("コールバック") && detail.contains("run") && detail.contains("Result"),
        "{detail}"
    );
    let (detail, edits) = inspect("fn task() = spawn { let n = 42; async { n } }", "spawn");
    assert!(
        detail.contains("Future") && detail.contains("分割例") && edits.len() == 1,
        "{detail} {edits:?}"
    );
    for (source, operator) in [
        ("fn f() = join { let n = 42; spawn async { n } }", "join"),
        (
            "fn f() = async { await { let n = 42; async { n } } }",
            "await",
        ),
        ("fn f() { yield { let n = 42; n } }", "yield"),
    ] {
        let (detail, edits) = inspect(source, operator);
        assert!(
            detail.contains("分割例") && edits.len() == 1,
            "{detail} {edits:?}"
        );
    }
}
