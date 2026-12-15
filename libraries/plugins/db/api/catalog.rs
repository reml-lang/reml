//! `reml-official-db` package interface contract.
//!
//! This catalog is intentionally excluded from `authored_contract()`: the core
//! checked std surface must not expose `official.db` without a resolved package
//! artifact. Frontend consumers activate it only for the matching package
//! identity.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, CallingConvention, EffectSet, Engine,
    EngineAvailability, EvidencePolicy, FrontendBinding, NativeFallbackPolicyV2, Ownership,
    OwnershipContract, Parameter, PrimitiveType, Signature, Stability, StdlibCategory,
    TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiShape, AbiType, ArtifactAbiContractV3, ArtifactKind,
    ArtifactProvider, ArtifactProviderStrength, ExecutionContractV3, ExecutionRouteV3,
    FailureEnvelope, FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField,
    RegistrationPhase, StdlibContractV3, SurfaceCatalogEntry, SurfaceDeclaration, SurfaceKey,
    TraitAssociatedType, TypeDeclaration, TypeDeclarationKind,
};

pub const PACKAGE_ID: &str = "reml-official-db";
pub const PACKAGE_NAMESPACE: &str = "official.db";
pub const ABI_VARIANT: &str = "reml-official-db-0.1-v1";

const SPEC_OWNER: &str = "libraries/std/db/reference.md";
const VALUE_PATHS: &[&str] = &[
    "official.db.acquire",
    "official.db.close",
    "official.db.connect",
    "official.db.health",
    "official.db.migration.apply",
    "official.db.migration.backup_before_migration",
    "official.db.migration.diff_to_table",
    "official.db.migration.render_summary",
    "official.db.migration.rollback_migration",
    "official.db.migration.validate_migration",
    "official.db.migration.verify_migration",
    "official.db.pool",
    "official.db.query.bind",
    "official.db.query.close",
    "official.db.query.decode",
    "official.db.query.execute",
    "official.db.query.execute_with_args",
    "official.db.query.get",
    "official.db.query.get_bytes",
    "official.db.query.next",
    "official.db.query.parameter",
    "official.db.query.prepare",
    "official.db.query.query",
    "official.db.query.query_with_args",
    "official.db.register_driver",
    "official.db.release",
    "official.db.secret_text",
    "official.db.transaction.begin",
    "official.db.transaction.commit",
    "official.db.transaction.rollback",
    "official.db.transaction.rollback_to",
    "official.db.transaction.savepoint",
    "official.db.transaction.with_transaction",
];
const TYPE_NAMES: &[&str] = &[
    "Column",
    "Connection",
    "ConnectOptions",
    "DbError",
    "DbHealth",
    "Driver",
    "ExecuteResult",
    "MigrationPlan",
    "MigrationReport",
    "MigrationError",
    "Parameter",
    "Pool",
    "PooledConnection",
    "PoolOptions",
    "QueryOptions",
    "Row",
    "RowStream",
    "Savepoint",
    "SecretText",
    "Statement",
    "Transaction",
    "TransactionOptions",
];
const TRAIT_TYPES: &[&str] = &[
    "DbDecode",
    "DbEncode",
    "DbResource",
    "DbSession",
    "RowDecode",
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = TYPE_NAMES
        .iter()
        .map(|name| type_surface(name, false))
        .chain(TRAIT_TYPES.iter().map(|name| type_surface(name, true)))
        .chain(VALUE_PATHS.iter().map(|path| value_surface(path)))
        .collect::<Vec<_>>();
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = surfaces
        .iter()
        .filter(|surface| surface.category == StdlibCategory::Type)
        .map(|surface| FrontendSemantics {
            surface_key: surface.key.clone(),
            signature: None,
            binding: FrontendBinding::None,
            registration_phase: RegistrationPhase::StdlibType,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner:
                "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_official_db_package_types"
                    .into(),
        })
        .chain(VALUE_PATHS
        .iter()
        .map(|path| FrontendSemantics {
            surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            signature: Some(signature(path)),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_official_db_package_contract".into(),
        }))
        .collect::<Vec<_>>();
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUE_PATHS
        .iter()
        .map(|path| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUE_PATHS
        .iter()
        .map(|path| value_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

pub fn direct_symbol(path: &str) -> Option<&'static str> {
    if let Some(symbol) = reml_symbol(path) {
        return Some(symbol);
    }
    match path {
        "official.db.migration.apply" => Some("reml_official_db_migration_apply_v1"),
        "official.db.migration.backup_before_migration" => {
            Some("reml_official_db_migration_backup_before_migration_v1")
        }
        "official.db.migration.diff_to_table" => {
            Some("reml_official_db_migration_diff_to_table_v2")
        }
        "official.db.migration.render_summary" => {
            Some("reml_official_db_migration_render_summary_v1")
        }
        "official.db.migration.rollback_migration" => {
            Some("reml_official_db_migration_rollback_migration_v1")
        }
        "official.db.migration.validate_migration" => {
            Some("reml_official_db_migration_validate_migration_v1")
        }
        "official.db.migration.verify_migration" => {
            Some("reml_official_db_migration_verify_migration_v1")
        }
        "official.db.query.decode" => Some("reml_official_db_query_decode_v1"),
        "official.db.query.get" => Some("reml_official_db_query_get_v1"),
        "official.db.register_driver" => Some("reml_official_db_register_driver_v1"),
        "official.db.transaction.rollback_to" => {
            Some("reml_official_db_transaction_rollback_to_v1")
        }
        "official.db.transaction.savepoint" => Some("reml_official_db_transaction_savepoint_v1"),
        "official.db.transaction.with_transaction" => {
            Some("reml_official_db_transaction_with_transaction_v1")
        }
        _ => None,
    }
}

fn reml_symbol(path: &str) -> Option<&'static str> {
    Some(match path {
        "official.db.acquire" => "reml_official_db_acquire_v2",
        "official.db.close" => "reml_official_db_close_v2",
        "official.db.connect" => "reml_official_db_connect_v2",
        "official.db.health" => "reml_official_db_health_v2",
        "official.db.pool" => "reml_official_db_pool_v2",
        "official.db.release" => "reml_official_db_release_v2",
        "official.db.secret_text" => "reml_official_db_secret_text_v1",
        "official.db.query.bind" => "reml_official_db_query_bind_v2",
        "official.db.query.close" => "reml_official_db_query_close_v2",
        "official.db.query.execute" => "reml_official_db_query_execute_v2",
        "official.db.query.execute_with_args" => "reml_official_db_query_execute_with_args_v1",
        "official.db.query.get_bytes" => "reml_official_db_query_get_bytes_v1",
        "official.db.query.next" => "reml_official_db_query_next_v2",
        "official.db.query.parameter" => "reml_official_db_query_parameter_v1",
        "official.db.query.prepare" => "reml_official_db_query_prepare_v2",
        "official.db.query.query" => "reml_official_db_query_query_v2",
        "official.db.query.query_with_args" => "reml_official_db_query_query_with_args_v1",
        "official.db.transaction.begin" => "reml_official_db_transaction_begin_v2",
        "official.db.transaction.commit" => "reml_official_db_transaction_commit_v2",
        "official.db.transaction.rollback" => "reml_official_db_transaction_rollback_v2",
        _ => return None,
    })
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let supported = |engine, evidence: &str| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::Supported,
            reason: "resolved reml-official-db artifactのversioned ABIで提供".into(),
            owner: "PKG-OFFICIAL-DB".into(),
            evidence: vec![evidence.into()],
            reopen_condition: "package ABI majorまたはartifact identityが変化する".into(),
        },
    };
    let not_audited = |engine| EngineAvailability {
        engine,
        availability: AvailabilityEvidence {
            status: Availability::NotAudited,
            reason: "このpackage sliceでは未監査".into(),
            owner: "P50-database-official-package-multi-layer-gap-001".into(),
            evidence: Vec::new(),
            reopen_condition: "対象engine fixtureを追加する".into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        },
        availability: AvailabilityContract {
            engines: vec![
                supported(Engine::Frontend, "compiler/analysis/src/typeck/driver.rs"),
                supported(Engine::DirectRuntime, "runtime/src/official_db.rs"),
                supported(
                    Engine::LlvmAot,
                    "compiler/backend/llvm/src/builtin_api_routes.rs",
                ),
                not_audited(Engine::Jit),
                not_audited(Engine::Interpreter),
                not_audited(Engine::Wasm),
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: AvailabilityEvidence {
                    status: Availability::Supported,
                    reason: "package staticlib ABI provider".into(),
                    owner: "PKG-OFFICIAL-DB".into(),
                    evidence: vec!["runtime/src/official_db.rs".into()],
                    reopen_condition: "native package providerが変化する".into(),
                },
            }],
            required_features: if matches!(
                path,
                "official.db.migration.backup_before_migration"
                    | "official.db.migration.rollback_migration"
                    | "official.db.migration.validate_migration"
                    | "official.db.migration.verify_migration"
            ) {
                vec![PACKAGE_ID.into(), "experimental_migration".into()]
            } else {
                vec![PACKAGE_ID.into()]
            },
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec!["runtime/src/official_db.rs".into()],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: "P50-database-official-package-multi-layer-gap-001".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner:
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_official_package_direct_symbol"
                .into(),
    }
}

fn value_abi(path: &str) -> ArtifactAbiContractV3 {
    let reml = reml_symbol(path).is_some();
    let carrier = if reml {
        "reml_value"
    } else {
        "reml_official_db_value_v1"
    };
    let runtime_owner = if reml {
        "runtime/src/official_db/reml_abi.rs"
    } else {
        "runtime/src/official_db.rs"
    };
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: carrier.into(),
        },
        ownership,
    };
    if let Some(legacy_path) = legacy_migration_path(path) {
        return ArtifactAbiContractV3 {
            abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
            owner: AbiOwnerKey::Surface {
                key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            },
            logical_operation: path.into(),
            calling_convention: CallingConvention::C,
            shape: super::db_catalog::db_abi_shape(legacy_path),
            providers: vec![ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition: if matches!(
                    path,
                    "official.db.migration.backup_before_migration"
                        | "official.db.migration.rollback_migration"
                        | "official.db.migration.validate_migration"
                        | "official.db.migration.verify_migration"
                ) {
                    vec![PACKAGE_ID.into(), "experimental_migration".into()]
                } else {
                    vec![PACKAGE_ID.into()]
                },
                symbol: direct_symbol(path)
                    .expect("fixed official DB migration path")
                    .into(),
                role: ProviderRole::Canonical,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: if path == "official.db.migration.diff_to_table" {
                    "reml-official-db-0.1-table-v2"
                } else {
                    ABI_VARIANT
                }
                .into(),
                source_owner: "runtime/src/official_db.rs".into(),
                implementation_hook: Some(format!("{PACKAGE_ID}@0.1.0")),
            }],
            runtime_owner: "runtime/src/official_db.rs".into(),
            native_owner: "package-artifact:reml-official-db".into(),
        };
    }
    let parameters = match path {
        "official.db.acquire" => vec![
            pointer("pool", Ownership::Borrowed),
            pointer("deadline", Ownership::Copy),
        ],
        "official.db.close" => vec![pointer("resource", Ownership::Owned)],
        "official.db.connect" | "official.db.pool" => vec![
            pointer("url", Ownership::Borrowed),
            pointer("options", Ownership::Borrowed),
        ],
        "official.db.health" => vec![pointer("connection", Ownership::Borrowed)],
        "official.db.migration.apply" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("plan", Ownership::Borrowed),
            pointer("deadline", Ownership::Copy),
        ],
        "official.db.query.bind" => vec![
            pointer("statement", Ownership::Borrowed),
            pointer("name", Ownership::Borrowed),
            pointer("value", Ownership::Borrowed),
        ],
        "official.db.query.close" => vec![pointer("rows", Ownership::Owned)],
        "official.db.query.parameter" | "official.db.secret_text" => {
            vec![pointer("text", Ownership::Borrowed)]
        }
        "official.db.query.decode" => vec![pointer("row", Ownership::Borrowed)],
        "official.db.query.execute" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("statement", Ownership::Borrowed),
            pointer("deadline", Ownership::Copy),
        ],
        "official.db.query.execute_with_args" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("statement", Ownership::Borrowed),
            pointer("arguments", Ownership::Borrowed),
            pointer("deadline", Ownership::Copy),
        ],
        "official.db.query.get" | "official.db.query.get_bytes" => vec![
            pointer("row", Ownership::Borrowed),
            pointer("column", Ownership::Borrowed),
        ],
        "official.db.query.next" => vec![pointer("rows", Ownership::BorrowedMut)],
        "official.db.query.prepare" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("sql", Ownership::Borrowed),
        ],
        "official.db.query.query" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("statement", Ownership::Borrowed),
            pointer("options", Ownership::Borrowed),
        ],
        "official.db.query.query_with_args" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("statement", Ownership::Borrowed),
            pointer("arguments", Ownership::Borrowed),
            pointer("options", Ownership::Borrowed),
        ],
        "official.db.register_driver" => vec![pointer("driver", Ownership::Owned)],
        "official.db.release" => vec![pointer("connection", Ownership::Owned)],
        "official.db.transaction.begin" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("options", Ownership::Borrowed),
        ],
        "official.db.transaction.commit" | "official.db.transaction.rollback" => {
            vec![pointer("transaction", Ownership::Owned)]
        }
        "official.db.transaction.rollback_to" => vec![
            pointer("transaction", Ownership::BorrowedMut),
            pointer("savepoint", Ownership::Borrowed),
        ],
        "official.db.transaction.savepoint" => vec![
            pointer("transaction", Ownership::BorrowedMut),
            pointer("name", Ownership::Borrowed),
        ],
        "official.db.transaction.with_transaction" => vec![
            pointer("connection", Ownership::BorrowedMut),
            pointer("options", Ownership::Borrowed),
            pointer("run", Ownership::Borrowed),
        ],
        _ => unreachable!("fixed official DB path"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:package:{PACKAGE_ID}:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: AbiType::Pointer {
                mutable: true,
                pointee: carrier.into(),
            },
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: vec![PACKAGE_ID.into()],
            symbol: direct_symbol(path).expect("fixed official DB path").into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if reml {
                "reml-official-db-0.1-reml"
            } else {
                ABI_VARIANT
            }
            .into(),
            source_owner: runtime_owner.into(),
            implementation_hook: Some(format!("{PACKAGE_ID}@0.1.0")),
        }],
        runtime_owner: runtime_owner.into(),
        native_owner: "package-artifact:reml-official-db".into(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Experimental,
        namespace: if path.contains(".migration.") {
            "official.db.migration".into()
        } else if path.contains(".query.") {
            "official.db.query".into()
        } else if path.contains(".transaction.") {
            "official.db.transaction".into()
        } else {
            PACKAGE_NAMESPACE.into()
        },
        catalog_family: "official-db".into(),
        subfamily: path
            .strip_prefix("official.db.")
            .and_then(|suffix| suffix.split_once('.').map(|(head, _)| head.to_string())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(name: &str, is_trait: bool) -> SurfaceCatalogEntry {
    let type_parameters = match name {
        "MigrationPlan" => vec![type_parameter("T", &[])],
        _ => Vec::new(),
    };
    let declaration = if is_trait {
        TypeDeclarationKind::Trait {
            associated_types: Vec::<TraitAssociatedType>::new(),
            methods: Vec::new(),
        }
    } else {
        let str = || TypeExpr::primitive(PrimitiveType::String);
        let int = || TypeExpr::primitive(PrimitiveType::Int);
        let fields = match name {
            "ConnectOptions" | "TransactionOptions" => {
                vec![("read_only", TypeExpr::primitive(PrimitiveType::Bool))]
            }
            "DbError" => vec![
                ("code", str()),
                ("parameter", TypeExpr::named("Option", vec![str()])),
            ],
            "ExecuteResult" => vec![("rows_affected", int())],
            "PoolOptions" => vec![("maximum_connections", int())],
            "QueryOptions" => vec![("maximum_rows", int())],
            _ => Vec::new(),
        };
        if fields.is_empty() {
            TypeDeclarationKind::Opaque {
                layout_owner: format!("packages/reml-official-db:{name}"),
            }
        } else {
            TypeDeclarationKind::Record {
                fields: fields
                    .into_iter()
                    .enumerate()
                    .map(|(layout_index, (name, ty))| RecordField {
                        name: name.into(),
                        ty,
                        layout_index,
                    })
                    .collect(),
            }
        }
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        canonical_path: name.into(),
        category: StdlibCategory::Type,
        stability: Stability::Experimental,
        namespace: PACKAGE_NAMESPACE.into(),
        catalog_family: "official-db".into(),
        subfamily: None,
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters,
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn signature(path: &str) -> Signature {
    if let Some(legacy_path) = legacy_migration_path(path) {
        let mut signature = super::db_catalog::db_signature(legacy_path);
        signature.id = format!("{}-v1", path.replace('.', "-"));
        return signature;
    }
    let named = |name: &str| TypeExpr::named(name, Vec::new());
    let option = |inner| TypeExpr::named("Option", vec![inner]);
    let result = |ok, err| TypeExpr::named("Result", vec![ok, err]);
    let unit = TypeExpr::primitive(PrimitiveType::Unit);
    let variable = |name: &str| TypeExpr::variable(name);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let arguments = || {
        parameter(
            "arguments",
            TypeExpr::named(
                "Map",
                vec![string(), TypeExpr::primitive(PrimitiveType::Bytes)],
            ),
        )
    };
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "official.db.acquire" => (
            Vec::new(),
            vec![
                parameter("pool", named("Pool")),
                parameter("deadline", option(named("Deadline"))),
            ],
            result(named("PooledConnection"), named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "official.db.close" => (
            vec![type_parameter("T", &["DbResource"])],
            vec![parameter("resource", variable("T"))],
            result(unit, named("DbError")),
            vec!["db"],
            vec![Ownership::Owned],
        ),
        "official.db.connect" => (
            Vec::new(),
            vec![
                parameter("url", named("SecretText")),
                parameter("options", named("ConnectOptions")),
            ],
            result(named("Connection"), named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.db.health" => (
            Vec::new(),
            vec![parameter("connection", named("Connection"))],
            result(named("DbHealth"), named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::Borrowed],
        ),
        "official.db.migration.apply" => (
            vec![type_parameter("T", &[])],
            vec![
                parameter("connection", named("Connection")),
                parameter(
                    "plan",
                    TypeExpr::named("MigrationPlan", vec![variable("T")]),
                ),
                parameter("deadline", named("Deadline")),
            ],
            result(named("MigrationReport"), named("MigrationError")),
            vec!["db"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed, Ownership::Copy],
        ),
        "official.db.pool" => (
            Vec::new(),
            vec![
                parameter("url", named("SecretText")),
                parameter("options", named("PoolOptions")),
            ],
            result(named("Pool"), named("DbError")),
            vec!["db"],
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.db.query.bind" => (
            vec![type_parameter("T", &["DbEncode"])],
            vec![
                parameter("statement", named("Statement")),
                parameter("name", named("Parameter")),
                parameter("value", variable("T")),
            ],
            result(named("Statement"), named("DbError")),
            Vec::new(),
            vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.db.query.close" => (
            Vec::new(),
            vec![parameter("rows", named("RowStream"))],
            result(unit, named("DbError")),
            vec!["db"],
            vec![Ownership::Owned],
        ),
        "official.db.query.parameter" | "official.db.secret_text" => (
            Vec::new(),
            vec![parameter("text", string())],
            result(
                named(if path.ends_with(".parameter") {
                    "Parameter"
                } else {
                    "SecretText"
                }),
                named("DbError"),
            ),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "official.db.query.decode" => (
            vec![type_parameter("T", &["RowDecode"])],
            vec![parameter("row", named("Row"))],
            result(variable("T"), named("DbError")),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "official.db.query.execute" => (
            vec![type_parameter("C", &["DbSession"])],
            vec![
                parameter("connection", variable("C")),
                parameter("statement", named("Statement")),
                parameter("deadline", option(named("Deadline"))),
            ],
            result(named("ExecuteResult"), named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed, Ownership::Copy],
        ),
        "official.db.query.execute_with_args" => (
            vec![type_parameter("C", &["DbSession"])],
            vec![
                parameter("connection", variable("C")),
                parameter("statement", named("Statement")),
                arguments(),
                parameter("deadline", option(named("Deadline"))),
            ],
            result(named("ExecuteResult"), named("DbError")),
            vec!["db", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Copy,
            ],
        ),
        "official.db.query.get" => (
            vec![type_parameter("T", &["DbDecode"])],
            vec![
                parameter("row", named("Row")),
                parameter("column", named("Column")),
            ],
            result(variable("T"), named("DbError")),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.db.query.get_bytes" => (
            Vec::new(),
            vec![
                parameter("row", named("Row")),
                parameter("column", string()),
            ],
            result(TypeExpr::primitive(PrimitiveType::Bytes), named("DbError")),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "official.db.query.next" => (
            Vec::new(),
            vec![parameter("rows", named("RowStream"))],
            result(option(named("Row")), named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::BorrowedMut],
        ),
        "official.db.query.prepare" => (
            vec![type_parameter("C", &["DbSession"])],
            vec![
                parameter("connection", variable("C")),
                parameter("sql", named("Text")),
            ],
            result(named("Statement"), named("DbError")),
            vec!["db"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "official.db.query.query" => (
            vec![type_parameter("C", &["DbSession"])],
            vec![
                parameter("connection", variable("C")),
                parameter("statement", named("Statement")),
                parameter("options", named("QueryOptions")),
            ],
            result(named("RowStream"), named("DbError")),
            vec!["db", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.db.query.query_with_args" => (
            vec![type_parameter("C", &["DbSession"])],
            vec![
                parameter("connection", variable("C")),
                parameter("statement", named("Statement")),
                arguments(),
                parameter("options", named("QueryOptions")),
            ],
            result(named("RowStream"), named("DbError")),
            vec!["db", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        "official.db.register_driver" => (
            Vec::new(),
            vec![parameter("driver", named("Driver"))],
            result(unit, named("DbError")),
            vec!["runtime"],
            vec![Ownership::Owned],
        ),
        "official.db.release" => (
            Vec::new(),
            vec![parameter("connection", named("PooledConnection"))],
            result(unit, named("DbError")),
            vec!["db"],
            vec![Ownership::Owned],
        ),
        "official.db.transaction.begin" => (
            Vec::new(),
            vec![
                parameter("connection", named("Connection")),
                parameter("options", named("TransactionOptions")),
            ],
            result(named("Transaction"), named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "official.db.transaction.commit" | "official.db.transaction.rollback" => (
            Vec::new(),
            vec![parameter("transaction", named("Transaction"))],
            result(unit, named("DbError")),
            vec!["db", "io.async"],
            vec![Ownership::Owned],
        ),
        "official.db.transaction.rollback_to" => (
            Vec::new(),
            vec![
                parameter("transaction", named("Transaction")),
                parameter("savepoint", named("Savepoint")),
            ],
            result(unit, named("DbError")),
            vec!["db"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "official.db.transaction.savepoint" => (
            Vec::new(),
            vec![
                parameter("transaction", named("Transaction")),
                parameter("name", named("Text")),
            ],
            result(named("Savepoint"), named("DbError")),
            vec!["db"],
            vec![Ownership::BorrowedMut, Ownership::Borrowed],
        ),
        "official.db.transaction.with_transaction" => (
            vec![type_parameter("T", &[])],
            vec![
                parameter("connection", named("Connection")),
                parameter("options", named("TransactionOptions")),
                parameter(
                    "run",
                    TypeExpr::Function {
                        parameters: vec![named("Transaction")],
                        result: Box::new(result(variable("T"), named("DbError"))),
                        effects: EffectSet::default(),
                    },
                ),
            ],
            result(variable("T"), named("DbError")),
            vec!["db", "io.async"],
            vec![
                Ownership::BorrowedMut,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
        ),
        _ => unreachable!("fixed official DB path"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects: effects.into_iter().map(str::to_string).collect(),
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    }
}

fn legacy_migration_path(path: &str) -> Option<&'static str> {
    match path {
        "official.db.migration.backup_before_migration" => {
            Some("std.db.migration.backup_before_migration")
        }
        "official.db.migration.diff_to_table" => Some("std.db.migration.diff_to_table"),
        "official.db.migration.render_summary" => Some("std.db.migration.render_summary"),
        "official.db.migration.rollback_migration" => Some("std.db.migration.rollback_migration"),
        "official.db.migration.validate_migration" => Some("std.db.migration.validate_migration"),
        "official.db.migration.verify_migration" => Some("std.db.migration.verify_migration"),
        _ => None,
    }
}

fn parameter(name: &str, ty: TypeExpr) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn type_parameter(name: &str, constraints: &[&str]) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: constraints.iter().map(|value| (*value).into()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_catalog_is_not_a_core_std_surface_and_has_complete_signatures() {
        let package = catalog_contract();
        super::super::validate_contract_v3(&package).expect("official package contract valid");
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../reml-official-db.json"
        ))
        .expect("公式DBのパッケージ契約を読む");
        let values = manifest["values"].as_array().expect("公開操作の一覧");
        let types = manifest["types"].as_array().expect("公開型の一覧");
        assert_eq!(package.frontend.len(), values.len() + types.len());
        assert_eq!(package.surfaces.len(), values.len() + types.len());
        assert_eq!(package.execution.len(), values.len());
        assert_eq!(package.artifact_abis.len(), values.len());
        let routes = manifest["abi"]["routes"].as_array().expect("ABI経路の一覧");
        assert_eq!(routes.len(), values.len());
        for (abi, route) in package.artifact_abis.iter().zip(routes) {
            assert_eq!(route["path"], abi.logical_operation);
            let variant = route["variant"].as_str().unwrap_or(ABI_VARIANT);
            let [provider] = abi.providers.as_slice() else {
                panic!("ABIプロバイダーは1件: {}", abi.logical_operation);
            };
            assert_eq!(route["symbol"], provider.symbol);
            assert_eq!(variant, provider.abi_variant);
        }
        assert!(package.surfaces.iter().all(|surface| {
            surface.namespace.starts_with(PACKAGE_NAMESPACE)
                || matches!(surface.category, StdlibCategory::Type)
        }));
        for frontend in &package.frontend {
            if let Some(signature) = &frontend.signature {
                signature.validate().expect("valid package signature");
            }
        }
        let core = super::super::authored_contract();
        assert!(core
            .surfaces
            .iter()
            .all(|surface| !surface.canonical_path.starts_with("official.db.")));
        assert!(core
            .artifact_abis
            .iter()
            .all(|abi| !abi.logical_operation.starts_with("official.db.")));
    }
}
