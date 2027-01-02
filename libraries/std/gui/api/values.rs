//! `std.gui.native` の宣言。窓、入力、描画、部品の配置を扱う低水準の操作。
//!
//! 画面を組み立てる `std.gui` は Reml で書き、この操作の上に置く。

use crate::stdlib::*;

use super::*;

const FAMILY: &str = "gui";
const MODULE: &str = "std.gui.native";
const SPEC: &str = "libraries/std/gui/reference.md";
const RUNTIME: &str = "libraries/std/gui/src/mod.rs";
const APPKIT_FIXTURE: &str = "tools/reml/tests/fixtures/graphics/system-appkit.reml";

/// 公開操作、ランタイムのシンボル、起動時の権限を受け取るか。
const OPERATIONS: &[(&str, &str, bool)] = &[
    (
        "std.gui.native.accessibility",
        "reml_std_gui_accessibility_v1",
        false,
    ),
    ("std.gui.native.activate", "reml_std_gui_activate_v1", false),
    (
        "std.gui.native.application",
        "reml_std_gui_application_v1",
        true,
    ),
    (
        "std.gui.native.clipboard",
        "reml_std_gui_clipboard_v1",
        false,
    ),
    ("std.gui.native.close", "reml_std_gui_close_v1", false),
    ("std.gui.native.compose", "reml_std_gui_compose_v1", false),
    (
        "std.gui.native.configure_game",
        "reml_std_gui_configure_game_v1",
        false,
    ),
    ("std.gui.native.controls", "reml_std_gui_controls_v1", false),
    ("std.gui.native.dispatch", "reml_std_gui_dispatch_v1", false),
    ("std.gui.native.events", "reml_std_gui_events_v1", false),
    ("std.gui.native.fill", "reml_std_gui_fill_v1", false),
    (
        "std.gui.native.game_frame",
        "reml_std_gui_game_frame_v1",
        false,
    ),
    ("std.gui.native.layer", "reml_std_gui_layer_v1", false),
    ("std.gui.native.notify", "reml_std_gui_notify_v1", false),
    (
        "std.gui.native.paint_image",
        "reml_std_gui_paint_image_v1",
        false,
    ),
    (
        "std.gui.native.paint_scene",
        "reml_std_gui_paint_scene_v1",
        false,
    ),
    (
        "std.gui.native.paint_text",
        "reml_std_gui_paint_text_v1",
        false,
    ),
    ("std.gui.native.receive", "reml_std_gui_receive_v1", false),
    ("std.gui.native.redraw", "reml_std_gui_redraw_v1", false),
    (
        "std.gui.native.request_close",
        "reml_std_gui_request_close_v1",
        false,
    ),
    (
        "std.gui.native.resolve_close",
        "reml_std_gui_resolve_close_v1",
        false,
    ),
    (
        "std.gui.native.select_renderer",
        "reml_std_gui_select_renderer_v1",
        false,
    ),
    (
        "std.gui.native.set_revision",
        "reml_std_gui_set_revision_v1",
        false,
    ),
    (
        "std.gui.native.stop_game",
        "reml_std_gui_stop_game_v1",
        false,
    ),
    ("std.gui.native.tree", "reml_std_gui_tree_v1", false),
    ("std.gui.native.window", "reml_std_gui_window_v1", false),
    (
        "std.gui.native.window_key",
        "reml_std_gui_window_key_v1",
        false,
    ),
    (
        "std.gui.native.with_frame",
        "reml_std_gui_with_frame_v1",
        false,
    ),
];

const ERROR_KINDS: &[&str] = &[
    "Unsupported",
    "Unavailable",
    "Denied",
    "InvalidOptions",
    "WrongThread",
    "Closed",
    "LimitExceeded",
    "ProviderFailure",
];

const MESSAGE_KINDS: &[&str] = &[
    "Empty",
    "End",
    "Wake",
    "Redraw",
    "Resize",
    "Focus",
    "KeyDown",
    "KeyUp",
    "Command",
    "PointerDown",
    "PointerMove",
    "PointerUp",
    "Scroll",
    "CloseRequest",
    "Closed",
    "InputLost",
    "CloseNotice",
    "Activated",
    "Edited",
];

const RENDERERS: &[&str] = &["Cpu", "Gpu", "Auto"];
const GUI_EVENTS: &[&str] = &["Wake", "CloseRequested", "RedrawRequested"];

pub(super) fn values() -> impl Iterator<Item = &'static str> {
    OPERATIONS.iter().map(|(path, _, _)| *path)
}

/// 起動時の権限を引数の最後に受け取るシンボルか。
pub(super) fn takes_launch_id(symbol: &str) -> bool {
    OPERATIONS
        .iter()
        .any(|(_, name, launch)| *launch && *name == symbol)
}

/// 窓を開ける対象か。`desktop` は、描画のライブラリを組み込んだランタイムかを表す。
pub fn gui_target_supported(desktop: bool) -> bool {
    let abi = if cfg!(target_env = "gnu") {
        "gnu"
    } else if cfg!(target_env = "msvc") {
        "msvc"
    } else {
        ""
    };
    target_supported(
        std::env::consts::OS,
        std::env::consts::ARCH,
        abi,
        desktop,
        cfg!(feature = "windows-gui-probe"),
    )
}

fn target_supported(os: &str, arch: &str, abi: &str, desktop: bool, probe: bool) -> bool {
    match (os, arch, abi) {
        ("macos", "aarch64", _) => true,
        ("linux", "aarch64", "gnu") => desktop,
        ("windows", "x86_64", "msvc") => desktop && probe,
        _ => false,
    }
}

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces: Vec<_> = values()
        .map(|path| {
            surface(
                StdlibCategory::Value,
                path,
                MODULE.into(),
                SurfaceDeclaration::ValueIdentity,
            )
        })
        .collect();
    surfaces.extend([
        record(
            "ApplicationOptions",
            vec![
                ("identifier", named("Str")),
                ("display_name", named("Str")),
                ("background", boolean()),
            ],
        ),
        opaque("Application", &[]),
        opaque("Window", &[]),
        opaque("Canvas", &[]),
        record(
            "GuiMessage",
            vec![
                ("kind", named("GuiMessageKind")),
                ("sequence", integer()),
                ("window_id", integer()),
                ("generation", integer()),
                ("serial", integer()),
                ("revision", integer()),
                ("width", integer()),
                ("height", integer()),
                ("scale", float()),
                ("focused", boolean()),
                ("code", integer()),
                ("modifiers", integer()),
                ("characters", named("Str")),
                ("repeat", boolean()),
                ("extend", boolean()),
                ("pointer_id", integer()),
                ("button", integer()),
                ("clicks", integer()),
                ("x", float()),
                ("y", float()),
                ("dx", float()),
                ("dy", float()),
                ("precise", boolean()),
                ("lost", integer()),
            ],
        ),
        record(
            "GameBinding",
            vec![("source", integer()), ("action", integer())],
        ),
        record(
            "GameTick",
            vec![
                ("number", integer()),
                ("held", list(integer())),
                ("edges", list(integer())),
                ("polls", list(integer())),
            ],
        ),
        record(
            "GameFrame",
            vec![
                ("event", named("GuiMessage")),
                ("updates", integer()),
                ("skipped", integer()),
                ("draw", boolean()),
                ("running", boolean()),
                ("reset", boolean()),
                ("device", integer()),
                ("button", integer()),
                ("down", boolean()),
                ("disconnected", boolean()),
                ("poll", integer()),
                ("pending", boolean()),
                ("ticks", list(named("GameTick"))),
            ],
        ),
        record(
            "PaintImage",
            vec![
                ("x", integer()),
                ("y", integer()),
                ("width", integer()),
                ("height", integer()),
                ("scale", integer()),
                ("pixels", list(integer())),
            ],
        ),
        record(
            "PaintMesh",
            vec![
                ("vertices", list(float())),
                ("indices", list(integer())),
                ("instances", list(float())),
            ],
        ),
        record(
            "PaintScene",
            vec![
                ("view", list(float())),
                ("fov_y", float()),
                ("near", float()),
                ("far", float()),
                ("ambient", float()),
                ("background", integer()),
                ("lights", list(float())),
                ("meshes", list(named("PaintMesh"))),
            ],
        ),
        record(
            "PaintText",
            vec![
                ("x", integer()),
                ("baseline", integer()),
                ("size", integer()),
                ("argb", integer()),
                ("label", named("Str")),
            ],
        ),
        record(
            "GuiNode",
            vec![
                ("kind", integer()),
                ("children", integer()),
                ("width", integer()),
                ("height", integer()),
                ("padding", integer()),
                ("gap", integer()),
                ("grow", integer()),
                ("offset", integer()),
                ("key", integer()),
                ("align", integer()),
                ("label", named("Str")),
                ("enabled", boolean()),
            ],
        ),
        record(
            "GuiControl",
            vec![
                ("key", integer()),
                ("label", named("Str")),
                ("button", boolean()),
                ("enabled", boolean()),
            ],
        ),
        record(
            "PaintRect",
            vec![
                ("x", integer()),
                ("y", integer()),
                ("width", integer()),
                ("height", integer()),
                ("argb", integer()),
            ],
        ),
        record(
            "WindowKey",
            vec![("window_id", integer()), ("generation", integer())],
        ),
        record(
            "GuiSelection",
            vec![("renderer", named("GuiRenderer")), ("reason", named("Str"))],
        ),
        sum("GuiMessageKind", MESSAGE_KINDS),
        sum("GuiRenderer", RENDERERS),
        opaque("Clipboard", &[]),
        record(
            "AccessibilityTree",
            vec![
                ("root_role", named("Str")),
                ("node_count", integer()),
                ("generation", integer()),
                ("text", named("Str")),
            ],
        ),
        record(
            "GuiError",
            vec![
                ("kind", named("GuiErrorKind")),
                ("code", named("Str")),
                ("message", named("Str")),
                (
                    "context",
                    TypeExpr::named("Map", vec![named("Str"), named("Str")]),
                ),
            ],
        ),
        sum("GuiErrorKind", ERROR_KINDS),
        record(
            "WindowOptions",
            vec![
                ("title", named("Str")),
                ("width", integer()),
                ("height", integer()),
                ("visible", boolean()),
            ],
        ),
        opaque("EventStream", &["T"]),
        sum("GuiEvent", GUI_EVENTS),
        record(
            "Notification",
            vec![("title", named("Str")), ("body", named("Str"))],
        ),
    ]);
    for (owner, variants) in [
        ("GuiErrorKind", ERROR_KINDS),
        ("GuiEvent", GUI_EVENTS),
        ("GuiMessageKind", MESSAGE_KINDS),
        ("GuiRenderer", RENDERERS),
    ] {
        surfaces.extend(variants.iter().enumerate().map(|(tag, variant)| {
            surface(
                StdlibCategory::Constructor,
                &format!("{owner}::{variant}"),
                format!("{MODULE}.{owner}"),
                SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
            )
        }));
    }
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let frontend = surfaces
        .iter()
        .map(|surface| {
            let value = surface.category == StdlibCategory::Value;
            FrontendSemantics {
                surface_key: surface.key.clone(),
                signature: value.then(|| signature(&surface.canonical_path)),
                binding: if value {
                    FrontendBinding::Generated
                } else {
                    FrontendBinding::None
                },
                registration_phase: match surface.category {
                    StdlibCategory::Type => RegistrationPhase::StdlibType,
                    StdlibCategory::Constructor => RegistrationPhase::Constructor,
                    _ => RegistrationPhase::DependentValue,
                },
                depends_on: Vec::new(),
                produces: Vec::new(),
                aliases: Vec::new(),
                fingerprint_policy: FingerprintPolicy::Exact,
                source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_gui".into(),
            }
        })
        .collect();

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: values().map(execution).collect(),
        artifact_abis: OPERATIONS
            .iter()
            .map(|(path, symbol, launch)| artifact_abi(path, symbol, *launch))
            .collect(),
    }
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

fn integer() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::Int)
}

fn boolean() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::Bool)
}

fn float() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::Float)
}

fn unit() -> TypeExpr {
    TypeExpr::primitive(PrimitiveType::Unit)
}

fn list(item: TypeExpr) -> TypeExpr {
    TypeExpr::named("List", vec![item])
}

pub(super) fn signature(path: &str) -> Signature {
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let (parameters, output, effects, ownership) = match path {
        "std.gui.native.accessibility" => (
            vec![parameter("window", named("Window"))],
            result(named("AccessibilityTree"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "std.gui.native.application" => (
            vec![parameter("options", named("ApplicationOptions"))],
            result(named("Application"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "std.gui.native.clipboard" => (
            vec![parameter("application", named("Application"))],
            result(named("Clipboard"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "std.gui.native.close" => (
            vec![parameter("application", named("Application"))],
            result(unit(), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Owned],
        ),
        "std.gui.native.dispatch" => (
            vec![
                parameter("application", named("Application")),
                parameter("event", named("GuiEvent")),
            ],
            result(unit(), named("GuiError")),
            vec!["gui"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.gui.native.events" => (
            vec![parameter("application", named("Application"))],
            result(
                TypeExpr::named("EventStream", vec![named("GuiEvent")]),
                named("GuiError"),
            ),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "std.gui.native.notify" => (
            vec![
                parameter("application", named("Application")),
                parameter("notification", named("Notification")),
            ],
            result(unit(), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gui.native.activate" => (
            vec![
                parameter("window", named("Window")),
                parameter("key", integer()),
            ],
            result(boolean(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "std.gui.native.compose" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter("nodes", list(named("GuiNode"))),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.gui.native.layer" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter("key", integer()),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Owned],
        ),
        "std.gui.native.tree" => (
            vec![
                parameter("window", named("Window")),
                parameter("nodes", list(named("GuiNode"))),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gui.native.controls" => (
            vec![
                parameter("window", named("Window")),
                parameter("items", list(named("GuiControl"))),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gui.native.configure_game" => (
            vec![
                parameter("window", named("Window")),
                parameter("hz", integer()),
                parameter("bindings", list(named("GameBinding"))),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Owned, Ownership::Borrowed],
        ),
        "std.gui.native.game_frame" => (
            vec![
                parameter("window", named("Window")),
                parameter(
                    "stream",
                    TypeExpr::named("EventStream", vec![named("GuiEvent")]),
                ),
                parameter("paused", boolean()),
            ],
            result(named("GameFrame"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Owned],
        ),
        "std.gui.native.paint_text"
        | "std.gui.native.paint_image"
        | "std.gui.native.paint_scene" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter(
                    "item",
                    named(match path {
                        "std.gui.native.paint_text" => "PaintText",
                        "std.gui.native.paint_image" => "PaintImage",
                        _ => "PaintScene",
                    }),
                ),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.gui.native.fill" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter("rect", named("PaintRect")),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "std.gui.native.receive" => (
            vec![
                parameter(
                    "stream",
                    TypeExpr::named("EventStream", vec![named("GuiEvent")]),
                ),
                parameter("timeout_ms", integer()),
            ],
            result(named("GuiMessage"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "std.gui.native.redraw" | "std.gui.native.request_close" | "std.gui.native.stop_game" => (
            vec![parameter("window", named("Window"))],
            result(unit(), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "std.gui.native.resolve_close" => (
            vec![
                parameter("window", named("Window")),
                parameter("request", named("GuiMessage")),
                parameter("accept", boolean()),
            ],
            result(boolean(), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Owned],
        ),
        "std.gui.native.select_renderer" => (
            vec![
                parameter("window", named("Window")),
                parameter("renderer", named("GuiRenderer")),
            ],
            result(named("GuiSelection"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "std.gui.native.set_revision" => (
            vec![
                parameter("window", named("Window")),
                parameter("revision", integer()),
            ],
            result(unit(), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "std.gui.native.window_key" => (
            vec![parameter("window", named("Window"))],
            result(named("WindowKey"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "std.gui.native.with_frame" => (
            vec![
                parameter("window", named("Window")),
                parameter(
                    "paint",
                    TypeExpr::Function {
                        parameters: vec![TypeExpr::named("WriteRef", vec![named("Canvas")])],
                        result: Box::new(result(TypeExpr::variable("T"), named("GuiError"))),
                        effects: EffectSet {
                            effects: Vec::new(),
                            open_row: Some("e".into()),
                        },
                    },
                ),
            ],
            result(TypeExpr::variable("T"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.gui.native.window" => (
            vec![
                parameter("application", named("Application")),
                parameter("options", named("WindowOptions")),
            ],
            result(named("Window"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        _ => unreachable!("std.gui.native の固定した操作"),
    };
    let scoped = path == "std.gui.native.with_frame";
    Signature {
        id: path.into(),
        type_parameters: scoped
            .then(|| TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            })
            .into_iter()
            .collect(),
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(String::from).collect(),
            open_row: scoped.then(|| "e".into()),
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn wayland_availability(path: &str) -> TargetAvailability {
    let (status, fixture) = match path {
        "std.gui.native.accessibility" | "std.gui.native.clipboard" | "std.gui.native.notify" => (
            Availability::Unsupported,
            "tools/reml/tests/fixtures/graphics/system-wayland.reml",
        ),
        "std.gui.native.tree" | "std.gui.native.layer" | "std.gui.native.compose" => {
            (Availability::Supported, "libraries/std/gui/gui.reml")
        }
        "std.gui.native.paint_scene" => (
            Availability::Supported,
            "libraries/packages/reml-3d/scene3d.reml",
        ),
        "std.gui.native.configure_game" | "std.gui.native.game_frame" => (
            Availability::Supported,
            "libraries/packages/reml-game/game.reml",
        ),
        "std.gui.native.activate" | "std.gui.native.controls" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/graphics/system-tickets.reml",
        ),
        "std.gui.native.paint_image" | "std.gui.native.paint_text" | "std.gui.native.stop_game" => {
            (
                Availability::Supported,
                "tools/reml/tests/fixtures/graphics/system-game.reml",
            )
        }
        "std.gui.native.application"
        | "std.gui.native.close"
        | "std.gui.native.dispatch"
        | "std.gui.native.events"
        | "std.gui.native.fill"
        | "std.gui.native.receive"
        | "std.gui.native.redraw"
        | "std.gui.native.request_close"
        | "std.gui.native.resolve_close"
        | "std.gui.native.select_renderer"
        | "std.gui.native.set_revision"
        | "std.gui.native.window"
        | "std.gui.native.window_key"
        | "std.gui.native.with_frame" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/graphics/system-canvas.reml",
        ),
        _ => (Availability::NotAudited, ""),
    };
    let reason = match status {
        Availability::Supported => {
            "Wayland と Reskia を組み込んだ Linux GNU arm64 の LLVM AOT で検証"
        }
        Availability::Unsupported => "Wayland ではこの OS の機能に接続していない",
        _ => "Wayland 上の公開例による検証が必要",
    };
    TargetAvailability {
        target: "linux-gnu-arm64-wayland".into(),
        availability: AvailabilityEvidence {
            status,
            reason: reason.into(),
            owner: MODULE.into(),
            evidence: if fixture.is_empty() {
                Vec::new()
            } else {
                vec![fixture.into()]
            },
            reopen_condition: "Wayland の公開例または OS 機能の検証範囲が変わる".into(),
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "対応する窓の API または対象環境が変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let fixture = APPKIT_FIXTURE;
    let unchecked = "GUI の操作は LLVM AOT だけで確かめている";
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: abi_key(path),
        },
        availability: AvailabilityContract {
            engines: vec![
                engine(
                    Engine::Frontend,
                    Availability::Supported,
                    "契約から署名を登録する",
                    &["compiler/frontend/tests/typeck_std_gui.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムが OS の窓を呼ぶ",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "macOS arm64 の実機で確かめた",
                    &[fixture],
                ),
                engine(Engine::Jit, Availability::NotAudited, unchecked, &[]),
                engine(
                    Engine::Interpreter,
                    Availability::NotAudited,
                    unchecked,
                    &[],
                ),
                engine(Engine::Wasm, Availability::NotAudited, unchecked, &[]),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64".into(),
                    availability: evidence(Availability::Supported, "AppKit を使う", &[fixture]),
                },
                wayland_availability(path),
                TargetAvailability {
                    target: "other".into(),
                    availability: evidence(
                        Availability::Unsupported,
                        "実行時に `GuiErrorKind.Unsupported` を返す",
                        &[RUNTIME],
                    ),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), fixture.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/gui.rs".into(),
    }
}

fn abi_key(path: &str) -> AbiKey {
    AbiKey::new(format!("abi:std:gui:value:{path}"))
}

fn artifact_abi(path: &str, symbol: &str, launch: bool) -> ArtifactAbiContractV3 {
    let value = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let Signature {
        parameters,
        ownership,
        ..
    } = signature(path);
    let parameters = parameters
        .into_iter()
        .zip(ownership.parameters)
        .map(|(parameter, ownership)| AbiParameter {
            name: parameter.name,
            ty: value(),
            ownership,
        })
        .chain(launch.then(|| AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        }))
        .collect();
    ArtifactAbiContractV3 {
        abi_key: abi_key(path),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: value(),
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "all-supported-native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-gui-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/native/generated/v3/gui.mk".into(),
    }
}

fn surface(
    category: StdlibCategory,
    path: &str,
    namespace: String,
    declaration: SurfaceDeclaration,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(category, path),
        canonical_path: path.into(),
        category,
        stability: Stability::Experimental,
        namespace,
        catalog_family: FAMILY.into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration,
        specification_owner: SPEC.into(),
    }
}

fn type_surface(
    name: &str,
    type_parameters: &[&str],
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    surface(
        StdlibCategory::Type,
        name,
        MODULE.into(),
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: type_parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            declaration,
        }),
    )
}

fn record(name: &str, fields: Vec<(&str, TypeExpr)>) -> SurfaceCatalogEntry {
    let fields = fields
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect();
    type_surface(name, &[], TypeDeclarationKind::Record { fields })
}

fn opaque(name: &str, type_parameters: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        type_parameters,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("{RUNTIME}:{name}"),
        },
    )
}

fn sum(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        name,
        &[],
        TypeDeclarationKind::Sum {
            constructors: variants
                .iter()
                .map(|variant| {
                    SurfaceKey::from_category_path(
                        StdlibCategory::Constructor,
                        &format!("{name}::{variant}"),
                    )
                })
                .collect(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_evidence_names_each_operation() {
        let mut unsupported = Vec::new();
        for path in values() {
            let entry = wayland_availability(path).availability;
            match entry.status {
                Availability::Unsupported => unsupported.push(path),
                Availability::Supported => {
                    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../..")
                        .join(&entry.evidence[0]);
                    let source = std::fs::read_to_string(source).unwrap();
                    let (module, name) = path.rsplit_once('.').unwrap();
                    let alias = source
                        .split_once(&format!("use {module} as "))
                        .unwrap_or_else(|| {
                            panic!("{path}: {} に use がありません", entry.evidence[0])
                        })
                        .1
                        .split_whitespace()
                        .next()
                        .unwrap();
                    assert!(source.contains(&format!("{alias}.{name}")), "{path}");
                }
                _ => panic!("{path} の確認が済んでいません"),
            }
        }
        assert_eq!(
            unsupported,
            [
                "std.gui.native.accessibility",
                "std.gui.native.clipboard",
                "std.gui.native.notify"
            ]
        );
    }

    #[test]
    fn windows_open_only_on_checked_targets() {
        for probe in [false, true] {
            assert!(target_supported("macos", "aarch64", "", true, probe));
            assert!(target_supported("linux", "aarch64", "gnu", true, probe));
            assert_eq!(
                target_supported("windows", "x86_64", "msvc", true, probe),
                probe
            );
            for (os, arch, abi) in [("linux", "aarch64", "gnu"), ("windows", "x86_64", "msvc")] {
                assert!(!target_supported(os, arch, abi, false, probe));
            }
            for (os, arch, abi) in [
                ("macos", "x86_64", ""),
                ("linux", "x86_64", "gnu"),
                ("linux", "aarch64", "musl"),
                ("windows", "aarch64", "msvc"),
                ("windows", "x86_64", "gnu"),
            ] {
                assert!(!target_supported(os, arch, abi, true, probe));
            }
        }
    }

    #[test]
    fn the_contract_is_valid_and_keeps_its_ownership() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("std.gui.native の契約");
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 28);
        assert_eq!(count(StdlibCategory::Type), 27);
        assert_eq!(count(StdlibCategory::Constructor), 33);
        for (path, ownership) in [
            ("std.gui.native.accessibility", Ownership::Borrowed),
            ("std.gui.native.clipboard", Ownership::Borrowed),
            ("std.gui.native.close", Ownership::Owned),
            ("std.gui.native.events", Ownership::Borrowed),
        ] {
            assert_eq!(signature(path).ownership.parameters, [ownership], "{path}");
        }
    }
}
