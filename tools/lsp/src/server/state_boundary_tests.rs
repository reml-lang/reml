//! Compares state creation, cloning, borrowing, and initialization updates and rejection order with the original implementation.
use super::dependency_catalog::load_dependency_trait_catalog;
use super::initialization::{build_initialize_response, build_initialize_result};
use super::*;
use crate::lsp::protocol::{JsonRpcId, JsonRpcResponse};
use crate::lsp::session::{DidOpenTextDocumentParams, TextDocumentItem};
use crate::parser::{ParserDriver, ParserOptions, RunConfig};
use crate::typeck::{
    export_trait_environment, TraitArtifactFingerprints, TypecheckConfig, TypecheckDriver,
};
use reml_contracts::trait_environment::PackageIdentity;
use serde_json::json;
mod original {
    use super::*;
    pub(super) fn build_initialize_response(
        id: crate::lsp::protocol::JsonRpcId,
        params: Option<Value>,
        state: &mut LspServerState,
    ) -> JsonRpcResponse {
        let incremental_enabled = params
            .as_ref()
            .and_then(|value| value.pointer("/initializationOptions/reml/incrementalCst"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        state.incremental.set_enabled(incremental_enabled);
        let catalog = match load_dependency_trait_catalog(params.as_ref()) {
            Ok(catalog) => catalog,
            Err(error) => return JsonRpcResponse::failure(id, error),
        };
        state.dependency_traits = catalog;
        JsonRpcResponse::success(id, build_initialize_result())
    }
}
impl LspServerState {
    fn original_new_for_comparison() -> Self {
        Self {
            session: LspSessionState::WaitingInitialized,
            documents: DocumentStore::new(),
            incremental: IncrementalLspStore::default(),
            dependency_traits: Vec::new(),
            project: project::ProjectContext::default(),
        }
    }
}
fn artifact() -> TraitEnvironmentArtifact {
    let source = "trait Show<T> { fn show(value: T) -> Int64; }\nimpl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }\n";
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
const URI: &str = "file:///state/日本😀.reml";
fn filled(artifact: TraitEnvironmentArtifact) -> LspServerState {
    let mut state = LspServerState::new();
    state.session = LspSessionState::ShutdownRequested;
    state.documents.apply_did_open(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: URI.into(),
            language_id: "reml".into(),
            version: 42,
            text: "fn value()=1\n".into(),
        },
    });
    state.incremental.set_enabled(true);
    state.incremental.open(URI, 42, "fn value()=1\n");
    state.incremental.store_semantic_tokens(URI, vec![0, 3, 5]);
    state
        .incremental
        .store_formatter_result(URI, json!({"cached":true}));
    state.dependency_traits.push(DependencyTraitCatalogEntry {
        alias: "Before".into(),
        artifact,
    });
    state
}
fn equal_state(a: &LspServerState, b: &LspServerState) {
    assert_eq!(a.session(), b.session());
    assert_eq!(a.documents(), b.documents());
    assert_eq!(a.dependency_traits, b.dependency_traits);
    assert_eq!(
        a.incremental.semantic_tokens(URI),
        b.incremental.semantic_tokens(URI)
    );
    assert_eq!(
        a.incremental.formatter_result(URI),
        b.incremental.formatter_result(URI)
    );
    assert_eq!(
        a.incremental.last_report(URI),
        b.incremental.last_report(URI)
    );
}
#[test]
fn public_state_new_default_clone_readonly_accessors_keep_identity_and_values() {
    let a = LspServerState::original_new_for_comparison();
    let b = LspServerState::new();
    let c = LspServerState::default();
    equal_state(&a, &b);
    equal_state(&b, &c);
    assert_eq!(b.session(), LspSessionState::WaitingInitialized);
    assert_eq!(b.documents().iter().count(), 0);
    assert!(b.dependency_traits.is_empty());
    assert!(std::ptr::eq(b.documents(), &b.documents));
    equal_state(&b, &b.clone());
}
#[test]
fn initialize_field_updates_refusals_priority_and_cache_match_original() {
    let directory = tempfile::tempdir().unwrap();
    let artifact = artifact();
    let ap = directory.path().join("artifact.json");
    let absent_manifest = directory.path().join("absent-manifest.json");
    std::fs::write(&ap, artifact.to_canonical_json().unwrap()).unwrap();
    for enabled in [false, true] {
        let cases = [
            None,
            Some(Value::Null),
            Some(json!({})),
            Some(json!({"initializationOptions":{"reml":{"incrementalCst":enabled}}})),
            Some(
                json!({"initializationOptions":{"reml":{"incrementalCst":enabled,"traitArtifacts":false,"guaranteeManifests":false}}}),
            ),
            Some(
                json!({"initializationOptions":{"reml":{"incrementalCst":enabled,"traitArtifacts":[{"alias":"Next","path":ap}],"guaranteeManifests":false}}}),
            ),
            Some(
                json!({"initializationOptions":{"reml":{"incrementalCst":enabled,"traitArtifacts":[{"alias":"Next","path":ap}],"guaranteeManifests":[absent_manifest]}}}),
            ),
        ];
        for (index, params) in cases.into_iter().enumerate() {
            for _ in 0..5 {
                let mut old = filled(artifact.clone());
                let mut current = old.clone();
                let docs = current.documents.clone();
                let a = original::build_initialize_response(
                    JsonRpcId::Number(1),
                    params.clone(),
                    &mut old,
                );
                let b = build_initialize_response(
                    JsonRpcId::Number(1),
                    params.clone(),
                    &mut current.incremental,
                    &mut current.dependency_traits,
                    &mut current.project,
                    &mut current.documents,
                );
                assert_eq!(a, b);
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
                equal_state(&old, &current);
                assert_eq!(current.session(), LspSessionState::ShutdownRequested);
                assert_eq!(current.documents, docs);
                match index {
                    4 => {
                        assert_eq!(current.dependency_traits[0].alias, "Before");
                        assert_eq!(b.error.as_ref().unwrap().code, -32602);
                    }
                    5 | 6 => {
                        assert!(b.error.is_none());
                        assert_eq!(current.dependency_traits[0].alias, "Next");
                    }
                    _ => {
                        assert!(b.error.is_none());
                        assert!(current.dependency_traits.is_empty());
                    }
                }
                if index >= 3 && enabled {
                    assert_eq!(
                        current.incremental.semantic_tokens(URI),
                        Some(vec![0, 3, 5])
                    );
                    assert_eq!(
                        current.incremental.formatter_result(URI),
                        Some(json!({"cached":true}))
                    );
                } else {
                    assert_eq!(current.incremental.semantic_tokens(URI), None);
                    assert_eq!(current.incremental.formatter_result(URI), None);
                }
            }
        }
    }
}
