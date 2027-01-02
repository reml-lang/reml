//! Contract of the `reml-profile-audio` runtime profile.
//!
//! This surface is separate from the checked core standard library. The frontend
//! and backend enable each namespace only when its artifact resolves.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr,
};

use super::{
    gpu_catalog, gui_catalog, AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType,
    ArtifactAbiContractV3, ArtifactKind, ArtifactProvider, ArtifactProviderStrength,
    ConstructorDeclaration, ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3,
    FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};

#[path = "../../../../libraries/std/audio/catalog.rs"]
mod audio;
pub(super) use audio::AUDIO_VALUES;
pub use audio::{
    AUDIO_ABI_VARIANT, AUDIO_CONFORMANCE_MASK, AUDIO_NAMESPACE, AUDIO_PROFILE_ID,
    AUDIO_SYSTEM_MASK, SYSTEM_AUDIO_LAUNCH_SYMBOL,
};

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
        AUDIO_PROFILE_ID => Some(AUDIO_ABI_VARIANT),
        _ => None,
    }
}

/// プロファイル操作の引数について、型検査とネイティブABIが共有する所有権契約。
pub fn graphics_parameter_ownership(id: reml_api_ids::StdApiId, index: usize) -> Option<Ownership> {
    use std::collections::BTreeMap;
    use std::sync::LazyLock;

    static PARAMETERS: LazyLock<BTreeMap<reml_api_ids::StdApiId, Vec<Ownership>>> =
        LazyLock::new(|| {
            AUDIO_VALUES
                .iter()
                .map(|path| (*path, audio::signature(path)))
                .chain(gpu_catalog::values().map(|path| (path, gpu_catalog::signature(path))))
                .chain(gui_catalog::values().map(|path| (path, gui_catalog::signature(path))))
                .map(|(path, signature)| {
                    (
                        reml_api_ids::StdApiId::from_canonical_path(path),
                        signature.ownership.parameters,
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

/// 追加の構成条件なしで公開 LLVM AOT の検証を終えた対象。
pub fn graphics_target_supported(package: &str, os: &str, arch: &str) -> bool {
    match package {
        AUDIO_PROFILE_ID => matches!((os, arch), ("macos", "aarch64")),
        _ => false,
    }
}

pub fn graphics_conformance_mask(package: &str) -> u64 {
    match package {
        AUDIO_PROFILE_ID => AUDIO_CONFORMANCE_MASK,
        _ => 0,
    }
}

pub fn graphics_provider_mask(package: &str, provider: GraphicsProfileProvider) -> u64 {
    match provider {
        GraphicsProfileProvider::Conformance => graphics_conformance_mask(package),
        GraphicsProfileProvider::System => match package {
            AUDIO_PROFILE_ID => AUDIO_SYSTEM_MASK,
            _ => 0,
        },
    }
}

const SPEC_OWNER: &str = "runtime/profiles/audio/reference.md";
const AUDIO_RUNTIME_OWNER: &str = "runtime/profiles/audio/src/mod.rs";

pub fn audio_contract() -> StdlibContractV3 {
    let mut surfaces = AUDIO_VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    audio::types(&mut surfaces);
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));

    let mut frontend = surfaces
        .iter()
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: (surface.category == StdlibCategory::Value)
                .then(|| audio::signature(&surface.canonical_path)),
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
            source_owner: "compiler/analysis/src/typeck/driver.rs::apply_profile_audio_contract"
                .into(),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));

    StdlibContractV3 {
        surfaces,
        frontend,
        execution: AUDIO_VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: AUDIO_VALUES.iter().map(|path| artifact_abi(path)).collect(),
    }
}

const GUARDED_ROUTES: &[(&str, &str)] = &[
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
];

pub fn graphics_launch_route(symbol: &str) -> bool {
    GUARDED_ROUTES.iter().any(|(_, guarded)| *guarded == symbol)
        || gpu_catalog::takes_launch_id(symbol)
        || gui_catalog::takes_launch_id(symbol)
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    if let Some((_, symbol)) = GUARDED_ROUTES.iter().find(|(api, _)| *api == path) {
        return Some(symbol);
    }
    match path {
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
        _ => None,
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    const FIXTURE: &str = "runtime/profiles/audio/src/tests.rs";
    let scope = "reml-sound-implementation-20261215-S3";
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: format!(
                "解決済み{}成果物の版付きABIでconformanceまたはsystemを選択",
                AUDIO_PROFILE_ID
            ),
            owner: AUDIO_PROFILE_ID.into(),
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
            abi_key: AbiKey::new(format!("abi:profile:{}:value:{path}", AUDIO_PROFILE_ID)),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, "compiler/analysis/src/typeck/driver.rs"),
                supported(Engine::DirectRuntime, AUDIO_RUNTIME_OWNER),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64-conformance".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason:
                            "explicit deterministic conformance artifact; real OS providerではない"
                                .into(),
                        owner: AUDIO_PROFILE_ID.into(),
                        evidence: vec![AUDIO_RUNTIME_OWNER.into()],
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
                    target: "macos-arm64-miniaudio".into(),
                    availability: AvailabilityEvidence {
                        status: Availability::Supported,
                        reason: "固定版の音声エンジンを機器なしで使う".into(),
                        owner: AUDIO_PROFILE_ID.into(),
                        evidence: vec![FIXTURE.into()],
                        reopen_condition: "機器出力の追加または対象環境の変更".into(),
                    },
                },
            ],
            required_features: vec![AUDIO_PROFILE_ID.into()],
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![AUDIO_RUNTIME_OWNER.into(), FIXTURE.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: scope.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_runtime_profile_direct_symbol"
                .into(),
    }
}

fn artifact_abi(path: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership,
    };
    let ownership = audio::signature(path).ownership.parameters;
    let mut parameters: Vec<_> = audio::signature(path)
        .parameters
        .into_iter()
        .zip(ownership)
        .map(|(parameter, ownership)| pointer(&parameter.name, ownership))
        .collect();
    let symbol = direct_symbol(path).expect("音声の固定した操作");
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
        abi_key: AbiKey::new(format!("abi:profile:{}:value:{path}", AUDIO_PROFILE_ID)),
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
            feature_condition: vec![AUDIO_PROFILE_ID.into()],
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: AUDIO_ABI_VARIANT.into(),
            source_owner: AUDIO_RUNTIME_OWNER.into(),
            implementation_hook: Some(format!("{}@0.1.0", AUDIO_PROFILE_ID)),
        }],
        runtime_owner: AUDIO_RUNTIME_OWNER.into(),
        native_owner: format!("runtime-profile-artifact:{}", AUDIO_PROFILE_ID),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: AUDIO_NAMESPACE.into(),
        catalog_family: "profile-audio".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: AUDIO_NAMESPACE.into(),
        catalog_family: "profile-audio".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn record_type(name: &str, fields: Vec<RecordField>) -> SurfaceCatalogEntry {
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn opaque_type(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("runtime-profiles/{}:{name}", AUDIO_PROFILE_ID),
        },
    )
}

fn sum_type(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
    type_surface(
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

fn enum_constructors(owner: &str, variants: &[&str]) -> Vec<SurfaceCatalogEntry> {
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
                namespace: format!("{}.{owner}", AUDIO_NAMESPACE),
                catalog_family: "profile-audio".into(),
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

fn text() -> TypeExpr {
    TypeExpr::named("Str", Vec::new())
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
    fn audio_target_requires_the_public_runtime() {
        let supported = |os, arch| graphics_target_supported(AUDIO_PROFILE_ID, os, arch);
        assert!(supported("macos", "aarch64"));
        for os in ["windows", "linux", "macos"] {
            assert!(!supported(os, "x86_64"));
        }
        for os in ["linux", "windows"] {
            assert!(!supported(os, "aarch64"));
        }
        assert!(!graphics_target_supported("unknown", "macos", "aarch64"));
    }
}
