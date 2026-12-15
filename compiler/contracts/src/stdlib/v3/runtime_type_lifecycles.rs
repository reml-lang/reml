use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{StdlibContractV3, SurfaceDeclaration, SurfaceKey, TypeLifecycleAbiContract};

pub const STDLIB_RUNTIME_TYPE_LIFECYCLES_SCHEMA_VERSION: &str =
    "reml.stdlib-runtime-type-lifecycles/1";

/// Auxiliary runtime carrier contract for existing types, independent of the type semantics registry.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeTypeLifecycleContract {
    pub surface_key: SurfaceKey,
    pub canonical_name: String,
    pub type_token: String,
    #[serde(flatten)]
    pub lifecycle: TypeLifecycleAbiContract,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeTypeLifecycleCatalog {
    pub schema_version: String,
    pub entries: Vec<RuntimeTypeLifecycleContract>,
}

pub fn runtime_type_lifecycle_catalog() -> RuntimeTypeLifecycleCatalog {
    serde_json::from_str(include_str!(
        "../../../data/stdlib_runtime_type_lifecycle_authoring.json"
    ))
    .expect("checked-in runtime type lifecycle authoring JSON")
}

pub fn validate_runtime_type_lifecycle_catalog(
    catalog: &RuntimeTypeLifecycleCatalog,
    contract: &StdlibContractV3,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if catalog.schema_version != STDLIB_RUNTIME_TYPE_LIFECYCLES_SCHEMA_VERSION {
        errors.push(format!(
            "runtime type lifecycle schema version mismatch: {}",
            catalog.schema_version
        ));
    }
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface))
        .collect::<BTreeMap<_, _>>();
    let mut keys = BTreeSet::new();
    let mut names = BTreeSet::new();
    for entry in &catalog.entries {
        if !keys.insert(&entry.surface_key) {
            errors.push(format!(
                "duplicate runtime type lifecycle surface: {}",
                entry.surface_key.0
            ));
        }
        if !names.insert(entry.canonical_name.as_str()) {
            errors.push(format!(
                "duplicate runtime type lifecycle name: {}",
                entry.canonical_name
            ));
        }
        let Some(surface) = surfaces.get(&entry.surface_key) else {
            errors.push(format!(
                "runtime type lifecycle surface is missing: {}",
                entry.surface_key.0
            ));
            continue;
        };
        let is_type = matches!(surface.declaration, SurfaceDeclaration::Type(_));
        if !is_type {
            errors.push(format!(
                "runtime lifecycle owner must be a type: {}",
                entry.surface_key.0
            ));
        }
        if entry.canonical_name.trim().is_empty() || entry.type_token.trim().is_empty() {
            errors.push(format!(
                "runtime lifecycle type identity is incomplete: {}",
                entry.surface_key.0
            ));
        }
        let lifecycle = &entry.lifecycle;
        let is_typed_arc = lifecycle.carrier == "typed-arc"
            && lifecycle.clone_strategy == "retain"
            && lifecycle.drop_strategy == "last-owner-release"
            && lifecycle
                .retain_symbol
                .as_deref()
                .is_some_and(|value| !value.is_empty())
            && lifecycle
                .release_symbol
                .as_deref()
                .is_some_and(|value| !value.is_empty());
        let is_unique_owner = lifecycle.carrier == "unique-owned-handle"
            && lifecycle.clone_strategy == "forbidden"
            && lifecycle.drop_strategy == "scope-release"
            && lifecycle.retain_symbol.is_none()
            && lifecycle
                .release_symbol
                .as_deref()
                .is_some_and(|value| !value.is_empty());
        if (!is_typed_arc && !is_unique_owner)
            || lifecycle.backend_lowering_status.trim().is_empty()
            || lifecycle.evidence_refs.is_empty()
            || lifecycle
                .evidence_refs
                .iter()
                .any(|value| value.trim().is_empty())
        {
            errors.push(format!(
                "invalid runtime type lifecycle: {}",
                entry.surface_key.0
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::authored_contract;

    #[test]
    fn validates_auxiliary_lifecycle_operations() {
        let catalog = runtime_type_lifecycle_catalog();
        validate_runtime_type_lifecycle_catalog(&catalog, &authored_contract())
            .expect("runtime type lifecycle must match v3 surfaces");
        let entry = catalog
            .entries
            .iter()
            .find(|entry| entry.surface_key.0 == "type:LexProfile")
            .expect("LexProfile lifecycle");
        assert_eq!(
            entry.lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_lex_profile_release_v1")
        );
        let run_config = catalog
            .entries
            .iter()
            .find(|entry| entry.surface_key.0 == "type:RunConfig")
            .expect("RunConfig lifecycle");
        assert_eq!(
            run_config.lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_run_config_release_v1")
        );
        let csv_reader = catalog
            .entries
            .iter()
            .find(|entry| entry.surface_key.0 == "type:CsvReader")
            .expect("CsvReader lifecycle");
        assert_eq!(csv_reader.lifecycle.carrier, "unique-owned-handle");
        assert_eq!(
            csv_reader.lifecycle.release_symbol.as_deref(),
            Some("reml_std_encode_csv_reader_release_v1")
        );
        let tools = catalog
            .entries
            .iter()
            .filter(|entry| entry.canonical_name.starts_with("std.tools."))
            .collect::<Vec<_>>();
        assert_eq!(tools.len(), 6);
        let diagnostic = tools
            .iter()
            .find(|entry| entry.type_token == "LspDiagnostic")
            .expect("LspDiagnostic lifecycle");
        assert_eq!(diagnostic.surface_key.0, "type:LspDiagnostic");
        assert_eq!(
            diagnostic.lifecycle.release_symbol.as_deref(),
            Some("reml_std_tools_lsp_diagnostic_release_v1")
        );
        let derive_model = tools
            .iter()
            .find(|entry| entry.type_token == "DeriveModel")
            .expect("DeriveModel lifecycle");
        assert_eq!(derive_model.surface_key.0, "type:DeriveModel");
        let capabilities = tools
            .iter()
            .find(|entry| entry.type_token == "LspCapabilities")
            .expect("LspCapabilities lifecycle");
        assert_eq!(capabilities.surface_key.0, "type:LspCapabilities");
        let stream = catalog
            .entries
            .iter()
            .filter(|entry| {
                entry.canonical_name.starts_with("std.parse.Stream")
                    || matches!(
                        entry.type_token.as_str(),
                        "Feeder" | "Continuation" | "LexerOutput"
                    )
            })
            .collect::<Vec<_>>();
        assert_eq!(stream.len(), 5);
        let continuation = stream
            .iter()
            .find(|entry| entry.type_token == "Continuation")
            .expect("Continuation lifecycle");
        assert_eq!(continuation.lifecycle.carrier, "unique-owned-handle");
        assert_eq!(continuation.lifecycle.clone_strategy, "forbidden");
        assert!(continuation.lifecycle.retain_symbol.is_none());
        assert_eq!(
            continuation.lifecycle.release_symbol.as_deref(),
            Some("reml_std_parse_stream_continuation_drop_v1")
        );
        let http_client = catalog
            .entries
            .iter()
            .find(|entry| entry.type_token == "Client")
            .expect("HTTP Client lifecycle");
        assert_eq!(http_client.lifecycle.carrier, "unique-owned-handle");
        assert_eq!(http_client.lifecycle.clone_strategy, "forbidden");
        assert!(http_client.lifecycle.retain_symbol.is_none());
        assert_eq!(
            http_client.lifecycle.release_symbol.as_deref(),
            Some("reml_std_net_http_client_drop_v1")
        );
        let actor_system = catalog
            .entries
            .iter()
            .find(|entry| entry.type_token == "ActorSystem")
            .expect("ActorSystem lifecycle");
        assert_eq!(actor_system.surface_key.0, "type:ActorSystem");
        assert_eq!(actor_system.lifecycle.carrier, "unique-owned-handle");
        assert_eq!(actor_system.lifecycle.clone_strategy, "forbidden");
        assert!(actor_system.lifecycle.retain_symbol.is_none());
        assert_eq!(
            actor_system.lifecycle.release_symbol.as_deref(),
            Some("reml_std_concurrency_actor_system_drop_v1")
        );
        let metrics_handle = catalog
            .entries
            .iter()
            .find(|entry| entry.type_token == "ChannelMetricsHandle")
            .expect("ChannelMetricsHandle lifecycle");
        assert_eq!(metrics_handle.surface_key.0, "type:ChannelMetricsHandle");
        assert_eq!(metrics_handle.lifecycle.carrier, "unique-owned-handle");
        assert_eq!(metrics_handle.lifecycle.clone_strategy, "forbidden");
        assert!(metrics_handle.lifecycle.retain_symbol.is_none());
        assert_eq!(
            metrics_handle.lifecycle.release_symbol.as_deref(),
            Some("reml_std_concurrency_channel_metrics_drop_v1")
        );
        let file = catalog
            .entries
            .iter()
            .find(|entry| entry.type_token == "File")
            .expect("File lifecycle");
        assert_eq!(file.surface_key.0, "type:File");
        assert_eq!(file.lifecycle.carrier, "unique-owned-handle");
        assert_eq!(file.lifecycle.clone_strategy, "forbidden");
        assert!(file.lifecycle.retain_symbol.is_none());
        assert_eq!(
            file.lifecycle.release_symbol.as_deref(),
            Some("reml_std_io_file_drop_v1")
        );
    }

    #[test]
    fn lifecycle_owners_cannot_become_value_producers() {
        let contract = authored_contract();
        let mut catalog = runtime_type_lifecycle_catalog();
        let derive_model = catalog
            .entries
            .iter_mut()
            .find(|entry| entry.type_token == "DeriveModel")
            .expect("DeriveModel lifecycle");
        derive_model.surface_key = SurfaceKey("value:std.tools.syntax.collect".into());
        let errors = validate_runtime_type_lifecycle_catalog(&catalog, &contract)
            .expect_err("value identity must not own a type lifecycle");
        assert!(errors.iter().any(|error| error.contains("must be a type")));
    }
}
