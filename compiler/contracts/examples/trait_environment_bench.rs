use std::time::Instant;

use reml_analysis_model::TRAIT_WITNESS_SCHEMA;
use reml_contracts::trait_environment::{
    merge_trait_environments, trait_incremental_impact_validated, CanonicalTypePattern, ImplExport,
    PackageIdentity, TraitEnvironmentArtifact, TraitExport, TraitIdentity, TypeConstructorIdentity,
    ValidatedTraitArtifacts, ORPHAN_POLICY_VERSION, TRAIT_ENVIRONMENT_SCHEMA, TRAIT_SOLVER_SCHEMA,
};

const IMPL_COUNT: usize = 10_000;
const SAMPLES: usize = 5;

fn main() {
    let baseline = corpus();
    let mut candidate = baseline.clone();
    candidate.impls[IMPL_COUNT - 1].module_path = "bench.changed".into();
    candidate.refresh_impl_set_sha256().expect("candidate hash");
    let validated_baseline =
        ValidatedTraitArtifacts::new(vec![baseline.clone()]).expect("validated baseline cache");
    let validated_candidate =
        ValidatedTraitArtifacts::new(vec![candidate]).expect("validated candidate cache");

    let mut clean_ms = Vec::new();
    let mut incremental_ms = Vec::new();
    for _ in 0..SAMPLES {
        let started = Instant::now();
        let snapshot = merge_trait_environments(std::slice::from_ref(&baseline))
            .expect("10k environment merge");
        assert_eq!(snapshot.impls.len(), IMPL_COUNT);
        clean_ms.push(started.elapsed().as_secs_f64() * 1_000.0);

        let started = Instant::now();
        let impact = trait_incremental_impact_validated(&validated_baseline, &validated_candidate);
        assert_eq!(impact.selection_invalidated_impls.len(), 1);
        incremental_ms.push(started.elapsed().as_secs_f64() * 1_000.0);
    }
    clean_ms.sort_by(f64::total_cmp);
    incremental_ms.sort_by(f64::total_cmp);
    let clean_median = clean_ms[SAMPLES / 2];
    let incremental_median = incremental_ms[SAMPLES / 2];
    println!(
        "{}",
        serde_json::json!({
            "schema": "reml.trait-environment-benchmark/1",
            "impl_count": IMPL_COUNT,
            "samples": SAMPLES,
            "clean_ms": clean_ms,
            "clean_median_ms": clean_median,
            "incremental_ms": incremental_ms,
            "incremental_median_ms": incremental_median,
            "incremental_ratio": incremental_median / clean_median,
        })
    );
}

fn corpus() -> TraitEnvironmentArtifact {
    let package = PackageIdentity {
        name: "trait-environment-bench".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "generated:seed-20260828".into(),
        checksum_sha256: "a".repeat(64),
    };
    let trait_identity = TraitIdentity {
        definition_package: package.clone(),
        module_path: "bench".into(),
        declaration_name: "Marker".into(),
        declaration_id: "bench::Marker".into(),
        schema_version: 1,
    };
    let type_constructors = (0..IMPL_COUNT)
        .map(|index| TypeConstructorIdentity {
            definition_package: package.clone(),
            module_path: "bench.types".into(),
            declaration_name: format!("Type{index:05}"),
            declaration_id: format!("bench.types::Type{index:05}"),
            arity: 0,
            kind: "newtype".into(),
        })
        .collect::<Vec<_>>();
    let impls = type_constructors
        .iter()
        .map(|constructor| ImplExport {
            impl_identity: format!(
                "{}::bench::impl:Marker:{}",
                package.canonical_id(),
                constructor.declaration_name
            ),
            definition_package: package.clone(),
            module_path: "bench".into(),
            trait_identity: trait_identity.clone(),
            self_type: constructor.declaration_name.clone(),
            explicit_arguments: vec![],
            input_patterns: vec![CanonicalTypePattern::Constructor {
                name: constructor.declaration_name.clone(),
                identity: Some(constructor.clone()),
                arguments: vec![],
            }],
            generic_parameters: vec![],
            requirements: vec![],
            item_implementations: vec![],
        })
        .collect();
    let mut artifact = TraitEnvironmentArtifact {
        schema: TRAIT_ENVIRONMENT_SCHEMA.into(),
        package,
        runtime_profile: None,
        orphan_policy_version: ORPHAN_POLICY_VERSION.into(),
        witness_abi_version: TRAIT_WITNESS_SCHEMA.into(),
        solver_policy_version: TRAIT_SOLVER_SCHEMA.into(),
        compiler_fingerprint: "bench:compiler".into(),
        stdlib_fingerprint: "bench:stdlib".into(),
        source_fingerprint: "generated:seed-20260828".into(),
        dependency_environment_sha256: None,
        dependency_package_identities: vec![],
        dependency_impl_identities: vec![],
        type_constructors,
        public_functions: vec![],
        returned_callables: None,
        scoped_io_borrows: None,
        sync_ownership: None,
        public_function_aliases: vec![],
        public_values: vec![],
        public_value_aliases: vec![],
        type_declarations: vec![],
        public_type_aliases: vec![],
        public_trait_aliases: vec![],
        traits: vec![TraitExport {
            identity: trait_identity,
            visibility: "public".into(),
            type_syntax: Default::default(),
            generic_parameters: vec![],
            requirements: vec![],
            trait_bindings: Default::default(),
            items: vec![],
        }],
        impls,
        codegen_fingerprints: vec![],
        proof_bindings: vec![],
        impl_set_sha256: String::new(),
    };
    artifact.refresh_impl_set_sha256().expect("baseline hash");
    artifact.validate().expect("valid benchmark artifact");
    artifact
}
