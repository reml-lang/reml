//! `std.audio` の宣言。機器なしのミキサー、機器への入出力、曲、録音、音の合成を扱う低水準の操作。

use crate::stdlib::*;

use super::*;

const FAMILY: &str = "audio";
const MODULE: &str = "std.audio";
const SPEC: &str = "libraries/std/audio/reference.md";
const RUNTIME: &str = "libraries/std/audio/src/mod.rs";
const INTERPRETER: &str = "compiler/execution/src/engines/mir_audio.rs";
const PUBLIC_TESTS: &str = "tools/reml/examples/gui_build/tests.rs";
/// 窓を受け取るので、MIR では使えない操作。
const WINDOW_OPERATION: &str = "std.audio.wake_at_remaining";

/// 公開操作、ランタイムのシンボル、起動時の権限を受け取るか。
const OPERATIONS: &[(&str, &str, bool)] = &[
    ("std.audio.adjust", "reml_std_audio_adjust_v1", false),
    ("std.audio.apply_mix", "reml_std_audio_apply_mix_v1", false),
    (
        "std.audio.block_clip",
        "reml_std_audio_block_clip_v1",
        false,
    ),
    ("std.audio.bus_gain", "reml_std_audio_bus_gain_v1", false),
    (
        "std.audio.check_graph",
        "reml_std_audio_check_graph_v1",
        false,
    ),
    ("std.audio.close", "reml_std_audio_close_v1", false),
    (
        "std.audio.connect_output",
        "reml_std_audio_connect_output_v1",
        true,
    ),
    ("std.audio.control", "reml_std_audio_control_v1", false),
    ("std.audio.decode", "reml_std_audio_decode_v1", false),
    (
        "std.audio.disconnect_output",
        "reml_std_audio_disconnect_output_v1",
        false,
    ),
    ("std.audio.duck", "reml_std_audio_duck_v1", false),
    (
        "std.audio.finish_input",
        "reml_std_audio_finish_input_v1",
        false,
    ),
    (
        "std.audio.input_level",
        "reml_std_audio_input_level_v1",
        false,
    ),
    (
        "std.audio.next_frame",
        "reml_std_audio_next_frame_v1",
        false,
    ),
    ("std.audio.offline", "reml_std_audio_offline_v1", false),
    ("std.audio.open_track", "reml_std_audio_open_track_v1", true),
    (
        "std.audio.pause_track",
        "reml_std_audio_pause_track_v1",
        false,
    ),
    ("std.audio.play", "reml_std_audio_play_v1", false),
    ("std.audio.poll", "reml_std_audio_poll_v1", false),
    ("std.audio.pump", "reml_std_audio_pump_v1", false),
    (
        "std.audio.queue_output",
        "reml_std_audio_queue_output_v1",
        false,
    ),
    (
        "std.audio.read_block",
        "reml_std_audio_read_block_v1",
        false,
    ),
    ("std.audio.release", "reml_std_audio_release_v1", false),
    (
        "std.audio.remove_track",
        "reml_std_audio_remove_track_v1",
        false,
    ),
    (
        "std.audio.render_wav",
        "reml_std_audio_render_wav_v1",
        false,
    ),
    ("std.audio.save_take", "reml_std_audio_save_take_v1", true),
    (
        "std.audio.seek_track",
        "reml_std_audio_seek_track_v1",
        false,
    ),
    (
        "std.audio.start_input",
        "reml_std_audio_start_input_v1",
        true,
    ),
    ("std.audio.stop", "reml_std_audio_stop_v1", false),
    ("std.audio.stop_all", "reml_std_audio_stop_all_v1", false),
    ("std.audio.synth", "reml_std_audio_synth_v1", false),
    (
        "std.audio.track_position",
        "reml_std_audio_track_position_v1",
        false,
    ),
    (
        "std.audio.wait_output",
        "reml_std_audio_wait_output_v1",
        false,
    ),
    (
        "std.audio.wake_at_remaining",
        "reml_std_audio_wake_at_remaining_v1",
        false,
    ),
    ("std.audio.waveform", "reml_std_audio_waveform_v1", false),
    (
        "std.audio.write_chunk",
        "reml_std_audio_write_chunk_v1",
        true,
    ),
];

const ERRORS: &[&str] = &[
    "Invalid",
    "Truncated",
    "Malformed",
    "Unsupported",
    "Capacity",
    "StaleId",
    "TooLate",
    "Engine",
    "Unbounded",
    "Denied",
    "NoDevice",
    "Interrupted",
    "Unavailable",
    "File",
];
const REASONS: &[&str] = &["Limit", "Manual", "Cancelled", "Interrupted", "Missing"];
const EVENTS: &[&str] = &["Started", "Ended", "Stopped", "Cancelled"];

pub(super) fn values() -> impl Iterator<Item = &'static str> {
    OPERATIONS.iter().map(|(path, _, _)| *path)
}

/// 起動時の権限を引数の最後に受け取るシンボルか。
pub(super) fn takes_launch_id(symbol: &str) -> bool {
    OPERATIONS
        .iter()
        .any(|(_, name, launch)| *launch && *name == symbol)
}

/// MIR の実行環境でも使える操作か。音声を組み込んだ実行環境が要る。
pub fn audio_interpreter_operation(path: &str) -> bool {
    path != WINDOW_OPERATION && values().any(|name| name == path)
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
    types(&mut surfaces);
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
                source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_audio".into(),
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

fn types(surfaces: &mut Vec<SurfaceCatalogEntry>) {
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    surfaces.extend([
        opaque("AudioSession"),
        opaque("AudioClip"),
        opaque("AudioVoice"),
        opaque("AudioTrack"),
        record(
            "AudioBlock",
            vec![
                ("start", int()),
                ("rate", int()),
                ("channels", int()),
                ("samples", TypeExpr::named("List", vec![float()])),
            ],
        ),
        record(
            "AudioNode",
            vec![
                ("owner", int()),
                ("key", int()),
                ("kind", int()),
                ("source", int()),
                ("other", int()),
                ("value", float()),
                ("low", float()),
                ("high", float()),
                ("step", float()),
                ("first", int()),
                ("second", int()),
                ("third", int()),
            ],
        ),
        record(
            "AudioChange",
            vec![
                ("owner", int()),
                ("key", int()),
                ("kind", int()),
                ("value", float()),
                ("frames", int()),
            ],
        ),
        opaque("AudioTakeId"),
        opaque("AudioTake"),
        sum("AudioTakeReason", REASONS),
        record("AudioGap", vec![("start", int()), ("frames", int())]),
        record("AudioLevel", vec![("frames", int()), ("peak", float())]),
        record("AudioRange", vec![("low", float()), ("high", float())]),
        record(
            "AudioTakeResult",
            vec![
                ("id", named("AudioTakeId")),
                ("take", named("AudioTake")),
                ("frames", int()),
                ("reason", named("AudioTakeReason")),
                ("gaps", TypeExpr::named("List", vec![named("AudioGap")])),
                ("recoverable", TypeExpr::primitive(PrimitiveType::Bool)),
            ],
        ),
        record(
            "AudioSavedTake",
            vec![
                ("id", named("AudioTakeId")),
                ("frames", int()),
                ("clipped", int()),
            ],
        ),
        record(
            "AudioPosition",
            vec![
                ("frame", int()),
                ("length", int()),
                ("paused", TypeExpr::primitive(PrimitiveType::Bool)),
                ("missing", int()),
                ("gap_start", int()),
                ("gap_length", int()),
            ],
        ),
        record(
            "AudioLoop",
            vec![
                ("key", int()),
                ("clip", named("AudioClip")),
                ("bus", int()),
                ("exit_fade", int()),
            ],
        ),
        record(
            "AudioDuck",
            vec![
                ("db", float()),
                ("attack", int()),
                ("hold", int()),
                ("release", int()),
            ],
        ),
        record(
            "AudioFormat",
            vec![
                ("rate", int()),
                ("channels", int()),
                ("voices", int()),
                ("buses", int()),
                ("clips", int()),
            ],
        ),
        record(
            "AudioCue",
            vec![
                ("start", int()),
                ("repeat", TypeExpr::primitive(PrimitiveType::Bool)),
                ("gain", float()),
                ("pan", float()),
                ("fade", int()),
                ("bus", int()),
            ],
        ),
        record(
            "AudioRender",
            vec![
                ("wav", TypeExpr::primitive(PrimitiveType::Bytes)),
                ("clipped", int()),
            ],
        ),
        record(
            "AudioNotice",
            vec![
                ("voice", named("AudioVoice")),
                ("frame", int()),
                ("kind", named("AudioEventKind")),
            ],
        ),
        record(
            "AudioError",
            vec![
                ("kind", named("AudioErrorKind")),
                ("code", named("Str")),
                ("message", named("Str")),
                (
                    "context",
                    TypeExpr::named("Map", vec![named("Str"), named("Str")]),
                ),
            ],
        ),
        sum("AudioErrorKind", ERRORS),
        sum("AudioEventKind", EVENTS),
    ]);
    surfaces.extend(constructors("AudioErrorKind", ERRORS));
    surfaces.extend(constructors("AudioEventKind", EVENTS));
    surfaces.extend(constructors("AudioTakeReason", REASONS));
}

pub(super) fn signature(path: &str) -> Signature {
    use Ownership::{Borrowed, BorrowedMut, Owned};
    let session = || ("session", named("AudioSession"), BorrowedMut);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let track = || ("track", named("AudioTrack"), Borrowed);
    let take = || ("take", named("AudioTake"), Borrowed);
    let id = || ("id", named("AudioTakeId"), Borrowed);
    let nodes = || {
        (
            "nodes",
            TypeExpr::named("List", vec![named("AudioNode")]),
            Borrowed,
        )
    };
    let (args, ok) = match path {
        "std.audio.read_block" => (
            vec![
                session(),
                ("clip", named("AudioClip"), Borrowed),
                ("start", int(), Borrowed),
                ("frames", int(), Borrowed),
            ],
            named("AudioBlock"),
        ),
        "std.audio.block_clip" => (
            vec![session(), ("block", named("AudioBlock"), Borrowed)],
            named("AudioClip"),
        ),
        "std.audio.check_graph" => (vec![session(), nodes(), ("frames", int(), Borrowed)], int()),
        "std.audio.synth" => (
            vec![
                session(),
                nodes(),
                ("frames", int(), Borrowed),
                ("cue", named("AudioCue"), Borrowed),
            ],
            named("AudioVoice"),
        ),
        "std.audio.adjust" => (
            vec![
                session(),
                ("voice", named("AudioVoice"), Borrowed),
                ("node", int(), Borrowed),
                ("value", TypeExpr::primitive(PrimitiveType::Float), Borrowed),
            ],
            unit(),
        ),
        "std.audio.control" => (
            vec![
                session(),
                ("voice", named("AudioVoice"), Borrowed),
                ("change", named("AudioChange"), Borrowed),
            ],
            unit(),
        ),
        "std.audio.start_input" => (
            vec![session(), ("frames", int(), Borrowed)],
            named("AudioTakeId"),
        ),
        "std.audio.input_level" => (vec![session(), id()], named("AudioLevel")),
        "std.audio.finish_input" => (
            vec![session(), id(), ("mode", int(), Borrowed)],
            TypeExpr::named("Option", vec![named("AudioTakeResult")]),
        ),
        "std.audio.save_take" => (
            vec![
                take(),
                ("path", TypeExpr::primitive(PrimitiveType::String), Borrowed),
            ],
            named("AudioSavedTake"),
        ),
        "std.audio.write_chunk" => (
            vec![
                session(),
                ("path", TypeExpr::primitive(PrimitiveType::String), Borrowed),
                ("frames", int(), Borrowed),
                ("last", TypeExpr::primitive(PrimitiveType::Bool), Borrowed),
            ],
            int(),
        ),
        "std.audio.queue_output" => (vec![session(), ("frames", int(), Borrowed)], unit()),
        "std.audio.waveform" => (
            vec![take(), ("columns", int(), Borrowed)],
            TypeExpr::named("List", vec![named("AudioRange")]),
        ),

        "std.audio.open_track" => (
            vec![
                session(),
                ("path", TypeExpr::primitive(PrimitiveType::String), Borrowed),
            ],
            named("AudioTrack"),
        ),
        "std.audio.track_position" => (vec![session(), track()], named("AudioPosition")),
        "std.audio.pause_track" => (
            vec![
                session(),
                track(),
                ("paused", TypeExpr::primitive(PrimitiveType::Bool), Borrowed),
            ],
            unit(),
        ),
        "std.audio.seek_track" => (vec![session(), track(), ("frame", int(), Borrowed)], unit()),
        "std.audio.remove_track" => (vec![session(), track()], unit()),
        "std.audio.apply_mix" => (
            vec![
                session(),
                (
                    "layers",
                    TypeExpr::named("List", vec![named("AudioLoop")]),
                    Borrowed,
                ),
            ],
            unit(),
        ),
        "std.audio.bus_gain" => (
            vec![
                session(),
                ("bus", int(), Borrowed),
                ("gain", TypeExpr::primitive(PrimitiveType::Float), Borrowed),
            ],
            unit(),
        ),
        "std.audio.duck" => (
            vec![
                session(),
                ("bus", int(), Borrowed),
                ("envelope", named("AudioDuck"), Borrowed),
            ],
            unit(),
        ),
        "std.audio.offline" => (
            vec![("format", named("AudioFormat"), Borrowed)],
            named("AudioSession"),
        ),
        "std.audio.close" => (vec![("session", named("AudioSession"), Owned)], unit()),
        "std.audio.decode" => (
            vec![
                session(),
                ("wav", TypeExpr::primitive(PrimitiveType::Bytes), Borrowed),
            ],
            named("AudioClip"),
        ),
        "std.audio.release" => (vec![session(), ("clip", named("AudioClip"), Owned)], unit()),
        "std.audio.next_frame" => (vec![("session", named("AudioSession"), Borrowed)], int()),
        "std.audio.play" => (
            vec![
                session(),
                ("clip", named("AudioClip"), Borrowed),
                ("cue", named("AudioCue"), Borrowed),
            ],
            named("AudioVoice"),
        ),
        "std.audio.stop" => (
            vec![
                session(),
                ("voice", named("AudioVoice"), Borrowed),
                ("frame", int(), Borrowed),
            ],
            unit(),
        ),
        "std.audio.stop_all" | "std.audio.connect_output" | "std.audio.disconnect_output" => {
            (vec![session()], unit())
        }
        "std.audio.pump" => (vec![session(), ("frames", int(), Borrowed)], int()),
        "std.audio.wait_output" => (vec![session(), ("frames", int(), Borrowed)], unit()),
        "std.audio.wake_at_remaining" => (
            vec![
                session(),
                ("window", named("Window"), Borrowed),
                ("frames", int(), Borrowed),
            ],
            unit(),
        ),
        "std.audio.poll" => (
            vec![session()],
            TypeExpr::named("Option", vec![named("AudioNotice")]),
        ),
        "std.audio.render_wav" => (
            vec![session(), ("frames", int(), Borrowed)],
            named("AudioRender"),
        ),
        _ => unreachable!("登録していない音声の操作: {path}"),
    };
    let (parameters, ownership) = args
        .into_iter()
        .map(|(name, ty, mode)| {
            (
                Parameter {
                    name: name.into(),
                    ty,
                },
                mode,
            )
        })
        .unzip();
    Signature {
        id: path.into(),
        type_parameters: Vec::new(),
        parameters,
        result: TypeExpr::named("Result", vec![ok, named("AudioError")]),
        effects: EffectSet {
            effects: if path == WINDOW_OPERATION {
                vec!["audio".into(), "gui".into()]
            } else if matches!(
                path,
                "std.audio.open_track" | "std.audio.save_take" | "std.audio.write_chunk"
            ) {
                vec!["audio".into(), "io".into(), "io.blocking".into()]
            } else {
                vec!["audio".into()]
            },
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Owned,
        },
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let evidence = |status, reason: &str, evidence: &[&str]| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: MODULE.into(),
        evidence: evidence.iter().map(|path| (*path).into()).collect(),
        reopen_condition: "音声の処理、機器の入出力、対象環境のどれかが変わる".into(),
    };
    let engine = |engine, status, reason: &str, files: &[&str]| EngineAvailability {
        engine,
        availability: evidence(status, reason, files),
    };
    let interpreter = if audio_interpreter_operation(path) {
        engine(
            Engine::Interpreter,
            Availability::Supported,
            "音声を組み込んだ実行環境で、AOT と同じ出力を確かめた",
            &[INTERPRETER, PUBLIC_TESTS],
        )
    } else {
        engine(
            Engine::Interpreter,
            Availability::Unsupported,
            "MIR は窓を扱えない",
            &[INTERPRETER],
        )
    };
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
                    &["compiler/frontend/tests/typeck_std_audio.rs"],
                ),
                engine(
                    Engine::DirectRuntime,
                    Availability::Supported,
                    "ランタイムが固定版の miniaudio を使う",
                    &[RUNTIME],
                ),
                engine(
                    Engine::LlvmAot,
                    Availability::Supported,
                    "macOS arm64 で、機器なしと仮想機器の動作を確かめた",
                    &[PUBLIC_TESTS],
                ),
                engine(
                    Engine::Jit,
                    Availability::NotAudited,
                    "JIT では確かめていない",
                    &[],
                ),
                interpreter,
                engine(
                    Engine::Wasm,
                    Availability::NotAudited,
                    "Wasm では確かめていない",
                    &[],
                ),
            ],
            targets: vec![
                TargetAvailability {
                    target: "macos-arm64".into(),
                    availability: evidence(
                        Availability::Supported,
                        "miniaudio を組み込んだランタイムで使う",
                        &[PUBLIC_TESTS],
                    ),
                },
                TargetAvailability {
                    target: "other".into(),
                    availability: evidence(
                        Availability::NotAudited,
                        "`std.audio` へ移した後は確かめていない",
                        &[],
                    ),
                },
            ],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![RUNTIME.into(), PUBLIC_TESTS.into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: MODULE.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/generated/stdlib_v3/audio.rs".into(),
    }
}

fn abi_key(path: &str) -> AbiKey {
    AbiKey::new(format!("abi:std:audio:value:{path}"))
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
            abi_variant: "std-audio-v1".into(),
            source_owner: RUNTIME.into(),
            implementation_hook: None,
        }],
        runtime_owner: RUNTIME.into(),
        native_owner: "runtime/native/generated/v3/audio.mk".into(),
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

fn type_surface(name: &str, declaration: TypeDeclarationKind) -> SurfaceCatalogEntry {
    surface(
        StdlibCategory::Type,
        name,
        MODULE.into(),
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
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
    type_surface(name, TypeDeclarationKind::Record { fields })
}

fn opaque(name: &str) -> SurfaceCatalogEntry {
    type_surface(
        name,
        TypeDeclarationKind::Opaque {
            layout_owner: format!("{RUNTIME}:{name}"),
        },
    )
}

fn sum(name: &str, variants: &[&str]) -> SurfaceCatalogEntry {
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

fn constructors(owner: &str, variants: &[&str]) -> Vec<SurfaceCatalogEntry> {
    variants
        .iter()
        .enumerate()
        .map(|(tag, variant)| {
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
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_catalog_covers_every_operation() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("std.audio の契約");
        let count = |category| {
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == category)
                .count()
        };
        assert_eq!(count(StdlibCategory::Value), 36);
        assert_eq!(count(StdlibCategory::Type), 25);
        assert_eq!(count(StdlibCategory::Constructor), 23);
        assert!(OPERATIONS.is_sorted_by_key(|(path, _, _)| path));
        for (path, symbol, launch) in OPERATIONS {
            let name = path.strip_prefix("std.audio.").unwrap();
            assert_eq!(*symbol, format!("reml_std_audio_{name}_v1"));
            let files = ["open_track", "save_take", "write_chunk"].contains(&name);
            let devices = ["connect_output", "start_input"].contains(&name);
            assert_eq!(*launch, files || devices, "{path}");
            let expected: &[&str] = match name {
                "wake_at_remaining" => &["audio", "gui"],
                _ if files => &["audio", "io", "io.blocking"],
                _ => &["audio"],
            };
            assert_eq!(signature(path).effects.effects, expected, "{path}");
            assert_eq!(
                audio_interpreter_operation(path),
                name != "wake_at_remaining"
            );
        }
    }
}
