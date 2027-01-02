//! `std.gui` と `std.draw` の型検査。成果物の解決なしで使え、借用、所有権、効果を守ることを確かめる。
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

const CONSUMER: &str = r#"use std.gui.native as Gui
fn application(options: &ApplicationOptions) -> Result<Application, GuiError> !{gui} { Gui.application(options) }
fn clipboard(application: &Application) -> Result<Clipboard, GuiError> !{gui} { Gui.clipboard(application) }
fn accessibility(window: &Window) -> Result<AccessibilityTree, GuiError> !{gui} { Gui.accessibility(window) }
fn window(application: &write Application, options: &WindowOptions) -> Result<Window, GuiError> !{gui} { Gui.window(application, options) }
fn events(application: &Application) -> Result<EventStream<GuiEvent>, GuiError> !{gui} { Gui.events(application) }
fn dispatch(application: &write Application, event: &GuiEvent) -> Result<(), GuiError> !{gui} { Gui.dispatch(application, event) }
fn notify(application: &Application, notification: &Notification) -> Result<(), GuiError> !{gui} { Gui.notify(application, notification) }
fn close(application: Application) -> Result<(), GuiError> !{gui} { Gui.close(application) }
"#;

#[test]
fn every_operation_checks_without_a_resolved_artifact() {
    for source in [
        CONSUMER,
        include_str!("../../../tools/reml/tests/fixtures/graphics/system-appkit.reml"),
        include_str!("../../../tools/reml/tests/fixtures/graphics/system-canvas.reml"),
        include_str!("../../../tools/reml/tests/fixtures/graphics/system-game.reml"),
        include_str!("../../../tools/reml/tests/fixtures/graphics/system-tickets.reml"),
        include_str!("../../../tools/reml/tests/fixtures/graphics/system-wayland.reml"),
    ] {
        let report = check(source);
        assert!(report.is_success(), "{:?}", report.violations);
    }
}

#[test]
fn widgets_events_and_drawing_are_standard_modules() {
    for source in [
        include_str!("../../../docs/examples/gui/calculator/main.reml"),
        include_str!("../../../docs/examples/gui/temperature/main.reml"),
        include_str!("../../../docs/examples/gui/todo/main.reml"),
        include_str!("../../../tools/reml/tests/fixtures/graphics/draw.reml"),
        include_str!("../../../tools/reml/tests/fixtures/graphics/events.reml"),
    ] {
        let report = check(source);
        assert!(report.is_success(), "{:?}", report.violations);
    }
}

#[test]
fn gui_frame_scope_checks_storage_return_capture_and_effects() {
    let good = r#"use std.gui.native as Gui
fn paint(window: &Window, rect: PaintRect) -> Result<(), GuiError> !{gui, write} {
  Gui.with_frame(window) <| canvas => { Gui.fill(canvas, rect) }
}
"#;
    let report = check(good);
    assert!(report.is_success(), "{:?}", report.violations);
    for (body, expected) in [
        ("Ok(canvas)", "ownership.storage.borrow_escape"),
        (
            "let stored = Some(canvas); Ok(())",
            "ownership.storage.borrow_escape",
        ),
        (
            "let later = () => Gui.fill(canvas, rect); Ok(())",
            "ownership.storage.borrow_escape",
        ),
        ("panic(\"中断\"); Ok(())", "effects.contract.mismatch"),
        ("Gui.fill(canvas, rect)", "effects.contract.mismatch"),
    ] {
        let output = if body == "Ok(canvas)" {
            "&write Canvas"
        } else {
            "()"
        };
        let source = format!(
            r#"use std.gui.native as Gui
fn paint(window: &Window, rect: PaintRect) -> Result<{output}, GuiError> !{{gui}} {{
  Gui.with_frame(window) <| canvas => {{ {body} }}
}}
"#
        );
        let report = check(&source);
        assert!(
            report.violations.iter().any(|v| v.code == expected),
            "{body}: {:?}",
            report.violations
        );
    }
}

#[test]
fn propagation_preserves_game_frame_layout() {
    use reml_frontend::semantics::typed::{TypedExprKind, TypedStmtKind};
    for body in [
        "let frame = try Gui.game_frame(win, stream, false)",
        "try let frame = Gui.game_frame(win, stream, false)",
    ] {
        let source = format!(
            r#"use std.gui.native as Gui
fn first(win: &Window, stream: &EventStream<GuiEvent>) -> Result<GuiMessage, GuiError> {{
  {body}
  Ok(frame.event)
}}"#
        );
        let report = check(&source);
        assert!(report.is_success(), "{:?}", report.violations);
        let f = report
            .typed_module
            .functions
            .iter()
            .find(|f| f.name == "first")
            .unwrap();
        let TypedExprKind::Block { statements, .. } = &f.body.kind else {
            panic!()
        };
        let TypedStmtKind::Let { value, .. } = &statements[0].kind else {
            panic!()
        };
        assert_eq!(value.ty, "GameFrame");
    }
}

#[test]
fn gui_user_functions_borrow_for_the_duration_of_the_call() {
    let source = r#"use std.gui.native as Gui
fn open(app: &write Application, options: WindowOptions) -> Result<Window, GuiError> =
  Gui.window(app, options)
fn observe(app: &Application) -> Result<EventStream<GuiEvent>, GuiError> = Gui.events(app)
fn both(a: &Application, b: &write Application) -> () = ()
fn run(config: ApplicationOptions, options: WindowOptions) -> Result<(), GuiError> {
  var app = try Gui.application(config)
  let _ = observe(app)
  let _ = open(app, options)
  Gui.close(app)
}"#;
    let report = check(source);
    assert!(report.is_success(), "{:?}", report.violations);
    let readonly = check(&source.replace("var app", "let app"));
    assert!(!readonly.is_success());
    let conflict = check(&source.replace("let _ = observe(app)", "both(app, app)"));
    assert!(
        conflict
            .violations
            .iter()
            .any(|v| v.code == "ownership.storage.borrow_conflict"),
        "{:?}",
        conflict.violations
    );
    let escaped = check(&format!(
        "{source}\nfn save(app: &Application) -> &Application = app"
    ));
    assert!(
        escaped
            .violations
            .iter()
            .any(|v| v.code == "ownership.storage.borrow_escape"),
        "{:?}",
        escaped.violations
    );
}

#[test]
fn gui_frame_requires_clock_and_file_effects_separately() {
    for (call, effects) in [
        ("Time.instant_now()", "time"),
        ("Fs.metadata(path)", "io, io.blocking"),
    ] {
        let source = format!(
            r#"use std.gui.native as Gui
use std.time as Time
use std.io.fs as Fs
fn paint(window: &Window, path: Path) -> Result<(), GuiError> !{{gui, {effects}}} {{
  Gui.with_frame(window) <| _canvas => {{
    let _ = {call}
    Ok(())
  }}
}}
"#
        );
        let allowed = check(&source);
        assert!(allowed.is_success(), "{call}: {:?}", allowed.violations);
        let restricted = source.replace(&format!("gui, {effects}"), "gui");
        let rejected = check(&restricted);
        assert!(
            rejected
                .violations
                .iter()
                .any(|v| v.code == "effects.contract.mismatch"),
            "{call}: {:?}",
            rejected.violations
        );
    }
}

#[test]
fn gui_signatures_borrow_handles() {
    let source = r#"use std.gui.native as Gui
fn reuse(application: Application) -> (Application, Result<Clipboard, GuiError>) !{gui} { let result = Gui.clipboard(application); (application, result) }
"#;
    let report = check(source);
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn closing_an_application_consumes_it_on_every_result() {
    let source = r#"use std.gui.native as Gui
fn duplicate(owner: Application) -> Result<(), GuiError> !{gui} { let _ = Gui.close(owner); Gui.close(owner) }
"#;
    let report = check(source);
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}
