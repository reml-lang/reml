//! `std.gui.native` を公開コマンドの LLVM AOT で動かす。
use std::process::{Command, Output};

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[path = "std_gui/examples.rs"]
mod desktop_examples;

fn run(source: &str, arguments: &[&str]) -> Output {
    let directory = tempfile::tempdir().expect("作業ディレクトリ");
    let program = directory.path().join("gui.reml");
    std::fs::write(&program, source).expect("試験のプログラム");
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .arg("run")
        .args(arguments)
        .arg(&program)
        .output()
        .expect("reml run")
}

fn assert_exit(output: &Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// 窓を開かずに起動の検査だけを確かめる。空の識別子は、権限と対象を確かめた後に拒否される。
const PROBE: &str = r#"use std.gui.native as Gui

fn clipboard(application: &Application) -> Result<Clipboard, GuiError> !{gui} { Gui.clipboard(application) }
fn accessibility(window: &Window) -> Result<AccessibilityTree, GuiError> !{gui} { Gui.accessibility(window) }
fn window(application: &write Application, options: WindowOptions) -> Result<Window, GuiError> !{gui} { Gui.window(application, options) }
fn events(application: &Application) -> Result<EventStream<GuiEvent>, GuiError> !{gui} { Gui.events(application) }
fn dispatch(application: &write Application, event: GuiEvent) -> Result<(), GuiError> !{gui} { Gui.dispatch(application, event) }
fn notify(application: &Application, notification: Notification) -> Result<(), GuiError> !{gui} { Gui.notify(application, notification) }
fn paint(window: &Window, rect: PaintRect) -> Result<(), GuiError> !{gui, write} {
  Gui.with_frame(window) <| canvas => { Gui.fill(canvas, rect) }
}

fn main() -> int {
  let options: ApplicationOptions = { identifier: "", display_name: "Reml", background: true }
  match Gui.application(options) with
    | Ok(app) -> if Result.is_ok(Gui.close(app)) then 2 else 3
    | Err(error) -> match error.kind with
      | GuiErrorKind.InvalidOptions -> if error.code == "std.gui.invalid_options" then 0 else 1
      | GuiErrorKind.Denied -> if error.code == "std.gui.denied" then 43 else 1
      | GuiErrorKind.Unsupported -> if error.code == "std.gui.unsupported" then 44 else 1
      | _ -> 1
}
"#;

#[test]
fn the_gui_capability_and_target_are_checked_at_run_time() {
    let granted = run(PROBE, &["--engine", "aot", "--capability", "gui"]);
    let denied = run(PROBE, &["--engine", "aot"]);
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        assert_exit(&granted, 0);
        assert_exit(&denied, 43);
    } else {
        // 描画を組み込んだランタイムだけが、Linux と Windows の窓に対応する。
        let supported = granted.status.code() != Some(44);
        assert_exit(&granted, if supported { 0 } else { 44 });
        assert_exit(&denied, if supported { 43 } else { 44 });
    }
}

#[test]
fn wasm_rejects_gui_operations_by_symbol() {
    let output = run(
        PROBE,
        &[
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
        ],
    );
    assert_ne!(output.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(
        diagnostic.contains("reml_std_gui_application_v1"),
        "{diagnostic}"
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "ログイン済みのmacOS arm64 GUIセッションで実行する"]
fn system_gui_runs_on_appkit_through_public_aot() {
    assert_desktop(include_str!("fixtures/graphics/system-appkit.reml"));
}

#[cfg(all(target_arch = "aarch64", target_os = "linux", target_env = "gnu"))]
#[test]
#[ignore = "Wayland で未接続の OS 機能を検査する"]
fn system_gui_wayland_services_through_public_aot() {
    assert_desktop(include_str!("fixtures/graphics/system-wayland.reml"));
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[test]
#[ignore = "GUI 描画を組み込んだランタイムと AppKit、Win32 または Wayland の実窓を使う"]
fn system_gui_canvas_through_public_aot() {
    automatic_gui("system-canvas.reml");
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[test]
#[ignore = "共通部品を組み込んだ AppKit、Win32 または Wayland の実窓で実行する"]
fn system_gui_tickets_through_public_aot() {
    automatic_gui("system-tickets.reml");
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[test]
#[ignore = "表示更新通知のある実窓でゲームを実行する"]
fn system_gui_game_through_public_aot() {
    automatic_gui("system-game.reml");
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
fn automatic_gui(filename: &str) {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/graphics")
        .join(filename);
    let source = std::fs::read_to_string(file).expect("実窓の描画例");
    let body = source
        .trim_end()
        .strip_suffix("fn main() -> int { start(false) }")
        .expect("手動操作の入口");
    assert_desktop(&format!("{body}fn main() -> int {{ start(true) }}\n"));
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
fn build_desktop(temp: &tempfile::TempDir, source: &str) -> std::path::PathBuf {
    let consumer = temp.path().join("system.reml");
    std::fs::write(&consumer, source).expect("試験のプログラム");
    let metadata_path = temp.path().join("build.json");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["build", "--engine", "aot", "--capability", "gui"])
        .arg("--emit-metadata")
        .arg(&metadata_path)
        .arg(&consumer)
        .output()
        .expect("reml build");
    assert_exit(&output, 0);
    let metadata: reml_contracts::build::RunArtifactMetadata =
        serde_json::from_slice(&std::fs::read(metadata_path).unwrap()).unwrap();
    assert!(metadata.runtime_profiles.is_empty());
    std::path::Path::new(&metadata.artifact_path)
        .join(format!("program{}", std::env::consts::EXE_SUFFIX))
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[test]
#[ignore = "手動確認用の実行物を指定した新規ディレクトリに保存する"]
fn build_desktop_examples() {
    let out = std::path::PathBuf::from(
        std::env::var_os("REML_DESKTOP_EXAMPLES").expect("実行物の出力先を指定してください"),
    );
    assert!(out.is_absolute());
    std::fs::create_dir(&out).expect("未使用の出力先を指定してください");
    for (name, source) in [
        (
            "canvas",
            include_str!("fixtures/graphics/system-canvas.reml"),
        ),
        (
            "tickets",
            include_str!("fixtures/graphics/system-tickets.reml"),
        ),
        ("game", include_str!("fixtures/graphics/system-game.reml")),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let mut source = source.to_owned();
        if let Ok(renderer) = std::env::var("REML_DESKTOP_SMOKE") {
            assert!(matches!(renderer.as_str(), "Gpu" | "Cpu"));
            source = source
                .strip_suffix("fn main() -> int { start(false) }\n")
                .expect("手動操作の入口")
                .to_owned()
                + "fn main() -> int { start(true) }\n";
            if name == "canvas" {
                let check = "if selected.renderer == GuiRenderer.Gpu";
                assert!(source.contains(check));
                source = source.replacen(check,
                    &format!("if selected.renderer != GuiRenderer.{renderer} then return Ok(38)\n  {check}"), 1);
            }
        }
        let program = build_desktop(&temp, &source);
        std::fs::copy(
            program,
            out.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
        )
        .expect("実行物を保存");
    }
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
fn assert_desktop(source: &str) {
    let temp = tempfile::tempdir().expect("作業ディレクトリ");
    let program = build_desktop(&temp, source);
    launch::assert_launch(&program, "std.gui", &[("gui@experimental", 0), ("", 43)]);
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[path = "std_gui/launch.rs"]
mod launch;
