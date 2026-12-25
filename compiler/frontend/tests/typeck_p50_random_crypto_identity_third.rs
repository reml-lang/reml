use reml_api_ids::StdApiId;
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

#[test]
fn six_random_crypto_and_identity_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn sample_values<T>(rng: Rng, values: List<T>, count: USize) -> Result<List<T>, SampleError> !{write} {
  std.random.sample(rng, values, count)
}
fn secure_bytes(length: USize) -> Result<SecretBytes, EntropyError> !{random, security} {
  std.random.secure.bytes(length)
}
fn secure_token(length: USize, alphabet: TokenAlphabet) -> Result<SecretText, EntropyError> !{random, security} {
  std.random.secure.token(length, alphabet)
}
fn seeded(seed: uint, algorithm: RandomAlgorithm) -> Rng { std.random.seeded(seed, algorithm) }
fn shuffle_values<T>(rng: Rng, values: &write Buffer<T>) -> () !{write, panic} { std.random.shuffle(rng, values) }
fn split(rng: Rng) -> Rng !{write} { std.random.split(rng) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.random.sample",
        "std.random.secure.bytes",
        "std.random.secure.token",
        "std.random.seeded",
        "std.random.shuffle",
        "std.random.split",
    ] {
        let id = StdApiId::from_canonical_path(path);
        assert!(
            report
                .mir
                .functions
                .iter()
                .flat_map(|function| &function.exprs)
                .any(|expr| expr.std_api_id == Some(id)),
            "{path}"
        );
    }
}

#[test]
fn random_crypto_and_identity_apis_reject_invalid_types_and_missing_arguments() {
    for source in [
        r#"fn bad(rng: Rng, values: List<int>, count: string) -> Result<List<int>, SampleError> !{write} { std.random.sample(rng, values, count) }"#,
        r#"fn bad(length: string) -> Result<SecretBytes, EntropyError> !{random, security} { std.random.secure.bytes(length) }"#,
        r#"fn bad(length: USize) -> Result<SecretText, EntropyError> !{random, security} { std.random.secure.token(length) }"#,
        r#"fn bad(seed: uint) -> Rng { std.random.seeded(seed) }"#,
        r#"fn bad(rng: Rng, values: List<int>) -> () !{write, panic} { std.random.shuffle(rng, values) }"#,
        r#"fn bad(rng: Rng, values: &Buffer<int>) -> () !{write, panic} { std.random.shuffle(rng, values) }"#,
    ] {
        let report = check(source);
        let codes: Vec<_> = report.violations.iter().map(|item| item.code).collect();
        assert_eq!(
            codes,
            ["type.mismatch"],
            "{source}: {:?}",
            report.violations
        );
    }
}
