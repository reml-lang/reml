//! Module-level incremental cache skeleton (`body_key` / `interface_key` and atomic disk storage).
//!
//! Designed to mirror the integrity rules of `reml_execution::cache::CompileCache`:
//! content-addressed keys, atomic temp-dir publication with `sync_all`, and corruption detection.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(in crate::typeck) const MODULE_CACHE_FORMAT_VERSION: u32 = 1;
pub(in crate::typeck) const MODULE_CACHE_SCHEMA: &str = "reml.module-incremental-cache/1";
const COMPLETE_MANIFEST: &str = "complete.json";
const INTERFACE_FILE: &str = "interface.json";
const MIR_SHARD_FILE: &str = "mir_shard.json";

/// Inputs that determine whether a module's typecheck and MIR shard must be recomputed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::typeck) struct ModuleBodyInputs {
    pub(in crate::typeck) schema: String,
    pub(in crate::typeck) compiler_version: String,
    pub(in crate::typeck) mir_schema_version: String,
    pub(in crate::typeck) stdlib_revision: String,
    pub(in crate::typeck) target: String,
    pub(in crate::typeck) config_hash: String,
    pub(in crate::typeck) module_path: String,
    pub(in crate::typeck) source_sha256: String,
    /// Direct dependency module path -> its canonical `interface_key`.
    pub(in crate::typeck) dependency_interfaces: BTreeMap<String, String>,
}

impl ModuleBodyInputs {
    pub(in crate::typeck) fn body_key(&self) -> String {
        let encoded =
            serde_json::to_vec(self).expect("module body inputs must serialize deterministically");
        sha256_hex(&encoded)
    }
}

/// Canonical summary of a module's externally observable interface for early cutoff.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::typeck) struct ModuleInterfaceSummary {
    pub(in crate::typeck) module_path: String,
    /// Public function name -> canonical fingerprint of signature + inferred effect summary.
    pub(in crate::typeck) public_functions: BTreeMap<String, String>,
    /// Public value name -> canonical fingerprint of type + effect summary + comptime value.
    pub(in crate::typeck) public_values: BTreeMap<String, String>,
    /// Type declaration name -> canonical layout/signature fingerprint.
    pub(in crate::typeck) type_declarations: BTreeMap<String, String>,
    /// Sorted canonical fingerprints of impl headers, where clauses, and associated items.
    pub(in crate::typeck) trait_implementations: Vec<String>,
    /// Reexported spelling -> canonical target identity.
    pub(in crate::typeck) reexports: BTreeMap<String, String>,
}

impl ModuleInterfaceSummary {
    pub(in crate::typeck) fn interface_key(&self) -> String {
        let mut canonical = self.clone();
        canonical.trait_implementations.sort();
        canonical.trait_implementations.dedup();
        let encoded = serde_json::to_vec(&canonical)
            .expect("module interface summary must serialize deterministically");
        sha256_hex(&encoded)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::typeck) struct ModuleCacheManifest {
    pub(in crate::typeck) format_version: u32,
    pub(in crate::typeck) body_key: String,
    pub(in crate::typeck) interface_key: String,
    pub(in crate::typeck) interface_sha256: String,
    pub(in crate::typeck) mir_shard_sha256: String,
    pub(in crate::typeck) created_unix_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::typeck) struct CachedModuleEntry {
    pub(in crate::typeck) manifest: ModuleCacheManifest,
    pub(in crate::typeck) interface_bytes: Vec<u8>,
    pub(in crate::typeck) mir_shard_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::typeck) enum ModuleCacheLookup {
    Hit(CachedModuleEntry),
    Miss,
    Corrupt(String),
}

#[derive(Debug, Clone)]
pub(in crate::typeck) struct ModuleIncrementalCache {
    root: PathBuf,
}

impl ModuleIncrementalCache {
    pub(in crate::typeck) fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub(in crate::typeck) fn entry_dir(&self, body_key: &str) -> PathBuf {
        self.root.join("modules").join("v1").join(body_key)
    }

    pub(in crate::typeck) fn lookup(&self, body_key: &str) -> io::Result<ModuleCacheLookup> {
        let entry = self.entry_dir(body_key);
        let manifest_path = entry.join(COMPLETE_MANIFEST);
        if !manifest_path.is_file() {
            return Ok(ModuleCacheLookup::Miss);
        }
        let manifest: ModuleCacheManifest = match serde_json::from_slice(&fs::read(&manifest_path)?)
        {
            Ok(value) => value,
            Err(error) => {
                return Ok(ModuleCacheLookup::Corrupt(format!(
                    "manifest parse error: {error}"
                )))
            }
        };
        if manifest.format_version != MODULE_CACHE_FORMAT_VERSION {
            return Ok(ModuleCacheLookup::Corrupt(format!(
                "unsupported format version {}",
                manifest.format_version
            )));
        }
        if manifest.body_key != body_key {
            return Ok(ModuleCacheLookup::Corrupt("body_key mismatch".into()));
        }
        let interface_path = entry.join(INTERFACE_FILE);
        let mir_shard_path = entry.join(MIR_SHARD_FILE);
        if !interface_path.is_file() || !mir_shard_path.is_file() {
            return Ok(ModuleCacheLookup::Corrupt("missing cache payload".into()));
        }
        let interface_bytes = fs::read(interface_path)?;
        if sha256_hex(&interface_bytes) != manifest.interface_sha256 {
            return Ok(ModuleCacheLookup::Corrupt(
                "interface sha256 mismatch".into(),
            ));
        }
        let mir_shard_bytes = fs::read(mir_shard_path)?;
        if sha256_hex(&mir_shard_bytes) != manifest.mir_shard_sha256 {
            return Ok(ModuleCacheLookup::Corrupt(
                "mir_shard sha256 mismatch".into(),
            ));
        }
        Ok(ModuleCacheLookup::Hit(CachedModuleEntry {
            manifest,
            interface_bytes,
            mir_shard_bytes,
        }))
    }

    pub(in crate::typeck) fn publish(
        &self,
        body_key: &str,
        interface_key: &str,
        interface_bytes: &[u8],
        mir_shard_bytes: &[u8],
    ) -> io::Result<()> {
        let entry = self.entry_dir(body_key);
        let parent = entry
            .parent()
            .expect("module cache entry directory must have a parent");
        fs::create_dir_all(parent)?;
        if entry.exists() {
            return Ok(());
        }
        let temp = tempfile::Builder::new()
            .prefix(&format!(".tmp-{}-", &body_key[..body_key.len().min(12)]))
            .tempdir_in(parent)?;

        write_synced(&temp.path().join(INTERFACE_FILE), interface_bytes)?;
        write_synced(&temp.path().join(MIR_SHARD_FILE), mir_shard_bytes)?;
        let manifest = ModuleCacheManifest {
            format_version: MODULE_CACHE_FORMAT_VERSION,
            body_key: body_key.to_owned(),
            interface_key: interface_key.to_owned(),
            interface_sha256: sha256_hex(interface_bytes),
            mir_shard_sha256: sha256_hex(mir_shard_bytes),
            created_unix_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        let manifest_bytes = serde_json::to_vec(&manifest)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        write_synced(&temp.path().join(COMPLETE_MANIFEST), &manifest_bytes)?;
        sync_directory(temp.path())?;

        match fs::rename(temp.path(), &entry) {
            Ok(()) => {
                let _ = sync_directory(parent);
                Ok(())
            }
            Err(_) if entry.is_dir() => Ok(()),
            Err(error) => Err(error),
        }
    }
}

pub(in crate::typeck) fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Extracts a canonical interface summary from a checked source module.
pub(super) fn extract_interface_summary(
    source: &super::SourceModuleInput<'_>,
    report: &super::TypecheckReport,
    reexports: &super::SourceReexports,
) -> ModuleInterfaceSummary {
    let mut public_functions = BTreeMap::new();
    for function in report
        .typed_module
        .functions
        .iter()
        .filter(|function| function.is_public)
    {
        let scheme = report
            .source_function_schemes
            .get(&function.name)
            .map(|scheme| format!("{scheme:?}"))
            .unwrap_or_default();
        let entry = format!(
            "scheme:{scheme}|eff:{:?}|unresolved:{}",
            function.effects, function.unresolved_effects
        );
        public_functions.insert(function.name.clone(), sha256_hex(entry.as_bytes()));
    }

    let mut public_values = BTreeMap::new();
    for (name, _) in super::public_value_declarations(source) {
        let scheme = report
            .source_value_schemes
            .get(&name)
            .map(|scheme| format!("{scheme:?}"))
            .unwrap_or_default();
        let comptime = report
            .source_comptime_values
            .get(&name)
            .and_then(|value| super::super::comptime::encode_package_value(value))
            .map(|encoded| format!("{encoded:?}"))
            .unwrap_or_default();
        let entry = format!("scheme:{scheme}|comptime:{comptime}");
        public_values.insert(name, sha256_hex(entry.as_bytes()));
    }

    let mut type_declarations = BTreeMap::new();
    for decl in &source.module.decls {
        let name = match &decl.kind {
            crate::parser::ast::DeclKind::Type { decl } => Some(decl.name.name.as_str()),
            crate::parser::ast::DeclKind::Struct(decl) => Some(decl.name.name.as_str()),
            crate::parser::ast::DeclKind::Enum(decl) => Some(decl.name.name.as_str()),
            _ => None,
        };
        if let Some(name) = name {
            type_declarations.insert(name.to_owned(), sha256_hex(format!("{decl:?}").as_bytes()));
        }
    }

    let mut trait_implementations = report
        .source_implementations
        .entries
        .iter()
        .map(|entry| sha256_hex(format!("{entry:?}").as_bytes()))
        .collect::<Vec<_>>();
    trait_implementations.sort();
    trait_implementations.dedup();

    let prefix = format!("{}.", source.module_path);
    let reexport_map = reexports
        .items
        .iter()
        .filter(|(spelling, _)| spelling.starts_with(&prefix))
        .map(|(spelling, target)| (spelling.clone(), target.clone()))
        .collect();

    ModuleInterfaceSummary {
        module_path: source.module_path.to_owned(),
        public_functions,
        public_values,
        type_declarations,
        trait_implementations,
        reexports: reexport_map,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::typeck) struct CachedCheckedModule {
    pub(in crate::typeck) status: super::super::TypecheckStatus,
    pub(in crate::typeck) functions: Vec<super::super::TypedFunctionSummary>,
    pub(in crate::typeck) typed_module: crate::semantics::typed::TypedModule,
    pub(in crate::typeck) mir: crate::semantics::mir::MirModule,
    pub(in crate::typeck) used_impls: Vec<String>,
    pub(in crate::typeck) qualified_call_table:
        BTreeMap<String, crate::semantics::mir::MirQualifiedCall>,
    pub(in crate::typeck) local_references:
        std::collections::HashMap<String, std::collections::HashSet<crate::span::Span>>,
    pub(in crate::typeck) source_function_schemes:
        std::collections::HashMap<String, crate::typeck::Scheme>,
    pub(in crate::typeck) source_value_schemes:
        std::collections::HashMap<String, crate::typeck::Scheme>,
}

/// Computes `body_key` for a module given already-resolved dependency interface keys.
pub(super) fn compute_body_key(
    source: &super::SourceModuleInput<'_>,
    dependency_interfaces: BTreeMap<String, String>,
    config: &super::TypecheckConfig,
    config_hash: &str,
    target: &str,
) -> String {
    let source_sha256 = match source.source {
        Some(text) => sha256_hex(text.as_bytes()),
        None => sha256_hex(format!("{:?}", source.module).as_bytes()),
    };
    let inputs = ModuleBodyInputs {
        schema: MODULE_CACHE_SCHEMA.into(),
        compiler_version: env!("CARGO_PKG_VERSION").into(),
        mir_schema_version: reml_mir::MIR_SCHEMA_VERSION.into(),
        stdlib_revision: reml_contracts::stdlib::v3::STDLIB_CONTRACT_V3_SCHEMA_VERSION.into(),
        target: target.to_owned(),
        config_hash: config_hash.to_owned(),
        module_path: source.module_path.to_owned(),
        source_sha256,
        dependency_interfaces,
    };
    let _ = config;
    inputs.body_key()
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(not(windows))]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(windows)]
fn sync_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_inputs(source_sha: &str, dep_iface: &str) -> ModuleBodyInputs {
        let mut dependency_interfaces = BTreeMap::new();
        dependency_interfaces.insert("Bench.Mod00".into(), dep_iface.into());
        ModuleBodyInputs {
            schema: MODULE_CACHE_SCHEMA.into(),
            compiler_version: "0.0.0".into(),
            mir_schema_version: reml_mir::MIR_SCHEMA_VERSION.into(),
            stdlib_revision: "current".into(),
            target: "aarch64-apple-darwin".into(),
            config_hash: "cfg-0".into(),
            module_path: "Bench.Mod01".into(),
            source_sha256: source_sha.into(),
            dependency_interfaces,
        }
    }

    #[test]
    fn body_key_changes_on_source_or_dependency_interface_change() {
        let base = sample_inputs("src-a", "iface-1").body_key();
        let same = sample_inputs("src-a", "iface-1").body_key();
        let src_changed = sample_inputs("src-b", "iface-1").body_key();
        let dep_changed = sample_inputs("src-a", "iface-2").body_key();

        assert_eq!(base, same);
        assert_ne!(base, src_changed);
        assert_ne!(base, dep_changed);
    }

    #[test]
    fn interface_key_is_canonical_and_supports_early_cutoff() {
        let mut a = ModuleInterfaceSummary {
            module_path: "Bench.Mod00".into(),
            public_functions: BTreeMap::from([("f".into(), "sig:int->int;eff:pure".into())]),
            trait_implementations: vec!["impl-b".into(), "impl-a".into()],
            ..ModuleInterfaceSummary::default()
        };
        let b = ModuleInterfaceSummary {
            module_path: "Bench.Mod00".into(),
            public_functions: BTreeMap::from([("f".into(), "sig:int->int;eff:pure".into())]),
            trait_implementations: vec!["impl-a".into(), "impl-b".into()],
            ..ModuleInterfaceSummary::default()
        };
        assert_eq!(a.interface_key(), b.interface_key());

        a.public_functions
            .insert("f".into(), "sig:int->int;eff:io".into());
        assert_ne!(a.interface_key(), b.interface_key());
    }

    #[test]
    fn publish_lookup_and_corruption_detection() {
        let root = tempfile::tempdir().unwrap();
        let cache = ModuleIncrementalCache::new(root.path());
        let body_key = sample_inputs("src-a", "iface-1").body_key();
        let interface = ModuleInterfaceSummary {
            module_path: "Bench.Mod01".into(),
            ..ModuleInterfaceSummary::default()
        };
        let iface_key = interface.interface_key();
        let iface_bytes = serde_json::to_vec(&interface).unwrap();
        let mir_bytes = br#"{"schema":"frontend-mir/0.8","functions":[]}"#;

        assert_eq!(cache.lookup(&body_key).unwrap(), ModuleCacheLookup::Miss);
        cache
            .publish(&body_key, &iface_key, &iface_bytes, mir_bytes)
            .unwrap();

        match cache.lookup(&body_key).unwrap() {
            ModuleCacheLookup::Hit(entry) => {
                assert_eq!(entry.manifest.interface_key, iface_key);
                assert_eq!(entry.interface_bytes, iface_bytes);
                assert_eq!(entry.mir_shard_bytes, mir_bytes);
            }
            other => panic!("expected Hit, got {other:?}"),
        }

        // Tamper with the stored MIR shard and confirm corruption is reported.
        fs::write(cache.entry_dir(&body_key).join(MIR_SHARD_FILE), b"corrupt").unwrap();
        assert!(matches!(
            cache.lookup(&body_key).unwrap(),
            ModuleCacheLookup::Corrupt(_)
        ));
    }

    #[test]
    fn mir_and_typed_module_round_trip_serde_json() {
        let parsed = crate::parser::ParserDriver::parse("pub fn add(x: int) -> int = x + 1\n");
        let module = parsed.value.expect("parse should succeed");
        let report = crate::typeck::TypecheckDriver::infer_module(
            Some(&module),
            &crate::typeck::TypecheckConfig::default(),
        );
        let mir_json = serde_json::to_vec(&report.mir).expect("serialize MirModule");
        let mir_roundtrip: crate::semantics::mir::MirModule =
            serde_json::from_slice(&mir_json).expect("deserialize MirModule");
        assert_eq!(mir_roundtrip.functions.len(), report.mir.functions.len());

        let typed_json =
            serde_json::to_vec(&report.typed_module).expect("serialize TypedModule");
        let typed_roundtrip: crate::semantics::typed::TypedModule =
            serde_json::from_slice(&typed_json).expect("deserialize TypedModule");
        assert_eq!(
            typed_roundtrip.functions.len(),
            report.typed_module.functions.len()
        );
    }
}
