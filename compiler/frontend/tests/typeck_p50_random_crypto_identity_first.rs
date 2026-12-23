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
fn equal(left: SecretBytes, right: SecretBytes) -> bool !{security} { std.crypto.digest.constant_time_equal(left, right) }
fn one_shot(algorithm: DigestAlgorithm, bytes: bytes) -> Result<Digest, CryptoError> { std.crypto.digest.digest(algorithm, bytes) }
fn finish(value: Hasher) -> Result<Digest, CryptoError> { std.crypto.digest.finish(value) }
fn render(value: Digest, encoding: DigestEncoding) -> string { std.crypto.digest.format(value, encoding) }
fn open(algorithm: DigestAlgorithm) -> Result<Hasher, CryptoError> { std.crypto.digest.hasher(algorithm) }
fn parse_digest(algorithm: DigestAlgorithm, text: string, encoding: DigestEncoding) -> Result<Digest, CryptoError> { std.crypto.digest.parse(algorithm, text, encoding) }
fn append(value: Hasher, bytes: bytes) -> Result<(), CryptoError> !{write} { std.crypto.digest.update(value, bytes) }
fn uuid_text(value: Uuid, style: UuidStyle) -> string { std.identity.uuid.format(value, style) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for path in [
        "std.crypto.digest.constant_time_equal",
        "std.crypto.digest.digest",
        "std.crypto.digest.finish",
        "std.crypto.digest.format",
        "std.crypto.digest.hasher",
        "std.crypto.digest.parse",
        "std.crypto.digest.update",
        "std.identity.uuid.format",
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
fn crypto_and_identity_defaults_apply_to_direct_calls() {
    let report = check(
        r#"
use std.crypto.digest.{parse as read_digest}
use std.crypto.digest as DigestOps
use std.identity.uuid as Identity
fn render(value: Digest) -> string { std.crypto.digest.format(value) }
fn parse_digest(algorithm: DigestAlgorithm, text: string) -> Result<Digest, CryptoError> { read_digest(text = text, algorithm = algorithm) }
fn uuid_text(value: Uuid) -> string { Identity.format(value) }
fn explicit_arity() -> (Digest, DigestEncoding) -> string { DigestOps.format }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);

    let report = check(
        "use std.crypto.digest as DigestOps\nfn bad(value: Digest) -> string { let render_digest = DigestOps.format; render_digest(value) }",
    );
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    assert_eq!(report.violations[0].code, "type.mismatch");
}

#[test]
fn first_crypto_and_identity_batch_rejects_invalid_types() {
    for source in [
        r#"fn bad(bytes: bytes) -> Result<Digest, CryptoError> { std.crypto.digest.digest(bytes, bytes) }"#,
        r#"fn bad(value: Digest) -> string { std.crypto.digest.format(value, true) }"#,
        r#"fn bad(value: bytes, bytes: bytes) -> Result<(), CryptoError> !{write} { std.crypto.digest.update(value, bytes) }"#,
        r#"fn bad(value: Uuid) -> string { std.identity.uuid.format(value, 1) }"#,
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "must reject: {source}");
    }
}
