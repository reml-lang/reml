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
fn eight_crypto_and_identity_apis_accept_complete_signatures() {
    let report = check(
        r#"
fn from_bytes(bytes: Bytes) -> Result<Uuid, UuidError> { std.identity.uuid.from_bytes(bytes) }
fn parse_uuid(text: Str) -> Result<Uuid, UuidError> { std.identity.uuid.parse(text) }
fn to_bytes(value: Uuid) -> Bytes { std.identity.uuid.to_bytes(value) }
fn make_v4() -> Result<Uuid, EntropyError> !{random} { std.identity.uuid.v4() }
fn make_v7() -> Result<Uuid, IdentityError> !{random, time} { std.identity.uuid.v7() }
fn next_float(rng: Rng) -> Float !{mut} { std.random.float(rng) }
fn in_range(rng: Rng, range: Range<Int>) -> Result<Int, RangeError> !{mut} { std.random.int(rng, range) }
fn next_word(rng: Rng) -> UInt !{mut} { std.random.next_u64(rng) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.identity.uuid.from_bytes",
        "std.identity.uuid.parse",
        "std.identity.uuid.to_bytes",
        "std.identity.uuid.v4",
        "std.identity.uuid.v7",
        "std.random.float",
        "std.random.int",
        "std.random.next_u64",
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
fn second_crypto_and_identity_batch_rejects_invalid_types() {
    for source in [
        r#"fn bad(text: Str) -> Result<Uuid, UuidError> { std.identity.uuid.from_bytes(text) }"#,
        r#"fn bad(bytes: Bytes) -> Result<Uuid, UuidError> { std.identity.uuid.parse(bytes) }"#,
        r#"fn bad(rng: Rng) -> Float !{mut} { std.random.float(1) }"#,
        r#"fn bad(rng: Rng, range: Range<Int>) -> UInt !{mut} { std.random.int(rng, range) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
