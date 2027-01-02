use reml_contracts::stdlib::v3::graphics_profile_abi;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use std::process::Command;

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[path = "profile_gpu_gui/examples.rs"]
mod desktop_examples;

fn export_profile(
    frontend: &std::path::Path,
    directory: &std::path::Path,
    name: &str,
    provider: &str,
) -> (
    PackageIdentity,
    TraitEnvironmentArtifact,
    std::path::PathBuf,
) {
    let source = directory.join(format!("{name}.reml"));
    let identity_path = directory.join(format!("{name}.identity.json"));
    let artifact_path = directory.join(format!("{name}.traits.json"));
    std::fs::write(&source, "module Profile.Conformance\n").expect("write profile source");
    let identity = PackageIdentity {
        name: name.into(),
        resolved_version: "0.1.0".into(),
        source_identity: format!("fixture:runtime-profiles/{name}"),
        checksum_sha256: match name {
            "reml-profile-gui" => "7",
            _ => unreachable!("fixed profile fixture"),
        }
        .repeat(64),
    };
    let mut declaration = serde_json::to_value(&identity).unwrap();
    declaration["runtime_profile"] = serde_json::json!({
        "abi_variant": graphics_profile_abi(name).expect("profile ABI"),
        "provider": provider,
    });
    std::fs::write(&identity_path, serde_json::to_vec(&declaration).unwrap())
        .expect("write profile identity");
    let output = Command::new(frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            source.to_str().unwrap(),
        ])
        .output()
        .expect("export profile artifact");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read profile artifact"),
    )
    .expect("validate profile artifact");
    (identity, artifact, artifact_path)
}

#[test]
fn gui_resolved_artifact_links_all_routes_and_runs_conformance_provider() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = std::env::var_os("REML_FRONTEND")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            repository
                .join("compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        });
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("GUI profile workspace");
    let (gui_identity, gui_artifact, gui_path) =
        export_profile(&frontend, temp.path(), "reml-profile-gui", "conformance");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![
            ResolvedDependencyEdge {
                import_alias: "GuiProfile".into(),
                package_id: gui_identity.canonical_id(),
            },
        ],
        packages: vec![
            ResolvedPackageNode {
                identity: gui_identity,
                artifact_sha256: trait_artifact_sha256(&gui_artifact).expect("GUI artifact hash"),
                dependencies: Vec::new(),
                reexported_packages: Vec::new(),
            },
        ],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");

    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &consumer,
        r#"module Profiles.GuiConsumer
use package(GuiProfile).profile.gui as Gui

fn application(options: ApplicationOptions) -> Result<Application, GuiError> !{gui} { Gui.application(options) }
fn clipboard(application: Application) -> Result<Clipboard, GuiError> !{gui} { Gui.clipboard(application) }
fn accessibility(window: Window) -> Result<AccessibilityTree, GuiError> !{gui} { Gui.accessibility(window) }
fn window(application: &write Application, options: WindowOptions) -> Result<Window, GuiError> !{gui} { Gui.window(application, options) }
fn events(application: Application) -> Result<EventStream<GuiEvent>, GuiError> !{gui} { Gui.events(application) }
fn dispatch(application: &write Application, event: GuiEvent) -> Result<(), GuiError> !{gui} { Gui.dispatch(application, event) }
fn notify(application: Application, notification: Notification) -> Result<(), GuiError> !{gui} { Gui.notify(application, notification) }
fn close_gui(application: Application) -> Result<(), GuiError> !{gui} { Gui.close(application) }

fn main() -> int {
  let options: ApplicationOptions = { identifier: "dev.reml.conformance", display_name: "Reml", background: true }
  match Gui.application(options) with
    | Err(error) -> if error.kind == GuiErrorKind.Denied then 43 else 3
    | Ok(opened) -> {
        var app = opened
        let notification: Notification = { title: "Reml", body: "conformance" }
        let clipboard_ok = Result.is_ok(Gui.clipboard(app))
        let notify_ok = Result.is_ok(Gui.notify(app, notification))
        let requested: WindowOptions = { title: "Reml", width: 64, height: 64, visible: true }
        match Gui.window(app, requested) with
          | Err(_) -> 3
          | Ok(child) -> match Gui.events(app) with
            | Err(_) -> 3
            | Ok(stream) -> {
                let duplicate = match Gui.events(app) with
                  | Err(error) -> error.code == "profile.gui.event_stream_active"
                  | Ok(_) -> false
                let redraw = match Gui.receive(stream, 0) with
                  | Ok(event) -> event.kind == GuiMessageKind.Redraw && event.window_id > 0
                  | Err(_) -> false
                let polled = match Gui.receive(stream, 0) with
                  | Ok(event) -> event.kind == GuiMessageKind.Empty
                  | Err(_) -> false
                let rect: PaintRect = { x: 1, y: 2, width: 16, height: 16, argb: 4294901760 }
                let painted = Gui.with_frame(child) <| canvas => { Gui.fill(canvas, rect) }
                let closed = Result.is_ok(Gui.close(app))
                let child_closed = match Gui.accessibility(child) with
                  | Err(error) -> error.kind == GuiErrorKind.Closed
                  | Ok(_) -> false
                let ended = match Gui.receive(stream, 0) with
                  | Ok(event) -> event.kind == GuiMessageKind.End
                  | Err(_) -> false
                let passed = clipboard_ok && notify_ok && duplicate && redraw && polled &&
                  Result.is_ok(painted) && closed && child_closed && ended
                if passed then 0 else 3
              }
      }
}
"#,
    )
    .expect("write consumer");

    let artifact_args = [
        "--trait-artifact",
        gui_path.to_str().unwrap(),
    ];
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "gui",
            "--trait-lock",
            lock_path.to_str().unwrap(),
        ])
        .args(artifact_args)
        .arg(consumer.to_str().unwrap())
        .output()
        .expect("run GUI profile AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let denied = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--trait-lock"])
        .arg(&lock_path)
        .args(artifact_args)
        .arg(&consumer)
        .output()
        .expect("run without graphics capabilities");
    assert_eq!(
        denied.status.code(),
        Some(43),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&denied.stdout),
        String::from_utf8_lossy(&denied.stderr)
    );

    let wasm = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--target",
            "wasm32-wasip2",
            "--entry",
            "reactor",
            "--trait-lock",
            lock_path.to_str().unwrap(),
        ])
        .args(artifact_args)
        .arg(consumer.to_str().unwrap())
        .output()
        .expect("reject GUI Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("profile.target.unsupported"),
        "{diagnostic}"
    );
}


#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "ログイン済みのmacOS arm64 GUIセッションで実行する"]
fn system_gui_runs_on_appkit_through_public_aot() {
    assert_system_profile_aot(
        "reml-profile-gui",
        "GuiProfile",
        "gui",
        include_str!("fixtures/graphics/system-appkit.reml"),
    );
}

#[cfg(all(target_arch = "aarch64", target_os = "linux", target_env = "gnu"))]
#[test]
#[ignore = "Wayland で未接続の OS 機能を検査する"]
fn system_gui_wayland_services_through_public_aot() {
    assert_system_profile_aot(
        "reml-profile-gui",
        "GuiProfile",
        "gui",
        include_str!("fixtures/graphics/system-wayland.reml"),
    );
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
    assert_system_profile_aot(
        "reml-profile-gui",
        "GuiProfile",
        "gui",
        &format!("{body}fn main() -> int {{ start(true) }}\n"),
    );
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
fn build_system_profile_aot(
    temp: &tempfile::TempDir,
    profile: &str,
    alias: &str,
    capability: &str,
    source: &str,
) -> std::path::PathBuf {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = std::env::var_os("REML_FRONTEND").map_or_else(
        || {
            repository
                .join("compiler/frontend/target/debug")
                .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX))
        },
        std::path::PathBuf::from,
    );
    let (identity, artifact, artifact_path) =
        export_profile(&frontend, temp.path(), profile, "system");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: format!("fixture:{profile}-consumer"),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: alias.into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("system artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    let consumer = temp.path().join("system.reml");
    std::fs::write(&consumer, source).expect("write system consumer");
    let metadata_path = temp.path().join("build.json");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args([
            "build",
            "--engine",
            "aot",
            "--capability",
            capability,
            "--trait-lock",
        ])
        .arg(&lock_path)
        .arg("--trait-artifact")
        .arg(&artifact_path)
        .arg("--emit-metadata")
        .arg(&metadata_path)
        .arg(&consumer)
        .output()
        .expect("build system consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: reml_contracts::build::RunArtifactMetadata =
        serde_json::from_slice(&std::fs::read(metadata_path).unwrap()).unwrap();
    let selection = metadata
        .runtime_profiles
        .iter()
        .find(|selection| selection.profile == profile)
        .expect("system profile selection");
    assert_eq!(selection.provider, "system");
    let environment = selection
        .environment
        .as_ref()
        .expect("system verification scope");
    assert_eq!(environment.os, std::env::consts::OS);
    assert_eq!(environment.cpu, std::env::consts::ARCH);
    assert_eq!(environment.execution_mode, "llvm-aot");
    assert_eq!(
        environment.support,
        if cfg!(any(target_os = "linux", windows)) {
            reml_contracts::build::RuntimeProfileSupport::NotAudited
        } else {
            reml_contracts::build::RuntimeProfileSupport::RealOsVerified
        }
    );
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
        let program =
            build_system_profile_aot(&temp, "reml-profile-gui", "GuiProfile", "gui", &source);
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
fn assert_system_profile_aot(profile: &str, alias: &str, capability: &str, source: &str) {
    let temp = tempfile::tempdir().expect("system profile workspace");
    let program = build_system_profile_aot(&temp, profile, alias, capability, source);
    let capability_grant = format!("{capability}@experimental");
    launch::assert_launch(
        &program,
        profile,
        &[(capability_grant.as_str(), 0), ("", 43)],
    );
}

#[cfg(any(
    all(
        target_arch = "aarch64",
        any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))
    ),
    all(target_arch = "x86_64", windows, target_env = "msvc")
))]
#[path = "profile_gpu_gui/launch.rs"]
mod launch;
