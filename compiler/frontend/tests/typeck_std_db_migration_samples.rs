use std::fs;
use std::path::PathBuf;

use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

#[test]
fn std_db_migration_spec_matrix_samples_are_typechecked() {
    let samples = [
        "libraries/std/config/tests/matrix/S3-7-C2-E01-schema-diff-migration.reml",
        "libraries/std/config/tests/matrix/S3-7-D2-E01-migration-safety.reml",
    ];

    for sample in samples {
        let source_path = repo_root().join(sample);
        let source = fs::read_to_string(&source_path)
            .unwrap_or_else(|err| panic!("{} を読めませんでした: {err}", source_path.display()));
        let report = typecheck_source(&source);
        assert!(
            report.violations.is_empty(),
            "{sample} は std.db.migration current owner sample として型検査を通過する必要があります: {:?}",
            report
                .violations
                .iter()
                .map(|v| format!("{}:{}", v.code, v.message))
                .collect::<Vec<_>>()
        );
    }
}
