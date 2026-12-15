//! `std.db` family contract authoring source.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ExecutionContractV3, ExecutionRouteV3,
    FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TypeDeclaration, TypeDeclarationKind,
};

const SPEC_OWNER: &str = "libraries/std/db/reference.md";
const VALUES: &[(&str, &str)] = &[
    ("std.db.migration.validate_migration", "plan"),
    ("std.db.migration.estimate_migration_cost", "plan"),
    ("std.db.migration.backup_before_migration", "backup"),
    ("std.db.migration.rollback_migration", "rollback"),
    ("std.db.migration.verify_migration", "verify"),
    ("std.db.migration.render_summary", "summary"),
    ("std.db.migration.diff_to_table", "summary"),
];
const TYPES: &[(&str, &str, &[&str])] = &[
    ("MigrationPlan", "plan", &["T"]),
    ("MigrationError", "errors", &[]),
    ("MigrationCost", "plan", &[]),
    ("BackupHandle", "backup", &[]),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|(path, subfamily)| value_surface(path, subfamily))
        .chain(
            TYPES
                .iter()
                .map(|(path, subfamily, parameters)| type_surface(path, subfamily, parameters)),
        )
        .collect::<Vec<_>>();
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = surfaces
        .iter()
        .map(|surface| match surface.category {
            StdlibCategory::Value => value_frontend(&surface.canonical_path),
            StdlibCategory::Type => declaration_frontend(&surface.canonical_path),
            StdlibCategory::Constructor => unreachable!("std.db has no constructor"),
        })
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUES
        .iter()
        .map(|(path, _)| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUES
        .iter()
        .map(|(path, _)| direct_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn value_surface(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.db.migration".into(),
        catalog_family: "db".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(path: &str, subfamily: &str, parameters: &[&str]) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: "std.db.migration".into(),
        catalog_family: "db".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "runtime/core/src/config/migration.rs".into(),
            },
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn declaration_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(db_signature(path)),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: db_dependencies(path),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_db"
            .into(),
    }
}

fn db_dependencies(path: &str) -> Vec<RegistrationDependency> {
    let names: &[&str] = match path {
        "std.db.migration.validate_migration" => &["MigrationPlan", "MigrationError"],
        "std.db.migration.estimate_migration_cost" => &["MigrationPlan", "MigrationCost"],
        "std.db.migration.backup_before_migration" => &["BackupHandle", "MigrationError"],
        "std.db.migration.rollback_migration" => &["BackupHandle", "MigrationError"],
        "std.db.migration.verify_migration"
        | "std.db.migration.render_summary"
        | "std.db.migration.diff_to_table" => &[],
        _ => unreachable!("fixed std.db path"),
    };
    names
        .iter()
        .map(|name| RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        })
        .collect()
}

pub(super) fn db_signature(path: &str) -> Signature {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let variable = |name: &str| TypeExpr::variable(name);
    let generic = |path: &str, argument| TypeExpr::named(path, vec![argument]);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (type_parameters, parameters, output) = match path {
        "std.db.migration.validate_migration" => (
            vec!["T"],
            vec![
                generic("Schema", variable("T")),
                generic("Schema", variable("T")),
            ],
            result(
                generic("MigrationPlan", variable("T")),
                named("MigrationError"),
            ),
        ),
        "std.db.migration.estimate_migration_cost" => (
            vec!["T"],
            vec![generic("MigrationPlan", variable("T"))],
            result(named("MigrationCost"), named("MigrationError")),
        ),
        "std.db.migration.backup_before_migration" => (
            vec!["T"],
            vec![
                generic("Schema", variable("T")),
                variable("T"),
                named("Path"),
            ],
            result(named("BackupHandle"), named("MigrationError")),
        ),
        "std.db.migration.rollback_migration" => (
            vec!["T"],
            vec![named("BackupHandle")],
            result(variable("T"), named("MigrationError")),
        ),
        "std.db.migration.verify_migration" => (
            vec!["T"],
            vec![
                variable("T"),
                variable("T"),
                generic("Schema", variable("T")),
            ],
            result(
                TypeExpr::primitive(PrimitiveType::Unit),
                named("ValidationError"),
            ),
        ),
        "std.db.migration.render_summary" => (
            vec![],
            vec![named("ChangeSet"), named("OutputFormat")],
            TypeExpr::primitive(PrimitiveType::String),
        ),
        "std.db.migration.diff_to_table" => (
            vec![],
            vec![named("ChangeSet")],
            TypeExpr::named(
                "Table",
                vec![TypeExpr::primitive(PrimitiveType::String), named("Json")],
            ),
        ),
        _ => unreachable!("fixed std.db path"),
    };
    let parameter_count = parameters.len();
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters: type_parameters
            .into_iter()
            .map(|name| TypeParameter {
                name: name.into(),
                constraints: Vec::new(),
            })
            .collect(),
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: format!("arg{index}"),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Owned; parameter_count],
            result: Ownership::Owned,
        },
    }
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: db_availability(path),
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                "runtime/src/lib.rs".into(),
                "tests/examples/runtime_smoke/std-canonical-db-migration-smoke.reml".into(),
            ],
            required_engines: vec![Engine::DirectRuntime, Engine::FixedPipeline],
            owner: "SIC2-W4-db-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}

fn db_availability(path: &str) -> AvailabilityContract {
    let gated = !matches!(
        path,
        "std.db.migration.render_summary" | "std.db.migration.diff_to_table"
    );
    let evidence = |status, owner: &str, source: &str| AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "current runtime/fixed-pipeline evidenceで実装を確認".into(),
            Availability::Unsupported => "current engine providerがない".into(),
            Availability::Deferred => "明示的にdeferred".into(),
            Availability::NotAudited => "optional profileは未監査として明示".into(),
        },
        owner: owner.into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、feature、engine、target evidenceが変化する".into(),
    };
    let row = |engine, status, owner: &str, source: &str| EngineAvailability {
        engine,
        availability: evidence(status, owner, source),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
                "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_db",
            ),
            row(
                Engine::PublicMir,
                Availability::NotAudited,
                "SIC2-W4-db-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            row(
                Engine::DirectRuntime,
                Availability::Supported,
                "runtime",
                "runtime/src/lib.rs",
            ),
            row(
                Engine::FixedPipeline,
                Availability::Supported,
                "stdlib-rebuild-fixed-pipeline",
                "tests/examples/runtime_smoke/std-canonical-db-migration-smoke.reml",
            ),
            row(
                Engine::LlvmAot,
                Availability::NotAudited,
                "SIC2-W4-db-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            row(
                Engine::Jit,
                Availability::NotAudited,
                "SIC2-W4-db-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            row(
                Engine::Interpreter,
                Availability::NotAudited,
                "SIC2-W4-db-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
            row(
                Engine::Wasm,
                Availability::NotAudited,
                "SIC2-W4-db-FG5",
                "compiler/contracts/data/stdlib_implementation_inventory.json",
            ),
        ],
        targets: vec![
            TargetAvailability {
                target: "native".into(),
                availability: evidence(Availability::Supported, "runtime", "runtime/src/lib.rs"),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: evidence(
                    Availability::NotAudited,
                    "SIC2-W4-db-FG5",
                    "compiler/contracts/data/stdlib_implementation_inventory.json",
                ),
            },
        ],
        required_features: if gated {
            vec!["experimental_migration".into()]
        } else {
            Vec::new()
        },
    }
}

fn direct_abi(path: &str) -> ArtifactAbiContractV3 {
    let symbol = match path {
        "std.db.migration.validate_migration" => "Migration_u002Evalidate_migration",
        "std.db.migration.estimate_migration_cost" => "Migration_u002Eestimate_migration_cost",
        "std.db.migration.backup_before_migration" => "Migration_u002Ebackup_before_migration",
        "std.db.migration.rollback_migration" => "Migration_u002Erollback_migration",
        "std.db.migration.verify_migration" => "Migration_u002Everify_migration",
        "std.db.migration.render_summary" => "Migration_u002Erender_summary",
        "std.db.migration.diff_to_table" => "reml_std_db_migration_diff_to_table_v2",
        _ => unreachable!("fixed std.db path"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: db_abi_shape(path),
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: if matches!(
                path,
                "std.db.migration.validate_migration"
                    | "std.db.migration.estimate_migration_cost"
                    | "std.db.migration.backup_before_migration"
                    | "std.db.migration.rollback_migration"
                    | "std.db.migration.verify_migration"
            ) {
                vec!["experimental_migration".into()]
            } else {
                Vec::new()
            },
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if path == "std.db.migration.diff_to_table" {
                "std-db-migration-table-v2"
            } else {
                "std-db-migration-v1"
            }
            .into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/lib.rs".into(),
        native_owner: "not-applicable".into(),
    }
}

pub(super) fn db_abi_shape(path: &str) -> AbiShape {
    let pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let (parameters, result) = match path {
        "std.db.migration.validate_migration" => {
            (vec![pointer("old"), pointer("new")], pointer_result())
        }
        "std.db.migration.estimate_migration_cost" => (vec![pointer("plan")], pointer_result()),
        "std.db.migration.render_summary" => (
            vec![pointer("diff"), pointer("format")],
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
        ),
        "std.db.migration.diff_to_table" => (vec![pointer("diff")], pointer_result()),
        "std.db.migration.verify_migration" => (
            vec![string("old_data"), string("new_data"), pointer("schema")],
            pointer_result(),
        ),
        "std.db.migration.backup_before_migration" => (
            vec![pointer("schema"), string("data"), pointer("backup_path")],
            pointer_result(),
        ),
        "std.db.migration.rollback_migration" => (vec![pointer("backup")], pointer_result()),
        _ => unreachable!("fixed std.db path"),
    };
    AbiShape::Explicit {
        parameters,
        result,
        result_ownership: Ownership::Owned,
        failure: FailureEnvelope::None,
    }
}

fn pointer_result() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::validate_contract_v3;

    #[test]
    fn db_catalog_has_seven_values_and_four_types() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).expect("db full contract valid");
        assert_eq!(contract.surfaces.len(), 11);
        assert_eq!(contract.frontend.len(), 11);
        assert_eq!(contract.execution.len(), 7);
        assert_eq!(contract.artifact_abis.len(), 7);
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Value)
                .count(),
            7
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            4
        );
    }

    #[test]
    fn three_db_migration_entries_borrow_abi_inputs_and_return_owned_reml_values() {
        let contract = catalog_contract();
        for path in [
            "std.db.migration.diff_to_table",
            "std.db.migration.rollback_migration",
            "std.db.migration.verify_migration",
        ] {
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .expect("DB migration ABI contract");
            let AbiShape::Explicit {
                parameters,
                result_ownership,
                ..
            } = &abi.shape
            else {
                panic!("{path} must use an explicit ABI shape");
            };
            assert_eq!(*result_ownership, Ownership::Owned, "{path}");
            assert!(
                parameters.iter().all(|parameter| matches!(
                    parameter.ownership,
                    Ownership::Borrowed | Ownership::Copy
                )),
                "{path} must not consume ABI inputs"
            );
        }

        let availability = |path: &str| {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            contract
                .execution
                .iter()
                .find(|execution| execution.surface_key == key)
                .expect("DB migration execution contract")
                .availability
                .required_features
                .clone()
        };
        assert!(availability("std.db.migration.diff_to_table").is_empty());
        assert_eq!(
            availability("std.db.migration.rollback_migration"),
            ["experimental_migration"]
        );
        assert_eq!(
            availability("std.db.migration.verify_migration"),
            ["experimental_migration"]
        );
    }
}
