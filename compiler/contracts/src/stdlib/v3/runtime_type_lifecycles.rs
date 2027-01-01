use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{StdlibContractV3, SurfaceDeclaration, SurfaceKey};

pub const STDLIB_RUNTIME_TYPE_LIFECYCLES_SCHEMA_VERSION: &str =
    "reml.stdlib-runtime-type-lifecycles/1";

/// How values of a type are retained and released.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeLifecycleAbiContract {
    pub carrier: String,
    pub clone_strategy: String,
    pub drop_strategy: String,
    pub retain_symbol: Option<String>,
    pub release_symbol: Option<String>,
}

/// Runtime carrier of one standard type.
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
        let named =
            |symbol: &Option<String>| symbol.as_deref().is_some_and(|name| !name.is_empty());
        let incomplete = [
            &lifecycle.carrier,
            &lifecycle.clone_strategy,
            &lifecycle.drop_strategy,
        ]
        .iter()
        .any(|text| text.trim().is_empty());
        let inconsistent = match lifecycle.carrier.as_str() {
            "typed-arc"
            | "reml-generic-arc"
            | "refcounted-runtime-record"
            | "refcounted-runtime-closure" => {
                lifecycle.clone_strategy != "retain"
                    || lifecycle.drop_strategy != "last-owner-release"
                    || !named(&lifecycle.retain_symbol)
                    || !named(&lifecycle.release_symbol)
            }
            "unique-owned-handle" => {
                lifecycle.clone_strategy != "forbidden"
                    || lifecycle.retain_symbol.is_some()
                    || !named(&lifecycle.release_symbol)
            }
            // `ParseResult` is two words, and the backend calls its owner operations directly.
            "owned-aggregate-value" => false,
            // The backend skips retain and release for a carrier it does not know.
            _ => true,
        };
        if incomplete || inconsistent {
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
    use crate::stdlib::v3::{authored_contract, TypeDeclarationKind};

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

    /// A type without an entry is neither retained nor released by the backend. Every opaque type
    /// must therefore have one, unless its values do not own anything.
    #[test]
    fn every_opaque_type_declares_how_it_is_released() {
        // The backend or the type mapping decides these by itself.
        const DECIDED_ELSEWHERE: &[&str] = &[
            "type:Buffer",
            "type:CMutPtr",
            "type:CPtr",
            "type:ConstPtr",
            "type:Generator",
            "type:IoHandle",
            "type:Iter",
            "type:List",
            "type:Map",
            "type:MutPtr",
            "type:NonNullPtr",
            "type:Path",
            "type:PathBuf",
            "type:Ptr",
            "type:Queue",
            "type:ReadView",
            "type:Receiver",
            "type:Sender",
            "type:Set",
            "type:Slot",
            "type:Table",
            "type:Task",
            "type:Timestamp",
            "type:base.intrinsics.Held",
            "type:std.c.memory.COutputBuffer",
            "type:std.c.memory.ForeignPtr",
            "type:std.c.string.CStrView",
            "type:std.c.string.CString",
        ];
        let catalog = runtime_type_lifecycle_catalog();
        let declared = catalog
            .entries
            .iter()
            .map(|entry| entry.surface_key.0.as_str())
            .collect::<BTreeSet<_>>();
        let contract = authored_contract();
        let missing = contract
            .surfaces
            .iter()
            .filter(|surface| {
                matches!(
                    &surface.declaration,
                    SurfaceDeclaration::Type(declaration)
                        if matches!(&declaration.declaration, TypeDeclarationKind::Opaque { .. })
                )
            })
            .map(|surface| surface.key.0.as_str())
            .filter(|key| !declared.contains(key))
            .collect::<Vec<_>>();
        assert_eq!(missing, DECIDED_ELSEWHERE);
    }

    #[test]
    fn lifecycle_owners_cannot_become_value_producers() {
        let contract = authored_contract();
        let mut catalog = runtime_type_lifecycle_catalog();
        let lex_profile = catalog
            .entries
            .iter_mut()
            .find(|entry| entry.type_token == "LexProfile")
            .expect("LexProfile lifecycle");
        lex_profile.surface_key = SurfaceKey("value:std.parse.lexeme".into());
        let errors = validate_runtime_type_lifecycle_catalog(&catalog, &contract)
            .expect_err("value identity must not own a type lifecycle");
        assert!(errors.iter().any(|error| error.contains("must be a type")));
    }
}
