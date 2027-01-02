//! 音声プロファイルの型検査。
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

fn resolved_profile_typecheck(consumer: &str) -> TypecheckReport {
    let package_name = "reml-profile-audio";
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
        assert!(report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter_map(|expr| expr.std_api_id)
            .any(|id| {
                ["close", "decode", "offline", "play"].iter().any(|name| {
                    id == StdApiId::from_canonical_path(&format!("profile.audio.{name}"))
                })
            }));
    }
    report
}

const AUDIO_CONSUMER: &str = r#"use package(ProfileFixture).profile.audio as Audio
fn open(format: &AudioFormat) -> Result<AudioSession, AudioError> !{audio} { Audio.offline(format) }
fn decode(s: &write AudioSession, wav: &bytes) -> Result<AudioClip, AudioError> !{audio} { Audio.decode(s, wav) }
fn play(s: &write AudioSession, clip: &AudioClip, cue: &AudioCue) -> Result<AudioVoice, AudioError> !{audio} { Audio.play(s, clip, cue) }
fn close(s: AudioSession) -> Result<(), AudioError> !{audio} { Audio.close(s) }
"#;

#[test]
fn audio_operations_need_a_resolved_artifact() {
    let report =
        TypecheckDriver::infer_module(Some(&parse(AUDIO_CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
    assert!(resolved_profile_typecheck(AUDIO_CONSUMER).is_success());
}

#[test]
fn closing_a_session_consumes_it_on_every_result() {
    let source = r#"use package(ProfileFixture).profile.audio as P
fn duplicate(owner: AudioSession) -> Result<(), AudioError> !{audio} { let _ = P.close(owner); P.close(owner) }
"#;
    let report = resolved_profile_typecheck(source);
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}

#[test]
fn audio_clips_can_be_shared_by_two_layers() {
    let source = r#"use package(ProfileFixture).profile.audio as Audio
fn pair(s: &write AudioSession, wav: &bytes) -> Result<(AudioClip, AudioClip), AudioError> !{audio} {
  try let clip = Audio.decode(s, wav)
  Ok((clip, clip))
}
"#;
    assert!(resolved_profile_typecheck(source).is_success());
}

#[test]
fn moved_profiles_point_to_the_standard_modules() {
    for (old, new) in [
        ("gpu", "std.gpu"),
        ("gui", "std.gui.native"),
        ("media", "std.image"),
    ] {
        let source = format!("use package(ProfileFixture).profile.{old} as Moved\n");
        let report = resolved_profile_typecheck(&source);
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
