//! Compares dependency artifact loading with the reference implementation and checks public initialization state.
use reml_contracts::trait_environment::{PackageIdentity, TraitEnvironmentArtifact};
use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
use reml_lsp::server::run_stdio_server;
use reml_syntax::parser::{ParserDriver, ParserOptions, RunConfig};
use reml_analysis::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;

const JSONRPC_INVALID_PARAMS: i64 = -32602;
#[derive(Debug, Clone, PartialEq, Eq)]
struct DependencyTraitCatalogEntry {
    alias: String,
    artifact: TraitEnvironmentArtifact,
}
mod lsp {
    pub use reml_lsp::protocol;
}
#[path = "../src/server/dependency_catalog.rs"]
mod dependency_catalog;
#[path = "lsp_dependency_catalog/original.rs"]
mod original;

fn artifact() -> TraitEnvironmentArtifact {
    let source = "pub trait Show<T> { fn show(value: T) -> Int64; }\nimpl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }\n";
    let config = RunConfig::default();
    let module = ParserDriver::parse_with_options_and_run_config(
        source,
        ParserOptions::from_run_config(&config),
        config,
    )
    .value
    .unwrap();
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.is_success(), "{:?}", report.violations);
    export_trait_environment(
        &module,
        &report.typed_module,
        PackageIdentity {
            name: "dependency".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "registry:test".into(),
            checksum_sha256: "1".repeat(64),
        },
        "dependency",
        TraitArtifactFingerprints {
            compiler: "compiler:test".into(),
            stdlib: "stdlib:test".into(),
            source: "source:test".into(),
        },
    )
    .unwrap()
}

#[test]
fn catalog_shape_alias_io_limits_validation_and_priority_match_original() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name).to_string_lossy().into_owned();
    let valid = path("valid.json");
    let invalid = path("invalid.json");
    let tampered = path("tampered.json");
    let oversized = path("oversized.json");
    let value = artifact();
    fs::write(&valid, value.to_canonical_json().unwrap()).unwrap();
    fs::write(&invalid, b"{").unwrap();
    let mut wrong = serde_json::to_value(&value).unwrap();
    wrong["impl_set_sha256"] = json!("0".repeat(64));
    fs::write(&tampered, wrong.to_string()).unwrap();
    fs::File::create(&oversized)
        .unwrap()
        .set_len(reml_contracts::trait_environment::MAX_ARTIFACT_BYTES as u64 + 1)
        .unwrap();
    let missing = path("missing.json");
    let entries = [
        json!([]),
        json!(false),
        json!(null),
        json!([{}]),
        json!(["path"]),
        json!([{"alias":"Dep"}]),
        json!([{"path":valid}]),
        json!([{"alias":false,"path":valid}]),
        json!([{"alias":"Dep","path":false}]),
        json!([{"alias":"Dep","path":""}]),
        json!([{"alias":"","path":valid}]),
        json!([{"alias":"Dep","path":missing}]),
        json!([{"alias":"Dep","path":directory.path()}]),
        json!([{"alias":"Dep","path":invalid}]),
        json!([{"alias":"Dep","path":tampered}]),
        json!([{"alias":"Dep","path":oversized}]),
        json!([{"alias":"Dep","path":valid}]),
        json!([{"alias":"z","path":valid},{"alias":"a","path":valid}]),
        json!([{"alias":"a","path":valid},{"alias":"z","path":valid}]),
        json!([{"alias":"Dep","path":valid},{"alias":"Dep","path":missing}]),
        json!([{"alias":"Dep","path":invalid},{"alias":"Dep","path":valid}]),
    ];
    assert_eq!(
        original::load_dependency_trait_catalog(None),
        dependency_catalog::load_dependency_trait_catalog(None)
    );
    for entries in entries {
        let params = json!({"initializationOptions":{"reml":{"traitArtifacts":entries}}});
        let expected = original::load_dependency_trait_catalog(Some(&params));
        let actual = dependency_catalog::load_dependency_trait_catalog(Some(&params));
        assert_eq!(actual, expected, "{params}");
        if let Err(error) = actual {
            assert_eq!(error.code, -32602);
            assert_eq!(
                error.data.unwrap()["code"],
                "typeclass.lsp.artifact_invalid"
            );
        }
    }
    let params = json!({"initializationOptions":{"reml":{"traitArtifacts":[{"alias":"z","path":valid},{"alias":"a","path":valid}]}}});
    let catalog = dependency_catalog::load_dependency_trait_catalog(Some(&params)).unwrap();
    assert_eq!(
        catalog
            .iter()
            .map(|entry| entry.alias.as_str())
            .collect::<Vec<_>>(),
        ["a", "z"]
    );
    assert_eq!(catalog[0].artifact, value);
}

#[test]
fn failed_initialize_keeps_existing_dependency_catalog_for_implementation() {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), artifact().to_canonical_json().unwrap()).unwrap();
    let uri = "file:///workspace/consumer.reml";
    let source =
        "use package(Dep).dependency.{Show as Display}\nfn main() -> Int64 { Display.show(42) }\n";
    let character = "fn main() -> Int64 { Display.".len() + 1;
    let mut messages = vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"initializationOptions":{"reml":{"traitArtifacts":[{"alias":"Dep","path":file.path()}]}}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"initializationOptions":{"reml":{"traitArtifacts":[{"alias":"Other","path":file.path()},{"alias":"Other","path":file.path()}]}}}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":source}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"textDocument/implementation","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":character}}}),
    ];
    let namespace_source =
        "use package(Dep).dependency as Api\nfn main() -> Int64 { Api.Show.show(42) }\n";
    let wrong_module_source = concat!(
        "use package(Dep).unrelated as Api\n",
        "trait Show<T> { fn show(value: T) -> Int64; }\n",
        "impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }\n",
        "fn main() -> Int64 { Api.Show.show(42) }\n",
    );
    let unimported_source = "fn main() -> Int64 { Dep.Show.show(42) }\n";
    for (index, text) in [namespace_source, wrong_module_source, unimported_source]
        .into_iter()
        .enumerate()
    {
        let uri = format!("file:///workspace/dependency-{index}.reml");
        let line = text.lines().count() - 1;
        let character = text.lines().last().unwrap().find("show").unwrap() + 1;
        messages.push(json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":text}}}));
        messages.push(json!({"jsonrpc":"2.0","id":4 + index,"method":"textDocument/implementation","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}}));
    }
    messages.push(json!({"jsonrpc":"2.0","method":"exit"}));
    let mut input = Vec::new();
    for message in messages {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut reader = Cursor::new(output);
    let mut responses = Vec::new();
    while let Some(bytes) = read_lsp_frame(&mut reader).unwrap() {
        responses.push(serde_json::from_slice::<Value>(&bytes).unwrap());
    }
    assert_eq!(responses.len(), 10);
    assert!(responses[0].get("result").is_some());
    assert_eq!(
        responses[1]["error"]["data"]["code"],
        "typeclass.lsp.artifact_invalid"
    );
    assert_eq!(
        responses[1]["error"]["data"]["detail"],
        "dependency trait alias must be unique"
    );
    assert_eq!(responses[3]["error"]["code"], -32004);
    assert_eq!(
        responses[3]["error"]["data"]["code"],
        "typeclass.lsp.source_unavailable"
    );
    assert_eq!(responses[3]["error"]["data"]["alias"], "Dep");
    assert_eq!(responses[5]["error"], responses[3]["error"]);
    assert_eq!(responses[7]["result"], json!([]));
    assert_eq!(responses[9]["result"], json!([]));
}
