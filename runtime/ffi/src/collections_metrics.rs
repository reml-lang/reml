//! Collects metrics for structural sharing in persistent collections.
//!
//! Produces representative List and Map scenarios and prepares their shared-node ratios
//! and estimated heap usage for CSV output.

use crate::collections::persistent::{
    btree::{PersistentMap, PersistentMapSharingStats},
    list::{List, ListSharingStats},
};
use std::fs;
use std::path::Path;

const LIST_SAMPLE_SIZE: usize = 100_000;
const MAP_SAMPLE_SIZE: usize = 50_000;

/// Scenario metrics recorded by the benchmark.
#[derive(Debug, Clone)]
pub struct ScenarioMetrics {
    /// Scenario identifier.
    pub scenario: &'static str,
    /// Number of input items.
    pub items: usize,
    /// Total input bytes.
    pub input_bytes: usize,
    /// Estimated peak effective memory in bytes.
    pub peak_effect_mem_bytes: usize,
    /// Ratio calculated as `peak_effect_mem_bytes / input_bytes`.
    pub peak_mem_ratio: f64,
    /// Average reuse ratio across snapshots.
    pub avg_reuse_ratio: f64,
    /// Number of shared nodes.
    pub shared_nodes: usize,
    /// Estimated number of allocated nodes.
    pub allocation_count: usize,
}

impl ScenarioMetrics {
    /// Generates one CSV row.
    fn csv_row(&self) -> String {
        format!(
            "{},{},{},{},{:.4},{:.4},{},{}",
            self.scenario,
            self.items,
            self.input_bytes,
            self.peak_effect_mem_bytes,
            self.peak_mem_ratio,
            self.avg_reuse_ratio,
            self.shared_nodes,
            self.allocation_count
        )
    }
}

/// Collects structural sharing metrics for persistent collections.
///
/// # Notes
///
/// - Ownership of the returned vector transfers to the caller.
/// - The result retains no borrowed data.
/// - The function has no global mutable state and can run concurrently.
pub fn collect_persistent_metrics() -> Vec<ScenarioMetrics> {
    let list_metrics = analyze_list_scenario();
    let map_metrics = analyze_map_scenario();
    vec![list_metrics, map_metrics]
}

/// Generates a CSV string.
///
/// # Notes
///
/// - Ownership of the returned string transfers to the caller.
/// - `metrics` is borrowed only for the duration of the call.
/// - The operation is read-only and thread-safe through shared references.
pub fn render_metrics_csv(metrics: &[ScenarioMetrics]) -> String {
    let mut rows = Vec::with_capacity(metrics.len() + 1);
    rows.push("scenario,items,input_bytes,peak_effect_mem_bytes,peak_mem_ratio,avg_reuse_ratio,shared_nodes,allocations".to_string());
    rows.extend(metrics.iter().map(ScenarioMetrics::csv_row));
    rows.join("\n")
}

/// Writes metrics to a CSV file.
///
/// # Errors
///
/// Returns `std::io::Error` if creating a parent directory or writing the file fails.
pub fn write_metrics_csv(
    path: impl AsRef<Path>,
    metrics: &[ScenarioMetrics],
) -> std::io::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, render_metrics_csv(metrics))
}

/// Generates a List scenario and summarizes its sharing statistics.
fn analyze_list_scenario() -> ScenarioMetrics {
    let records = build_list_records(LIST_SAMPLE_SIZE);
    let versions = build_list_versions(&records);
    let stats: Vec<ListSharingStats> = versions
        .iter()
        .map(|list| list.sharing_stats_with(DslRecord::heap_bytes))
        .collect();
    let input_bytes = records.iter().map(DslRecord::heap_bytes).sum::<usize>();
    summarize_list_stats("ListPersistentPatch", LIST_SAMPLE_SIZE, input_bytes, &stats)
}

/// Generates a Map scenario and summarizes its sharing statistics.
fn analyze_map_scenario() -> ScenarioMetrics {
    let entries = build_map_entries(MAP_SAMPLE_SIZE);
    let versions = build_map_versions(&entries);
    let stats: Vec<PersistentMapSharingStats> = versions
        .iter()
        .map(|map| map.sharing_stats_with(|key, value| key.len() + value.heap_bytes()))
        .collect();
    let input_bytes = entries
        .iter()
        .map(|(key, value)| key.len() + value.heap_bytes())
        .sum::<usize>();
    summarize_map_stats("MapPersistentMerge", MAP_SAMPLE_SIZE, input_bytes, &stats)
}

/// Builds the final metrics from the List sharing statistics.
fn summarize_list_stats(
    scenario: &'static str,
    items: usize,
    input_bytes: usize,
    stats: &[ListSharingStats],
) -> ScenarioMetrics {
    let (peak_bytes, shared_nodes, allocations) = stats.iter().fold(
        (0usize, 0usize, 0usize),
        |(max_bytes, max_shared, max_alloc), current| {
            (
                max_bytes.max(current.estimated_heap_bytes),
                max_shared.max(current.shared_nodes),
                max_alloc.max(current.total_nodes),
            )
        },
    );
    ScenarioMetrics {
        scenario,
        items,
        input_bytes,
        peak_effect_mem_bytes: peak_bytes,
        peak_mem_ratio: if input_bytes == 0 {
            0.0
        } else {
            peak_bytes as f64 / input_bytes as f64
        },
        avg_reuse_ratio: average_ratio(stats.iter().map(ListSharingStats::reuse_ratio)),
        shared_nodes,
        allocation_count: allocations,
    }
}

/// Builds the final metrics from the Map sharing statistics.
fn summarize_map_stats(
    scenario: &'static str,
    items: usize,
    input_bytes: usize,
    stats: &[PersistentMapSharingStats],
) -> ScenarioMetrics {
    let (peak_bytes, shared_nodes, allocations) = stats.iter().fold(
        (0usize, 0usize, 0usize),
        |(max_bytes, max_shared, max_alloc), current| {
            (
                max_bytes.max(current.estimated_heap_bytes),
                max_shared.max(current.shared_nodes),
                max_alloc.max(current.total_nodes),
            )
        },
    );
    ScenarioMetrics {
        scenario,
        items,
        input_bytes,
        peak_effect_mem_bytes: peak_bytes,
        peak_mem_ratio: if input_bytes == 0 {
            0.0
        } else {
            peak_bytes as f64 / input_bytes as f64
        },
        avg_reuse_ratio: average_ratio(stats.iter().map(PersistentMapSharingStats::reuse_ratio)),
        shared_nodes,
        allocation_count: allocations,
    }
}

/// Calculates the mean of a series of ratios.
fn average_ratio<I>(iter: I) -> f64
where
    I: Iterator<Item = f64>,
{
    let mut total = 0.0;
    let mut count = 0.0;
    for value in iter {
        total += value;
        count += 1.0;
    }
    if count == 0.0 {
        0.0
    } else {
        total / count
    }
}

/// DSL record used by the List scenario.
#[derive(Clone)]
struct DslRecord {
    /// Target path.
    path: String,
    /// Synthetic DSL text.
    payload: String,
    /// Sort order index.
    #[allow(dead_code)]
    ordinal: u32,
}

impl DslRecord {
    /// Generates a synthetic record from an index.
    fn new(index: usize) -> Self {
        let module = match index % 4 {
            0 => "collector",
            1 => "diagnostics",
            2 => "config",
            _ => "runtime",
        };
        let bucket = index % 256;
        let path = format!("dsl://{module}/component/{bucket:04}");
        let payload = format!(
            "fn apply_patch_{bucket:04}() -> Result<Stage, Error> {{ stage({}) }} // audit:links-ch0:{module}:{:04}:{} // source:reports/spec-audit/ch0/links.md#dsl-sample:{}:{} // patch-body:{module}:{:04}:{} // replay-hash:{:016x}",
            1000 + bucket,
            bucket,
            index % 128,
            module,
            index % 512,
            bucket,
            index % 2048,
            (index as u64).wrapping_mul(0xA24BAED5)
        );
        Self {
            path,
            payload,
            ordinal: (index % 8192) as u32,
        }
    }

    /// Returns an estimate of the heap memory occupied by the record.
    fn heap_bytes(&self) -> usize {
        self.path.len() + self.payload.len() + std::mem::size_of::<u32>()
    }
}

/// Configuration entry used by the Map scenario.
#[derive(Clone)]
struct ConfigEntry {
    /// Version number.
    version: u32,
    /// Checksum string.
    checksum: String,
    /// Enabled flag.
    enabled: bool,
    /// Stage name.
    #[allow(dead_code)]
    stage: &'static str,
    /// Notes.
    notes: String,
}

impl ConfigEntry {
    /// Generates a synthetic configuration entry from an index.
    fn new(index: usize) -> Self {
        let stage = match index % 3 {
            0 => "beta",
            1 => "stable",
            _ => "legacy",
        };
        let checksum = format!("{:016x}", (index as u64).wrapping_mul(0x9E3779B97F4A7C15));
        let notes = format!("remap:component:{}:{}", stage, index % 97);
        Self {
            version: 100 + (index % 500) as u32,
            checksum,
            enabled: !index.is_multiple_of(5),
            stage,
            notes,
        }
    }

    /// Returns an estimate of the heap memory occupied by the entry.
    fn heap_bytes(&self) -> usize {
        self.checksum.len() + self.notes.len()
    }
}

/// Builds synthetic input records for the List scenario.
fn build_list_records(count: usize) -> Vec<DslRecord> {
    (0..count).map(DslRecord::new).collect()
}

/// Builds synthetic input entries for the Map scenario.
fn build_map_entries(count: usize) -> Vec<(String, ConfigEntry)> {
    (0..count)
        .map(|index| {
            let key = format!("config://schema/{:05}/{}", index % 327, index);
            (key, ConfigEntry::new(index))
        })
        .collect()
}

/// Generates multiple List versions for comparing structural sharing.
fn build_list_versions(records: &[DslRecord]) -> Vec<List<DslRecord>> {
    let base = List::of_iter(records.iter().cloned());
    let mut versions = vec![base.clone()];
    let mut rolling = base;

    let chunk = (records.len() / 10).max(1);
    for segment in records.chunks(chunk).take(5) {
        for record in segment.iter().step_by(7) {
            rolling = rolling.push_front(record.clone());
        }
        versions.push(rolling.clone());
    }

    let tail = List::of_iter(records.iter().skip(records.len() / 2).cloned());
    versions.push(tail.clone());

    let merged = tail.concat(&rolling);
    versions.push(merged);
    versions
}

/// Generates multiple Map versions for comparing structural sharing after a merge.
fn build_map_versions(
    entries: &[(String, ConfigEntry)],
) -> Vec<PersistentMap<String, ConfigEntry>> {
    let mut base = PersistentMap::new();
    for (key, value) in entries.iter().cloned() {
        base = base.insert(key, value);
    }

    let mut versions = vec![base.clone()];
    let mut working = base;

    let chunk = (entries.len() / 6).max(1);
    for (idx, segment) in entries.chunks(chunk).enumerate().take(5) {
        let mut delta = PersistentMap::new();
        for (offset, (key, value)) in segment.iter().enumerate().step_by(13) {
            let mut modified = value.clone();
            modified.enabled = (idx + offset) % 2 == 0;
            modified.version = modified.version.wrapping_add((idx * 3 + offset) as u32);
            modified.notes = format!("{}#patch{}", modified.notes, idx);
            let patch_key = format!("{key}#{}", idx);
            delta = delta.insert(patch_key, modified);
        }
        working = working.merge_with(&delta, |_, left, right| {
            if idx % 2 == 0 {
                right.clone()
            } else {
                left.clone()
            }
        });
        versions.push(working.clone());
    }
    versions
}
