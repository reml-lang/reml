use std::fs;
use std::path::{Path, PathBuf as StdPathBuf};

use reml_runtime::{
    path::{
        is_safe_symlink, sandbox_path, validate_path, PathBuf, PathSecurityErrorKind,
        SecurityErrorKind, SecurityPolicy, SecurityResult,
    },
    prelude::ensure::IntoDiagnostic,
};
use serde_json::Value;

const RELATIVE_DENIED_JSON: &str = "tests/data/std_path/security/relative_denied.json";
const SANDBOX_ESCAPE_JSON: &str = "tests/data/std_path/security/sandbox_escape.json";
const SYMLINK_ABSOLUTE_JSON: &str = "tests/data/std_path/security/symlink_absolute.json";

#[test]
fn validate_path_rejects_relative_input() {
    let policy = SecurityPolicy::new().add_allowed_root(sample_root());
    let path = PathBuf::try_from("config.yaml").expect("valid path literal");
    let err = validate_path(&path, &policy).expect_err("policy should reject relative paths");
    assert_eq!(err.kind(), PathSecurityErrorKind::InvalidInput);
    assert_eq!(err.reason(), "relative_path_denied");
    assert_eq!(err.path(), Some(&path));
    assert!(!err.message().is_empty());
    let actual = err.into_diagnostic().into_json();
    let expected = load_expected(RELATIVE_DENIED_JSON);
    assert_contains(&actual, &expected);
}

#[test]
fn sandbox_path_detects_escape() {
    let root = sample_root();
    let forbidden = PathBuf::try_from("../secrets/ssh.key").expect("relative path");
    let err = sandbox_path(&forbidden, &root).expect_err("sandbox must block traversal");
    assert_eq!(err.kind(), PathSecurityErrorKind::SandboxViolation);
    let actual = err.into_diagnostic().into_json();
    let expected = load_expected(SANDBOX_ESCAPE_JSON);
    assert_contains(&actual, &expected);
}

#[test]
fn validate_path_rejects_invalid_allowed_roots_at_operation_boundary() {
    for root in ["relative/root", "/tmp/reml/../escape"] {
        let policy = SecurityPolicy::new()
            .add_allowed_root(PathBuf::try_from(root).expect("valid path literal"));
        let path = sample_child("config.yaml");
        let err = validate_path(&path, &policy).expect_err("invalid policy must fail closed");
        assert_eq!(err.kind(), PathSecurityErrorKind::InvalidInput);
        assert_eq!(err.reason(), "invalid_allowed_root");
    }
}

#[test]
fn sandbox_path_rejects_parent_components_before_normalization() {
    let root = sample_root();
    let path = PathBuf::try_from("logs/../secret.txt").expect("valid path literal");
    let err = sandbox_path(&path, &root).expect_err("parent components are always rejected");
    assert_eq!(err.kind(), PathSecurityErrorKind::SandboxViolation);
    assert_eq!(err.reason(), "traversal_detected");
}

#[test]
fn sandbox_path_rejects_invalid_root_with_public_projection() {
    let root = PathBuf::try_from("relative/root").expect("valid path literal");
    let path = PathBuf::try_from("child.txt").expect("valid path literal");
    let err = sandbox_path(&path, &root).expect_err("relative root must fail closed");
    assert_eq!(err.kind(), PathSecurityErrorKind::InvalidInput);
    assert_eq!(err.reason(), "invalid_sandbox_root");
    assert_eq!(err.path(), Some(&root));
}

#[cfg(unix)]
#[test]
fn is_safe_symlink_rejects_absolute_target() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().expect("tempdir");
    let link_path = dir.path().join("config.yaml");
    symlink("/etc/passwd", &link_path).expect("symlink creation");

    let path_buf = PathBuf::from_std(link_path.clone());
    let err = is_safe_symlink(&path_buf).expect_err("absolute targets should be blocked");
    assert_eq!(err.kind(), PathSecurityErrorKind::SymlinkViolation);

    let actual = err.into_diagnostic().into_json();
    let expected = load_expected(SYMLINK_ABSOLUTE_JSON);
    assert_contains(&actual, &expected);
}

#[test]
fn security_aliases_match_canonical_types() {
    let policy = SecurityPolicy::new().allow_relative(false);
    let path = PathBuf::try_from("config.yaml").expect("valid path literal");

    let result: SecurityResult<PathBuf> = validate_path(&path, &policy);
    let err = result.expect_err("policy should reject relative paths");
    assert_eq!(err.kind(), PathSecurityErrorKind::InvalidInput);
    assert_eq!(err.kind(), SecurityErrorKind::InvalidInput);
}

#[test]
fn sandbox_path_accepts_child_runtime_pathbuf_for_file_copy_bridge() {
    let root = sample_root();
    let child = sample_child("output.txt");

    let resolved = sandbox_path(&child, &root).expect("child path should remain inside sandbox");
    assert_eq!(resolved, child.normalize());
}

#[test]
fn validate_path_accepts_allowed_runtime_pathbuf() {
    let root = sample_root();
    let policy = SecurityPolicy::new().add_allowed_root(root.clone());
    let child = sample_child("config.yaml");

    let validated = validate_path(&child, &policy).expect("allowed child path should validate");
    assert_eq!(validated, child.normalize());
}

fn load_expected(relative: &str) -> Value {
    let path = repo_root().join(relative);
    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|err| panic!("invalid JSON in {}: {err}", path.display()))
}

fn assert_contains(actual: &Value, expected: &Value) {
    match expected {
        Value::Object(map) => {
            let actual_map = actual.as_object().expect("actual JSON should be an object");
            for (key, expected_value) in map {
                let actual_value = actual_map
                    .get(key)
                    .unwrap_or_else(|| panic!("missing key `{key}` in diagnostic JSON"));
                assert_contains(actual_value, expected_value);
            }
        }
        Value::Array(expected_array) => {
            let actual_array = actual.as_array().expect("actual JSON should be an array");
            for (index, expected_value) in expected_array.iter().enumerate() {
                let actual_value = actual_array
                    .get(index)
                    .unwrap_or_else(|| panic!("missing index {index} in diagnostic JSON array"));
                assert_contains(actual_value, expected_value);
            }
        }
        _ => assert_eq!(
            actual, expected,
            "diagnostic value mismatch (expected {expected:?}, got {actual:?})"
        ),
    }
}

fn sample_root() -> PathBuf {
    #[cfg(target_family = "windows")]
    {
        PathBuf::try_from(r"C:\reml\sandbox").expect("windows root literal")
    }
    #[cfg(not(target_family = "windows"))]
    {
        PathBuf::try_from("/tmp/reml/sandbox").expect("posix root literal")
    }
}

fn sample_child(name: &str) -> PathBuf {
    sample_root().join(name).expect("valid child path")
}

fn repo_root() -> StdPathBuf {
    let manifest_dir = StdPathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .ancestors()
        .nth(1)
        .map(Path::to_path_buf)
        .expect("ランタイムの親ディレクトリが見つかりません")
}
