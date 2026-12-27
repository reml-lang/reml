use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::MirExprKind;
use reml_frontend::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
    TypecheckReport,
};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

#[test]
fn official_db_does_not_resolve_as_a_compiler_builtin() {
    let report = check(
        r#"
use package(DbPackage).official.db.migration as Migration

fn relocate(plan: MigrationPlan<Json>) -> Result<MigrationCost, MigrationError> {
  Migration.estimate_migration_cost(plan)
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "official package artifactなしにofficial.dbをbuiltin解決してはならない"
    );
}

#[test]
fn std_db_migration_preserves_placement_compatibility() {
    let report = check(
        r#"
use std.db.migration as Migration

fn retained(plan: MigrationPlan<Json>) -> Result<MigrationCost, MigrationError> {
  Migration.estimate_migration_cost(plan)
}
"#,
    );

    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn only_the_resolved_official_db_artifact_enables_the_package_surface() {
    let package_source = parse(
        r#"
module Official.Db
pub trait DbResource {}
pub trait DbEncode {}
pub trait DbDecode {}
pub trait DbSession {}
pub trait RowDecode {}
"#,
    );
    let package_report =
        TypecheckDriver::infer_module(Some(&package_source), &TypecheckConfig::default());
    assert!(
        package_report.is_success(),
        "{:?}",
        package_report.violations
    );
    let package = PackageIdentity {
        name: "reml-official-db".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-db".into(),
        checksum_sha256: "d".repeat(64),
    };
    let artifact = export_trait_environment(
        &package_source,
        &package_report.typed_module,
        package.clone(),
        "official.db",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "official-db:test".into(),
        },
    )
    .expect("official DB package artifact");
    let package_id = package.canonical_id();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "DbPackage".into(),
            package_id,
        }],
        packages: vec![ResolvedPackageNode {
            identity: package,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("artifact hash"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    let consumer = ParserDriver::parse(
        r#"
use package(DbPackage).official.db as Db

fn open(url: SecretText, options: ConnectOptions) -> Result<Connection, DbError> {
  Db.connect(url, options)
}

fn stop<T: DbResource>(resource: T) -> Result<(), DbError> {
  Db.close(resource)
}

fn prepare<C: DbSession>(connection: &write C, sql: string) -> Result<Statement, DbError> {
  Db.query.prepare(connection, sql)
}

fn execute<C: DbSession>(connection: &write C, statement: Statement, deadline: Option<Deadline>) -> Result<ExecuteResult, DbError> {
  Db.query.execute(connection, statement, deadline)
}

fn query<C: DbSession>(connection: &write C, statement: Statement, options: QueryOptions) -> Result<RowStream, DbError> {
  Db.query.query(connection, statement, options)
}

fn next(rows: &write RowStream) -> Result<Option<Row>, DbError> {
  Db.query.next(rows)
}

fn get<T: DbDecode>(row: Row, column: Column) -> Result<T, DbError> {
  Db.query.get(row, column)
}

fn decode<T: RowDecode>(row: Row) -> Result<T, DbError> {
  Db.query.decode(row)
}

fn register(driver: Driver) -> Result<(), DbError> {
  Db.register_driver(driver)
}

fn release(connection: PooledConnection) -> Result<(), DbError> {
  Db.release(connection)
}

fn begin(connection: &write Connection, options: TransactionOptions) -> Result<Transaction, DbError> {
  Db.transaction.begin(connection, options)
}

fn commit(transaction: Transaction) -> Result<(), DbError> {
  Db.transaction.commit(transaction)
}

fn rollback(transaction: Transaction) -> Result<(), DbError> {
  Db.transaction.rollback(transaction)
}

fn savepoint(transaction: &write Transaction, name: string) -> Result<Savepoint, DbError> {
  Db.transaction.savepoint(transaction, name)
}

fn rollback_to(transaction: &write Transaction, savepoint: Savepoint) -> Result<(), DbError> {
  Db.transaction.rollback_to(transaction, savepoint)
}

fn transact(connection: &write Connection, options: TransactionOptions) -> Result<int, DbError> {
  Db.transaction.with_transaction(connection, options, _transaction => Ok(1))
}

fn migration_validate<T>(old: Schema<T>, next_schema: Schema<T>) -> Result<MigrationPlan<T>, MigrationError> {
  Db.migration.validate_migration(old, next_schema)
}

fn migration_backup<T>(schema: Schema<T>, data: T, backup_path: Path) -> Result<BackupHandle, MigrationError> {
  Db.migration.backup_before_migration(schema, data, backup_path)
}

fn migration_rollback<T>(backup: BackupHandle) -> Result<T, MigrationError> {
  Db.migration.rollback_migration(backup)
}

fn migration_verify<T>(old_data: T, new_data: T, schema: Schema<T>) -> Result<(), ValidationError> {
  Db.migration.verify_migration(old_data, new_data, schema)
}

fn migration_summary(diff: ChangeSet, format: OutputFormat) -> string {
  Db.migration.render_summary(diff, format)
}

fn migration_table(diff: ChangeSet) -> Table<string, Json> {
  Db.migration.diff_to_table(diff)
}
"#,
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
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        std::slice::from_ref(&artifact),
        &consumer.path_syntax,
    )
    .expect("resolved package typecheck");
    assert!(output.report.is_success(), "{:?}", output.report.violations);
    for path in [
        "official.db.query.decode",
        "official.db.query.execute",
        "official.db.query.get",
        "official.db.query.next",
        "official.db.query.prepare",
        "official.db.query.query",
        "official.db.register_driver",
        "official.db.release",
        "official.db.transaction.begin",
        "official.db.transaction.commit",
        "official.db.transaction.rollback",
        "official.db.transaction.rollback_to",
        "official.db.transaction.savepoint",
        "official.db.transaction.with_transaction",
        "official.db.migration.backup_before_migration",
        "official.db.migration.diff_to_table",
        "official.db.migration.render_summary",
        "official.db.migration.rollback_migration",
        "official.db.migration.validate_migration",
        "official.db.migration.verify_migration",
    ] {
        let id = StdApiId::from_canonical_path(path);
        let observed = output
            .report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter())
            .filter(|expr| expr.std_api_id == Some(id))
            .count();
        assert!(
            observed >= 2,
            "{path}のcalleeとcallにStdApiIdが残ること: observed={observed}"
        );
        let call = output
            .report
            .mir
            .functions
            .iter()
            .flat_map(|function| function.exprs.iter().map(move |expr| (function, expr)))
            .find(|(_, expr)| {
                expr.std_api_id == Some(id) && matches!(expr.kind, MirExprKind::Call { .. })
            })
            .expect("package call MIR");
        let MirExprKind::Call { callee, .. } = &call.1.kind else {
            unreachable!()
        };
        let callee_expr = call
            .0
            .exprs
            .iter()
            .find(|expr| expr.id == *callee)
            .expect("package callee MIR");
        assert_eq!(
            callee_expr.std_api_id,
            Some(id),
            "{path}のcalleeへStdApiIdが付くこと"
        );
    }

    let discarded = ParserDriver::parse(include_str!(
        "../../../tools/reml/tests/fixtures/db-discard-bind.reml"
    ));
    assert!(
        discarded.diagnostics.is_empty(),
        "{:?}",
        discarded.diagnostics
    );
    let discarded = TypecheckDriver::infer_package_module_from_lock_with_path_syntax(
        discarded.value.as_ref(),
        &TypecheckConfig::default(),
        &lock,
        "consumer.main",
        TraitArtifactFingerprints {
            compiler: "frontend:test".into(),
            stdlib: "stdlib:test".into(),
            source: "consumer:test".into(),
        },
        &[artifact],
        &discarded.path_syntax,
    )
    .expect("公式DBを解決して戻り値の破棄を検査する");
    assert!(
        discarded.report.is_success(),
        "{:?}",
        discarded.report.violations
    );
    assert_eq!(
        discarded
            .report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>(),
        ["effects.contract.must_use"]
    );
}
use reml_api_ids::StdApiId;
