use reml_api_ids::StdApiId;
use reml_contracts::stdlib::v3::{
    graphics_profile_abi, GraphicsProfileArtifact, GraphicsProfileProvider,
};
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_profile_report(package_name: &str, consumer: &str) -> bool {
    resolved_profile_typecheck(package_name, consumer).is_success()
}

fn resolved_profile_typecheck(package_name: &str, consumer: &str) -> TypecheckReport {
    let package_source = parse("module Profile.Fixture\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(package_report.is_success());
    let package = PackageIdentity {
        name: package_name.into(),
        resolved_version: "0.1.0".into(),
        source_identity: format!("fixture:{package_name}"),
        checksum_sha256: "1".repeat(64),
    };
    let mut artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Profile.Fixture",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: format!("{package_name}:test"),
        },
    )
    .expect("profile artifact");
    artifact.runtime_profile = Some(GraphicsProfileArtifact {
        abi_variant: graphics_profile_abi(package_name)
            .expect("profile ABI")
            .into(),
        provider: GraphicsProfileProvider::Conformance,
    });
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "ProfileFixture".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let consumer = ParserDriver::parse(consumer);
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let report = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("resolved profile typecheck")
    .report;
    if !report.is_success() {
        eprintln!("{:?}", report.violations);
    }
    if report.is_success() {
        let prefix = match package_name {
            "reml-profile-gpu" => "profile.gpu.",
            "reml-profile-gui" => "profile.gui.",
            "reml-profile-audio" => "profile.audio.",
            "reml-profile-media" => "profile.media.",
            _ => unreachable!("fixed profile fixture"),
        };
        assert!(report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter_map(|expr| expr.std_api_id)
            .any(|id| {
                [
                    "close",
                    "affine_into",
                    "devices",
                    "download",
                    "open",
                    "submit",
                    "upload",
                    "wait",
                    "with_device",
                    "zeros",
                    "accessibility",
                    "activate",
                    "controls",
                    "application",
                    "clipboard",
                    "dispatch",
                    "events",
                    "notify",
                    "fill",
                    "game_frame",
                    "paint_image",
                    "paint_scene",
                    "paint_text",
                    "stop_game",
                    "receive",
                    "redraw",
                    "request_close",
                    "resolve_close",
                    "select_renderer",
                    "set_revision",
                    "window_key",
                    "with_frame",
                    "window",
                    "offline",
                    "play",
                    "decode",
                    "decoder",
                    "decoders",
                    "finish",
                ]
                .iter()
                .any(|name| id == StdApiId::from_canonical_path(&format!("{prefix}{name}")))
            }));
    }
    report
}

const GPU_CONSUMER: &str = r#"use package(ProfileFixture).profile.gpu as Gpu
fn list_devices() -> Result<List<GpuDeviceInfo>, GpuError> !{gpu} { Gpu.devices() }
fn open_device(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<GpuDevice, GpuError> !{gpu} { Gpu.open(info, limits) }
fn submit(device: &write GpuDevice, commands: CommandBuffer) -> Result<Submission, GpuError> !{gpu} { Gpu.submit(device, commands) }
fn wait(submission: &write Submission, deadline: Deadline) -> Result<(), GpuError> !{gpu} { Gpu.wait(submission, deadline) }
fn close(device: GpuDevice) -> Result<(), GpuError> !{gpu} { Gpu.close(device) }
fn upload(device: &GpuDevice, values: &f32[*]) -> Result<GpuBuffer<f32>, GpuError> !{gpu, panic} { Gpu.upload(device, values) }
fn download(device: &GpuDevice, buffer: &GpuBuffer<f32>) -> Result<f32[*], GpuError> !{gpu} { Gpu.download(device, buffer) }
fn affine(device: &write GpuDevice, dst: &write GpuBuffer<f32>, src: &GpuBuffer<f32>) -> Result<Submission, GpuError> !{gpu} {
  Gpu.affine_into(device, dst, src, offset: 1.0 as f32, scale: 2.0 as f32)
}
fn scoped(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<f32[*], GpuError> !{gpu} {
  Gpu.with_device(info, limits) <| device => {
    let buffer: GpuBuffer<f32> = try Gpu.zeros(device, 7)
    Gpu.download(device, buffer)
  }
}
"#;

#[test]
fn gui_frame_scope_checks_storage_return_capture_and_effects() {
    let good = r#"use package(ProfileFixture).profile.gui as Gui
fn paint(window: &Window, rect: PaintRect) -> Result<(), GuiError> !{gui, write} {
  Gui.with_frame(window) <| canvas => { Gui.fill(canvas, rect) }
}
"#;
    let report = resolved_profile_typecheck("reml-profile-gui", good);
    assert!(report.is_success(), "{:?}", report.violations);
    for (body, expected) in [
        ("Ok(canvas)", "ownership.storage.borrow_escape"),
        (
            "let stored = Some(canvas); Ok(())",
            "ownership.storage.borrow_escape",
        ),
        (
            "let later = async { Gui.fill(canvas, rect) }; Ok(())",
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
            r#"use package(ProfileFixture).profile.gui as Gui
fn paint(window: &Window, rect: PaintRect) -> Result<{output}, GuiError> !{{gui}} {{
  Gui.with_frame(window) <| canvas => {{ {body} }}
}}
"#
        );
        let report = resolved_profile_typecheck("reml-profile-gui", &source);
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
    for body in ["let frame = try Gui.game_frame(win, stream, false)", "try let frame = Gui.game_frame(win, stream, false)"] {
        let source = format!(r#"use package(ProfileFixture).profile.gui as Gui
fn first(win: &Window, stream: &EventStream<GuiEvent>) -> Result<GuiMessage, GuiError> {{
  {body}
  Ok(frame.event)
}}"#);
        let report = resolved_profile_typecheck("reml-profile-gui", &source);
        assert!(report.is_success(), "{:?}", report.violations);
        let f = report.typed_module.functions.iter().find(|f| f.name == "first").unwrap();
        let TypedExprKind::Block { statements, .. } = &f.body.kind else { panic!() };
        let TypedStmtKind::Let { value, .. } = &statements[0].kind else { panic!() };
        assert_eq!(value.ty, "GameFrame");
    }
}

#[test]
fn game_typechecks_against_gui_package() {
    let source = include_str!("../../../tools/reml/tests/fixtures/graphics/system-game.reml")
        .replace("package(GuiProfile)", "package(ProfileFixture)");
    let report = resolved_profile_typecheck("reml-profile-gui", &source);
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn tickets_view_typechecks_against_gui_package() {
    let source = include_str!("../../../tools/reml/tests/fixtures/graphics/system-tickets.reml")
        .replace("package(GuiProfile)", "package(ProfileFixture)");
    let report = resolved_profile_typecheck("reml-profile-gui", &source);
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn gui_user_functions_borrow_for_the_duration_of_the_call() {
    let source = r#"use package(ProfileFixture).profile.gui as Gui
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
    let check = |s: &str| resolved_profile_typecheck("reml-profile-gui", s);
    let report = check(source);
    assert!(report.is_success(), "{:?}", report.violations);
    let readonly = check(&source.replace("var app", "let app"));
    assert!(!readonly.is_success());
    let conflict = check(&source.replace("let _ = observe(app)", "both(app, app)"));
    assert!(conflict.violations.iter().any(|v| v.code == "ownership.storage.borrow_conflict"), "{:?}", conflict.violations);
    let escaped = check(&format!("{source}\nfn save(app: &Application) -> &Application = app"));
    assert!(escaped.violations.iter().any(|v| v.code == "ownership.storage.borrow_escape"), "{:?}", escaped.violations);
}

#[test]
fn gui_frame_requires_clock_and_file_effects_separately() {
    for (call, effects) in [
        ("Time.instant_now()", "time"),
        ("Fs.metadata(path)", "io, io_blocking"),
    ] {
        let source = format!(
            r#"use package(ProfileFixture).profile.gui as Gui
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
        let allowed = resolved_profile_typecheck("reml-profile-gui", &source);
        assert!(allowed.is_success(), "{call}: {:?}", allowed.violations);
        let restricted = source.replace(&format!("gui, {effects}"), "gui");
        let rejected = resolved_profile_typecheck("reml-profile-gui", &restricted);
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
fn gpu_device_scope_checks_borrow_escape_and_callback_effects() {
    let escape = r#"use package(ProfileFixture).profile.gpu as Gpu
fn escape(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<&write GpuDevice, GpuError> {
  Gpu.with_device(info, limits) <| device => { Ok(device) }
}
"#;
    let hidden_effect = r#"use package(ProfileFixture).profile.gpu as Gpu
fn run(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<(), GpuError> !{gpu} {
  Gpu.with_device(info, limits) <| _device => {
    panic("本体の効果")
    Ok(())
  }
}
"#;
    for (source, expected) in [
        (escape, "ownership.storage.borrow_escape"),
        (hidden_effect, "effects.contract.mismatch"),
    ] {
        let report = resolved_profile_typecheck("reml-profile-gpu", source);
        assert!(report
            .violations
            .iter()
            .any(|violation| violation.code == expected));
    }
}

#[test]
fn gpu_compute_rejects_non_f32_upload_and_read_only_destination() {
    let wrong_element = r#"use package(ProfileFixture).profile.gpu as Gpu
fn upload(device: &GpuDevice, values: &float[*]) -> Result<GpuBuffer<f32>, GpuError> !{gpu, panic} {
  Gpu.upload(device, values)
}
"#;
    let read_only = r#"use package(ProfileFixture).profile.gpu as Gpu
fn affine(device: &write GpuDevice, dst: &GpuBuffer<f32>, src: &GpuBuffer<f32>) -> Result<Submission, GpuError> !{gpu} {
  Gpu.affine_into(device, dst, src, 2.0 as f32, 1.0 as f32)
}
"#;
    assert!(!resolved_profile_report("reml-profile-gpu", wrong_element));
    assert!(!resolved_profile_report("reml-profile-gpu", read_only));
}

const GUI_CONSUMER: &str = r#"use package(ProfileFixture).profile.gui as Gui
fn application(options: &ApplicationOptions) -> Result<Application, GuiError> !{gui} { Gui.application(options) }
fn clipboard(application: &Application) -> Result<Clipboard, AvailabilityError> !{gui} { Gui.clipboard(application) }
fn accessibility(window: &Window) -> Result<AccessibilityTree, GuiError> !{gui} { Gui.accessibility(window) }
fn window(application: &write Application, options: &WindowOptions) -> Result<Window, GuiError> !{gui} { Gui.window(application, options) }
fn events(application: &Application) -> Result<EventStream<GuiEvent>, GuiError> !{gui} { Gui.events(application) }
fn dispatch(application: &write Application, event: &GuiEvent) -> Result<(), GuiError> !{gui} { Gui.dispatch(application, event) }
fn notify(application: &Application, notification: &Notification) -> Result<(), GuiError> !{gui} { Gui.notify(application, notification) }
fn close(application: Application) -> Result<(), GuiError> !{gui} { Gui.close(application) }
"#;

const MEDIA_CONSUMER: &str = r#"use package(ProfileFixture).profile.media as Media
fn decoders(format: &MediaFormat) -> Result<List<MediaDecoderInfo>, MediaError> !{media} { Media.decoders(format) }
fn decoder(format: &MediaFormat, options: &DecoderOptions) -> Result<MediaDecoder, MediaError> !{media} { Media.decoder(format, options) }
fn decode(decoder: &write MediaDecoder, input: &bytes) -> Result<List<MediaFrame>, MediaError> !{media} { Media.decode(decoder, input) }
fn finish(decoder: MediaDecoder) -> Result<List<MediaFrame>, MediaError> !{media} { Media.finish(decoder) }
"#;

const AUDIO_CONSUMER: &str = r#"use package(ProfileFixture).profile.audio as Audio
fn open(format: &AudioFormat) -> Result<AudioSession, AudioError> !{audio} { Audio.offline(format) }
fn decode(s: &write AudioSession, wav: &bytes) -> Result<AudioClip, AudioError> !{audio} { Audio.decode(s, wav) }
fn play(s: &write AudioSession, clip: &AudioClip, cue: &AudioCue) -> Result<AudioVoice, AudioError> !{audio} { Audio.play(s, clip, cue) }
fn close(s: AudioSession) -> Result<(), AudioError> !{audio} { Audio.close(s) }
"#;

#[test]
fn profiles_are_unregistered_without_resolved_artifacts() {
    for source in [GPU_CONSUMER, GUI_CONSUMER, MEDIA_CONSUMER, AUDIO_CONSUMER] {
        let report =
            TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default());
        assert!(!report.is_success());
    }
}

#[test]
fn each_artifact_enables_only_its_corresponding_namespace() {
    assert!(resolved_profile_report("reml-profile-gpu", GPU_CONSUMER));
    assert!(!resolved_profile_report("reml-profile-gpu", GUI_CONSUMER));
    assert!(resolved_profile_report("reml-profile-gui", GUI_CONSUMER));
    assert!(!resolved_profile_report("reml-profile-gui", GPU_CONSUMER));
    assert!(resolved_profile_report(
        "reml-profile-media",
        MEDIA_CONSUMER
    ));
    assert!(!resolved_profile_report("reml-profile-media", GUI_CONSUMER));
    assert!(resolved_profile_report("reml-profile-audio", AUDIO_CONSUMER));
    assert!(!resolved_profile_report("reml-profile-media", AUDIO_CONSUMER));
    assert!(!resolved_profile_report("reml-profile-audio", MEDIA_CONSUMER));
}

#[test]
fn gui_signatures_borrow_handles_and_reject_legacy_owned_wrappers() {
    let old_gpu = r#"use package(ProfileFixture).profile.gpu as Gpu
fn bad(info: GpuDeviceInfo, limits: DeviceLimits) -> Result<OwnedDevice<GpuDevice>, GpuError> !{gpu} { Gpu.open(info, limits) }
"#;
    assert!(!resolved_profile_report("reml-profile-gpu", old_gpu));
    let borrowed_gui = r#"use package(ProfileFixture).profile.gui as Gui
fn reuse(application: Application) -> (Application, Result<Clipboard, AvailabilityError>) !{gui} { let result = Gui.clipboard(application); (application, result) }
"#;
    assert!(resolved_profile_report("reml-profile-gui", borrowed_gui));
}

#[test]
fn audio_clips_can_be_shared_by_two_layers() {
    let source = r#"use package(ProfileFixture).profile.audio as Audio
fn pair(s: &write AudioSession, wav: &bytes) -> Result<(AudioClip, AudioClip), AudioError> !{audio} {
  try let clip = Audio.decode(s, wav)
  Ok((clip, clip))
}
"#;
    assert!(resolved_profile_report("reml-profile-audio", source));
}

#[test]
fn graphics_close_and_finish_consume_the_owner_on_every_result() {
    for (package, domain, ty, api, result) in [
        (
            "reml-profile-audio",
            "audio",
            "AudioSession",
            "close",
            "Result<(), AudioError>",
        ),
        (
            "reml-profile-gpu",
            "gpu",
            "GpuDevice",
            "close",
            "Result<(), GpuError>",
        ),
        (
            "reml-profile-gui",
            "gui",
            "Application",
            "close",
            "Result<(), GuiError>",
        ),
        (
            "reml-profile-media",
            "media",
            "MediaDecoder",
            "finish",
            "Result<List<MediaFrame>, MediaError>",
        ),
    ] {
        let source = format!(
            "use package(ProfileFixture).profile.{domain} as P\n\
             fn duplicate(owner: {ty}) -> {result} !{{{domain}}} {{ \
               let _ = P.{api}(owner); P.{api}(owner) \
             }}\n"
        );
        let report = resolved_profile_typecheck(package, &source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "ownership.unique.use_after_move"),
            "{package}: {:?}",
            report.violations
        );
    }
}
