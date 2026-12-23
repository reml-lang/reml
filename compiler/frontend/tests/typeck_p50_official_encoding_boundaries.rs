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

fn resolved_package_succeeds(package_name: &str, namespace: &str, consumer: &str) -> bool {
    let package_source = parse(&format!("module {namespace}\n"));
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: package_name.into(),
        resolved_version: "0.1.0".into(),
        source_identity: format!("fixture:packages/{package_name}"),
        checksum_sha256: "e".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        namespace,
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: format!("{package_name}:test"),
        },
    )
    .expect("official encoding package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialPackage".into(),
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
fn official_encoding_does_not_resolve_as_a_compiler_builtin() {
    for source in [
        "use package(OfficialPackage).official.archive as Archive\nfn stop(reader: ArchiveReader) -> Result<(), ArchiveError> { Archive.close(reader) }\n",
        "use package(OfficialPackage).official.encode.mime as Mime\nfn done<W: Writer>(writer: MultipartWriter, output: &write W) -> Result<(), MimeError> { Mime.finish(writer, output) }\n",
    ] {
        let report = TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default());
        assert!(!report.is_success(), "package artifactなしで解決してはならない");
    }
}

#[test]
fn only_the_resolved_archive_package_enables_archive_apis() {
    let archive = "use package(OfficialPackage).official.archive as Archive\nfn stop(reader: ArchiveReader) -> Result<(), ArchiveError> { Archive.close(reader) }\n";
    assert!(resolved_package_succeeds(
        "reml-official-archive",
        "Official.Archive",
        archive
    ));
    assert!(!resolved_package_succeeds(
        "reml-official-encode",
        "Official.Encode",
        archive
    ));
}

#[test]
fn only_the_resolved_encode_package_enables_mime_apis() {
    let mime = r#"use package(OfficialPackage).official.encode.mime as Mime
fn done<W: Writer>(writer: MultipartWriter, output: &write W) -> Result<(), MimeError> { Mime.finish(writer, output) }
fn format(value: MediaType) -> string { Mime.format_media_type(value) }
fn multipart(boundary: Boundary) -> MultipartWriter { Mime.multipart(boundary) }
fn next(reader: &write MultipartReader) -> Result<Option<MimePartReader>, MimeError> { Mime.next_part(reader) }
fn parse(text: string) -> Result<MediaType, MimeError> { Mime.parse_media_type(text) }
fn reader<R: Reader>(input: R, boundary: Boundary, limits: MultipartLimits) -> MultipartReader { Mime.reader(input, boundary, limits) }
fn write<W: Writer>(writer: &write MultipartWriter, output: &write W, part: MimePart, limits: MultipartLimits) -> Result<(), MimeError> { Mime.write_part(writer, output, part, limits) }
"#;
    assert!(resolved_package_succeeds(
        "reml-official-encode",
        "Official.Encode",
        mime
    ));
    assert!(!resolved_package_succeeds(
        "reml-official-archive",
        "Official.Archive",
        mime
    ));
}
