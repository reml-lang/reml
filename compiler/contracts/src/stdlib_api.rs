//! Canonical manifest contract for Reml standard APIs.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

// These names also occur in the frozen logical product projections.
const RETIRED_CLOCK_OPERATIONS: [&str; 2] = ["std.time.monotonic_now", "std.time.timestamp_now"];

const RETIRED_COLLECTION_OPERATIONS: &[(&str, &str)] = &[
    (
        "std.collections.iter.collect_vec",
        "Iter.collect_vec は廃止されました。Iter.collect_buffer に移行してください。",
    ),
    (
        "std.collections.cell.new_cell",
        "Cell.new_cell は廃止されました。Slot(value) に移行してください。",
    ),
    (
        "std.collections.cell.get",
        "Cell.get は廃止されました。slot.value に移行してください。",
    ),
    (
        "std.collections.cell.set",
        "Cell.set は廃止されました。slot.value = value に移行してください。",
    ),
    (
        "std.collections.ref.new_ref",
        "Ref.new_ref は廃止されました。Slot(value) に移行してください。",
    ),
    (
        "std.collections.ref.clone_ref",
        "Ref.clone_ref は廃止されました。所有ハンドルで Slot.share に移行してください。",
    ),
    (
        "std.collections.ref.get",
        "Ref.get は廃止されました。要素型に応じて slot.value、Slot.freeze、Slot.borrow を使ってください。",
    ),
    (
        "std.collections.ref.set",
        "Ref.set は廃止されました。slot.value = value に移行してください。",
    ),
    (
        "std.collections.ref.borrow",
        "Ref.borrow は廃止されました。Slot.borrow に移行してください。",
    ),
    (
        "std.collections.ref.borrow_mut",
        "Ref.borrow_mut は廃止されました。書き込みには &write Slot<T> を使ってください。",
    ),
    (
        "std.collections.vec.new",
        "Vec.new は廃止されました。Buffer([]) に移行してください。",
    ),
    (
        "std.collections.vec.push",
        "Vec.push は廃止されました。Buffer.push に移行し、更新後も元の所有ハンドルを使ってください。",
    ),
    (
        "std.collections.vec.pop",
        "Vec.pop は廃止されました。Buffer.pop に移行してください。",
    ),
    (
        "std.collections.vec.with_capacity",
        "Vec.with_capacity は廃止されました。Buffer.with_capacity に移行してください。",
    ),
    (
        "std.collections.vec.collect_from",
        "Vec.collect_from は廃止されました。Buffer.from_iter の Result を処理してください。",
    ),
    (
        "std.collections.table.to_map",
        "Table.to_map は廃止されました。不変なキーと値のコピーには Table.freeze を使ってください。",
    ),
];

/// 移行前の標準コレクションの呼び出しに対応する診断を返す。
pub fn retired_collection_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_COLLECTION_OPERATIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

const RETIRED_UTF8_CONVERSIONS: &[(&str, &str)] = &[
    (
        "std.text.as_bytes",
        "Text.as_bytes は std.text.utf8.encode へ移行してください。",
    ),
    (
        "std.text.bytes.from_slice",
        "Bytes.from_slice は std.text.utf8.encode へ移行してください。",
    ),
    (
        "std.text.bytes.decode_utf8",
        "Bytes.decode_utf8 は std.text.utf8.decode へ移行してください。",
    ),
];

/// 旧名で生成された MIR の診断に使う正準の変換先を返す。
pub fn retired_utf8_conversion_message(id: StdApiId) -> Option<&'static str> {
    RETIRED_UTF8_CONVERSIONS
        .iter()
        .find_map(|&(path, message)| (id == StdApiId::from_canonical_path(path)).then_some(message))
}

/// Owner of the standard I/O effect, distinct from any source-defined `Io` declaration.
pub const STANDARD_IO_EFFECT_OWNER: &str = "stdlib::std.io::Io";

/// Recognizes the source effect operation that delegates to `std.time.sleep`.
pub fn is_time_sleep_effect(operation: &str) -> bool {
    matches!(
        operation,
        "Time::sleep" | "Time.sleep" | "std::time::sleep" | "std.time.sleep"
    )
}

use serde::{Deserialize, Serialize};
use serde_json::Value;

use reml_api_ids::StdApiId;

/// canonical manifest schema version.
pub const STDLIB_API_MANIFEST_SCHEMA_VERSION: &str = "reml.std-api-manifest/1";

/// Category of a standard API entry.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StdApiCategory {
    Value,
    Type,
    Constructor,
}

/// Standard API availability classes for the initial Wasm target.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StdApiTargetAvailability {
    /// Implemented in the portable guest runtime without a host import.
    Pure,
    /// Requires a WASI 0.2 capability or import.
    WasiP2,
    /// Available only on native targets. Wasm rejects it at compile time.
    NativeOnly,
    /// Rejected at compile time as unsupported in the initial M2 release.
    UnsupportedInitial,
}

impl StdApiTargetAvailability {
    /// Classifies a canonical value path under the initial Wasm target policy.
    pub fn for_source_path(path: &str) -> Option<Self> {
        if !path.starts_with("std.")
            || RETIRED_CLOCK_OPERATIONS.contains(&path)
            || matches!(
                path,
                "std.parse.stream.continuation" | "std.parse.stream.continuation_v2"
            )
            || RETIRED_COLLECTION_OPERATIONS
                .iter()
                .chain(RETIRED_UTF8_CONVERSIONS)
                .any(|(retired, _)| *retired == path)
        {
            return None;
        }
        if matches!(
            path,
            "std.observability.log.event"
                | "std.observability.log.field"
                | "std.observability.log.error"
        ) {
            return Some(Self::Pure);
        }
        if crate::stdlib::v3::is_text_float_conversion_operation(path)
            || crate::stdlib::v3::is_text_position_operation(path)
            || crate::stdlib::v3::is_text_utf8_conversion_operation(path)
            || crate::stdlib::v3::parse_stream_terminal_owns_continuation(path)
            || [
                "std.collections.iter.empty",
                "std.collections.iter.enumerate",
                "std.collections.iter.once",
                "std.collections.iter.try_unfold",
                "std.collections.iter.collect_table",
                "std.db.migration.diff_to_table",
                "std.collections.table.load_csv",
                "std.collections.table.load_csv_with_header",
                "std.io.buffered",
                "std.io.create",
                "std.io.decode_options_default",
                "std.io.decode_stream",
                "std.io.encode_options_default",
                "std.io.encode_stream",
                "std.io.log_io",
                "std.io.open",
                "std.io.read_line",
                "std.io.reader_open",
                "std.io.sync_all",
                "std.io.sync_data",
                "std.io.with_lines",
                "std.io.with_stdin_lines",
                "std.io.with_reader",
                "std.io.with_writer",
                "std.io.writer_create",
                "std.io.fs.atomic_replace",
                "std.io.fs.copy_file",
                "std.io.fs.create_dir",
                "std.io.fs.metadata",
                "std.io.fs.move_path",
                "std.io.fs.read_dir",
                "std.io.fs.remove",
                "std.io.fs.temp_dir",
                "std.io.fs.walk",
                "std.io.read_bytes",
                "std.io.read_text",
                "std.io.stream.flush",
                "std.io.stream.close",
                "std.io.stream.open_reader",
                "std.io.stream.open_writer",
                "std.io.stream.read",
                "std.io.stream.read_exact",
                "std.io.stream.write",
                "std.io.stream.write_all",
                "std.io.write_bytes",
                "std.io.write_text",
                "std.io.write_text_with_options",
                "std.io.append_text",
                "std.math.mean",
                "std.math.variance",
                "std.math.bits.count_ones",
                "std.math.bits.is_set",
                "std.math.bits.logical_shift_right",
                "std.math.bits.lowest_one_mask",
                "std.math.bits.trailing_zeros",
                "std.math.modular.mul",
                "std.math.modular.pow",
                "std.math.div_ceil",
                "std.collections.iter.range",
                "std.math.checked.pow",
                "std.math.checked.shl",
                "std.math.checked.shr",
                "std.path.components",
                "std.path.extension",
                "std.path.filename",
                "std.path.is_absolute",
                "std.path.join",
                "std.path.normalize_lexically",
                "std.path.parent",
                "std.path.parse",
                "std.path.resolve_under",
                "std.text.generate",
                "std.text.unicode.find_canonical",
                "std.text.utf8.decoder_lossy",
                "std.time.elapsed",
                "std.time.instant_now",
                "std.time.now",
            ]
            .contains(&path)
            || crate::float_math::complex::Operation::from_path(path).is_some()
            || crate::float_math::scalar::Operation::from_path(path).is_some()
        {
            return Some(Self::UnsupportedInitial);
        }
        if path.starts_with("std.interop.")
            || path.starts_with("std.platform.")
            || path.starts_with("std.system.env.")
            || path == "std.system.runtime.plugin.invoke"
            || matches!(
                path,
                "std.io.watch"
                    | "std.io.watch_with_limits"
                    | "std.io.dispatch_watcher"
                    | "std.io.request_watch_stop"
                    | "std.io.close_watcher"
                    | "std.encode.csv.reader"
                    | "std.encode.csv.reader_with_mode"
                    | "std.encode.csv.read_record"
            )
        {
            return Some(Self::NativeOnly);
        }
        if ["std.io.", "std.path.", "std.time.", "std.db."]
            .iter()
            .any(|prefix| path.starts_with(prefix))
            || path.starts_with("std.system.config.")
        {
            return Some(Self::WasiP2);
        }
        if [
            "std.collections.array.",
            "std.collections.buffer.",
            "std.collections.queue.",
            "std.collections.read_view.",
            "std.collections.slot.",
            "std.collections.table.",
            "std.concurrency.",
            "std.net.",
            "std.observability.",
            "std.testing.",
            "std.tools.",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        {
            return Some(Self::UnsupportedInitial);
        }
        Some(Self::Pure)
    }
}

/// Entry in the canonical manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdApiEntry {
    pub category: StdApiCategory,
    pub source_path: String,
    /// Stable contract path when it differs from the public source path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_path: Option<String>,
    pub owner_namespace: String,
    pub runtime_owner: String,
}

impl StdApiEntry {
    /// Returns the path used in contract keys and value IDs.
    pub fn identity_path(&self) -> &str {
        self.identity_path.as_deref().unwrap_or(&self.source_path)
    }

    /// Returns the stable ID of a value entry.
    pub fn id(&self) -> Option<StdApiId> {
        (self.category == StdApiCategory::Value)
            .then(|| StdApiId::from_canonical_path(self.identity_path()))
    }
}

/// Manifest counts by category.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StdApiManifestCounts {
    pub values: usize,
    pub types: usize,
    pub constructors: usize,
    pub total: usize,
}

/// Complete canonical manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdApiManifest {
    pub schema_version: String,
    pub source: String,
    pub counts: StdApiManifestCounts,
    pub entries: Vec<StdApiEntry>,
}

/// Loads the checked-in canonical manifest.
pub fn manifest() -> StdApiManifest {
    serde_json::from_str(include_str!("../data/stdlib_api_manifest.json"))
        .expect("checked-in stdlib API manifestはschemaに適合する")
}

/// Returns the stable operation path for a `StdApiId`.
///
/// The physical manifest and the logical functions retained in the product
/// projection distinguish canonical IDs from surfaces actually implemented by an engine.
pub fn canonical_value_path(id: StdApiId) -> Option<String> {
    if retired_collection_message(id).is_some() || retired_utf8_conversion_message(id).is_some() {
        return None;
    }
    canonical_value_paths()
        .get(&id)
        .map(String::as_str)
        .or_else(|| crate::stdlib::v3::official_parse_value_path(id))
        .or_else(|| crate::stdlib::v3::runtime_profile_operation(id).map(|(_, path)| path))
        .or_else(|| logical_function_paths().get(&id).map(String::as_str))
        .map(str::to_owned)
}

/// Value paths of the canonical manifest. Interpreters resolve an operation on every call,
/// so the checked-in JSON is parsed only once per process.
fn canonical_value_paths() -> &'static HashMap<StdApiId, String> {
    static PATHS: OnceLock<HashMap<StdApiId, String>> = OnceLock::new();
    PATHS.get_or_init(|| {
        let mut paths = HashMap::new();
        for entry in manifest().entries {
            if entry.category != StdApiCategory::Value {
                continue;
            }
            if let Some(id) = entry.id() {
                paths
                    .entry(id)
                    .or_insert_with(|| entry.identity_path.unwrap_or(entry.source_path));
            }
        }
        paths
    })
}

/// Function paths retained in the logical product projections.
fn logical_function_paths() -> &'static HashMap<StdApiId, String> {
    static PATHS: OnceLock<HashMap<StdApiId, String>> = OnceLock::new();
    PATHS.get_or_init(|| {
        let mut paths = HashMap::new();
        for source in [
            include_str!("../data/stdlib/logical/products/portable-std.json"),
            include_str!("../data/stdlib/logical/products/runtime-profile.json"),
            include_str!("../data/stdlib/logical/products/official-package.json"),
            include_str!("../data/stdlib/logical/products/internal.json"),
        ] {
            let product: Value = serde_json::from_str(source)
                .expect("checked-in product projectionはJSONとして妥当");
            let Some(entries) = product.get("entries").and_then(Value::as_array) else {
                continue;
            };
            for entry in entries {
                let field = |name| entry.get(name).and_then(Value::as_str);
                if let (Some("function"), Some(path)) = (field("kind"), field("canonicalName")) {
                    if !RETIRED_CLOCK_OPERATIONS.contains(&path) {
                        paths
                            .entry(StdApiId::from_canonical_path(path))
                            .or_insert_with(|| path.to_owned());
                    }
                }
            }
        }
        paths
    })
}

/// Checks whether the path and ID identify the same value entry in the canonical manifest.
pub fn is_canonical_value_operation(path: &str, id: StdApiId) -> bool {
    canonical_value_path(id).is_some_and(|canonical| canonical == path)
}

/// Validates manifest structure and key and ID uniqueness.
pub fn validate_manifest(manifest: &StdApiManifest) -> Result<(), String> {
    if manifest.schema_version != STDLIB_API_MANIFEST_SCHEMA_VERSION {
        return Err(format!("未対応schema version: {}", manifest.schema_version));
    }
    if manifest.counts.total != manifest.entries.len() {
        return Err("manifest total countがentriesと一致しません".to_string());
    }

    let mut keys = BTreeSet::new();
    let mut ids = BTreeMap::new();
    let mut counts = StdApiManifestCounts {
        values: 0,
        types: 0,
        constructors: 0,
        total: manifest.entries.len(),
    };
    for entry in &manifest.entries {
        let key = format!("{:?}:{}", entry.category, entry.source_path);
        if !keys.insert(key.clone()) {
            return Err(format!("manifest key重複: {key}"));
        }
        match entry.category {
            StdApiCategory::Value => {
                counts.values += 1;
                let id = entry.id().expect("value entryにはIDがある");
                if let Some(previous) = ids.insert(id, entry.source_path.as_str()) {
                    return Err(format!(
                        "StdApiId collision: {previous} / {}",
                        entry.source_path
                    ));
                }
                if !entry.source_path.starts_with("std.") {
                    return Err(format!(
                        "value canonical pathがstd.*ではありません: {}",
                        entry.source_path
                    ));
                }
            }
            StdApiCategory::Type => counts.types += 1,
            StdApiCategory::Constructor => counts.constructors += 1,
        }
    }
    if counts != manifest.counts {
        return Err("manifestの分類別countが一致しません".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_clock_names_have_no_executable_identity() {
        for path in RETIRED_CLOCK_OPERATIONS {
            assert_eq!(
                canonical_value_path(StdApiId::from_canonical_path(path)),
                None
            );
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn retired_collections_are_absent_from_current_and_frozen_projections() {
        for &(path, hint) in RETIRED_COLLECTION_OPERATIONS {
            let id = StdApiId::from_canonical_path(path);
            assert_eq!(retired_collection_message(id), Some(hint));
            assert_eq!(canonical_value_path(id), None);
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn retired_utf8_names_do_not_resolve_to_executable_operations() {
        for &(path, hint) in RETIRED_UTF8_CONVERSIONS {
            let id = StdApiId::from_canonical_path(path);
            assert_eq!(retired_utf8_conversion_message(id), Some(hint));
            assert_eq!(canonical_value_path(id), None);
            assert_eq!(StdApiTargetAvailability::for_source_path(path), None);
        }
    }

    #[test]
    fn checked_in_manifest_is_unique_and_complete() {
        let manifest = manifest();
        assert_eq!(manifest.counts.values, 1_164);
        assert_eq!(manifest.counts.types, 570);
        assert_eq!(manifest.counts.constructors, 585);
        assert_eq!(manifest.counts.total, 2_319);
        validate_manifest(&manifest).expect("canonical manifestは有効であること");
    }

    #[test]
    fn std_math_observed_inventory_matches_the_shared_contract() {
        let manifest = manifest();
        let observed = manifest
            .entries
            .iter()
            .filter(|entry| {
                entry.category == StdApiCategory::Value
                    && entry.source_path.starts_with("std.math.")
            })
            .map(|entry| entry.source_path.clone())
            .collect::<BTreeSet<_>>();
        let authored = crate::stdlib::v3::math_values_catalog_contract()
            .surfaces
            .into_iter()
            .filter(|entry| entry.category == crate::stdlib::StdlibCategory::Value)
            .map(|entry| entry.canonical_path)
            .collect::<BTreeSet<_>>();
        assert_eq!(observed, authored);
        assert_eq!(authored.len(), 70);
    }

    #[test]
    fn storage_operations_do_not_claim_initial_wasm_support() {
        let contract = crate::stdlib::v3::collections_storage_catalog_contract();
        for surface in contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == crate::stdlib::StdlibCategory::Value)
        {
            let path = &surface.canonical_path;
            assert_eq!(
                StdApiTargetAvailability::for_source_path(path),
                Some(StdApiTargetAvailability::UnsupportedInitial),
                "{path}"
            );
        }
    }

    #[test]
    fn all_canonical_values_have_initial_wasm_availability() {
        let manifest = manifest();
        let counts = manifest
            .entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Value)
            .fold(BTreeMap::new(), |mut counts, entry| {
                let availability = StdApiTargetAvailability::for_source_path(&entry.source_path)
                    .unwrap_or_else(|| panic!("unclassified std API: {}", entry.source_path));
                *counts.entry(availability).or_insert(0usize) += 1;
                counts
            });
        assert_eq!(counts.values().sum::<usize>(), manifest.counts.values);
        assert_eq!(
            counts,
            BTreeMap::from([
                (StdApiTargetAvailability::Pure, 613),
                (StdApiTargetAvailability::WasiP2, 72),
                (StdApiTargetAvailability::NativeOnly, 121),
                (StdApiTargetAvailability::UnsupportedInitial, 358),
            ])
        );
    }

    #[test]
    fn canonical_value_paths_and_ids_resolve_to_matching_manifest_entries() {
        let path = "std.collections.map.empty_map";
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
        assert!(is_canonical_value_operation(path, id));
        assert!(!is_canonical_value_operation(
            "std.collections.set.empty_set",
            id
        ));
    }

    #[test]
    fn official_parse_values_resolve_from_the_current_package_catalog() {
        let path = "official.parse.tooling.encode_publish_diagnostics";
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
    }

    #[test]
    fn tool_members_have_dotted_source_paths_and_keep_their_operation_ids() {
        let manifest = manifest();
        for identity in [
            "std.tools.ContextBridge::inherit",
            "std.tools.lsp.DiagnosticSeverity::Error",
            "std.tools.lsp.DiagnosticSeverity::Hint",
            "std.tools.lsp.DiagnosticSeverity::Information",
            "std.tools.lsp.DiagnosticSeverity::Warning",
        ] {
            let source = identity.replace("::", ".");
            let entry = manifest
                .entries
                .iter()
                .find(|entry| entry.source_path == source)
                .expect("標準型メンバーはドットで公開する");
            assert_eq!(entry.identity_path(), identity);
            let id = StdApiId::from_canonical_path(identity);
            assert_eq!(entry.id(), Some(id));
            assert_eq!(canonical_value_path(id).as_deref(), Some(identity));
        }
    }

    #[test]
    fn physical_from_error_resolves_its_canonical_id() {
        let path = "std.errors.diagnostic.from_error";
        let id = StdApiId::from_canonical_path(path);
        assert!(manifest()
            .entries
            .iter()
            .any(|entry| entry.source_path == path));
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
        assert!(is_canonical_value_operation(path, id));
    }

    #[test]
    fn official_package_functions_resolve_canonical_ids_from_product_projection() {
        let path = "official.db.register_driver";
        let id = StdApiId::from_canonical_path(path);
        assert_eq!(canonical_value_path(id).as_deref(), Some(path));
        assert!(is_canonical_value_operation(path, id));
    }
}
