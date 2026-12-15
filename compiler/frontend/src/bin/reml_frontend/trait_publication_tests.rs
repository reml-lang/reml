//! Tests transactional publication of a trait artifact pair and protection of existing output when publication is rejected.
use super::publish_trait_artifact_transaction;
use std::{fs, io};

#[test]
fn trait_artifact_transaction_publishes_a_new_pair_and_rejects_overwrites() {
    let directory = tempfile::tempdir().unwrap();
    let environment = directory.path().join("environment.json");
    let code = directory.path().join("code.json");
    publish_trait_artifact_transaction(&environment, b"environment", Some((&code, b"code")))
        .unwrap();
    assert_eq!(fs::read(&environment).unwrap(), b"environment");
    assert_eq!(fs::read(&code).unwrap(), b"code");

    let protected_environment = directory.path().join("protected-environment.json");
    let blocked_code = directory.path().join("blocked-code.json");
    fs::write(&blocked_code, b"existing").unwrap();
    let error = publish_trait_artifact_transaction(
        &protected_environment,
        b"new-environment",
        Some((&blocked_code, b"new-code")),
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert!(!protected_environment.exists());
    assert_eq!(fs::read(&blocked_code).unwrap(), b"existing");
}
