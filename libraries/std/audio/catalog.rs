//! 音声操作の公開型と所有権。機器なしの操作に入出力権限は付けない。
use super::*;

pub const AUDIO_PROFILE_ID: &str = "reml-profile-audio";
pub const AUDIO_NAMESPACE: &str = "profile.audio";
pub const AUDIO_ABI_VARIANT: &str = "reml-profile-audio-0.1-v1";
pub const AUDIO_CONFORMANCE_MASK: u64 = 64;
pub const AUDIO_SYSTEM_MASK: u64 = 128;
pub const SYSTEM_AUDIO_LAUNCH_SYMBOL: &str = "reml_capture_graphics_launch_v5";
pub(in super::super) const AUDIO_VALUES: &[&str] = &[
    "profile.audio.apply_mix",
    "profile.audio.adjust",
    "profile.audio.control",
    "profile.audio.read_block",
    "profile.audio.block_clip",
    "profile.audio.check_graph",
    "profile.audio.synth",
    "profile.audio.bus_gain",
    "profile.audio.close",
    "profile.audio.connect_output",
    "profile.audio.decode",
    "profile.audio.disconnect_output",
    "profile.audio.duck",
    "profile.audio.start_input",
    "profile.audio.input_level",
    "profile.audio.finish_input",
    "profile.audio.save_take",
    "profile.audio.write_chunk",
    "profile.audio.queue_output",
    "profile.audio.waveform",
    "profile.audio.next_frame",
    "profile.audio.offline",
    "profile.audio.open_track",
    "profile.audio.pause_track",
    "profile.audio.remove_track",
    "profile.audio.seek_track",
    "profile.audio.track_position",
    "profile.audio.play",
    "profile.audio.poll",
    "profile.audio.pump",
    "profile.audio.release",
    "profile.audio.render_wav",
    "profile.audio.stop",
    "profile.audio.stop_all",
    "profile.audio.wait_output",
    "profile.audio.wake_at_remaining",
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
    "ProviderMissing",
    "File",
];
const REASONS: &[&str] = &["Limit", "Manual", "Cancelled", "Interrupted", "Missing"];
const EVENTS: &[&str] = &["Started", "Ended", "Stopped", "Cancelled"];

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

pub(super) fn types(surfaces: &mut Vec<SurfaceCatalogEntry>) {
    let p = Profile::Audio;
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    surfaces.extend([
        opaque_type(p, "AudioSession"),
        opaque_type(p, "AudioClip"),
        opaque_type(p, "AudioVoice"),
        opaque_type(p, "AudioTrack"),
        record_type(
            p,
            "AudioBlock",
            fields(vec![
                ("start", int()),
                ("rate", int()),
                ("channels", int()),
                ("samples", TypeExpr::named("List", vec![float()])),
            ]),
        ),
        record_type(
            p,
            "AudioNode",
            fields(vec![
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
            ]),
        ),
        record_type(
            p,
            "AudioChange",
            fields(vec![
                ("owner", int()),
                ("key", int()),
                ("kind", int()),
                ("value", float()),
                ("frames", int()),
            ]),
        ),
        opaque_type(p, "AudioTakeId"),
        opaque_type(p, "AudioTake"),
        sum_type(p, "AudioTakeReason", REASONS),
        record_type(
            p,
            "AudioGap",
            fields(vec![("start", int()), ("frames", int())]),
        ),
        record_type(
            p,
            "AudioLevel",
            fields(vec![("frames", int()), ("peak", float())]),
        ),
        record_type(
            p,
            "AudioRange",
            fields(vec![("low", float()), ("high", float())]),
        ),
        record_type(
            p,
            "AudioTakeResult",
            fields(vec![
                ("id", named("AudioTakeId")),
                ("take", named("AudioTake")),
                ("frames", int()),
                ("reason", named("AudioTakeReason")),
                ("gaps", TypeExpr::named("List", vec![named("AudioGap")])),
                ("recoverable", TypeExpr::primitive(PrimitiveType::Bool)),
            ]),
        ),
        record_type(
            p,
            "AudioSavedTake",
            fields(vec![
                ("id", named("AudioTakeId")),
                ("frames", int()),
                ("clipped", int()),
            ]),
        ),
        record_type(
            p,
            "AudioPosition",
            fields(vec![
                ("frame", int()),
                ("length", int()),
                ("paused", TypeExpr::primitive(PrimitiveType::Bool)),
                ("missing", int()),
                ("gap_start", int()),
                ("gap_length", int()),
            ]),
        ),
        record_type(
            p,
            "AudioLoop",
            fields(vec![
                ("key", int()),
                ("clip", named("AudioClip")),
                ("bus", int()),
                ("exit_fade", int()),
            ]),
        ),
        record_type(
            p,
            "AudioDuck",
            fields(vec![
                ("db", float()),
                ("attack", int()),
                ("hold", int()),
                ("release", int()),
            ]),
        ),
        record_type(
            p,
            "AudioFormat",
            fields(vec![
                ("rate", int()),
                ("channels", int()),
                ("voices", int()),
                ("buses", int()),
                ("clips", int()),
            ]),
        ),
        record_type(
            p,
            "AudioCue",
            fields(vec![
                ("start", int()),
                ("repeat", TypeExpr::primitive(PrimitiveType::Bool)),
                ("gain", float()),
                ("pan", float()),
                ("fade", int()),
                ("bus", int()),
            ]),
        ),
        record_type(
            p,
            "AudioRender",
            fields(vec![
                ("wav", TypeExpr::primitive(PrimitiveType::Bytes)),
                ("clipped", int()),
            ]),
        ),
        record_type(
            p,
            "AudioNotice",
            fields(vec![
                ("voice", named("AudioVoice")),
                ("frame", int()),
                ("kind", named("AudioEventKind")),
            ]),
        ),
        record_type(p, "AudioError", error_fields("AudioErrorKind")),
        sum_type(p, "AudioErrorKind", ERRORS),
        sum_type(p, "AudioEventKind", EVENTS),
    ]);
    surfaces.extend(enum_constructors(p, "AudioErrorKind", ERRORS));
    surfaces.extend(enum_constructors(p, "AudioEventKind", EVENTS));
    surfaces.extend(enum_constructors(p, "AudioTakeReason", REASONS));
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
        "profile.audio.read_block" => (
            vec![
                session(),
                ("clip", named("AudioClip"), Borrowed),
                ("start", int(), Borrowed),
                ("frames", int(), Borrowed),
            ],
            named("AudioBlock"),
        ),
        "profile.audio.block_clip" => (
            vec![session(), ("block", named("AudioBlock"), Borrowed)],
            named("AudioClip"),
        ),
        "profile.audio.check_graph" => {
            (vec![session(), nodes(), ("frames", int(), Borrowed)], int())
        }
        "profile.audio.synth" => (
            vec![
                session(),
                nodes(),
                ("frames", int(), Borrowed),
                ("cue", named("AudioCue"), Borrowed),
            ],
            named("AudioVoice"),
        ),
        "profile.audio.adjust" => (
            vec![
                session(),
                ("voice", named("AudioVoice"), Borrowed),
                ("node", int(), Borrowed),
                ("value", TypeExpr::primitive(PrimitiveType::Float), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.control" => (
            vec![
                session(),
                ("voice", named("AudioVoice"), Borrowed),
                ("change", named("AudioChange"), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.start_input" => (
            vec![session(), ("frames", int(), Borrowed)],
            named("AudioTakeId"),
        ),
        "profile.audio.input_level" => (vec![session(), id()], named("AudioLevel")),
        "profile.audio.finish_input" => (
            vec![session(), id(), ("mode", int(), Borrowed)],
            TypeExpr::named("Option", vec![named("AudioTakeResult")]),
        ),
        "profile.audio.save_take" => (
            vec![
                take(),
                ("path", TypeExpr::primitive(PrimitiveType::String), Borrowed),
            ],
            named("AudioSavedTake"),
        ),
        "profile.audio.write_chunk" => (
            vec![
                session(),
                ("path", TypeExpr::primitive(PrimitiveType::String), Borrowed),
                ("frames", int(), Borrowed),
                ("last", TypeExpr::primitive(PrimitiveType::Bool), Borrowed),
            ],
            int(),
        ),
        "profile.audio.queue_output" => (vec![session(), ("frames", int(), Borrowed)], unit()),
        "profile.audio.waveform" => (
            vec![take(), ("columns", int(), Borrowed)],
            TypeExpr::named("List", vec![named("AudioRange")]),
        ),

        "profile.audio.open_track" => (
            vec![
                session(),
                ("path", TypeExpr::primitive(PrimitiveType::String), Borrowed),
            ],
            named("AudioTrack"),
        ),
        "profile.audio.track_position" => (vec![session(), track()], named("AudioPosition")),
        "profile.audio.pause_track" => (
            vec![
                session(),
                track(),
                ("paused", TypeExpr::primitive(PrimitiveType::Bool), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.seek_track" => {
            (vec![session(), track(), ("frame", int(), Borrowed)], unit())
        }
        "profile.audio.remove_track" => (vec![session(), track()], unit()),
        "profile.audio.apply_mix" => (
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
        "profile.audio.bus_gain" => (
            vec![
                session(),
                ("bus", int(), Borrowed),
                ("gain", TypeExpr::primitive(PrimitiveType::Float), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.duck" => (
            vec![
                session(),
                ("bus", int(), Borrowed),
                ("envelope", named("AudioDuck"), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.offline" => (
            vec![("format", named("AudioFormat"), Borrowed)],
            named("AudioSession"),
        ),
        "profile.audio.close" => (vec![("session", named("AudioSession"), Owned)], unit()),
        "profile.audio.decode" => (
            vec![
                session(),
                ("wav", TypeExpr::primitive(PrimitiveType::Bytes), Borrowed),
            ],
            named("AudioClip"),
        ),
        "profile.audio.release" => (vec![session(), ("clip", named("AudioClip"), Owned)], unit()),
        "profile.audio.next_frame" => (vec![("session", named("AudioSession"), Borrowed)], int()),
        "profile.audio.play" => (
            vec![
                session(),
                ("clip", named("AudioClip"), Borrowed),
                ("cue", named("AudioCue"), Borrowed),
            ],
            named("AudioVoice"),
        ),
        "profile.audio.stop" => (
            vec![
                session(),
                ("voice", named("AudioVoice"), Borrowed),
                ("frame", int(), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.stop_all"
        | "profile.audio.connect_output"
        | "profile.audio.disconnect_output" => (vec![session()], unit()),
        "profile.audio.pump" => (vec![session(), ("frames", int(), Borrowed)], int()),
        "profile.audio.wait_output" => (vec![session(), ("frames", int(), Borrowed)], unit()),
        "profile.audio.wake_at_remaining" => (
            vec![
                session(),
                ("window", named("Window"), Borrowed),
                ("frames", int(), Borrowed),
            ],
            unit(),
        ),
        "profile.audio.poll" => (
            vec![session()],
            TypeExpr::named("Option", vec![named("AudioNotice")]),
        ),
        "profile.audio.render_wav" => (
            vec![session(), ("frames", int(), Borrowed)],
            named("AudioRender"),
        ),
        _ => unreachable!("音声操作の登録漏れ"),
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
            effects: if path == "profile.audio.wake_at_remaining" {
                vec!["audio".into(), "gui".into()]
            } else if matches!(
                path,
                "profile.audio.open_track"
                    | "profile.audio.save_take"
                    | "profile.audio.write_chunk"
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

#[test]
fn audio_catalog_covers_every_operation() {
    let contract = audio_contract();
    super::super::validate_contract_v3(&contract).expect("音声の公開契約");
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../runtime/profiles/audio/reml-profile-audio.json"
    ))
    .unwrap();
    assert_eq!(manifest["profile"]["id"], AUDIO_PROFILE_ID);
    assert_eq!(manifest["profile"]["namespace"], AUDIO_NAMESPACE);
    assert_eq!(
        manifest["provider"]["runtimeOwner"],
        Profile::Audio.runtime_owner()
    );
    assert_eq!(manifest["abi"]["variant"], AUDIO_ABI_VARIANT);
    assert_eq!(manifest["values"], serde_json::json!(AUDIO_VALUES));
    let types = manifest["types"].as_array().unwrap();
    let mut names: Vec<_> = contract
        .surfaces
        .iter()
        .filter(|s| s.category == StdlibCategory::Type)
        .map(|s| format!("{}.{}", s.namespace, s.canonical_path))
        .collect();
    let mut declared: Vec<_> = types
        .iter()
        .map(|t| t["canonicalPath"].as_str().unwrap())
        .collect();
    names.sort();
    declared.sort();
    assert_eq!(names, declared);
    let routes = manifest["abi"]["routes"].as_array().unwrap();
    assert_eq!(routes.len(), AUDIO_VALUES.len());
    assert_eq!(contract.execution.len(), AUDIO_VALUES.len());
    for (path, route) in AUDIO_VALUES.iter().zip(routes) {
        let id = reml_api_ids::StdApiId::from_canonical_path(path);
        assert_eq!(
            crate::stdlib_api::canonical_value_path(id).as_deref(),
            Some(*path)
        );
        let symbol = direct_symbol(path).expect("対応する音声 ABI");
        assert_eq!(route["path"], *path);
        assert_eq!(route["symbol"], symbol);
        assert_eq!(
            route["hiddenParameters"] == serde_json::json!(["launch_id"]),
            graphics_launch_route(symbol)
        );
        assert_eq!(
            graphics_launch_route(symbol),
            matches!(
                *path,
                "profile.audio.offline"
                    | "profile.audio.connect_output"
                    | "profile.audio.open_track"
                    | "profile.audio.start_input"
                    | "profile.audio.save_take"
                    | "profile.audio.write_chunk"
            )
        );
        if *path == "profile.audio.wake_at_remaining" {
            assert_eq!(signature(path).effects.effects, ["audio", "gui"]);
        } else if matches!(
            *path,
            "profile.audio.open_track" | "profile.audio.save_take" | "profile.audio.write_chunk"
        ) {
            assert_eq!(
                signature(path).effects.effects,
                ["audio", "io", "io.blocking"]
            );
        } else {
            assert_eq!(signature(path).effects.effects, ["audio"]);
        }
    }
}
