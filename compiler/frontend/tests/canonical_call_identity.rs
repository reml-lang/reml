use reml_contracts::trait_environment::{PackageIdentity, PackageResolutionLock};
use reml_frontend::{
    diagnostic::DiagnosticSeverity,
    parser::ParserDriver,
    resolver::semantic_edit::{SemanticEditPrecondition, SemanticEditStaleReason},
    semantics::typed::{ResolvedItemKind, ResolvedOwnerKind},
    testing::{build_test_discovery, TestDiscoveryContext},
    typeck::{TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver, TypecheckReport},
};
use reml_interpreter::{ExecutableMirProgram, InterpreterOptions};

fn typecheck(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.severity == Some(DiagnosticSeverity::Warning)),
        "parser diagnostics: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn trait_source(call: &str) -> String {
    format!(
        r#"
trait Show<T> {{ fn show(value: T) -> Int64; }}
impl Show<Int64> for Int64 {{ fn show(value: Int64) -> Int64 = value }}
fn main() -> Int64 {{ {call} }}
"#
    )
}

#[test]
fn shorthand_and_full_witness_share_dispatch_identity_and_evaluation_plan() {
    let shorthand = typecheck(&trait_source("Show.show(42)"));
    let explicit = typecheck(&trait_source("via(Show<Int64> for Int64)::show(42)"));
    assert!(shorthand.is_success(), "{:?}", shorthand.violations);
    assert!(explicit.is_success(), "{:?}", explicit.violations);
    let shorthand_call = shorthand
        .mir
        .qualified_calls
        .values()
        .find(|call| call.name.as_deref() == Some("show"))
        .expect("shorthand call");
    let explicit_call = explicit
        .mir
        .qualified_calls
        .values()
        .find(|call| call.name.as_deref() == Some("show"))
        .expect("explicit call");
    assert_eq!(shorthand_call.identity, explicit_call.identity);
    assert_eq!(shorthand_call.evaluation, explicit_call.evaluation);
    let identity = shorthand_call.identity.as_ref().expect("resolved identity");
    assert_eq!(identity.owner_kind, ResolvedOwnerKind::Trait);
    assert_eq!(identity.item_kind, ResolvedItemKind::TraitMethod);
    assert!(identity
        .declaring_trait_id
        .as_deref()
        .is_some_and(|trait_id| trait_id.contains("Show")));
    assert_eq!(identity.trait_arguments, ["Int64"]);
    assert_eq!(identity.self_type.as_deref(), Some("Int64"));
    assert!(identity.witness_id.is_some());
    assert_eq!(
        shorthand_call
            .evaluation
            .as_ref()
            .expect("evaluation plan")
            .receiver_evaluations,
        1
    );

    let wire = serde_json::to_value(shorthand_call).expect("MIR call JSON");
    let artifact: reml_mir::MirQualifiedCall =
        serde_json::from_value(wire).expect("shared MIR qualified-call contract");
    assert_eq!(
        artifact
            .identity
            .as_ref()
            .expect("artifact identity")
            .def_id,
        identity.def_id
    );

    let execute = |report: &TypecheckReport| {
        let bytes = serde_json::to_vec(&report.mir).expect("serialize executable MIR");
        let program = ExecutableMirProgram::load_json(&bytes).expect("load executable MIR");
        let outcome = program.run("main", Vec::new(), InterpreterOptions::default());
        assert!(outcome.diagnostic.is_none(), "{:?}", outcome.diagnostic);
        (
            outcome.value,
            outcome.exit_status,
            outcome.stdout,
            outcome.stderr,
        )
    };
    assert_eq!(execute(&shorthand), execute(&explicit));
}

#[test]
fn dot_resolves_trait_methods_and_the_legacy_separator_is_rejected() {
    let canonical = typecheck(&trait_source("Show.show(42)"));
    let legacy = ParserDriver::parse(&trait_source("Show::show(42)"));
    assert!(canonical.is_success(), "{:?}", canonical.violations);
    assert!(legacy.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.as_deref() == Some("language.path.legacy_selection_separator")
            && diagnostic.severity == Some(DiagnosticSeverity::Error)
    }));
}

#[test]
fn inherent_receiver_identity_records_one_evaluation_and_source_order() {
    let report = typecheck(
        r#"
type Counter = new Int64
impl Counter { fn value(counter: Counter, delta: Int64) -> Int64 = delta }
fn read(counter: Counter) -> Int64 { counter.value(2) }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let call = report
        .mir
        .qualified_calls
        .values()
        .find(|call| call.name.as_deref() == Some("value"))
        .expect("inherent receiver call");
    let identity = call.identity.as_ref().expect("resolved identity");
    assert_eq!(identity.owner_kind, ResolvedOwnerKind::Type);
    assert_eq!(identity.item_kind, ResolvedItemKind::ReceiverMethod);
    assert_eq!(identity.def_id, "impl__Counter__value");
    assert_eq!(identity.self_type.as_deref(), Some("Counter"));
    let evaluation = call.evaluation.as_ref().expect("evaluation plan");
    assert_eq!(evaluation.receiver_evaluations, 1);
    assert_eq!(evaluation.argument_order, [0, 1]);
}

#[test]
fn receiver_and_unbound_inherent_spelling_share_def_id_and_evaluation_plan() {
    let declarations = r#"
type Counter = new Int64
impl Counter { fn value(counter: Counter) -> Int64 = 42 }
"#;
    let receiver = typecheck(&format!(
        "{declarations}\nfn read(counter: Counter) -> Int64 {{ counter.value() }}"
    ));
    let unbound = typecheck(&format!(
        "{declarations}\nfn read(counter: Counter) -> Int64 {{ Counter.value(counter) }}"
    ));
    assert!(receiver.is_success(), "{:?}", receiver.violations);
    assert!(unbound.is_success(), "{:?}", unbound.violations);
    let projection = |label: &str, report: &TypecheckReport| {
        let call = report
            .mir
            .qualified_calls
            .values()
            .find(|call| call.name.as_deref() == Some("value"))
            .unwrap_or_else(|| panic!("{label} inherent call: {:?}", report.mir.qualified_calls));
        (call.identity.clone(), call.evaluation.clone())
    };
    assert_eq!(
        projection("receiver", &receiver),
        projection("unbound", &unbound)
    );
}

#[test]
fn equivalent_integer_type_names_do_not_change_test_discovery_identity() {
    let canonical_source = "test width { let value: Int64 = 1; expect value == 1 }";
    let compatibility_source = "test width { let value: Int = 1; expect value == 1 }";
    let canonical = typecheck(canonical_source);
    let compatibility = typecheck(compatibility_source);
    for report in [&canonical, &compatibility] {
        assert!(report.is_success(), "{:?}", report.violations);
    }
    let context = |source| TestDiscoveryContext {
        package: Some("fixture@1"),
        module: "fixture.tests",
        logical_path: "tests/width.reml",
        source,
        dependency_hash: Some("0000000000000000000000000000000000000000000000000000000000000000"),
    };
    let canonical_artifact =
        build_test_discovery(&canonical.typed_module, &context(canonical_source)).unwrap();
    let compatibility_artifact =
        build_test_discovery(&compatibility.typed_module, &context(compatibility_source)).unwrap();
    assert_eq!(
        canonical_artifact.tests[0].id,
        compatibility_artifact.tests[0].id
    );
    assert_eq!(
        canonical_artifact.tests[0].harness_symbol,
        compatibility_artifact.tests[0].harness_symbol
    );
}

fn lock(checksum: char) -> PackageResolutionLock {
    PackageResolutionLock {
        schema: reml_contracts::trait_environment::PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "fixture".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:root".into(),
            checksum_sha256: checksum.to_string().repeat(64),
        },
        direct_dependencies: Vec::new(),
        packages: Vec::new(),
    }
}

#[test]
fn semantic_edit_rejects_stale_source_document_lock_and_profile() {
    let lock_a = lock('a');
    let lock_b = lock('b');
    let captured = SemanticEditPrecondition::capture("source", 7, &lock_a).unwrap();
    assert_eq!(captured.validate("source", 7, &lock_a), Ok(()));
    assert_eq!(
        captured.validate("changed", 7, &lock_a),
        Err(SemanticEditStaleReason::Source)
    );
    assert_eq!(
        captured.validate("source", 8, &lock_a),
        Err(SemanticEditStaleReason::DocumentVersion)
    );
    assert_eq!(
        captured.validate("source", 7, &lock_b),
        Err(SemanticEditStaleReason::PackageLock)
    );
    let mut stale_profile = captured;
    stale_profile.profile_version += 1;
    assert_eq!(
        stale_profile.validate("source", 7, &lock_a),
        Err(SemanticEditStaleReason::CanonicalProfile)
    );
    assert_eq!(
        SemanticEditStaleReason::PackageLock.code(),
        "language.semantic_edit.stale_package_lock"
    );
}

#[test]
fn package_compilation_binds_local_dispatch_to_canonical_package_id() {
    let source = r#"
type Item = new Int64
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Item> for Item { fn show(value: Item) -> Int64 = 42 }
fn main(value: Item) -> Int64 { Show.show(value) }
"#;
    let parsed = ParserDriver::parse(source);
    assert!(parsed.value.is_some(), "{:?}", parsed.diagnostics);
    let package = PackageIdentity {
        name: "identity-fixture".into(),
        resolved_version: "1.2.3".into(),
        source_identity: "fixture:identity".into(),
        checksum_sha256: "c".repeat(64),
    };
    let expected_package_id = package.canonical_id();
    let output = TypecheckDriver::infer_package_module(
        parsed.value.as_ref(),
        &TypecheckConfig::default(),
        package,
        "fixture.identity",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "source:test".into(),
        },
        &[],
    )
    .expect("package typecheck");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let identity = output
        .report
        .mir
        .qualified_calls
        .values()
        .find_map(|call| call.identity.as_deref())
        .expect("dispatch identity");
    assert_eq!(identity.package_id, expected_package_id);
    assert!(identity
        .declaring_trait_id
        .as_deref()
        .is_some_and(|trait_id| trait_id.starts_with(expected_package_id.as_str())));
}
