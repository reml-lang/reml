use reml_api_ids::StdApiId;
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

fn resolved_parse_report(consumer: &str) -> bool {
    let package_source = parse("module Official.Parse\n");
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-parse".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-parse".into(),
        checksum_sha256: "5".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "Official.Parse",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "reml-official-parse:test".into(),
        },
    )
    .expect("official parse package artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "OfficialParse".into(),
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
    .expect("resolved package typecheck")
    .report;
    if report.is_success() {
        for path in [
            "official.parse.tooling.concrete_tree",
            "official.parse.tooling.diagnostics",
            "official.parse.tooling.encode_publish_diagnostics",
            "official.parse.tooling.parse_document",
            "official.parse.tooling.source_map",
            "official.parse.tooling.update",
        ] {
            let id = StdApiId::from_canonical_path(path);
            assert!(
                report
                    .mir
                    .functions
                    .iter()
                    .flat_map(|f| f.exprs.iter())
                    .any(|expr| expr.std_api_id == Some(id)),
                "{path}にStdApiIdが必要"
            );
        }
    } else {
        eprintln!("{:?}", report.violations);
    }
    report.is_success()
}

const CONSUMER: &str = r#"use package(OfficialParse).official.parse.tooling as Tooling
fn parse<T>(parser: Parser<T>, document: SourceDocument, options: ToolingParseOptions) -> Result<ToolingParse<T>, ToolingError> { Tooling.parse_document(parser, document, options) }
fn tree<T>(snapshot: ToolingParse<T>) -> ConcreteSyntaxTree { Tooling.concrete_tree(snapshot) }
fn diagnostics<T>(snapshot: ToolingParse<T>) -> List<Diagnostic> { Tooling.diagnostics(snapshot) }
fn publish<T>(snapshot: ToolingParse<T>, warnings: List<LspDiagnostic>, related: List<SourceDocument>) -> Result<string, ToolingError> { Tooling.encode_publish_diagnostics(snapshot, warnings, related) }
fn source_map<T>(snapshot: ToolingParse<T>) -> SourceMap { Tooling.source_map(snapshot) }
fn update<T>(snapshot: ToolingParse<T>, changes: List<TextChange>) -> Result<ToolingParse<T>, ToolingError> { Tooling.update(snapshot, changes) }
fn literal_inputs() -> (SourceDocument, ToolingParseOptions, TextChange) {
  let document: SourceDocument = {source_id: "memo.reml", version: 7, text: "α"}
  let options: ToolingParseOptions = {max_bytes: 128, max_nodes: 128, max_diagnostics: 8, preserve_trivia: true}
  let change: TextChange = {expected_version: 7, start_byte: 0, end_byte: 2, replacement: "雪"}
  (document, options, change)
}
"#;

#[test]
fn official_parse_is_unregistered_without_a_resolved_package() {
    let report = TypecheckDriver::infer_module(Some(&parse(CONSUMER)), &TypecheckConfig::default());
    assert!(!report.is_success());
}

#[test]
fn only_the_resolved_parse_package_enables_six_values_and_seven_types() {
    assert!(resolved_parse_report(CONSUMER));
}

#[test]
fn parse_document_rejects_the_legacy_infallible_return_type() {
    let source = r#"use package(OfficialParse).official.parse.tooling as Tooling
fn bad<T>(parser: Parser<T>, document: SourceDocument, options: ToolingParseOptions) -> ToolingParse<T> { Tooling.parse_document(parser, document, options) }
"#;
    assert!(!resolved_parse_report(source));
}
