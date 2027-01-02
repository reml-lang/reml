//! `std.audio` の型検査。成果物の解決なしで使え、借用、所有権、効果を守ることを確かめる。
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn rejects(source: &str, code: &str) {
    let report = check(source);
    assert!(
        report.violations.iter().any(|v| v.code == code),
        "{code}: {:?}",
        report.violations
    );
}

const CONSUMER: &str = r#"use std.audio as Audio
fn open(format: &AudioFormat) -> Result<AudioSession, AudioError> !{audio} { Audio.offline(format) }
fn decode(s: &write AudioSession, wav: &bytes) -> Result<AudioClip, AudioError> !{audio} { Audio.decode(s, wav) }
fn play(s: &write AudioSession, clip: &AudioClip, cue: &AudioCue) -> Result<AudioVoice, AudioError> !{audio} { Audio.play(s, clip, cue) }
fn close(s: AudioSession) -> Result<(), AudioError> !{audio} { Audio.close(s) }
"#;

#[test]
fn operations_check_without_a_resolved_artifact() {
    for source in [
        CONSUMER,
        include_str!("../../../libraries/packages/reml-sound/sound.reml"),
    ] {
        let report = check(source);
        assert!(report.is_success(), "{:?}", report.violations);
    }
    rejects(
        &CONSUMER.replace("!{audio} { Audio.offline", "!{io} { Audio.offline"),
        "effects.contract.mismatch",
    );
}

#[test]
fn closing_a_session_consumes_it_on_every_result() {
    rejects(
        r#"use std.audio as P
fn duplicate(owner: AudioSession) -> Result<(), AudioError> !{audio} { let _ = P.close(owner); P.close(owner) }
"#,
        "ownership.unique.use_after_move",
    );
}

#[test]
fn audio_clips_can_be_shared_by_two_layers() {
    let report = check(
        r#"use std.audio as Audio
fn pair(s: &write AudioSession, wav: &bytes) -> Result<(AudioClip, AudioClip), AudioError> !{audio} {
  try let clip = Audio.decode(s, wav)
  Ok((clip, clip))
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
}

/// 以前の書き方と同じく、依存ロックで解決したパッケージを通して古い名前を使う。
fn check_with_locked_package(consumer: &str) -> TypecheckReport {
    let fingerprints = |source: &str| TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: source.into(),
    };
    let identity = |name: &str, digit: &str| PackageIdentity {
        name: name.into(),
        resolved_version: "1.0.0".into(),
        source_identity: format!("fixture:{name}"),
        checksum_sha256: digit.repeat(64),
    };
    let source = ParserDriver::parse("module Old.Fixture\n")
        .value
        .expect("AST");
    let typed = TypecheckDriver::infer_module(Some(&source), &TypecheckConfig::default());
    let package = identity("old", "1");
    let artifact = export_trait_environment(
        &source,
        &typed.typed_module,
        package.clone(),
        "Old.Fixture",
        fingerprints("old:test"),
    )
    .expect("成果物");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: identity("consumer", "c"),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Old".into(),
            package_id: package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("成果物のハッシュ"),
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
    TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        fingerprints("consumer:test"),
        &[artifact],
        &consumer.path_syntax,
    )
    .expect("型検査")
    .report
}

#[test]
fn moved_profiles_point_to_the_standard_modules() {
    for (old, new) in [
        ("audio", "std.audio"),
        ("gpu", "std.gpu"),
        ("gui", "std.gui.native"),
        ("media", "std.image"),
    ] {
        let report =
            check_with_locked_package(&format!("use package(Old).profile.{old} as Moved\n"));
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "language.module.moved"
                    && violation.message.contains(&format!("`{new}`"))),
            "{old}: {:?}",
            report.violations
        );
    }
}
