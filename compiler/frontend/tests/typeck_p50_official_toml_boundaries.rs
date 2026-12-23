use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn resolved_encode_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Encode\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-encode".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-encode".into(),
        checksum_sha256: "e".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Encode",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-encode:test".into(),
        },
    )
    .expect("official encode package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialEncode".into(),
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
    TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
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
    .expect("resolved package typecheck")
    .report
    .is_success()
}

#[test]
fn official_toml_is_unregistered_without_a_resolved_package() {
    let source = r#"use package(OfficialEncode).official.encode.toml as Toml
fn decode<T: TomlDecode>(text: string, options: TomlOptions) -> Result<T, DecodeError> { Toml.decode(text, options) }
"#;
    let report = TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn resolved_encode_package_enables_toml_types_and_two_values() {
    let source = r#"use package(OfficialEncode).official.encode.toml as Toml
fn decode<T: TomlDecode>(text: string, options: TomlOptions) -> Result<T, DecodeError> { Toml.decode(text, options) }
fn encode<T: TomlEncode>(value: T) -> Result<string, EncodeError> { Toml.encode(value) }
fn decode_json(text: string, options: TomlOptions) -> Result<Json, DecodeError> { Toml.decode(text, options) }
fn encode_json(value: Json) -> Result<string, EncodeError> { Toml.encode(value) }
fn options() -> TomlOptions { { max_input_bytes: 4096, max_output_bytes: 4096, max_depth: 32, reject_duplicate_keys: true } }
"#;
    assert!(resolved_encode_report(source));
}

#[test]
fn official_toml_rejects_incorrect_types() {
    let source = r#"use package(OfficialEncode).official.encode.toml as Toml
fn bad(text: string, options: TomlOptions) -> Result<string, EncodeError> { Toml.encode(text, options) }
"#;
    assert!(!resolved_encode_report(source));
}
