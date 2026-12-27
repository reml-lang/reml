//! `reml-profile-gpu` / `reml-profile-gui` runtime-profile contracts.
//!
//! This surface is separate from the checked core standard library. The frontend
//! and backend enable each namespace only when its artifact resolves.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationPhase,
    StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey, TypeDeclaration,
    TypeDeclarationKind,
};

#[path = "../../../../libraries/std/audio/catalog.rs"]
mod audio;
pub(super) use audio::AUDIO_VALUES;
pub use audio::{
    AUDIO_ABI_VARIANT, AUDIO_CONFORMANCE_MASK, AUDIO_NAMESPACE, AUDIO_PROFILE_ID,
    AUDIO_SYSTEM_MASK, SYSTEM_AUDIO_LAUNCH_SYMBOL,
};

pub const GPU_PROFILE_ID: &str = "reml-profile-gpu";
pub const GPU_NAMESPACE: &str = "profile.gpu";
pub const GPU_ABI_VARIANT: &str = "reml-profile-gpu-0.1-v3";
pub const GUI_PROFILE_ID: &str = "reml-profile-gui";
pub const GUI_NAMESPACE: &str = "profile.gui";
pub const GUI_ABI_VARIANT: &str = "reml-profile-gui-0.1-v4";
pub const MEDIA_PROFILE_ID: &str = "reml-profile-media";
pub const MEDIA_NAMESPACE: &str = "profile.media";
pub const MEDIA_ABI_VARIANT: &str = "reml-profile-media-0.1-v2";
pub const GRAPHICS_PROFILE_VERSION: &str = "0.1.x";

/// 依存成果物が要求する提供元。
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsProfileProvider {
    Conformance,
    System,
}

impl GraphicsProfileProvider {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Conformance => "explicit-deterministic-in-process-conformance",
            Self::System => "system",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct GraphicsProfileArtifact {
    pub abi_variant: String,
    pub provider: GraphicsProfileProvider,
}

pub fn graphics_profile_abi(package: &str) -> Option<&'static str> {
    match package {
        GPU_PROFILE_ID => Some(GPU_ABI_VARIANT),
        GUI_PROFILE_ID => Some(GUI_ABI_VARIANT),
        MEDIA_PROFILE_ID => Some(MEDIA_ABI_VARIANT),
        AUDIO_PROFILE_ID => Some(AUDIO_ABI_VARIANT),
        _ => None,
    }
}

/// プロファイル操作の引数について、型検査とネイティブABIが共有する所有権契約。
pub fn graphics_parameter_ownership(
    id: reml_api_ids::StdApiId,
    index: usize,
) -> Option<Ownership> {
    use std::collections::BTreeMap;
    use std::sync::LazyLock;

    static PARAMETERS: LazyLock<BTreeMap<reml_api_ids::StdApiId, Vec<Ownership>>> =
        LazyLock::new(|| {
            [GPU_VALUES, GUI_VALUES, MEDIA_VALUES, AUDIO_VALUES]
                .into_iter()
                .flatten()
                .map(|path| {
                    (
                        reml_api_ids::StdApiId::from_canonical_path(path),
                        signature(path).ownership.parameters,
                    )
                })
                .collect()
        });
    PARAMETERS.get(&id)?.get(index).copied()
}

pub fn graphics_profile_version_supported(version: &str) -> bool {
    let core = match version.split_once('+') {
        Some((core, build)) => {
            if !build.split('.').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            }) {
                return false;
            }
            core
        }
        None => version,
    };
    core.strip_prefix("0.1.").is_some_and(|patch| {
        (patch == "0" || !patch.starts_with('0'))
            && patch.bytes().all(|byte| byte.is_ascii_digit())
            && patch.parse::<u64>().is_ok()
    })
}

pub const GPU_CONFORMANCE_MASK: u64 = 1;
pub const GUI_CONFORMANCE_MASK: u64 = 2;
pub const MEDIA_CONFORMANCE_MASK: u64 = 4;
pub const GPU_SYSTEM_MASK: u64 = 8;
pub const MEDIA_SYSTEM_MASK: u64 = 16;
pub const GUI_SYSTEM_MASK: u64 = 32;
pub const SYSTEM_GRAPHICS_LAUNCH_SYMBOL: &str = "reml_capture_graphics_launch_v2";
pub const SYSTEM_MEDIA_LAUNCH_SYMBOL: &str = "reml_capture_graphics_launch_v3";
pub const SYSTEM_GUI_LAUNCH_SYMBOL: &str = "reml_capture_graphics_launch_v4";

/// 追加構成を要する GUI の system 提供元。実 OS 検証済みの判定とは分離する。
pub fn graphics_desktop_target(package: &str, desktop: bool) -> bool {
    let abi = if cfg!(target_env = "gnu") {
        "gnu"
    } else if cfg!(target_env = "msvc") {
        "msvc"
    } else {
        ""
    };
    desktop
        && desktop_system(
            package,
            std::env::consts::OS,
            std::env::consts::ARCH,
            abi,
            cfg!(feature = "windows-gui-probe"),
        )
}

fn desktop_system(package: &str, os: &str, arch: &str, abi: &str, probe: bool) -> bool {
    package == GUI_PROFILE_ID
        && match (os, arch, abi) {
            ("linux", "aarch64", "gnu") => true,
            ("windows", "x86_64", "msvc") => probe,
            _ => false,
        }
}

/// 追加の構成条件なしで公開 LLVM AOT の検証を終えた対象。
pub fn graphics_target_supported(package: &str, os: &str, arch: &str) -> bool {
    match package {
        GUI_PROFILE_ID => matches!((os, arch), ("macos", "aarch64")),
        GPU_PROFILE_ID | MEDIA_PROFILE_ID | AUDIO_PROFILE_ID => {
            matches!((os, arch), ("macos", "aarch64"))
        }
        _ => false,
    }
}

pub fn graphics_conformance_mask(package: &str) -> u64 {
    match package {
        GPU_PROFILE_ID => GPU_CONFORMANCE_MASK,
        GUI_PROFILE_ID => GUI_CONFORMANCE_MASK,
        MEDIA_PROFILE_ID => MEDIA_CONFORMANCE_MASK,
        AUDIO_PROFILE_ID => AUDIO_CONFORMANCE_MASK,
        _ => 0,
    }
}

pub fn graphics_provider_mask(package: &str, provider: GraphicsProfileProvider) -> u64 {
    match provider {
        GraphicsProfileProvider::Conformance => graphics_conformance_mask(package),
        GraphicsProfileProvider::System => match package {
            GPU_PROFILE_ID => GPU_SYSTEM_MASK,
            MEDIA_PROFILE_ID => MEDIA_SYSTEM_MASK,
            AUDIO_PROFILE_ID => AUDIO_SYSTEM_MASK,
            GUI_PROFILE_ID => GUI_SYSTEM_MASK,
            _ => 0,
        },
    }
}

const SPEC_OWNER: &str = "runtime/profiles/gpu-gui/reference.md";
const FIRST_SCOPE: &str = "P50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-001";
const SECOND_SCOPE: &str = "P50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-002";
const THIRD_SCOPE: &str = "P50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-003";
const GPU_RUNTIME_OWNER: &str = "runtime/profiles/gpu/src/mod.rs";
const GPU_METAL_FIXTURE: &str = "tools/reml/tests/fixtures/graphics/system-metal.reml";
const GUI_APPKIT_FIXTURE: &str = "tools/reml/tests/fixtures/graphics/system-appkit.reml";
const MEDIA_IMAGEIO_FIXTURE: &str =
    "tools/reml/tests/fixtures/graphics/system-imageio.reml";
const GUI_RUNTIME_OWNER: &str = "runtime/profiles/gui/src/mod.rs";
const MEDIA_RUNTIME_OWNER: &str = "runtime/profiles/media/src/mod.rs";

pub(super) const GPU_VALUES: &[&str] = &[
    "profile.gpu.affine_into",
    "profile.gpu.close",
    "profile.gpu.devices",
    "profile.gpu.download",
    "profile.gpu.open",
    "profile.gpu.submit",
    "profile.gpu.upload",
    "profile.gpu.wait",
    "profile.gpu.with_device",
    "profile.gpu.zeros",
];
pub(super) const GUI_VALUES: &[&str] = &[
    "profile.gui.accessibility",
    "profile.gui.activate",
    "profile.gui.application",
    "profile.gui.clipboard",
    "profile.gui.close",
    "profile.gui.controls",
    "profile.gui.tree",
    "profile.gui.compose",
    "profile.gui.layer",
    "profile.gui.dispatch",
    "profile.gui.events",
    "profile.gui.fill",
    "profile.gui.configure_game",
    "profile.gui.game_frame",
    "profile.gui.paint_image",
    "profile.gui.paint_scene",
    "profile.gui.paint_text",
    "profile.gui.stop_game",
    "profile.gui.notify",
    "profile.gui.receive",
    "profile.gui.redraw",
    "profile.gui.request_close",
    "profile.gui.resolve_close",
    "profile.gui.select_renderer",
    "profile.gui.set_revision",
    "profile.gui.window",
    "profile.gui.window_key",
    "profile.gui.with_frame",
];
pub(super) const MEDIA_VALUES: &[&str] = &[
    "profile.media.decode",
    "profile.media.decoder",
    "profile.media.decoders",
    "profile.media.finish",
];
const GPU_ERROR_KINDS: &[&str] = &[
    "ProviderMissing",
    "Unsupported",
    "Unavailable",
    "Denied",
    "InvalidDescriptor",
    "InvalidLimits",
    "InvalidCommands",
    "Busy",
    "Timeout",
    "Closed",
    "ProviderFailure",
];
const GUI_ERROR_KINDS: &[&str] = &[
    "ProviderMissing",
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
const MEDIA_ERROR_KINDS: &[&str] = &[
    "ProviderMissing",
    "Unsupported",
    "Unavailable",
    "Denied",
    "InvalidFormat",
    "InvalidOptions",
    "InvalidInput",
    "LimitExceeded",
    "Closed",
    "ProviderFailure",
];

#[derive(Clone, Copy)]
enum Profile {
    Gpu,
    Gui,
    Media,
    Audio,
}

impl Profile {
    fn id(self) -> &'static str {
        match self {
            Self::Gpu => GPU_PROFILE_ID,
            Self::Gui => GUI_PROFILE_ID,
            Self::Media => MEDIA_PROFILE_ID,
            Self::Audio => AUDIO_PROFILE_ID,
        }
    }

    fn namespace(self) -> &'static str {
        match self {
            Self::Gpu => GPU_NAMESPACE,
            Self::Gui => GUI_NAMESPACE,
            Self::Media => MEDIA_NAMESPACE,
            Self::Audio => AUDIO_NAMESPACE,
        }
    }

    fn abi_variant(self) -> &'static str {
        match self {
            Self::Gpu => GPU_ABI_VARIANT,
            Self::Gui => GUI_ABI_VARIANT,
            Self::Media => MEDIA_ABI_VARIANT,
            Self::Audio => AUDIO_ABI_VARIANT,
        }
    }

    fn runtime_owner(self) -> &'static str {
        match self {
            Self::Gpu => GPU_RUNTIME_OWNER,
            Self::Gui => GUI_RUNTIME_OWNER,
            Self::Media => MEDIA_RUNTIME_OWNER,
            Self::Audio => "runtime/profiles/audio/src/mod.rs",
        }
    }

    fn values(self) -> &'static [&'static str] {
        match self {
            Self::Gpu => GPU_VALUES,
            Self::Gui => GUI_VALUES,
            Self::Media => MEDIA_VALUES,
            Self::Audio => AUDIO_VALUES,
        }
    }

    fn family(self) -> &'static str {
        match self {
            Self::Gpu => "profile-gpu",
            Self::Gui => "profile-gui",
            Self::Media => "profile-media",
            Self::Audio => "profile-audio",
        }
    }
}

pub fn gpu_contract() -> StdlibContractV3 {
    catalog(Profile::Gpu)
}

pub fn gui_contract() -> StdlibContractV3 {
    catalog(Profile::Gui)
}

pub fn audio_contract() -> StdlibContractV3 {
    catalog(Profile::Audio)
}

pub fn media_contract() -> StdlibContractV3 {
    catalog(Profile::Media)
}

fn catalog(profile: Profile) -> StdlibContractV3 {
    let mut surfaces = profile
        .values()
        .iter()
        .map(|path| value_surface(profile, path))
        .collect::<Vec<_>>();
    match profile {
        Profile::Gpu => {
            surfaces.extend([
                record_type(profile, "GpuDeviceInfo", gpu_device_info_fields()),
                record_type(profile, "DeviceLimits", device_limits_fields()),
                record_type(profile, "CommandBuffer", command_buffer_fields()),
                opaque_type(profile, "GpuDevice"),
                generic_opaque_type(profile, "GpuBuffer", "T"),
                opaque_type(profile, "Submission"),
                record_type(profile, "GpuError", error_fields("GpuErrorKind")),
                sum_type(profile, "GpuErrorKind", GPU_ERROR_KINDS),
            ]);
            surfaces.extend(enum_constructors(profile, "GpuErrorKind", GPU_ERROR_KINDS));
        }
        Profile::Gui => {
            surfaces.extend([
                record_type(profile, "ApplicationOptions", application_options_fields()),
                opaque_type(profile, "Application"),
                opaque_type(profile, "Window"),
                opaque_type(profile, "Canvas"),
                record_type(
                    profile,
                    "GuiMessage",
                    fields(vec![
                        ("kind", TypeExpr::named("GuiMessageKind", Vec::new())),
                        ("sequence", TypeExpr::primitive(PrimitiveType::Int)),
                        ("window_id", TypeExpr::primitive(PrimitiveType::Int)),
                        ("generation", TypeExpr::primitive(PrimitiveType::Int)),
                        ("serial", TypeExpr::primitive(PrimitiveType::Int)),
                        ("revision", TypeExpr::primitive(PrimitiveType::Int)),
                        ("width", TypeExpr::primitive(PrimitiveType::Int)),
                        ("height", TypeExpr::primitive(PrimitiveType::Int)),
                        ("scale", TypeExpr::primitive(PrimitiveType::Float)),
                        ("focused", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("code", TypeExpr::primitive(PrimitiveType::Int)),
                        ("modifiers", TypeExpr::primitive(PrimitiveType::Int)),
                        ("characters", text()),
                        ("repeat", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("extend", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("pointer_id", TypeExpr::primitive(PrimitiveType::Int)),
                        ("button", TypeExpr::primitive(PrimitiveType::Int)),
                        ("clicks", TypeExpr::primitive(PrimitiveType::Int)),
                        ("x", TypeExpr::primitive(PrimitiveType::Float)),
                        ("y", TypeExpr::primitive(PrimitiveType::Float)),
                        ("dx", TypeExpr::primitive(PrimitiveType::Float)),
                        ("dy", TypeExpr::primitive(PrimitiveType::Float)),
                        ("precise", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("lost", TypeExpr::primitive(PrimitiveType::Int)),
                    ]),
                ),
                record_type(
                    profile,
                    "GameBinding",
                    fields(vec![
                        ("source", TypeExpr::primitive(PrimitiveType::Int)),
                        ("action", TypeExpr::primitive(PrimitiveType::Int)),
                    ]),
                ),
                record_type(
                    profile,
                    "GameTick",
                    fields(vec![
                        ("number", TypeExpr::primitive(PrimitiveType::Int)),
                        (
                            "held",
                            TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                        ),
                        (
                            "edges",
                            TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                        ),
                        (
                            "polls",
                            TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                        ),
                    ]),
                ),
                record_type(
                    profile,
                    "GameFrame",
                    fields(vec![
                        ("event", TypeExpr::named("GuiMessage", Vec::new())),
                        ("updates", TypeExpr::primitive(PrimitiveType::Int)),
                        ("skipped", TypeExpr::primitive(PrimitiveType::Int)),
                        ("draw", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("running", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("reset", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("device", TypeExpr::primitive(PrimitiveType::Int)),
                        ("button", TypeExpr::primitive(PrimitiveType::Int)),
                        ("down", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("disconnected", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("poll", TypeExpr::primitive(PrimitiveType::Int)),
                        ("pending", TypeExpr::primitive(PrimitiveType::Bool)),
                        (
                            "ticks",
                            TypeExpr::named("List", vec![TypeExpr::named("GameTick", Vec::new())]),
                        ),
                    ]),
                ),
                record_type(
                    profile,
                    "PaintImage",
                    fields(vec![
                        ("x", TypeExpr::primitive(PrimitiveType::Int)),
                        ("y", TypeExpr::primitive(PrimitiveType::Int)),
                        ("width", TypeExpr::primitive(PrimitiveType::Int)),
                        ("height", TypeExpr::primitive(PrimitiveType::Int)),
                        ("scale", TypeExpr::primitive(PrimitiveType::Int)),
                        (
                            "pixels",
                            TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                        ),
                    ]),
                ),
                record_type(
                    profile,
                    "PaintMesh",
                    fields(vec![
                        ("vertices", floats()),
                        (
                            "indices",
                            TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                        ),
                        ("instances", floats()),
                    ]),
                ),
                record_type(
                    profile,
                    "PaintScene",
                    fields(vec![
                        ("view", floats()),
                        ("fov_y", TypeExpr::primitive(PrimitiveType::Float)),
                        ("near", TypeExpr::primitive(PrimitiveType::Float)),
                        ("far", TypeExpr::primitive(PrimitiveType::Float)),
                        ("ambient", TypeExpr::primitive(PrimitiveType::Float)),
                        ("background", TypeExpr::primitive(PrimitiveType::Int)),
                        ("lights", floats()),
                        (
                            "meshes",
                            TypeExpr::named("List", vec![TypeExpr::named("PaintMesh", Vec::new())]),
                        ),
                    ]),
                ),
                record_type(
                    profile,
                    "PaintText",
                    fields(vec![
                        ("x", TypeExpr::primitive(PrimitiveType::Int)),
                        ("baseline", TypeExpr::primitive(PrimitiveType::Int)),
                        ("size", TypeExpr::primitive(PrimitiveType::Int)),
                        ("argb", TypeExpr::primitive(PrimitiveType::Int)),
                        ("label", text()),
                    ]),
                ),
                record_type(
                    profile,
                    "GuiNode",
                    fields(vec![
                        ("kind", TypeExpr::primitive(PrimitiveType::Int)),
                        ("children", TypeExpr::primitive(PrimitiveType::Int)),
                        ("width", TypeExpr::primitive(PrimitiveType::Int)),
                        ("height", TypeExpr::primitive(PrimitiveType::Int)),
                        ("padding", TypeExpr::primitive(PrimitiveType::Int)),
                        ("gap", TypeExpr::primitive(PrimitiveType::Int)),
                        ("grow", TypeExpr::primitive(PrimitiveType::Int)),
                        ("offset", TypeExpr::primitive(PrimitiveType::Int)),
                        ("key", TypeExpr::primitive(PrimitiveType::Int)),
                        ("align", TypeExpr::primitive(PrimitiveType::Int)),
                        ("label", text()),
                        ("enabled", TypeExpr::primitive(PrimitiveType::Bool)),
                    ]),
                ),
                record_type(
                    profile,
                    "GuiControl",
                    fields(vec![
                        ("key", TypeExpr::primitive(PrimitiveType::Int)),
                        ("label", text()),
                        ("button", TypeExpr::primitive(PrimitiveType::Bool)),
                        ("enabled", TypeExpr::primitive(PrimitiveType::Bool)),
                    ]),
                ),
                record_type(
                    profile,
                    "PaintRect",
                    fields(vec![
                        ("x", TypeExpr::primitive(PrimitiveType::Int)),
                        ("y", TypeExpr::primitive(PrimitiveType::Int)),
                        ("width", TypeExpr::primitive(PrimitiveType::Int)),
                        ("height", TypeExpr::primitive(PrimitiveType::Int)),
                        ("argb", TypeExpr::primitive(PrimitiveType::Int)),
                    ]),
                ),
                record_type(
                    profile,
                    "WindowKey",
                    fields(vec![
                        ("window_id", TypeExpr::primitive(PrimitiveType::Int)),
                        ("generation", TypeExpr::primitive(PrimitiveType::Int)),
                    ]),
                ),
                record_type(
                    profile,
                    "GuiSelection",
                    fields(vec![
                        ("renderer", TypeExpr::named("GuiRenderer", Vec::new())),
                        ("reason", text()),
                    ]),
                ),
                sum_type(profile, "GuiMessageKind", MESSAGE_KINDS),
                sum_type(profile, "GuiRenderer", RENDERERS),
                opaque_type(profile, "Clipboard"),
                record_type(profile, "AccessibilityTree", accessibility_tree_fields()),
                record_type(profile, "GuiError", error_fields("GuiErrorKind")),
                sum_type(profile, "GuiErrorKind", GUI_ERROR_KINDS),
                record_type(profile, "WindowOptions", window_options_fields()),
                generic_opaque_type(profile, "EventStream", "T"),
                sum_type(profile, "GuiEvent", GUI_EVENTS),
                record_type(profile, "Notification", notification_fields()),
            ]);
            surfaces.extend(enum_constructors(profile, "GuiErrorKind", GUI_ERROR_KINDS));
            surfaces.extend(enum_constructors(profile, "GuiEvent", GUI_EVENTS));
            surfaces.extend(enum_constructors(profile, "GuiMessageKind", MESSAGE_KINDS));
            surfaces.extend(enum_constructors(profile, "GuiRenderer", RENDERERS));
        }
        Profile::Audio => audio::types(&mut surfaces),
        Profile::Media => {
            surfaces.extend([
                record_type(profile, "MediaFormat", media_format_fields()),
                record_type(profile, "MediaDecoderInfo", media_decoder_info_fields()),
                record_type(profile, "DecoderOptions", decoder_options_fields()),
                opaque_type(profile, "MediaDecoder"),
                record_type(profile, "MediaError", error_fields("MediaErrorKind")),
                sum_type(profile, "MediaErrorKind", MEDIA_ERROR_KINDS),
                record_type(profile, "MediaFrame", media_frame_fields()),
            ]);
            surfaces.extend(enum_constructors(
                profile,
                "MediaErrorKind",
                MEDIA_ERROR_KINDS,
            ));
        }
    }
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| signature(&surface.canonical_path)),
            binding: if surface.category == StdlibCategory::Value {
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
            source_owner: format!(
                "compiler/analysis/src/typeck/driver.rs::apply_{}_contract",
                profile.family().replace('-', "_")
            ),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: profile
            .values()
            .iter()
            .map(|path| execution(profile, path))
            .collect(),
        artifact_abis: profile
            .values()
            .iter()
            .map(|path| artifact_abi(profile, path))
            .collect(),
    }
}

const GUARDED_ROUTES: &[(&str, &str)] = &[
    ("profile.gpu.affine_into", "reml_profile_gpu_affine_into_v1"),
    ("profile.gpu.devices", "reml_profile_gpu_devices_v2"),
    ("profile.gpu.download", "reml_profile_gpu_download_v1"),
    ("profile.gpu.open", "reml_profile_gpu_open_v2"),
    ("profile.gpu.upload", "reml_profile_gpu_upload_v1"),
    ("profile.gpu.with_device", "reml_profile_gpu_with_device_v1"),
    ("profile.gpu.zeros", "reml_profile_gpu_zeros_v1"),
    ("profile.gui.application", "reml_profile_gui_application_v2"),
    (
        "profile.audio.connect_output",
        "reml_profile_audio_connect_output_v1",
    ),
    ("profile.audio.offline", "reml_profile_audio_offline_v1"),
    (
        "profile.audio.open_track",
        "reml_profile_audio_open_track_v1",
    ),
    (
        "profile.audio.start_input",
        "reml_profile_audio_start_input_v1",
    ),
    ("profile.audio.save_take", "reml_profile_audio_save_take_v1"),
    (
        "profile.audio.write_chunk",
        "reml_profile_audio_write_chunk_v1",
    ),
    ("profile.media.decoder", "reml_profile_media_decoder_v2"),
    ("profile.media.decoders", "reml_profile_media_decoders_v2"),
];

pub fn graphics_launch_route(symbol: &str) -> bool {
    GUARDED_ROUTES.iter().any(|(_, guarded)| *guarded == symbol)
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    if let Some((_, symbol)) = GUARDED_ROUTES.iter().find(|(api, _)| *api == path) {
        return Some(symbol);
    }
    match path {
        "profile.gpu.close" => Some("reml_profile_gpu_close_v2"),
        "profile.gpu.submit" => Some("reml_profile_gpu_submit_v1"),
        "profile.gpu.wait" => Some("reml_profile_gpu_wait_v2"),
        "profile.gui.accessibility" => Some("reml_profile_gui_accessibility_v1"),
        "profile.gui.clipboard" => Some("reml_profile_gui_clipboard_v1"),
        "profile.gui.close" => Some("reml_profile_gui_close_v1"),
        "profile.gui.dispatch" => Some("reml_profile_gui_dispatch_v1"),
        "profile.gui.events" => Some("reml_profile_gui_events_v1"),
        "profile.gui.notify" => Some("reml_profile_gui_notify_v1"),
        "profile.gui.activate" => Some("reml_profile_gui_activate_v3"),
        "profile.gui.controls" => Some("reml_profile_gui_controls_v3"),
        "profile.gui.tree" => Some("reml_profile_gui_tree_v4"),
        "profile.gui.compose" => Some("reml_profile_gui_compose_v4"),
        "profile.gui.layer" => Some("reml_profile_gui_layer_v4"),
        "profile.gui.configure_game" => Some("reml_profile_gui_configure_game_v4"),
        "profile.gui.game_frame" => Some("reml_profile_gui_game_frame_v4"),
        "profile.gui.paint_image" => Some("reml_profile_gui_paint_image_v3"),
        "profile.gui.paint_scene" => Some("reml_profile_gui_paint_scene_v4"),
        "profile.gui.paint_text" => Some("reml_profile_gui_paint_text_v3"),
        "profile.gui.stop_game" => Some("reml_profile_gui_stop_game_v3"),
        "profile.gui.fill" => Some("reml_profile_gui_fill_v3"),
        "profile.gui.receive" => Some("reml_profile_gui_receive_v3"),
        "profile.gui.redraw" => Some("reml_profile_gui_redraw_v3"),
        "profile.gui.request_close" => Some("reml_profile_gui_request_close_v3"),
        "profile.gui.resolve_close" => Some("reml_profile_gui_resolve_close_v3"),
        "profile.gui.select_renderer" => Some("reml_profile_gui_select_renderer_v3"),
        "profile.gui.set_revision" => Some("reml_profile_gui_set_revision_v3"),
        "profile.gui.window_key" => Some("reml_profile_gui_window_key_v3"),
        "profile.gui.with_frame" => Some("reml_profile_gui_with_frame_v3"),
        "profile.gui.window" => Some("reml_profile_gui_window_v1"),
        "profile.audio.pause_track" => Some("reml_profile_audio_pause_track_v1"),
        "profile.audio.remove_track" => Some("reml_profile_audio_remove_track_v1"),
        "profile.audio.seek_track" => Some("reml_profile_audio_seek_track_v1"),
        "profile.audio.track_position" => Some("reml_profile_audio_track_position_v1"),
        "profile.audio.input_level" => Some("reml_profile_audio_input_level_v1"),
        "profile.audio.finish_input" => Some("reml_profile_audio_finish_input_v1"),
        "profile.audio.waveform" => Some("reml_profile_audio_waveform_v1"),
        "profile.audio.adjust" => Some("reml_profile_audio_adjust_v1"),
        "profile.audio.control" => Some("reml_profile_audio_control_v1"),
        "profile.audio.read_block" => Some("reml_profile_audio_read_block_v1"),
        "profile.audio.block_clip" => Some("reml_profile_audio_block_clip_v1"),
        "profile.audio.check_graph" => Some("reml_profile_audio_check_graph_v1"),
        "profile.audio.synth" => Some("reml_profile_audio_synth_v1"),
        "profile.audio.apply_mix" => Some("reml_profile_audio_apply_mix_v1"),
        "profile.audio.bus_gain" => Some("reml_profile_audio_bus_gain_v1"),
        "profile.audio.duck" => Some("reml_profile_audio_duck_v1"),
        "profile.audio.close" => Some("reml_profile_audio_close_v1"),
        "profile.audio.disconnect_output" => Some("reml_profile_audio_disconnect_output_v1"),
        "profile.audio.pump" => Some("reml_profile_audio_pump_v1"),
        "profile.audio.wait_output" => Some("reml_profile_audio_wait_output_v1"),
        "profile.audio.queue_output" => Some("reml_profile_audio_queue_output_v1"),
        "profile.audio.wake_at_remaining" => Some("reml_profile_audio_wake_at_remaining_v1"),
        "profile.audio.decode" => Some("reml_profile_audio_decode_v1"),
        "profile.audio.next_frame" => Some("reml_profile_audio_next_frame_v1"),
        "profile.audio.play" => Some("reml_profile_audio_play_v1"),
        "profile.audio.poll" => Some("reml_profile_audio_poll_v1"),
        "profile.audio.release" => Some("reml_profile_audio_release_v1"),
        "profile.audio.render_wav" => Some("reml_profile_audio_render_wav_v1"),
        "profile.audio.stop" => Some("reml_profile_audio_stop_v1"),
        "profile.audio.stop_all" => Some("reml_profile_audio_stop_all_v1"),
        "profile.media.decode" => Some("reml_profile_media_decode_v1"),
        "profile.media.finish" => Some("reml_profile_media_finish_v1"),
        _ => None,
    }
}

fn signature(path: &str) -> Signature {
    if path.starts_with("profile.audio.") {
        return audio::signature(path);
    }
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let host_f32 = || TypeExpr::named("Buffer", vec![named("f32")]);
    let gpu_f32 = || TypeExpr::named("GpuBuffer", vec![named("f32")]);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let (parameters, output, effects, ownership) = match path {
        "profile.gpu.affine_into" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("dst", gpu_f32()),
                parameter("src", gpu_f32()),
                parameter("scale", named("f32")),
                parameter("offset", named("f32")),
            ],
            result(named("Submission"), named("GpuError")),
            vec!["gpu"],
            vec![
                Ownership::BorrowedMut,
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Copy,
                Ownership::Copy,
            ],
        ),
        "profile.gpu.close" => (
            vec![parameter("device", named("GpuDevice"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Owned],
        ),
        "profile.gpu.devices" => (
            Vec::new(),
            result(
                TypeExpr::named("List", vec![named("GpuDeviceInfo")]),
                named("GpuError"),
            ),
            vec!["gpu"],
            Vec::new(),
        ),
        "profile.gpu.download" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("buffer", gpu_f32()),
            ],
            result(host_f32(), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.gpu.open" => (
            vec![
                parameter("device", named("GpuDeviceInfo")),
                parameter("limits", named("DeviceLimits")),
            ],
            result(named("GpuDevice"), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.gpu.submit" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("commands", named("CommandBuffer")),
            ],
            result(named("Submission"), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.gpu.upload" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("values", host_f32()),
            ],
            result(gpu_f32(), named("GpuError")),
            vec!["gpu", "panic"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.gpu.wait" => (
            vec![
                parameter("submission", named("Submission")),
                parameter("deadline", named("Deadline")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.gpu.with_device" => (
            vec![
                parameter("device", named("GpuDeviceInfo")),
                parameter("limits", named("DeviceLimits")),
                parameter(
                    "body",
                    TypeExpr::Function {
                        parameters: vec![TypeExpr::named("WriteRef", vec![named("GpuDevice")])],
                        result: Box::new(result(TypeExpr::variable("T"), named("GpuError"))),
                        effects: EffectSet {
                            effects: Vec::new(),
                            open_row: Some("e".into()),
                        },
                    },
                ),
            ],
            result(TypeExpr::variable("T"), named("GpuError")),
            vec!["gpu"],
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "profile.gpu.zeros" => (
            vec![
                parameter("device", named("GpuDevice")),
                parameter("count", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(gpu_f32(), named("GpuError")),
            vec!["gpu"],
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "profile.gui.accessibility" => (
            vec![parameter("window", named("Window"))],
            result(named("AccessibilityTree"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "profile.gui.application" => (
            vec![parameter("options", named("ApplicationOptions"))],
            result(named("Application"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "profile.gui.clipboard" => (
            vec![parameter("application", named("Application"))],
            result(named("Clipboard"), named("AvailabilityError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "profile.gui.close" => (
            vec![parameter("application", named("Application"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Owned],
        ),
        "profile.gui.dispatch" => (
            vec![
                parameter("application", named("Application")),
                parameter("event", named("GuiEvent")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.gui.events" => (
            vec![parameter("application", named("Application"))],
            result(
                TypeExpr::named("EventStream", vec![named("GuiEvent")]),
                named("GuiError"),
            ),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "profile.gui.notify" => (
            vec![
                parameter("application", named("Application")),
                parameter("notification", named("Notification")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.gui.activate" => (
            vec![
                parameter("window", named("Window")),
                parameter("key", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(TypeExpr::primitive(PrimitiveType::Bool), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.gui.compose" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter("nodes", TypeExpr::named("List", vec![named("GuiNode")])),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.gui.layer" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter("key", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Owned],
        ),
        "profile.gui.tree" => (
            vec![
                parameter("window", named("Window")),
                parameter("nodes", TypeExpr::named("List", vec![named("GuiNode")])),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.gui.controls" => (
            vec![
                parameter("window", named("Window")),
                parameter("items", TypeExpr::named("List", vec![named("GuiControl")])),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.gui.configure_game" => (
            vec![
                parameter("window", named("Window")),
                parameter("hz", TypeExpr::primitive(PrimitiveType::Int)),
                parameter(
                    "bindings",
                    TypeExpr::named("List", vec![named("GameBinding")]),
                ),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Owned, Ownership::Borrowed],
        ),
        "profile.gui.game_frame" => (
            vec![
                parameter("window", named("Window")),
                parameter(
                    "stream",
                    TypeExpr::named("EventStream", vec![named("GuiEvent")]),
                ),
                parameter("paused", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            result(named("GameFrame"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.gui.paint_text" | "profile.gui.paint_image" | "profile.gui.paint_scene" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter(
                    "item",
                    named(match path {
                        "profile.gui.paint_text" => "PaintText",
                        "profile.gui.paint_image" => "PaintImage",
                        _ => "PaintScene",
                    }),
                ),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.gui.fill" => (
            vec![
                parameter("canvas", named("Canvas")),
                parameter("rect", named("PaintRect")),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.gui.receive" => (
            vec![
                parameter(
                    "stream",
                    TypeExpr::named("EventStream", vec![named("GuiEvent")]),
                ),
                parameter("timeout_ms", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(named("GuiMessage"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.gui.redraw" | "profile.gui.request_close" | "profile.gui.stop_game" => (
            vec![parameter("window", named("Window"))],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "profile.gui.resolve_close" => (
            vec![
                parameter("window", named("Window")),
                parameter("request", named("GuiMessage")),
                parameter("accept", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
            result(TypeExpr::primitive(PrimitiveType::Bool), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.gui.select_renderer" => (
            vec![
                parameter("window", named("Window")),
                parameter("renderer", named("GuiRenderer")),
            ],
            result(named("GuiSelection"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.gui.set_revision" => (
            vec![
                parameter("window", named("Window")),
                parameter("revision", TypeExpr::primitive(PrimitiveType::Int)),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), named("GuiError")),
            vec!["gui", "write"],
            vec![Ownership::Borrowed, Ownership::Owned],
        ),
        "profile.gui.window_key" => (
            vec![parameter("window", named("Window"))],
            result(named("WindowKey"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::Borrowed],
        ),
        "profile.gui.with_frame" => (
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
        "profile.gui.window" => (
            vec![
                parameter("application", named("Application")),
                parameter("options", named("WindowOptions")),
            ],
            result(named("Window"), named("GuiError")),
            vec!["gui"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.media.decode" => (
            vec![
                parameter("decoder", named("MediaDecoder")),
                parameter("input", TypeExpr::primitive(PrimitiveType::Bytes)),
            ],
            result(
                TypeExpr::named("List", vec![named("MediaFrame")]),
                named("MediaError"),
            ),
            vec!["media"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "profile.media.decoder" => (
            vec![
                parameter("format", named("MediaFormat")),
                parameter("options", named("DecoderOptions")),
            ],
            result(named("MediaDecoder"), named("MediaError")),
            vec!["media"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "profile.media.decoders" => (
            vec![parameter("format", named("MediaFormat"))],
            result(
                TypeExpr::named("List", vec![named("MediaDecoderInfo")]),
                named("MediaError"),
            ),
            vec!["media"],
            vec![Ownership::Borrowed],
        ),
        "profile.media.finish" => (
            vec![parameter("decoder", named("MediaDecoder"))],
            result(
                TypeExpr::named("List", vec![named("MediaFrame")]),
                named("MediaError"),
            ),
            vec!["media"],
            vec![Ownership::Owned],
        ),
        _ => unreachable!("fixed GPU/GUI profile path"),
    };
    let scoped_device = matches!(path, "profile.gpu.with_device" | "profile.gui.with_frame");
    Signature {
        id: path.into(),
        type_parameters: if scoped_device {
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }]
        } else {
            Vec::new()
        },
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(String::from).collect(),
            open_row: scoped_device.then(|| "e".into()),
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn wayland_availability(path: &str) -> TargetAvailability {
    // 新設の操作は公開例で通るまで未検証とする。
    let (status, fixture) = match path {
        "profile.gui.accessibility" | "profile.gui.clipboard" | "profile.gui.notify" => (
            Availability::Unsupported,
            "tools/reml/tests/fixtures/graphics/system-wayland.reml",
        ),
        "profile.gui.tree" | "profile.gui.layer" | "profile.gui.compose" => (
            Availability::Supported,
            "libraries/packages/reml-gui/gui.reml",
        ),
        "profile.gui.paint_scene" => (
            Availability::Supported,
            "libraries/packages/reml-3d/scene3d.reml",
        ),
        "profile.gui.configure_game" | "profile.gui.game_frame" => (
            Availability::Supported,
            "libraries/packages/reml-game/game.reml",
        ),
        "profile.gui.activate" | "profile.gui.controls" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/graphics/system-tickets.reml",
        ),
        "profile.gui.paint_image" | "profile.gui.paint_text" | "profile.gui.stop_game" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/graphics/system-game.reml",
        ),
        "profile.gui.application"
        | "profile.gui.close"
        | "profile.gui.dispatch"
        | "profile.gui.events"
        | "profile.gui.fill"
        | "profile.gui.receive"
        | "profile.gui.redraw"
        | "profile.gui.request_close"
        | "profile.gui.resolve_close"
        | "profile.gui.select_renderer"
        | "profile.gui.set_revision"
        | "profile.gui.window"
        | "profile.gui.window_key"
        | "profile.gui.with_frame" => (
            Availability::Supported,
            "tools/reml/tests/fixtures/graphics/system-canvas.reml",
        ),
        _ => (Availability::NotAudited, ""),
    };
    let reason = match status {
        Availability::Supported => {
            "Wayland と Reskia を組み込んだ Linux GNU arm64 の LLVM AOT で検証"
        }
        Availability::Unsupported => "Wayland の system 提供元にこの OS 機能は未接続",
        _ => "Wayland 上の公開例による検証が必要",
    };
    TargetAvailability {
        target: "linux-gnu-arm64-wayland".into(),
        availability: AvailabilityEvidence {
            status,
            reason: reason.into(),
            owner: GUI_PROFILE_ID.into(),
            evidence: if fixture.is_empty() {
                Vec::new()
            } else {
                vec![fixture.into()]
            },
            reopen_condition: "Wayland の公開例または OS 機能の検証範囲が変わる".into(),
        },
    }
}

fn execution(profile: Profile, path: &str) -> ExecutionContractV3 {
    let (target, fixture, reason, reopen_condition) = match profile {
        Profile::Gpu if is_gpu_compute(path) || path == "profile.gpu.with_device" => (
            "macos-arm64-metal",
            "docs/examples/numerics/gpu_affine/main.reml",
            "macOS arm64 LLVM AOTのsystem提供元でMetalのf32バッファを確保し、計算と後始末を行う",
            "Metalの計算・共有メモリの契約または対象環境が変化する",
        ),
        Profile::Gpu => (
            "macos-arm64-metal",
            GPU_METAL_FIXTURE,
            "macOS arm64 LLVM AOTのsystem提供元はMetalでGPUを列挙する",
            "Metalのデバイス・送信・終了の契約または対象環境が変化する",
        ),
        Profile::Audio => (
            "macos-arm64-miniaudio",
            "runtime/profiles/audio/src/tests.rs",
            "固定版の音声エンジンを機器なしで使う",
            "機器出力の追加または対象環境の変更",
        ),
        Profile::Media => (
            "macos-arm64-imageio",
            MEDIA_IMAGEIO_FIXTURE,
            "macOS arm64 LLVM AOTのsystem提供元はImageIOでPNGとJPEGを処理する",
            "ImageIOの入力形式・出力形式・終了の契約または対象環境が変化する",
        ),
        Profile::Gui => (
            "macos-arm64-appkit",
            GUI_APPKIT_FIXTURE,
            "macOS arm64 LLVM AOTのsystem提供元はGUIセッションでAppKit資源を使う",
            "AppKitの資源・イベント・終了の契約または対象環境が変化する",
        ),
    };
    let scope = if matches!(profile, Profile::Audio) {
        "reml-sound-implementation-20261215-S3"
    } else if path == "profile.media.finish" {
        THIRD_SCOPE
    } else if matches!(
        path,
        "profile.gpu.close"
            | "profile.gpu.devices"
            | "profile.gpu.open"
            | "profile.gpu.submit"
            | "profile.gpu.wait"
            | "profile.gui.accessibility"
            | "profile.gui.application"
            | "profile.gui.clipboard"
    ) {
        FIRST_SCOPE
    } else {
        SECOND_SCOPE
    };
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: format!(
                "解決済み{}成果物の版付きABIでconformanceまたはsystemを選択",
                profile.id()
            ),
            owner: profile.id().into(),
            evidence: vec![evidence.into()],
            reopen_condition: "profile ABI majorまたはprovider identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このruntime-profile sliceでは未監査".into(),
            owner: scope.into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine/provider fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:profile:{}:value:{path}", profile.id())),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, "compiler/analysis/src/typeck/driver.rs"),
                supported(Engine::DirectRuntime, profile.runtime_owner()),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: [
                TargetAvailability {
                    target: "macos-arm64-conformance".into(),
                    availability: AvailabilityEvidence {
                        status: if is_gpu_compute(path) {
                            Availability::Unsupported
                        } else {
                            Availability::Supported
                        },
                        reason: if is_gpu_compute(path) {
                            "conformance提供元はGPU計算をUnsupportedで拒否する"
                        } else {
                            "explicit deterministic conformance artifact; real OS providerではない"
                        }
                        .into(),
                        owner: profile.id().into(),
                        evidence: vec![profile.runtime_owner().into()],
                        reopen_condition: "conformance provider ABIまたはfixtureが変化する".into(),
                    },
                },
                TargetAvailability {
                    target: "real-os-provider-or-other-target".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::NotAudited,
                        reason:
                            "conformance artifactの結果をreal OS providerや他targetへ外挿しない"
                                .into(),
                        owner: scope.into(),
                        evidence: Vec::new(),
                        reopen_condition: "target/provider固有fixtureを追加する".into(),
                    },
                },
                TargetAvailability {
                    target: target.into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: reason.into(),
                        owner: profile.id().into(),
                        evidence: vec![fixture.into()],
                        reopen_condition: reopen_condition.into(),
                    },
                },
            ]
            .into_iter()
            .chain(matches!(profile, Profile::Gui).then(|| wayland_availability(path)))
            .collect(),
            required_features: vec![profile.id().into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![profile.runtime_owner().into(), fixture.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: scope.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn is_gpu_compute(path: &str) -> bool {
    matches!(
        path,
        "profile.gpu.affine_into"
            | "profile.gpu.download"
            | "profile.gpu.upload"
            | "profile.gpu.zeros"
    )
}

fn artifact_abi(profile: Profile, path: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let ownership = signature(path).ownership.parameters;
    let mut parameters: Vec<_> = signature(path)
        .parameters
        .into_iter()
        .zip(ownership)
        .map(|(parameter, ownership)| pointer(&parameter.name, ownership))
        .collect();
    let symbol = direct_symbol(path).expect("fixed GPU/GUI/media profile path");
    if graphics_launch_route(symbol) {
        parameters.push(AbiParameter {
            name: "launch_id".into(),
            ty: AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            ownership: Ownership::Copy,
        });
    }
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:profile:{}:value:{path}", profile.id())),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "macos-arm64".into(),
            feature_condition: vec![profile.id().into()],
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: profile.abi_variant().into(),
            source_owner: profile.runtime_owner().into(),
            implementation_hook: Some(format!("{}@0.1.0", profile.id())),
        }],
        runtime_owner: profile.runtime_owner().into(),
        native_owner: format!("runtime-profile-artifact:{}", profile.id()),
    }
}

fn value_surface(profile: Profile, path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: profile.namespace().into(),
        catalog_family: profile.family().into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(
    profile: Profile,
    name: &str,
    declaration: TypeDeclarationKind,
) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: profile.namespace().into(),
        catalog_family: profile.family().into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn record_type(profile: Profile, name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(profile, name, TypeDeclarationKind::Record { fields })
}

fn opaque_type(profile: Profile, name: &str) -> SurfaceCatalogEntry {
    type_surface(
        profile,
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/{}:{name}", profile.id()),
        },
    )
}

fn generic_opaque_type(profile: Profile, name: &str, parameter: &str) -> SurfaceCatalogEntry {
    let mut surface = opaque_type(profile, name);
    if let SurfaceDeclaration::Type(declaration) = &mut surface.declaration {
        declaration.type_parameters = vec![TypeParameter {
            name: parameter.into(),
            constraints: Vec::new(),
        }];
    }
    surface
}

fn sum_type(profile: Profile, name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
        profile,
        name,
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

fn enum_constructors(profile: Profile, owner: &str, variants: &[&str]) -> Vec<SurfaceCatalogEntry> {
    variants
        .iter()
        .enumerate()
        .map(|(tag, variant)| {
            let path = format!("{owner}::{variant}");
            SurfaceCatalogEntry {
                key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
                canonical_path: path,
                category: StdlibCategory::Constructor,
                stability: Stability::Experimental,
                namespace: format!("{}.{owner}", profile.namespace()),
                catalog_family: profile.family().into(),
                subfamily: None,
                aliases: Vec::new(),
                declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
                specification_owner: SPEC_OWNER.into(),
            }
        })
        .collect()
}

fn fields(entries: Vec<(&str, TypeExpr)>) -> Vec<RecordField> {
    entries
        .into_iter()
        .enumerate()
        .map(|(layout_index, (name, ty))| RecordField {
            name: name.into(),
            ty,
            layout_index,
        })
        .collect()
}

fn floats() -> TypeExpr {
    TypeExpr::named("List", vec![TypeExpr::primitive(PrimitiveType::Float)])
}

fn text() -> TypeExpr {
    TypeExpr::named("Str", Vec::new())
}

fn gpu_device_info_fields() -> Vec<RecordField> {
    fields(vec![
        ("id", text()),
        ("name", text()),
        ("backend", text()),
        ("command_codecs", TypeExpr::named("List", vec![text()])),
        ("max_command_bytes", TypeExpr::primitive(PrimitiveType::Int)),
    ])
}

fn device_limits_fields() -> Vec<RecordField> {
    fields(vec![
        ("max_command_bytes", TypeExpr::primitive(PrimitiveType::Int)),
        (
            "max_in_flight_submissions",
            TypeExpr::primitive(PrimitiveType::Int),
        ),
    ])
}

fn command_buffer_fields() -> Vec<RecordField> {
    fields(vec![
        ("codec", text()),
        ("bytes", TypeExpr::primitive(PrimitiveType::Bytes)),
    ])
}

fn application_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("identifier", text()),
        ("display_name", text()),
        ("background", TypeExpr::primitive(PrimitiveType::Bool)),
    ])
}

fn accessibility_tree_fields() -> Vec<RecordField> {
    fields(vec![
        ("root_role", text()),
        ("node_count", TypeExpr::primitive(PrimitiveType::Int)),
        ("generation", TypeExpr::primitive(PrimitiveType::Int)),
        ("text", text()),
    ])
}

fn window_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("title", text()),
        ("width", TypeExpr::primitive(PrimitiveType::Int)),
        ("height", TypeExpr::primitive(PrimitiveType::Int)),
        ("visible", TypeExpr::primitive(PrimitiveType::Bool)),
    ])
}

fn notification_fields() -> Vec<RecordField> {
    fields(vec![("title", text()), ("body", text())])
}

fn media_format_fields() -> Vec<RecordField> {
    fields(vec![("mime_type", text()), ("codec", text())])
}

fn media_decoder_info_fields() -> Vec<RecordField> {
    fields(vec![
        ("id", text()),
        ("name", text()),
        ("format", TypeExpr::named("MediaFormat", Vec::new())),
        ("codec", text()),
        ("max_input_bytes", TypeExpr::primitive(PrimitiveType::Int)),
        (
            "max_frames_per_call",
            TypeExpr::primitive(PrimitiveType::Int),
        ),
    ])
}

fn decoder_options_fields() -> Vec<RecordField> {
    fields(vec![
        ("max_input_bytes", TypeExpr::primitive(PrimitiveType::Int)),
        (
            "max_frames_per_call",
            TypeExpr::primitive(PrimitiveType::Int),
        ),
    ])
}

fn media_frame_fields() -> Vec<RecordField> {
    fields(vec![
        ("format", TypeExpr::named("MediaFormat", Vec::new())),
        ("data", TypeExpr::primitive(PrimitiveType::Bytes)),
        ("timestamp_micros", TypeExpr::primitive(PrimitiveType::Int)),
        ("key_frame", TypeExpr::primitive(PrimitiveType::Bool)),
    ])
}

fn error_fields(kind: &str) -> Vec<RecordField> {
    fields(vec![
        ("kind", TypeExpr::named(kind, Vec::new())),
        ("code", text()),
        ("message", text()),
        ("context", TypeExpr::named("Map", vec![text(), text()])),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_rejects_unconnected_system_services() {
        let unsupported = GUI_VALUES
            .iter()
            .copied()
            .filter(|path| {
                wayland_availability(path).availability.status == Availability::Unsupported
            })
            .collect::<Vec<_>>();
        assert_eq!(
            unsupported,
            [
                "profile.gui.accessibility",
                "profile.gui.clipboard",
                "profile.gui.notify"
            ]
        );
    }

    #[test]
    fn desktop_providers_are_limited_to_gui_and_native_abi() {
        assert!(!graphics_desktop_target(GUI_PROFILE_ID, false));
        for probe in [false, true] {
            assert!(desktop_system(
                GUI_PROFILE_ID,
                "linux",
                "aarch64",
                "gnu",
                probe
            ));
            assert_eq!(
                desktop_system(GUI_PROFILE_ID, "windows", "x86_64", "msvc", probe),
                probe
            );
            for (os, arch, abi) in [
                ("windows", "aarch64", "msvc"),
                ("windows", "x86_64", "gnu"),
                ("linux", "x86_64", "gnu"),
                ("linux", "aarch64", "musl"),
                ("macos", "aarch64", ""),
            ] {
                assert!(!desktop_system(GUI_PROFILE_ID, os, arch, abi, probe));
            }
            for package in [GPU_PROFILE_ID, MEDIA_PROFILE_ID, "unknown"] {
                assert!(!desktop_system(package, "linux", "aarch64", "gnu", probe));
                assert!(!desktop_system(package, "windows", "x86_64", "msvc", probe));
            }
        }
    }

    #[test]
    fn gui_target_requires_the_public_runtime() {
        for package in [GUI_PROFILE_ID, GPU_PROFILE_ID, MEDIA_PROFILE_ID] {
            assert!(graphics_target_supported(package, "macos", "aarch64"));
            for os in ["windows", "linux", "macos"] {
                assert!(!graphics_target_supported(package, os, "x86_64"));
            }
            for os in ["linux", "windows"] {
                assert!(!graphics_target_supported(package, os, "aarch64"));
            }
        }
        assert!(!graphics_target_supported("unknown", "macos", "aarch64"));
    }

    #[test]
    fn gui_package_and_llvm_symbols_match_the_catalog() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../gui/reml-profile-gui.json"
        ))
        .unwrap();
        assert_eq!(manifest["abi"]["variant"], GUI_ABI_VARIANT);
        assert_eq!(manifest["values"], serde_json::json!(GUI_VALUES));
        let target = &manifest["provider"]["experimentalSystemTarget"];
        for &path in GUI_VALUES {
            let entry = wayland_availability(path);
            assert_eq!(target["target"], entry.target);
            let pending = target["notAudited"].as_array().unwrap();
            assert_eq!(
                entry.availability.status == Availability::NotAudited,
                pending.iter().any(|api| api == path),
                "{path}"
            );
            if entry.availability.status == Availability::NotAudited {
                assert!(entry.availability.evidence.is_empty());
                continue;
            }
            let unsupported = target["unsupported"].as_array().unwrap();
            assert_eq!(
                entry.availability.status == Availability::Unsupported,
                unsupported.iter().any(|api| api == path),
                "{path}"
            );
            let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(&entry.availability.evidence[0]);
            let source = std::fs::read_to_string(source).unwrap();
            let alias = if source.contains("use package(GuiProfile).profile.gui as Low") {
                "Low."
            } else {
                "Gui."
            };
            let spelling = path.replace("profile.gui.", alias);
            assert!(source.contains(&spelling), "{path}");
        }
        let supported = GUI_VALUES
            .iter()
            .filter(|path| {
                wayland_availability(path).availability.status == Availability::Supported
            })
            .count();
        assert_eq!(supported, 25);
        assert_eq!(
            wayland_availability("profile.gui.unknown")
                .availability
                .status,
            Availability::NotAudited
        );
        let routes = manifest["abi"]["routes"].as_array().unwrap();
        assert_eq!(routes.len(), GUI_VALUES.len());
        for (route, &path) in routes.iter().zip(GUI_VALUES) {
            assert_eq!(route["path"], path);
            assert_eq!(route["symbol"].as_str(), Some(direct_symbol(path).unwrap()));
        }
    }

    #[test]
    fn gpu_gui_media_artifact_defines_42_types_55_constructors_and_42_values() {
        let gpu = gpu_contract();
        let gui = gui_contract();
        let media = media_contract();
        super::super::validate_contract_v3(&gpu).expect("GPU profile contract valid");
        super::super::validate_contract_v3(&gui).expect("GUI profile contract valid");
        super::super::validate_contract_v3(&media).expect("media profile contract valid");
        assert_eq!(gpu.execution.len(), 10);
        assert_eq!(gui.execution.len(), 28);
        assert_eq!(media.execution.len(), 4);
        assert_eq!(
            [gpu.clone(), gui.clone(), media.clone()]
                .into_iter()
                .flat_map(|contract| contract.surfaces)
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            42
        );
        assert_eq!(
            [gpu, gui, media]
                .into_iter()
                .flat_map(|contract| contract.surfaces)
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            55
        );
    }

    #[test]
    fn artifact_identity_and_ownership_corrections_are_stable() {
        let gpu = gpu_contract();
        let gui = gui_contract();
        let media = media_contract();
        assert!(gpu
            .artifact_abis
            .iter()
            .all(|abi| abi.providers[0].abi_variant == GPU_ABI_VARIANT));
        assert!(gui
            .artifact_abis
            .iter()
            .all(|abi| abi.providers[0].abi_variant == GUI_ABI_VARIANT));
        assert!(media
            .artifact_abis
            .iter()
            .all(|abi| abi.providers[0].abi_variant == MEDIA_ABI_VARIANT));
        assert_eq!(
            signature("profile.gpu.close").ownership.parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("profile.gui.clipboard").ownership.parameters,
            vec![Ownership::Borrowed]
        );
        assert_eq!(
            signature("profile.gui.accessibility").ownership.parameters,
            vec![Ownership::Borrowed]
        );
        assert_eq!(
            signature("profile.gui.events").ownership.parameters,
            vec![Ownership::Borrowed]
        );
        assert_eq!(
            signature("profile.gui.close").ownership.parameters,
            vec![Ownership::Owned]
        );
        assert_eq!(
            signature("profile.media.decode").ownership.parameters,
            vec![Ownership::BorrowedMut, Ownership::Borrowed]
        );
        assert_eq!(
            signature("profile.media.finish").ownership.parameters,
            vec![Ownership::Owned]
        );
    }
}
