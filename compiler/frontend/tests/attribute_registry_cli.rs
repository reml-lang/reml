use serde_json::Value;
use std::{fs, process::Command};
use tempfile::tempdir;

fn run_source(source: &str) -> (std::process::ExitStatus, Value) {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("attribute.reml");
    fs::write(&path, source).expect("source fixture");
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args(["--output", "json", path.to_str().expect("utf8 path")])
        .output()
        .expect("reml_frontend");
    let json = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "stdout json: {error}; stderr={}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status, json)
}

#[test]
fn old_attribute_separators_point_to_the_separator_and_prevent_mir_emission() {
    let directory = tempdir().unwrap();
    let source = directory.path().join("old_separator.reml");
    let mir = directory.path().join("old_separator.mir.json");
    for separator in ["=", "=="] {
        for input in [
            format!("@ignore(reason {separator} \"disabled\")\ntest example {{ expect true }}"),
            format!("@cfg(feature {separator} \"disabled\")\nfn hidden() = unresolved"),
            format!("@[cfg(feature {separator} \"disabled\"), pure]\nfn hidden() = unresolved"),
            format!("@[ignore(reason {separator} \"disabled\"), tag(\"unit\")]\ntest example {{ expect true }}"),
            format!(
                "@cfg(all(feature: \"disabled\", not(feature {separator} \"other\")))\nfn hidden() = unresolved"
            ),
            format!(
                "@cfg(feature: \"disabled\")\n@cfg((all((feature {separator} \"other\"))))\nfn hidden() = unresolved"
            ),
        ] {
            fs::write(&source, &input).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
                .args(["--output", "json", "--emit-mir"])
                .arg(&mir)
                .arg(&source)
                .output()
                .unwrap();
            let report: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(output.status.code(), Some(1), "{input}: {report:#}");
            assert!(report["diagnostics"].as_array().unwrap().iter().any(|entry| {
                entry["code"] == "parser.syntax.expected_tokens"
                    && entry["primary"]["highlight"]["highlight_text"] == separator
                    && entry["message"]
                        .as_str()
                        .is_some_and(|message| message.contains("直後には `:`"))
            }), "{input}: {report:#}");
            assert!(!mir.exists(), "{input}");
        }
    }
    let (status, report) =
        run_source("@ignore(((reason) == \"disabled\"))\ntest example { expect true }");
    assert_eq!(status.code(), Some(1), "{report:#}");
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["code"] == "parser.syntax.expected_tokens"
                    && entry["primary"]["highlight"]["highlight_text"] == "=="
                    && entry["message"]
                        .as_str()
                        .is_some_and(|message| message.contains("直後には `:`"))
            }),
        "{report:#}"
    );
}

#[test]
fn public_cli_rejects_known_attribute_contract_loss() {
    for (source, expected_field, expected_reason) in [
        (
            "@dsl_export(unknown_contract: \"silently ignored\")\npub fn export_dsl() = 1",
            "unknown_contract",
            "unknown_argument",
        ),
        (
            "@requires_capability(id: \"net.connect\", stage: \"stable\", unknown_contract: \"ignored\")\nfn privileged() = 1",
            "unknown_contract",
            "unknown_argument",
        ),
        (
            "@handles(\"Console\")\nfn handled() = 1",
            "<positional>",
            "argument_type_mismatch",
        ),
        (
            "extern \"C\" { @ownership(\"borrowed\") fn legacy(value: Ptr<Int>) -> Int; }",
            "<positional>",
            "legacy_function_level_string_removed",
        ),
    ] {
        let (status, json) = run_source(source);
        assert_eq!(status.code(), Some(1), "{json:#}");
        let diagnostic = json["diagnostics"]
            .as_array()
            .expect("diagnostics array")
            .iter()
            .find(|diagnostic| {
                diagnostic["extensions"]["attribute"]["reason"].as_str()
                    == Some(expected_reason)
            })
            .unwrap_or_else(|| panic!("missing reason `{expected_reason}`: {json:#}"));
        assert_eq!(diagnostic["code"], "language.attribute.invalid_arguments");
        let field = diagnostic["extensions"]["attribute"]["field"]
            .as_str()
            .unwrap_or("<positional>");
        assert_eq!(field, expected_field);
    }
}

#[test]
fn retired_proof_attributes_are_rejected_before_mir_emission() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("retired.reml");
    let mir = dir.path().join("retired.mir.json");
    for (attribute, declaration) in [
        (
            "invariant",
            "@invariant(true)\ntype Interval = { start: Int64, end: Int64 }",
        ),
        (
            "invariant",
            "@invariant(true)\nstruct Interval { start: Int64, end: Int64 }",
        ),
        (
            "invariant",
            "@invariant(true)\nenum Interval = Bounds(Int64, Int64)",
        ),
        ("requires", "@requires(true)\nfn run() -> Int64 = 42"),
        ("ensures", "@ensures(result == 42)\nfn run() -> Int64 = 42"),
        ("ghost", "@ghost\nfn run() -> Int64 = 42"),
        ("lemma", "@lemma\nfn run() -> Bool = true"),
        (
            "law",
            "trait Checked<T> { @law\nfn run(value: T) -> Bool = true }",
        ),
        (
            "decreases",
            "@decreases(value)\nfn run(value: Int64) -> Int64 = value",
        ),
        (
            "requires",
            "trait Checked<T> { @requires(true)\nfn run(value: T) -> T; }",
        ),
    ] {
        fs::write(&source, declaration).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
            .args(["--output", "json", "--emit-mir"])
            .arg(&mir)
            .arg(&source)
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(1), "{report:#}");
        assert!(report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| {
                entry["code"] == "language.attribute.unknown"
                    && entry["message"]
                        .as_str()
                        .is_some_and(|message| message.contains(&format!("@{attribute}")))
            }));
        assert!(!mir.exists());
    }
}

#[test]
fn public_cli_reports_no_alloc_source_and_emits_bound_summary_artifact() {
    let (status, json) = run_source("@no_alloc\nfn values() = [1, 2, 3]");
    assert_eq!(status.code(), Some(1), "{json:#}");
    let diagnostic = json["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .find(|diagnostic| diagnostic["code"] == "effects.contract.no_alloc")
        .expect("no_alloc diagnostic");
    let rendered = diagnostic.to_string();
    assert!(rendered.contains("source_kind=collection_growth"));
    assert!(rendered.contains("contract_owner=values"));

    let dir = tempdir().expect("tempdir");
    let source_path = dir.path().join("no_alloc.reml");
    let mir_path = dir.path().join("no_alloc.mir.json");
    fs::write(
        &source_path,
        "@no_alloc\nfn identity(value: Int) -> Int { value }",
    )
    .expect("source fixture");
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args([
            "--output",
            "json",
            "--emit-mir",
            mir_path.to_str().expect("mir path"),
            source_path.to_str().expect("source path"),
        ])
        .output()
        .expect("reml_frontend");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let artifact: Value =
        serde_json::from_slice(&fs::read(mir_path).expect("MIR artifact")).expect("MIR JSON");
    let function = &artifact["functions"][0];
    assert_eq!(
        function["allocation_summary_schema"],
        "reml.allocation-summary/1"
    );
    assert_eq!(function["allocation_summary"], "no_alloc");
    assert_eq!(
        function["allocation_body_sha256"].as_str().map(str::len),
        Some(64)
    );
}

#[test]
fn no_alloc_reports_implicit_storage_borrow_allocation() {
    let (status, json) = run_source("@no_alloc\nfn accept(slot: &Slot<Int>) -> Int = 42");
    assert_eq!(status.code(), Some(1), "{json:#}");
    let diagnostic = json["diagnostics"]
        .as_array()
        .expect("診断一覧")
        .iter()
        .find(|diagnostic| diagnostic["code"] == "effects.contract.no_alloc")
        .expect("借用の確保に対する診断");
    assert!(diagnostic
        .to_string()
        .contains("source_kind=implicit_lowering"));
}

#[test]
fn public_cli_emits_structured_ownership_contract() {
    let dir = tempdir().expect("tempdir");
    let source_path = dir.path().join("ownership.reml");
    let mir_path = dir.path().join("ownership.mir.json");
    fs::write(
        &source_path,
        r#"extern "C" {
  @link_name("transform")
  @ownership(parameter: "input", mode: "borrowed", lifetime: "call", mutability: "const", nullable: false)
  @ownership(result: true, mode: "owned", allocator: "fixture", destructor: "fixture_free", mutability: "mut", nullable: false)
  fn transform(input: Ptr<Int>) -> Ptr<Int>;
}"#,
    )
    .expect("source fixture");
    let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .args([
            "--output",
            "json",
            "--emit-mir",
            mir_path.to_str().expect("mir path"),
            source_path.to_str().expect("source path"),
        ])
        .output()
        .expect("reml_frontend");
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let artifact: Value =
        serde_json::from_slice(&fs::read(mir_path).expect("MIR artifact")).expect("MIR JSON");
    let contracts = artifact["externs"][0]["ownership_contracts"]
        .as_array()
        .expect("ownership contracts");
    assert_eq!(contracts.len(), 2);
    assert_eq!(contracts[0]["schema_version"], "reml.ffi-ownership/1");
    assert_eq!(contracts[0]["subject"]["kind"], "parameter");
    assert_eq!(contracts[0]["subject"]["index"], 0);
    assert_eq!(contracts[1]["subject"]["kind"], "return");
    assert_eq!(contracts[1]["allocator_domain"], "fixture");
    assert_eq!(contracts[1]["destructor_symbol"], "fixture_free");
}
