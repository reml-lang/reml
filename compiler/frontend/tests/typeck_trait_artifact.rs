use std::collections::BTreeMap;

use reml_contracts::trait_environment::{
    trait_artifact_sha256, CanonicalTypePattern, PackageComptimeValue, PackageIdentity,
    PackageResolutionLock, ResolvedDependencyEdge, ResolvedPackageNode,
    TraitAssociatedItemContract, TraitEnvironmentArtifact, TraitIdentity,
    PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    export_checked_source_trait_environment, export_checked_trait_environment, export_trait_code,
    export_trait_environment, SourceModuleInput, TraitArtifactFingerprints, TypecheckConfig,
    TypecheckDriver,
};

#[test]
fn primitive_type_names_publish_trait_implementations() {
    let (integer, flag, text) = ("i64", "bool", "string");
    {
        let input = format!(
            "pub trait Echo<T> {{ fn echo(value: T) -> T; }}\n\
             impl Echo<{integer}> for {integer} {{ fn echo(value: {integer}) -> {integer} = value }}\n\
             impl Echo<Option<({flag}, {text})>> for Option<({flag}, {text})> {{\n\
               fn echo(value: Option<({flag}, {text})>) -> Option<({flag}, {text})> = value\n\
             }}\n\
             fn main() -> {integer} = Echo.echo(42)\n"
        );
        let parsed = ParserDriver::parse(&input);
        let module = parsed.value.as_ref().unwrap();
        let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
        assert!(report.can_publish_mir(), "{:?}", report.violations);
        let artifact = export_checked_trait_environment(
            module,
            &report,
            package(),
            "packages.external",
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: "source:test".into(),
            },
            Some(&input),
            None,
        )
        .unwrap();
        assert_eq!(artifact.impls.len(), 2);
    }
}

#[test]
fn links_dependency_impl_code_to_the_consumer_call_symbol() {
    let dependency = ParserDriver::parse(
        r#"
pub trait External<T> { fn run(value: T) -> i64; }
fn dependency_answer() -> i64 { 42 }
impl<T> External<T> for T { fn run(value: T) -> i64 = dependency_answer() }
"#,
    );
    let dependency_module = dependency.value.as_ref().expect("dependency module");
    let dependency_report =
        TypecheckDriver::infer_module(Some(dependency_module), &TypecheckConfig::default());
    assert!(dependency_report.is_success());
    let environment = export_trait_environment(
        dependency_module,
        &dependency_report.typed_module,
        package(),
        "packages.external",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "dependency-code:test".into(),
        },
    )
    .unwrap();
    let code = export_trait_code(&environment, &dependency_report.mir).unwrap();
    let symbol = environment.impls[0].item_implementations[0]
        .implementation_symbol
        .clone();
    assert!(symbol.starts_with("pkg__"));
    assert!(code.module["functions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|function| function["name"] == symbol));
    assert!(!code.module["functions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|function| function["name"] == "main"));
    assert!(code.module["functions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|function| function["name"]
            .as_str()
            .is_some_and(|name| name.contains("dependency_answer"))));

    let consumer = ParserDriver::parse("fn main() -> i64 { External.run(0) }");
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "e".repeat(64),
        },
        "packages.consumer",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-code:test".into(),
        },
        &[environment],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let mir = serde_json::to_string(&output.report.mir).unwrap();
    assert!(mir.contains(&symbol), "{mir}");
}

#[test]
fn dependency_impl_rechecks_its_immutable_requirement() {
    dependency_impl_rechecks_builtin_requirement(
        TraitIdentity::immutable_marker(),
        "fn main() -> int = Score.score(Slot(1))",
    );
}

#[test]
fn dependency_impl_rechecks_its_c_value_requirement() {
    dependency_impl_rechecks_requirement(
        TraitIdentity::c_value_marker(),
        "1",
        "fn main() -> int = Score.score(\"text\")",
    );
}

#[test]
fn dependency_impl_rechecks_its_c_value_family_requirements() {
    for (marker, unsupported) in [
        (TraitIdentity::atomic_value_marker(), "1.5"),
        (TraitIdentity::atomic_integer_marker(), "true"),
        (TraitIdentity::held_value_marker(), "[1, *]"),
    ] {
        dependency_impl_rechecks_requirement(
            marker,
            "1",
            &format!("fn main() -> int = Score.score({unsupported})"),
        );
    }
}

#[test]
fn dependency_impl_rechecks_its_collection_key_requirement() {
    dependency_impl_rechecks_builtin_requirement(
        TraitIdentity::collection_key_marker(),
        "use std.collections.list as List
         fn main() -> int = Score.score(List.singleton(1))",
    );
}

fn dependency_impl_rechecks_builtin_requirement(marker: TraitIdentity, unsupported: &str) {
    dependency_impl_rechecks_requirement(marker, "\"値\"", unsupported);
}

fn dependency_impl_rechecks_requirement(marker: TraitIdentity, supported: &str, unsupported: &str) {
    let parsed = ParserDriver::parse(&format!(
        "pub trait Score<T> {{ fn score(value: T) -> int; }}
         impl<T> Score<T> for T where T: {} {{
           fn score(value: T) -> int = 42
         }}",
        marker.declaration_name
    ));
    let module = parsed.value.as_ref().unwrap();
    let config = TypecheckConfig::default();
    let report = TypecheckDriver::infer_module(Some(module), &config);
    assert!(report.is_success(), "{:?}", report.violations);
    let fingerprints = || TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: format!("builtin-requirement:{}:test", marker.declaration_name),
    };
    let environment = export_trait_environment(
        module,
        &report.typed_module,
        package(),
        "packages.immutable",
        fingerprints(),
    )
    .unwrap();
    let bytes = environment.to_canonical_json().unwrap();
    let environment = TraitEnvironmentArtifact::from_json(&bytes).unwrap();
    assert_eq!(
        environment.impls[0].requirements[0].goal.trait_identity,
        marker,
    );
    let infer = |source: &str| {
        let parsed = ParserDriver::parse(source);
        let consumer = PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "b".repeat(64),
        };
        TypecheckDriver::infer_package_module(
            parsed.value.as_ref(),
            &config,
            consumer,
            "packages.consumer",
            fingerprints(),
            std::slice::from_ref(&environment),
        )
        .unwrap()
        .report
    };
    let accepted = infer(&format!("fn main() -> int = Score.score({supported})"));
    assert!(accepted.is_success(), "{:?}", accepted.violations);
    let rejected = infer(unsupported);
    assert!(rejected
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.missing"));
}

#[test]
fn lock_aliases_distinguish_same_named_traits_from_different_packages() {
    fn dependency(name: &str, checksum: char, value: i64) -> TraitEnvironmentArtifact {
        let source = format!(
            "pub trait Same<T> {{ fn run(value: T) -> i64; }}\nimpl Same<i64> for i64 {{ fn run(value: i64) -> i64 = {value} }}"
        );
        let parsed = ParserDriver::parse(&source);
        let module = parsed.value.as_ref().unwrap();
        let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
        assert!(report.is_success());
        export_trait_environment(
            module,
            &report.typed_module,
            PackageIdentity {
                name: name.into(),
                resolved_version: "1.0.0".into(),
                source_identity: format!("registry:https://packages.reml.dev/{name}"),
                checksum_sha256: checksum.to_string().repeat(64),
            },
            &format!("packages.{name}"),
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: format!("source:{name}"),
            },
        )
        .unwrap()
    }

    let left = dependency("left", '1', 20);
    let right = dependency("right", '2', 22);
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "3".repeat(64),
        },
        direct_dependencies: vec![
            ResolvedDependencyEdge {
                import_alias: "Left".into(),
                package_id: left.package.canonical_id(),
            },
            ResolvedDependencyEdge {
                import_alias: "Right".into(),
                package_id: right.package.canonical_id(),
            },
        ],
        packages: vec![
            ResolvedPackageNode {
                identity: left.package.clone(),
                artifact_sha256: trait_artifact_sha256(&left).unwrap(),
                dependencies: vec![],
                reexported_packages: vec![],
            },
            ResolvedPackageNode {
                identity: right.package.clone(),
                artifact_sha256: trait_artifact_sha256(&right).unwrap(),
                dependencies: vec![],
                reexported_packages: vec![],
            },
        ],
    };
    let consumer = ParserDriver::parse(
        "use package(Left).packages.left.Same as LeftSame\n\
         use package(Right).packages.right.Same as RightSame\n\
         fn main() -> i64 { LeftSame.run(0) + RightSame.run(0) }",
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "packages.consumer",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:aliases".into(),
        },
        &[left.clone(), right.clone()],
        &consumer.path_syntax,
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let selected = output
        .report
        .mir
        .dict_refs
        .iter()
        .map(|dict_ref| dict_ref.impl_id.clone())
        .collect::<Vec<_>>();
    assert!(selected.iter().any(|identity| identity.contains("left@")));
    assert!(selected.iter().any(|identity| identity.contains("right@")));

    let ambiguous = ParserDriver::parse("fn main() -> i64 { Same.run(0) }");
    let report = TypecheckDriver::infer_package_module_from_lock(
        ambiguous.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "packages.consumer",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:ambiguous".into(),
        },
        &[left, right],
    )
    .unwrap()
    .report;
    assert!(!report.is_success());
    assert!(!report.can_publish_mir());
}

const SOURCE: &str = r#"
pub trait Show<T> { fn show(value: T) -> i64; }
impl Show<i64> for i64 { fn show(value: i64) -> i64 = value }
impl Show<bool> for bool { fn show(value: bool) -> i64 = if value then 1 else 0 }
fn show_pair<T, U>(left: T, right: U) -> i64 where T: Show, U: Show {
  Show.show(left) + Show.show(right)
}
fn main() -> i64 { show_pair(41, true) }
"#;

fn package() -> PackageIdentity {
    PackageIdentity {
        name: "trait-artifact-fixture".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "path:tests/typeck_trait_artifact".into(),
        checksum_sha256: "a".repeat(64),
    }
}

#[test]
fn export_round_trip_preserves_proofs_for_two_targets_of_the_same_trait() {
    let parsed = ParserDriver::parse(SOURCE);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.as_ref().expect("module");
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);

    let artifact = export_trait_environment(
        module,
        &report.typed_module,
        package(),
        "fixture.show",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "source:test".into(),
        },
    )
    .expect("export trait environment");
    assert_eq!(artifact.traits.len(), 1);
    assert_eq!(artifact.impls.len(), 2);

    let bytes = artifact.to_canonical_json().expect("canonical JSON");
    let decoded = TraitEnvironmentArtifact::from_json(&bytes).expect("round trip");
    let main = decoded
        .proof_bindings
        .iter()
        .filter(|binding| binding.owner_identity == "function:main")
        .map(|binding| {
            (
                binding.obligation_slot_id.clone(),
                binding.goal.self_type.clone(),
                binding.impl_identity.clone(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(main.len(), 2);
    assert_ne!(main[0].1, main[1].1);
    assert_ne!(main[0].2, main[1].2);

    let slot_map = main
        .iter()
        .map(|(slot, target, _)| (slot.clone(), target.clone()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(slot_map.len(), 2);
}

#[test]
fn impl_set_hash_is_independent_of_declaration_order() {
    let reversed = SOURCE.replace(
        "impl Show<i64> for i64 { fn show(value: i64) -> i64 = value }\nimpl Show<bool> for bool { fn show(value: bool) -> i64 = if value then 1 else 0 }",
        "impl Show<bool> for bool { fn show(value: bool) -> i64 = if value then 1 else 0 }\nimpl Show<i64> for i64 { fn show(value: i64) -> i64 = value }",
    );
    let export = |source: &str| {
        let parsed = ParserDriver::parse(source);
        let module = parsed.value.as_ref().expect("module");
        let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
        assert!(report.is_success(), "{:?}", report.violations);
        export_trait_environment(
            module,
            &report.typed_module,
            package(),
            "fixture.show",
            TraitArtifactFingerprints {
                compiler: "frontend:test".into(),
                stdlib: "stdlib:test".into(),
                source: "source:test".into(),
            },
        )
        .unwrap()
    };
    assert_eq!(
        export(SOURCE).impl_set_sha256,
        export(&reversed).impl_set_sha256
    );
}

#[test]
fn exports_nested_generic_impl_heads_as_structured_types() {
    let parsed = ParserDriver::parse(
        r#"
pub trait Marker<T> {}
impl<T> Marker<T> for (T, T[2]) {}
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.as_ref().expect("module");
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let artifact = export_trait_environment(
        module,
        &report.typed_module,
        package(),
        "fixture.structural",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "structural:test".into(),
        },
    )
    .expect("structural artifact");
    let decoded =
        TraitEnvironmentArtifact::from_json(&artifact.to_canonical_json().expect("canonical JSON"))
            .expect("round trip");
    assert!(matches!(
        &decoded.impls[0].input_patterns[0],
        CanonicalTypePattern::Structural {
            shape,
            arguments,
            ..
        } if shape == "tuple"
            && matches!(arguments[0], CanonicalTypePattern::Generic { index: 0 })
            && matches!(
                &arguments[1],
                CanonicalTypePattern::Structural { shape, arguments, .. }
                    if shape == "array"
                        && matches!(arguments[0], CanonicalTypePattern::Generic { index: 0 })
            )
    ));
}

#[test]
fn typechecks_a_local_newtype_impl_for_an_imported_marker_trait() {
    let dependency_source = "pub trait Marker<T> {}";
    let dependency_parsed = ParserDriver::parse(dependency_source);
    let dependency_module = dependency_parsed.value.as_ref().expect("dependency module");
    let dependency_report =
        TypecheckDriver::infer_module(Some(dependency_module), &TypecheckConfig::default());
    assert!(dependency_report.is_success());
    let dependency = export_trait_environment(
        dependency_module,
        &dependency_report.typed_module,
        PackageIdentity {
            name: "marker-contract".into(),
            resolved_version: "1.2.3".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "b".repeat(64),
        },
        "dependency.marker",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "dependency:test".into(),
        },
    )
    .unwrap();

    let consumer = ParserDriver::parse(
        r#"
type Local = new i64
impl Marker<Local> for Local {}
fn accept<T>(value: T) -> T where T: Marker { value }
fn main() -> i64 { let value = accept(Local(42)); 42 }
"#,
    );
    let dependency_id = dependency.package.canonical_id();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: package(),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "marker".into(),
            package_id: dependency_id,
        }],
        packages: vec![ResolvedPackageNode {
            identity: dependency.package.clone(),
            artifact_sha256: trait_artifact_sha256(&dependency).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    let output = TypecheckDriver::infer_package_module_from_lock(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.imported_impl",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-import:test".into(),
        },
        &[dependency],
    )
    .expect("dependency artifact");
    let report = &output.report;
    assert!(report.is_success(), "{:?}", report.violations);
    assert!(report.can_publish_mir());
}

#[test]
fn consumer_solver_uses_implementations_from_dependency_artifacts() {
    let dependency_source = r#"
pub trait Marker<T> {}
impl Marker<i64> for i64 {}
"#;
    let dependency_parsed = ParserDriver::parse(dependency_source);
    let dependency_module = dependency_parsed.value.as_ref().expect("dependency module");
    let dependency_report =
        TypecheckDriver::infer_module(Some(dependency_module), &TypecheckConfig::default());
    assert!(dependency_report.is_success());
    let dependency = export_trait_environment(
        dependency_module,
        &dependency_report.typed_module,
        PackageIdentity {
            name: "marker-implementation".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "c".repeat(64),
        },
        "dependency.marker_impl",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "dependency-impl:test".into(),
        },
    )
    .unwrap();

    let consumer = ParserDriver::parse(
        r#"
fn accept<T>(value: T) -> T where T: Marker { value }
fn main() -> i64 { accept(42) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.imported_impl",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-import:test".into(),
        },
        &[dependency],
    )
    .expect("dependency artifact");
    let report = &output.report;
    assert!(report.is_success(), "{:?}", report.violations);
    assert!(report.can_publish_mir());
    assert!(report
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .any(|witness| witness.impl_identity.contains("marker-implementation")));
    let artifact = output.artifact.expect("successful package artifact");
    assert!(artifact.dependency_environment_sha256.is_some());
    assert_eq!(artifact.dependency_package_identities.len(), 1);
    assert_eq!(artifact.dependency_impl_identities.len(), 1);
    assert!(output.environment.is_some());
}

#[test]
fn package_api_rejects_unused_dependency_overlap_before_publication() {
    let dependency_source = r#"
pub trait Marker<T> {}
impl<T> Marker<T> for T {}
"#;
    let parsed = ParserDriver::parse(dependency_source);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "blanket-owner".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "d".repeat(64),
        },
        "dependency.blanket",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "blanket:test".into(),
        },
    )
    .unwrap();

    let consumer = ParserDriver::parse(
        r#"
type Local = new i64
impl Marker<Local> for Local {}
fn main() -> i64 { 42 }
"#,
    );
    let error = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.overlap",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[dependency],
    )
    .unwrap_err();
    assert!(error.to_string().contains("typeclass.impl.overlap"));
}

#[test]
fn package_api_withholds_trait_artifacts_after_a_type_error() {
    let source = ParserDriver::parse(
        r#"
trait Marker<T> {}
fn accept<T>(value: T) -> T where T: Marker { value }
fn main() -> i64 { accept(42) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        source.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.failure",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "failure:test".into(),
        },
        &[],
    )
    .unwrap();
    assert!(!output.report.is_success());
    assert!(output.artifact.is_none());
    assert!(output.environment.is_none());
}

#[test]
fn local_impl_and_call_for_an_imported_trait_method_lower_to_mir() {
    let dependency_source = "pub trait Show<T> { fn show(value: T) -> i64; }";
    let parsed = ParserDriver::parse(dependency_source);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success());
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "show-contract".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "e".repeat(64),
        },
        "dependency.show",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "show-contract:test".into(),
        },
    )
    .unwrap();
    let consumer = ParserDriver::parse(
        r#"
type Local = new i64
impl Show<Local> for Local { fn show(value: Local) -> i64 = 42 }
fn main() -> i64 { Show.show(Local(1)) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.show",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-show:test".into(),
        },
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    assert!(output.report.can_publish_mir());
    assert!(output.artifact.is_some());
    assert!(output.environment.is_some());
    assert!(serde_json::to_string(&output.report.mir)
        .unwrap()
        .contains("impl__Local__show"));
}

#[test]
fn expected_type_selects_the_canonical_imported_associated_function() {
    let dependency_source = "pub trait Make<T> { fn make(seed: i64) -> T; }";
    let parsed = ParserDriver::parse(dependency_source);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success());
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "make-contract".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "f".repeat(64),
        },
        "dependency.make",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "make-contract:test".into(),
        },
    )
    .unwrap();
    let consumer = ParserDriver::parse(
        r#"
type LocalBool = new bool
type LocalText = new string
impl Make<LocalBool> for LocalBool {
  fn make(seed: i64) -> LocalBool = LocalBool(seed > 0)
}
impl Make<LocalText> for LocalText {
  fn make(seed: i64) -> LocalText = LocalText("fallback")
}
fn main() -> LocalBool { Make.make(1) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.make",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-make:test".into(),
        },
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    assert!(serde_json::to_string(&output.report.mir)
        .unwrap()
        .contains("impl__LocalBool__make"));
}

#[test]
fn consumer_solver_proves_nested_requirements_of_imported_generic_impls() {
    let dependency_source = r#"
pub trait Base<T> {}
pub trait Marker<T> {}
impl Base<i64> for i64 {}
impl<T> Marker<T> for T where T: Base {}
"#;
    let parsed = ParserDriver::parse(dependency_source);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "conditional-marker".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "f".repeat(64),
        },
        "dependency.conditional",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "conditional:test".into(),
        },
    )
    .unwrap();
    let consumer = ParserDriver::parse(
        r#"
fn accept<T>(value: T) -> T where T: Marker { value }
fn main() -> i64 { accept(42) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.conditional",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "conditional-consumer:test".into(),
        },
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let witness = output
        .report
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .find(|witness| witness.trait_declaration_name == "Marker")
        .expect("Marker witness");
    assert_eq!(witness.nested_witnesses.len(), 1);
    assert_eq!(witness.nested_witnesses[0].trait_declaration_name, "Base");
}

#[test]
fn dependency_solver_uses_structured_impl_heads_with_expanded_aliases() {
    let parsed = ParserDriver::parse(
        r#"
pub trait Marker<T> {}
type Alias<T> = T[2]
impl<T> Marker<Alias<T>> for Alias<T> {}
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "alias-marker".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "9".repeat(64),
        },
        "dependency.alias_marker",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "alias-marker:test".into(),
        },
    )
    .unwrap();
    assert!(matches!(
        &dependency.impls[0].input_patterns[0],
        CanonicalTypePattern::Structural { shape, arguments, .. }
            if shape == "array"
                && matches!(arguments[0], CanonicalTypePattern::Generic { index: 0 })
    ));

    let consumer = ParserDriver::parse(
        r#"
fn accept<T>(value: T) -> i64 where T: Marker { 42 }
fn main() -> i64 { accept([1, 2]) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.alias_marker",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "alias-consumer:test".into(),
        },
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    assert!(output.report.can_publish_mir());
}

#[test]
fn round_trips_bytes_separately_from_utf8_strings() {
    let config = TypecheckConfig::default();
    let provider = ParserDriver::parse(
        r#"
comptime let OCTETS = std.collections.buffer.freeze(Buffer([65, 0, 255, 42]))
pub comptime let RAW: bytes = match std.text.bytes.from_list(OCTETS) with
  | Ok(value) -> value
  | Err(_) -> std.text.utf8.encode("")
pub comptime let TEXT: string = "é"
"#,
    );
    let module = provider.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &config);
    assert!(report.is_success(), "{:?}", report.violations);
    let fingerprints = || TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: "comptime-bytes:test".into(),
    };
    let dependency = export_checked_trait_environment(
        module,
        &report,
        PackageIdentity {
            name: "bytes-provider".into(),
            ..package()
        },
        "dependency.bytes",
        fingerprints(),
        None,
        None,
    )
    .unwrap();
    let bytes = dependency.to_canonical_json().unwrap();
    let dependency = TraitEnvironmentArtifact::from_json(&bytes).unwrap();
    assert!(dependency.public_values.iter().any(|value| {
        value.name == "RAW"
            && value.comptime_value == Some(PackageComptimeValue::Bytes(vec![65, 0, 255, 42]))
    }));
    assert!(dependency.public_values.iter().any(|value| {
        value.name == "TEXT"
            && value.comptime_value == Some(PackageComptimeValue::Str("e\u{301}".into()))
    }));

    let consumer = ParserDriver::parse(
        r#"
use package(bytes_provider).dependency.bytes.RAW as RAW
pub comptime let FORWARDED = RAW
fn main() -> bytes = comptime { FORWARDED }
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: package(),
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "bytes_provider".into(),
            package_id: dependency.package.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity: dependency.package.clone(),
            artifact_sha256: trait_artifact_sha256(&dependency).unwrap(),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    let output = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        consumer.value.as_ref(),
        &config,
        &lock,
        "consumer.bytes",
        fingerprints(),
        &[dependency],
        &consumer.path_syntax,
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    assert!(output.artifact.unwrap().public_values.iter().any(|value| {
        value.name == "FORWARDED"
            && value.comptime_value == Some(PackageComptimeValue::Bytes(vec![65, 0, 255, 42]))
    }));
}

#[test]
fn imported_comptime_associated_values_distinguish_fixed_array_lengths() {
    let config = TypecheckConfig::default();
    let provider = ParserDriver::parse(
        r#"
pub trait Width<T> { comptime let N: int; }
impl Width<bool> for bool { comptime let N: int = 2; }
pub trait Count<T> { comptime let N: int; }
impl Count<[int; <bool as Width<bool>>::N]> for [int; <bool as Width<bool>>::N] {
    comptime let N: int = 2;
}
impl Count<[int; 3]> for [int; 3] { comptime let N: int = 3; }
"#,
    );
    let module = provider.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &config);
    assert!(report.is_success(), "{:?}", report.violations);
    let fingerprints = || TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: "fixed-array-heads:test".into(),
    };
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "array-heads".into(),
            ..package()
        },
        "dependency.array_heads",
        fingerprints(),
    )
    .unwrap();
    let dependency =
        TraitEnvironmentArtifact::from_json(&dependency.to_canonical_json().unwrap()).unwrap();

    let consumer = ParserDriver::parse(
        r#"
fn main() -> int {
    let pair: [int; <[int; 2] as Count<[int; 2]>>::N] = [40, 41]
    let triple: [int; <[int; 3] as Count<[int; 3]>>::N] = [0, 0, 1]
    pair[1] + triple[2]
}
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &config,
        package(),
        "consumer.array_heads",
        fingerprints(),
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    assert!(output.report.can_publish_mir());
}

#[test]
fn associated_item_contract_round_trip_preserves_consumer_resolution() {
    let parsed = ParserDriver::parse(
        r#"
comptime let BASE = 1
pub trait Limits<T> {
    const MAX: i64 = 7;
    comptime let WIDTH: int = BASE + 1;
    type Item = T;
}
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "limits-contract".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "7".repeat(64),
        },
        "dependency.limits",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "limits:test".into(),
        },
    )
    .unwrap();
    let items = &dependency.traits[0].items;
    assert!(items.iter().any(|item| matches!(
        item.associated_contract,
        Some(TraitAssociatedItemContract::Const { .. })
    )));
    assert!(items.iter().any(|item| matches!(
        item.associated_contract,
        Some(TraitAssociatedItemContract::Type { .. })
    )));
    assert!(items.iter().any(|item| matches!(
        &item.associated_contract,
        Some(TraitAssociatedItemContract::Const {
            comptime: true,
            default_comptime_value: Some(PackageComptimeValue::Integer(value)),
            ..
        }) if value == "2"
    )));
    let decoded = TraitEnvironmentArtifact::from_json(
        &dependency.to_canonical_json().expect("canonical JSON"),
    )
    .expect("round trip");

    let consumer = ParserDriver::parse(
        r#"
comptime let BASE = 8
type Local = new i64
impl Limits<Local> for Local {}
fn project(value: <Local as Limits<Local>>::Item) -> Local { value }
fn compiled(row: [int; <Local as Limits<Local>>::WIDTH]) -> int { row[1] }
fn main() -> i64 { Limits.MAX }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.limits",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-limits:test".into(),
        },
        &[decoded],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let artifact = output.artifact.expect("consumer artifact");
    assert!(artifact.impls[0]
        .item_implementations
        .iter()
        .any(|item| item.kind == "associated_type" && item.associated_type_value.is_some()));
    assert!(artifact.impls[0]
        .item_implementations
        .iter()
        .any(|item| item.kind == "associated_const"));
    assert!(artifact.impls[0].item_implementations.iter().any(|item| {
        item.item_name == "WIDTH"
            && item.comptime_value == Some(PackageComptimeValue::Integer("2".to_owned()))
    }));
}

#[test]
fn quantified_associated_types_preserve_binders_across_package_round_trip() {
    let parsed = ParserDriver::parse(
        r#"
type Wrap<Outer> = fn<Inner>(Inner) -> (Outer, Inner)
pub trait Factory<T> {
    type Identity = fn<T>(T) -> T
    type Aliased = fn<T>(T) -> Wrap<T>
    type Direct = fn<A>(A) -> fn<B>(B) -> (A, B)
    type Output
}
impl<T> Factory<T> for T { type Output = fn<U>(U) -> U }
pub trait Route<T> { type Output }
impl<T> Route<fn<U>(T, U) -> U> for T { type Output = T }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let fingerprints = TraitArtifactFingerprints {
        compiler: "frontend:test".into(),
        stdlib: "stdlib:test".into(),
        source: "quantified-associated-types:test".into(),
    };
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        package(),
        "dependency.factory",
        fingerprints.clone(),
    )
    .unwrap();
    let decoded = TraitEnvironmentArtifact::from_json(&dependency.to_canonical_json().unwrap())
        .expect("多相関数型を含む成果物の往復");
    let factory = decoded
        .traits
        .iter()
        .find(|item| item.identity.declaration_name == "Factory")
        .unwrap();
    let associated_default = |name: &str| {
        let item = factory.items.iter().find(|item| item.name == name).unwrap();
        let Some(TraitAssociatedItemContract::Type {
            default: Some(pattern),
            ..
        }) = &item.associated_contract
        else {
            panic!("関連型の既定値: {name}")
        };
        pattern
    };
    let identity = CanonicalTypePattern::QuantifiedFunction {
        requires_unsafe: false,
        arity: 1,
        labels: vec![String::new()],
        arguments: vec![CanonicalTypePattern::Bound { depth: 0, index: 0 }; 2],
    };
    assert_eq!(associated_default("Identity"), &identity);
    assert_eq!(associated_default("Aliased"), associated_default("Direct"));
    let implementation = decoded
        .impls
        .iter()
        .find(|item| item.trait_identity == factory.identity)
        .unwrap();
    let output = implementation
        .item_implementations
        .iter()
        .find(|item| item.item_name == "Output")
        .unwrap();
    assert_eq!(output.associated_type_value.as_ref(), Some(&identity));

    let consumer = ParserDriver::parse(
        r#"
type Local = new i64
fn same(f: <Local as Factory<Local>>::Aliased) -> <Local as Factory<Local>>::Direct = f
fn route(value: <Local as Route<fn<Renamed>(Local, Renamed) -> Renamed>>::Output) -> Local = value
fn apply_default(f: <Local as Factory<Local>>::Identity) -> i64 =
    if f(true) then f(42) else 0
fn apply_impl(f: <Local as Factory<Local>>::Output) -> i64 =
    if f(true) then f(42) else 0
fn main() -> i64 {
    let identity: fn<T>(T) -> T = value => value
    apply_default(identity) + apply_impl(identity) - 42
}
"#,
    );
    assert!(
        consumer.diagnostics.is_empty(),
        "{:?}",
        consumer.diagnostics
    );
    let consumer_package = PackageIdentity {
        name: "consumer".into(),
        ..package()
    };
    let checked = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        consumer_package,
        "consumer.factory",
        fingerprints,
        &[decoded],
    )
    .unwrap();
    assert!(
        checked.report.can_publish_mir(),
        "{:?}",
        checked.report.violations
    );
}

#[test]
fn cross_source_associated_default_keeps_the_definition_type_alias() {
    let origin = ParserDriver::parse(
        r#"
module sample.origin
type Shape<A> = fn<B>(B) -> (A, B)
pub trait Factory<T> { type Output = fn<A>(A) -> Shape<A> }
"#,
    );
    let provider = ParserDriver::parse(
        r#"
module sample.provider
use package.sample.origin.Factory
type Shape<A> = bool
impl Factory<i64> for i64 {}
fn keep(f: <i64 as Factory<i64>>::Output) -> fn<A>(A) -> fn<B>(B) -> (A, B) = f
"#,
    );
    assert!(origin.diagnostics.is_empty(), "{:?}", origin.diagnostics);
    assert!(
        provider.diagnostics.is_empty(),
        "{:?}",
        provider.diagnostics
    );
    let sources = [
        SourceModuleInput {
            module_path: "sample.origin",
            module: origin.value.as_ref().unwrap(),
            source: None,
        },
        SourceModuleInput {
            module_path: "sample.provider",
            module: provider.value.as_ref().unwrap(),
            source: None,
        },
    ];
    let report = TypecheckDriver::infer_source_modules(&sources, 1, &TypecheckConfig::default())
        .expect("異なるソースのトレイトと実装");
    assert!(report.can_publish_mir(), "{:?}", report.violations);
    let artifact = export_checked_source_trait_environment(
        &report,
        package(),
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "source-associated-default:test".into(),
        },
        None,
    )
    .expect("関連型の既定値を発行");
    assert_eq!(artifact.impls[0].item_implementations.len(), 1);
}

#[test]
fn local_impl_witness_retains_imported_supertrait_requirements() {
    let parsed = ParserDriver::parse(
        r#"
pub trait Parent<T> { fn parent(value: T) -> i64; }
pub trait Child<T>: Parent<T> { fn child(value: T) -> i64; }
"#,
    );
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "hierarchy-contract".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "8".repeat(64),
        },
        "dependency.hierarchy",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "hierarchy:test".into(),
        },
    )
    .unwrap();
    let consumer = ParserDriver::parse(
        r#"
type Local = new i64
impl Parent<Local> for Local { fn parent(value: Local) -> i64 = 42 }
impl Child<Local> for Local { fn child(value: Local) -> i64 = Parent.parent(value) }
fn main() -> i64 { Child.child(Local(1)) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.hierarchy",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-hierarchy:test".into(),
        },
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    let child = output
        .report
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .find(|witness| witness.trait_declaration_name == "Child")
        .expect("Child witness");
    assert!(child
        .nested_witnesses
        .iter()
        .any(|witness| witness.trait_declaration_name == "Parent"));
}

#[test]
fn normalizes_associated_type_projections_in_imported_generic_impls() {
    let parsed = ParserDriver::parse(
        r#"
pub trait Iterator<T> { type Item; }
impl<T> Iterator<T> for T { type Item = T; }
"#,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let module = parsed.value.as_ref().unwrap();
    let report = TypecheckDriver::infer_module(Some(module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    let dependency = export_trait_environment(
        module,
        &report.typed_module,
        PackageIdentity {
            name: "generic-iterator".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:https://packages.reml.dev/index".into(),
            checksum_sha256: "6".repeat(64),
        },
        "dependency.generic_iterator",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "generic-iterator:test".into(),
        },
    )
    .unwrap();
    let consumer = ParserDriver::parse(
        r#"
fn project<U>(value: <U as Iterator<U>>::Item) -> U { value }
fn main() -> i64 { project(42) }
"#,
    );
    let output = TypecheckDriver::infer_package_module(
        consumer.value.as_ref(),
        &TypecheckConfig::default(),
        package(),
        "consumer.generic_iterator",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer-generic-iterator:test".into(),
        },
        &[dependency],
    )
    .unwrap();
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    assert!(output.report.can_publish_mir());
}
