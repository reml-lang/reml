use std::fs;
use std::path::PathBuf;

use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn load_algebraic_effects_source() -> String {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = manifest_dir
        .join("..")
        .join("..")
        .join("tests/examples")
        .join("language-impl-samples")
        .join("reml")
        .join("algebraic_effects.reml");
    fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
}

#[test]
fn algebraic_effects_e2e_typecheck() {
    // Type-checking algebraic_effects.reml recurses deeply, so use a dedicated stack.
    const TYPECHECK_STACK_BYTES: usize = 8 * 1024 * 1024;
    let source = load_algebraic_effects_source();
    let parsed = ParserDriver::parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parser diagnostics should be empty: {:?}",
        parsed
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    let module = parsed.value.expect("AST should be produced");
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let handle = std::thread::Builder::new()
        .stack_size(TYPECHECK_STACK_BYTES)
        .spawn(move || TypecheckDriver::infer_module(Some(&module), &config))
        .expect("failed to spawn typecheck thread");
    let report = handle.join().expect("typecheck thread panicked");
    assert!(
        report.violations.is_empty(),
        "typecheck violations should be empty: {:?}",
        report
            .violations
            .iter()
            .map(|entry| entry.code)
            .collect::<Vec<_>>()
    );
}
