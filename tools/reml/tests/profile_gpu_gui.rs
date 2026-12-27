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
            "reml-profile-gpu" => "6",
            "reml-profile-gui" => "7",
            "reml-profile-media" => "8",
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
fn gpu_gui_media_resolved_artifacts_link_all_routes_and_run_conformance_provider() {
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

    let temp = tempfile::tempdir().expect("GPU/GUI profile workspace");
    let (gpu_identity, gpu_artifact, gpu_path) =
        export_profile(&frontend, temp.path(), "reml-profile-gpu", "conformance");
    let (gui_identity, gui_artifact, gui_path) =
        export_profile(&frontend, temp.path(), "reml-profile-gui", "conformance");
    let (media_identity, media_artifact, media_path) =
        export_profile(&frontend, temp.path(), "reml-profile-media", "conformance");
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
                import_alias: "GpuProfile".into(),
                package_id: gpu_identity.canonical_id(),
            },
            ResolvedDependencyEdge {
                import_alias: "GuiProfile".into(),
                package_id: gui_identity.canonical_id(),
            },
            ResolvedDependencyEdge {
                import_alias: "MediaProfile".into(),
                package_id: media_identity.canonical_id(),
            },
        ],
        packages: vec![
            ResolvedPackageNode {
                identity: gpu_identity,
                artifact_sha256: trait_artifact_sha256(&gpu_artifact).expect("GPU artifact hash"),
                dependencies: Vec::new(),
                reexported_packages: Vec::new(),
            },
            ResolvedPackageNode {
                identity: gui_identity,
                artifact_sha256: trait_artifact_sha256(&gui_artifact).expect("GUI artifact hash"),
                dependencies: Vec::new(),
                reexported_packages: Vec::new(),
            },
            ResolvedPackageNode {
                identity: media_identity,
                artifact_sha256: trait_artifact_sha256(&media_artifact)
                    .expect("media artifact hash"),
                dependencies: Vec::new(),
                reexported_packages: Vec::new(),
            },
        ],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");

    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &consumer,
        r#"module Profiles.GpuGuiConsumer
use package(GpuProfile).profile.gpu as Gpu
use package(GuiProfile).profile.gui as Gui
use package(MediaProfile).profile.media as Media

fn devices() -> Result<List<GpuDeviceInfo>, GpuError> !{gpu} { Gpu.devices() }
fn open(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<GpuDevice, GpuError> !{gpu} { Gpu.open(info, limits) }
fn submit(device: &write GpuDevice, commands: CommandBuffer) -> Result<Submission, GpuError> !{gpu} { Gpu.submit(device, commands) }
fn wait(submission: &write Submission, deadline: Deadline) -> Result<(), GpuError> !{gpu} { Gpu.wait(submission, deadline) }
fn close(device: GpuDevice) -> Result<(), GpuError> !{gpu} { Gpu.close(device) }
fn application(options: ApplicationOptions) -> Result<Application, GuiError> !{gui} { Gui.application(options) }
fn clipboard(application: Application) -> Result<Clipboard, AvailabilityError> !{gui} { Gui.clipboard(application) }
fn accessibility(window: Window) -> Result<AccessibilityTree, GuiError> !{gui} { Gui.accessibility(window) }
fn window(application: &write Application, options: WindowOptions) -> Result<Window, GuiError> !{gui} { Gui.window(application, options) }
fn events(application: Application) -> Result<EventStream<GuiEvent>, GuiError> !{gui} { Gui.events(application) }
fn dispatch(application: &write Application, event: GuiEvent) -> Result<(), GuiError> !{gui} { Gui.dispatch(application, event) }
fn notify(application: Application, notification: Notification) -> Result<(), GuiError> !{gui} { Gui.notify(application, notification) }
fn close_gui(application: Application) -> Result<(), GuiError> !{gui} { Gui.close(application) }
fn decoders(format: MediaFormat) -> Result<List<MediaDecoderInfo>, MediaError> !{media} { Media.decoders(format) }
fn decoder(format: MediaFormat, options: DecoderOptions) -> Result<MediaDecoder, MediaError> !{media} { Media.decoder(format, options) }
fn decode(decoder: &write MediaDecoder, input: bytes) -> Result<List<MediaFrame>, MediaError> !{media} { Media.decode(decoder, input) }
fn finish(decoder: MediaDecoder) -> Result<List<MediaFrame>, MediaError> !{media} { Media.finish(decoder) }

fn retry_gpu(info: GpuDeviceInfo) -> bool {
  let limits: DeviceLimits = { max_command_bytes: 8, max_in_flight_submissions: 1 }
  let scoped = Gpu.with_device(info, limits) <| device => { Gpu.zeros(device, 1) }
  let zeros_unavailable = match scoped with
    | Err(error) -> error.kind == GpuErrorKind.Unsupported
    | Ok(_) -> false
  match Gpu.open(info, limits) with
    | Err(_) -> false
    | Ok(opened) -> {
        var device = opened
        let values: f32[*] = [1.0 as f32, *]
        let compute_unavailable = match Gpu.upload(device, values) with
          | Err(error) -> error.kind == GpuErrorKind.Unsupported
          | Ok(_) -> false
        let noop: CommandBuffer = { codec: "reml.gpu.noop/1", bytes: std.text.utf8.encode("") }
        match Gpu.submit(device, noop) with
          | Err(_) -> false
          | Ok(pending) -> {
              var submission = pending
              let expired = std.time.deadline.after(std.time.duration.from_millis(0))
              let open = std.time.deadline.after(std.time.duration.from_millis(5000))
              match (expired, open) with
                | (Ok(first), Ok(second)) -> {
                    let timed_out = match Gpu.wait(submission, first) with
                      | Err(error) -> error.kind == GpuErrorKind.Timeout
                      | Ok(_) -> false
                    let closed = Result.is_ok(Gpu.close(device))
                    let retried = Result.is_ok(Gpu.wait(submission, second))
                    zeros_unavailable && compute_unavailable && timed_out && closed && retried
                  }
                | _ -> false
            }
      }
}

fn main() -> int {
  let gpu_status = match Gpu.devices() with
    | Ok(infos) -> match std.collections.list.head(infos) with
      | Some(info) -> if retry_gpu(info) then 0 else 2
      | .None -> 2
    | Err(error) -> match error.kind with
      | GpuErrorKind.Denied -> if error.code == "profile.gpu.denied" then 43 else 1
      | _ -> 1
  let options: ApplicationOptions = { identifier: "dev.reml.conformance", display_name: "Reml", background: true }
  let gui_ok = match Gui.application(options) with
    | Err(_) -> false
    | Ok(opened) -> {
        var app = opened
        let notification: Notification = { title: "Reml", body: "conformance" }
        let clipboard_ok = Result.is_ok(Gui.clipboard(app))
        let notify_ok = Result.is_ok(Gui.notify(app, notification))
        let requested: WindowOptions = { title: "Reml", width: 64, height: 64, visible: true }
        match Gui.window(app, requested) with
          | Err(_) -> false
          | Ok(child) -> match Gui.events(app) with
            | Err(_) -> false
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
                clipboard_ok && notify_ok && duplicate && redraw && polled &&
                  Result.is_ok(painted) && closed && child_closed && ended
              }
      }
  let format: MediaFormat = { mime_type: "application/octet-stream", codec: "reml.media.echo/1" }
  let decoder_options: DecoderOptions = { max_input_bytes: 4, max_frames_per_call: 1 }
  let decoders_ok = Result.is_ok(Media.decoders(format))
  let media_ok = match Media.decoder(format, decoder_options) with
    | Err(_) -> false
    | Ok(opened) -> {
        var media_decoder = opened
        let input_rejected = match Media.decode(media_decoder, std.text.utf8.encode("too long")) with
          | Err(error) -> error.kind == MediaErrorKind.LimitExceeded
          | Ok(_) -> false
        let decoded = match Media.decode(media_decoder, std.text.utf8.encode("reml")) with
          | Ok(frames) -> !std.collections.list.is_empty(frames)
          | Err(_) -> false
        let finished = match Media.finish(media_decoder) with
          | Ok(frames) -> std.collections.list.is_empty(frames)
          | Err(_) -> false
        input_rejected && decoded && finished
      }
  if gpu_status != 0 then gpu_status
  else if !gui_ok then 3
  else if !decoders_ok then 4
  else if !media_ok then 5
  else 0
}
"#,
    )
    .expect("write consumer");

    let artifact_args = [
        "--trait-artifact",
        gpu_path.to_str().unwrap(),
        "--trait-artifact",
        gui_path.to_str().unwrap(),
        "--trait-artifact",
        media_path.to_str().unwrap(),
    ];
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "gpu",
            "--capability",
            "gui",
            "--capability",
            "media",
            "--trait-lock",
            lock_path.to_str().unwrap(),
        ])
        .args(artifact_args)
        .arg(consumer.to_str().unwrap())
        .output()
        .expect("run GPU/GUI/media profile AOT consumer");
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
        .expect("reject GPU/GUI/media Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let diagnostic = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        diagnostic.contains("profile.target.unsupported"),
        "{diagnostic}"
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
fn system_gpu_runs_on_metal_through_public_aot() {
    assert_system_profile_aot(
        "reml-profile-gpu",
        "GpuProfile",
        "gpu",
        include_str!("fixtures/graphics/system-metal.reml"),
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
#[ignore = "MetalデバイスのあるmacOS arm64実機で実行する"]
fn system_gpu_affine_matches_cpu_through_public_aot() {
    assert_system_profile_aot(
        "reml-profile-gpu",
        "GpuProfile",
        "gpu",
        include_str!("../../../docs/examples/numerics/gpu_affine/main.reml"),
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn system_media_runs_on_imageio_through_public_aot() {
    assert_system_profile_aot(
        "reml-profile-media",
        "MediaProfile",
        "media",
        include_str!("fixtures/graphics/system-imageio.reml"),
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
