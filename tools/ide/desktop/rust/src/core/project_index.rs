use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(feature = "frontend_ast_index")]
use reml_syntax::parser::index_adapter::syntax_index_input_from_module;
#[cfg(feature = "frontend_ast_index")]
use reml_syntax::parser::ParserDriver;
use reml_syntax::architecture::build_project_graph;
#[cfg(feature = "frontend_ast_index")]
use reml_syntax::index::extract_project_items_from_ast;
use reml_syntax::index::{
    classify_occurrence_namespace, extract_project_items, is_identifier,
    is_shadowed_local_occurrence, is_word_boundary, occurrence_matches_namespace,
    occurrence_matches_qualifier, qualifier_before, resolve_local_reference_scope,
    symbol_column_at_or_after, SyntaxIndexFile, SyntaxIndexSymbol, SyntaxModuleDependency,
    SyntaxReferenceScope,
};
use serde::Serialize;
use serde_json::{json, Value};

const MAX_INDEX_DEPTH: usize = 18;
const MAX_INDEX_FILES: usize = 5000;
const MAX_SYMBOL_FILE_BYTES: u64 = 512 * 1024;
const IGNORED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "out",
    ".tmp",
    ".next",
    ".turbo",
];

#[derive(Debug, Clone, Default)]
pub struct ProjectIndexState {
    latest: Option<ProjectIndexSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexSnapshot {
    pub root_path: String,
    pub state: String,
    pub file_count: usize,
    pub reml_file_count: usize,
    pub symbol_count: usize,
    pub skipped_large_files: usize,
    pub truncated: bool,
    pub duration_ms: u128,
    pub built_at_unix_ms: u128,
    pub symbols: Vec<ProjectIndexedSymbol>,
    pub files: Vec<String>,
    pub module_dependencies: Vec<ProjectModuleDependency>,
    #[serde(skip)]
    architecture_files: Vec<SyntaxIndexFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexStatus {
    pub root_path: Option<String>,
    pub state: String,
    pub file_count: usize,
    pub reml_file_count: usize,
    pub symbol_count: usize,
    pub dependency_count: usize,
    pub skipped_large_files: usize,
    pub truncated: bool,
    pub duration_ms: u128,
    pub built_at_unix_ms: Option<u128>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSymbolSearchResult {
    pub symbols: Vec<ProjectIndexedSymbol>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectReferenceSearchResult {
    pub symbol: String,
    pub locations: Vec<ProjectIndexedLocation>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRenamePreviewResult {
    pub symbol: String,
    pub edit: Value,
    pub location_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexBenchmarkResult {
    pub root_path: String,
    pub iterations: usize,
    pub cold_build_ms: u128,
    pub rebuild_durations_ms: Vec<u128>,
    pub min_ms: u128,
    pub max_ms: u128,
    pub avg_ms: f64,
    pub last_file_count: usize,
    pub last_reml_file_count: usize,
    pub last_symbol_count: usize,
    pub last_dependency_count: usize,
    pub last_truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexMutationResult {
    pub root_path: String,
    pub path: String,
    pub operation: String,
    pub duration_ms: u128,
    pub file_count: usize,
    pub reml_file_count: usize,
    pub symbol_count: usize,
    pub dependency_count: usize,
    pub truncated: bool,
    pub built_at_unix_ms: u128,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexIncrementalBenchmarkResult {
    pub root_path: String,
    pub path: String,
    pub iterations: usize,
    pub update_durations_ms: Vec<u128>,
    pub remove_durations_ms: Vec<u128>,
    pub avg_update_ms: f64,
    pub avg_remove_ms: f64,
    pub final_file_count: usize,
    pub final_reml_file_count: usize,
    pub final_symbol_count: usize,
    pub final_dependency_count: usize,
    pub final_truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexedSymbol {
    pub name: String,
    pub kind: String,
    pub namespace: String,
    pub qualified_name: String,
    pub path: String,
    pub line: u32,
    pub column: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectModuleDependency {
    pub from_module: String,
    pub to_module: String,
    pub from_path: String,
    pub line: u32,
    pub column: u32,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexedLocation {
    pub uri: String,
    pub path: String,
    pub range: ProjectIndexedRange,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexedRange {
    pub start: ProjectIndexedPosition,
    pub end: ProjectIndexedPosition,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexedPosition {
    pub line: u32,
    pub character: u32,
}

impl ProjectIndexState {
    pub fn build(&mut self, root_path: &str) -> Result<ProjectIndexSnapshot, String> {
        let started = Instant::now();
        let canonical_root = validate_workspace_root(root_path)?;
        let mut builder = IndexBuilder::default();
        collect_project_index(&canonical_root, &canonical_root, 0, &mut builder)?;
        let module_dependencies = shared_module_dependencies(&builder.architecture_files);

        let snapshot = ProjectIndexSnapshot {
            root_path: canonical_root.to_string_lossy().to_string(),
            state: "ready".to_string(),
            file_count: builder.file_count,
            reml_file_count: builder.reml_file_count,
            symbol_count: builder.symbols.len(),
            skipped_large_files: builder.skipped_large_files,
            truncated: builder.truncated,
            duration_ms: started.elapsed().as_millis(),
            built_at_unix_ms: current_unix_ms(),
            symbols: builder.symbols,
            files: builder.files,
            module_dependencies,
            architecture_files: builder.architecture_files,
        };
        self.latest = Some(snapshot.clone());
        Ok(snapshot)
    }

    pub fn status(&self) -> ProjectIndexStatus {
        match &self.latest {
            Some(snapshot) => ProjectIndexStatus {
                root_path: Some(snapshot.root_path.clone()),
                state: snapshot.state.clone(),
                file_count: snapshot.file_count,
                reml_file_count: snapshot.reml_file_count,
                symbol_count: snapshot.symbol_count,
                dependency_count: snapshot.module_dependencies.len(),
                skipped_large_files: snapshot.skipped_large_files,
                truncated: snapshot.truncated,
                duration_ms: snapshot.duration_ms,
                built_at_unix_ms: Some(snapshot.built_at_unix_ms),
            },
            None => ProjectIndexStatus {
                root_path: None,
                state: "empty".to_string(),
                file_count: 0,
                reml_file_count: 0,
                symbol_count: 0,
                dependency_count: 0,
                skipped_large_files: 0,
                truncated: false,
                duration_ms: 0,
                built_at_unix_ms: None,
            },
        }
    }

    pub fn benchmark(
        &mut self,
        root_path: &str,
        iterations: usize,
    ) -> Result<ProjectIndexBenchmarkResult, String> {
        let iterations = iterations.clamp(1, 10);
        let mut durations = Vec::with_capacity(iterations);
        let mut latest_snapshot = None;

        for _ in 0..iterations {
            let snapshot = self.build(root_path)?;
            durations.push(snapshot.duration_ms);
            latest_snapshot = Some(snapshot);
        }

        let snapshot = latest_snapshot
            .ok_or_else(|| "Project Index benchmark could not produce a snapshot.".to_string())?;
        let cold_build_ms = durations.first().copied().unwrap_or(0);
        let min_ms = durations.iter().copied().min().unwrap_or(0);
        let max_ms = durations.iter().copied().max().unwrap_or(0);
        let total_ms: u128 = durations.iter().sum();
        let avg_ms = total_ms as f64 / durations.len() as f64;

        Ok(ProjectIndexBenchmarkResult {
            root_path: snapshot.root_path,
            iterations,
            cold_build_ms,
            rebuild_durations_ms: durations,
            min_ms,
            max_ms,
            avg_ms,
            last_file_count: snapshot.file_count,
            last_reml_file_count: snapshot.reml_file_count,
            last_symbol_count: snapshot.symbol_count,
            last_dependency_count: snapshot.module_dependencies.len(),
            last_truncated: snapshot.truncated,
        })
    }

    pub fn update_file(
        &mut self,
        root_path: &str,
        path: &str,
        content: Option<&str>,
    ) -> Result<ProjectIndexMutationResult, String> {
        let started = Instant::now();
        let canonical_root = validate_workspace_root(root_path)?;
        let target_path = validate_index_file_path(&canonical_root, path)?;
        let relative_path = relative_path_string(&target_path, &canonical_root);
        let snapshot = self.latest_snapshot_for_root_mut(&canonical_root)?;
        let existed = snapshot.files.iter().any(|item| item == &relative_path);
        remove_path_from_snapshot(snapshot, &relative_path, false);

        let content = match content {
            Some(content) => content.to_string(),
            None => std::fs::read_to_string(&target_path).map_err(|err| {
                format!(
                    "Project Index 更新対象を読めません: {} ({err})",
                    target_path.display()
                )
            })?,
        };
        if u64::try_from(content.len()).unwrap_or(u64::MAX) > MAX_SYMBOL_FILE_BYTES {
            snapshot.skipped_large_files += 1;
            snapshot.built_at_unix_ms = current_unix_ms();
            snapshot.duration_ms = started.elapsed().as_millis();
            snapshot.symbol_count = snapshot.symbols.len();
            return Ok(mutation_result(
                snapshot,
                &relative_path,
                "updateFile",
                started.elapsed().as_millis(),
            ));
        }

        snapshot.files.push(relative_path.clone());
        snapshot.files.sort();
        snapshot.files.dedup();
        if !existed {
            snapshot.file_count += 1;
            snapshot.reml_file_count += 1;
        }
        let indexed_file = extract_index_file(&content, &relative_path);
        snapshot.symbols.extend(indexed_file.symbols);
        snapshot.architecture_files.push(indexed_file.syntax_file);
        snapshot.module_dependencies = shared_module_dependencies(&snapshot.architecture_files);
        snapshot.symbol_count = snapshot.symbols.len();
        snapshot.duration_ms = started.elapsed().as_millis();
        snapshot.built_at_unix_ms = current_unix_ms();

        Ok(mutation_result(
            snapshot,
            &relative_path,
            "updateFile",
            started.elapsed().as_millis(),
        ))
    }

    pub fn remove_file(
        &mut self,
        root_path: &str,
        path: &str,
    ) -> Result<ProjectIndexMutationResult, String> {
        let started = Instant::now();
        let canonical_root = validate_workspace_root(root_path)?;
        let target_path = validate_index_relative_path(&canonical_root, path)?;
        let snapshot = self.latest_snapshot_for_root_mut(&canonical_root)?;
        let existed = snapshot.files.iter().any(|item| item == &target_path);
        remove_path_from_snapshot(snapshot, &target_path, existed);
        snapshot.symbol_count = snapshot.symbols.len();
        snapshot.duration_ms = started.elapsed().as_millis();
        snapshot.built_at_unix_ms = current_unix_ms();

        Ok(mutation_result(
            snapshot,
            &target_path,
            "removeFile",
            started.elapsed().as_millis(),
        ))
    }

    pub fn benchmark_incremental(
        &mut self,
        root_path: &str,
        path: &str,
        content: &str,
        iterations: usize,
    ) -> Result<ProjectIndexIncrementalBenchmarkResult, String> {
        let iterations = iterations.clamp(1, 20);
        let mut update_durations = Vec::with_capacity(iterations);
        let mut remove_durations = Vec::with_capacity(iterations);

        for iteration in 0..iterations {
            let update_content =
                format!("{content}\n// incremental benchmark iteration {iteration}\n");
            let update = self.update_file(root_path, path, Some(&update_content))?;
            update_durations.push(update.duration_ms);
            let remove = self.remove_file(root_path, path)?;
            remove_durations.push(remove.duration_ms);
        }

        let restore = self.update_file(root_path, path, Some(content))?;
        let snapshot = self
            .latest
            .as_ref()
            .ok_or_else(|| "Project Index が未構築です。".to_string())?;

        Ok(ProjectIndexIncrementalBenchmarkResult {
            root_path: restore.root_path,
            path: restore.path,
            iterations,
            update_durations_ms: update_durations.clone(),
            remove_durations_ms: remove_durations.clone(),
            avg_update_ms: average_duration_ms(&update_durations),
            avg_remove_ms: average_duration_ms(&remove_durations),
            final_file_count: snapshot.file_count,
            final_reml_file_count: snapshot.reml_file_count,
            final_symbol_count: snapshot.symbol_count,
            final_dependency_count: snapshot.module_dependencies.len(),
            final_truncated: snapshot.truncated,
        })
    }

    pub fn search_symbols(&self, query: &str, max_results: usize) -> ProjectSymbolSearchResult {
        let limit = max_results.clamp(1, 500);
        let needle = query.trim().to_lowercase();
        let mut symbols = self
            .latest
            .as_ref()
            .map(|snapshot| snapshot.symbols.clone())
            .unwrap_or_default();

        if !needle.is_empty() {
            symbols.retain(|symbol| {
                symbol.name.to_lowercase().contains(&needle)
                    || symbol.qualified_name.to_lowercase().contains(&needle)
            });
        }
        symbols.sort_by(|left, right| {
            symbol_score(right, &needle)
                .cmp(&symbol_score(left, &needle))
                .then_with(|| left.path.cmp(&right.path))
                .then_with(|| left.line.cmp(&right.line))
        });
        symbols.truncate(limit);
        ProjectSymbolSearchResult { symbols }
    }

    pub fn search_references(
        &self,
        root_path: &str,
        symbol: &str,
        max_results: usize,
        target_path: Option<&str>,
        target_line: Option<u32>,
        target_character: Option<u32>,
    ) -> Result<ProjectReferenceSearchResult, String> {
        let symbol = symbol.trim();
        if !is_identifier(symbol) {
            return Ok(ProjectReferenceSearchResult {
                symbol: symbol.to_string(),
                locations: Vec::new(),
            });
        }
        let snapshot = self
            .latest
            .as_ref()
            .ok_or_else(|| "Project Index が未構築です。".to_string())?;
        let canonical_root = validate_workspace_root(root_path)?;
        let scope = resolve_reference_scope(
            snapshot,
            &canonical_root,
            symbol,
            target_path,
            target_line,
            target_character,
        );
        let namespace = resolve_target_namespace(
            snapshot,
            &canonical_root,
            symbol,
            target_path,
            target_line,
            target_character,
        );
        let qualifier = resolve_target_qualifier(
            &canonical_root,
            symbol,
            target_path,
            target_line,
            target_character,
        );
        let limit = max_results.clamp(1, 2000);
        let mut locations = Vec::new();
        for relative_path in scope.files(snapshot) {
            if locations.len() >= limit {
                break;
            }
            let path = canonical_root.join(relative_path);
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let absolute_path = path.to_string_lossy().to_string();
            locations.extend(find_identifier_locations(
                &content,
                relative_path,
                &absolute_path,
                symbol,
                limit.saturating_sub(locations.len()),
                scope.line_range_for(relative_path),
                matches!(scope, ReferenceScope::Workspace),
                namespace.as_deref(),
                qualifier.as_deref(),
            ));
        }
        if qualifier.is_some() {
            append_qualified_target_definitions(
                snapshot,
                symbol,
                namespace.as_deref(),
                limit,
                &mut locations,
            );
        }
        Ok(ProjectReferenceSearchResult {
            symbol: symbol.to_string(),
            locations,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn rename_preview(
        &self,
        root_path: &str,
        symbol: &str,
        new_name: &str,
        max_results: usize,
        target_path: Option<&str>,
        target_line: Option<u32>,
        target_character: Option<u32>,
    ) -> Result<ProjectRenamePreviewResult, String> {
        let new_name = new_name.trim();
        if !is_identifier(new_name) {
            return Err("newName は識別子である必要があります。".to_string());
        }
        let references = self.search_references(
            root_path,
            symbol,
            max_results,
            target_path,
            target_line,
            target_character,
        )?;
        let mut changes = serde_json::Map::new();
        for location in &references.locations {
            let edit = json!({
                "range": location.range,
                "newText": new_name,
            });
            changes
                .entry(location.uri.clone())
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
                .expect("workspace edit changes entry must be array")
                .push(edit);
        }
        Ok(ProjectRenamePreviewResult {
            symbol: references.symbol,
            edit: json!({ "changes": changes }),
            location_count: references.locations.len(),
        })
    }

    fn latest_snapshot_for_root_mut(
        &mut self,
        canonical_root: &Path,
    ) -> Result<&mut ProjectIndexSnapshot, String> {
        let snapshot = self.latest.as_mut().ok_or_else(|| {
            "Project Index が未構築です。先に projectIndex.build を実行してください。".to_string()
        })?;
        if Path::new(&snapshot.root_path) != canonical_root {
            return Err("Project Index の root が現在の workspace と一致しません。".to_string());
        }
        Ok(snapshot)
    }
}

#[derive(Default)]
struct IndexBuilder {
    file_count: usize,
    reml_file_count: usize,
    skipped_large_files: usize,
    truncated: bool,
    symbols: Vec<ProjectIndexedSymbol>,
    files: Vec<String>,
    module_dependencies: Vec<ProjectModuleDependency>,
    architecture_files: Vec<SyntaxIndexFile>,
}

fn collect_project_index(
    current_dir: &Path,
    root_dir: &Path,
    depth: usize,
    builder: &mut IndexBuilder,
) -> Result<(), String> {
    if depth >= MAX_INDEX_DEPTH || builder.file_count >= MAX_INDEX_FILES {
        builder.truncated = true;
        return Ok(());
    }

    let entries = sorted_dir_entries(current_dir)?;
    for (name, path, is_dir) in entries {
        if builder.file_count >= MAX_INDEX_FILES {
            builder.truncated = true;
            break;
        }
        if is_dir {
            if IGNORED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_project_index(&path, root_dir, depth + 1, builder)?;
            continue;
        }

        builder.file_count += 1;
        if path.extension().and_then(|item| item.to_str()) != Some("reml") {
            continue;
        }

        builder.reml_file_count += 1;
        let metadata = std::fs::metadata(&path)
            .map_err(|err| format!("ファイル情報を参照できません: {} ({err})", path.display()))?;
        if metadata.len() > MAX_SYMBOL_FILE_BYTES {
            builder.skipped_large_files += 1;
            continue;
        }
        let relative_path = relative_path_string(&path, root_dir);
        builder.files.push(relative_path.clone());
        let content = std::fs::read_to_string(&path)
            .map_err(|err| format!("ファイルを読めません: {} ({err})", path.display()))?;
        let indexed_file = extract_index_file(&content, &relative_path);
        builder.symbols.extend(indexed_file.symbols);
        builder
            .module_dependencies
            .extend(indexed_file.module_dependencies);
        builder.architecture_files.push(indexed_file.syntax_file);
    }
    Ok(())
}

fn validate_index_file_path(root: &Path, path: &str) -> Result<PathBuf, String> {
    let candidate = if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        root.join(path)
    };
    if candidate.extension().and_then(|item| item.to_str()) != Some("reml") {
        return Err("Project Index の差分更新対象は .reml file である必要があります。".to_string());
    }
    let parent = candidate.parent().unwrap_or(root);
    let canonical_parent = parent.canonicalize().map_err(|err| {
        format!(
            "Project Index 更新対象の親ディレクトリを参照できません: {} ({err})",
            parent.display()
        )
    })?;
    if !canonical_parent.starts_with(root) {
        return Err("Project Index 更新対象が workspace 外です。".to_string());
    }
    Ok(canonical_parent.join(
        candidate
            .file_name()
            .ok_or_else(|| "Project Index 更新対象 file 名が不正です。".to_string())?,
    ))
}

fn validate_index_relative_path(root: &Path, path: &str) -> Result<String, String> {
    let candidate = PathBuf::from(path);
    let relative = if candidate.is_absolute() {
        if !candidate.starts_with(root) {
            return Err("Project Index 対象が workspace 外です。".to_string());
        }
        candidate
            .strip_prefix(root)
            .map_err(|_| "Project Index 対象 path を相対化できません。".to_string())?
            .to_string_lossy()
            .replace('\\', "/")
    } else {
        path.replace('\\', "/")
    };
    if relative.is_empty()
        || relative.starts_with("../")
        || relative.contains("/../")
        || Path::new(&relative).is_absolute()
    {
        return Err("Project Index 対象が workspace 外です。".to_string());
    }
    if Path::new(&relative)
        .extension()
        .and_then(|item| item.to_str())
        != Some("reml")
    {
        return Err("Project Index の差分更新対象は .reml file である必要があります。".to_string());
    }
    Ok(relative)
}

fn remove_path_from_snapshot(
    snapshot: &mut ProjectIndexSnapshot,
    relative_path: &str,
    existed: bool,
) {
    snapshot.files.retain(|item| item != relative_path);
    snapshot.symbols.retain(|item| item.path != relative_path);
    snapshot
        .module_dependencies
        .retain(|item| item.from_path != relative_path);
    snapshot
        .architecture_files
        .retain(|item| item.path != relative_path);
    snapshot.module_dependencies = shared_module_dependencies(&snapshot.architecture_files);
    if existed {
        snapshot.file_count = snapshot.file_count.saturating_sub(1);
        snapshot.reml_file_count = snapshot.reml_file_count.saturating_sub(1);
    }
}

fn mutation_result(
    snapshot: &ProjectIndexSnapshot,
    path: &str,
    operation: &str,
    duration_ms: u128,
) -> ProjectIndexMutationResult {
    ProjectIndexMutationResult {
        root_path: snapshot.root_path.clone(),
        path: path.to_string(),
        operation: operation.to_string(),
        duration_ms,
        file_count: snapshot.file_count,
        reml_file_count: snapshot.reml_file_count,
        symbol_count: snapshot.symbols.len(),
        dependency_count: snapshot.module_dependencies.len(),
        truncated: snapshot.truncated,
        built_at_unix_ms: snapshot.built_at_unix_ms,
    }
}

fn average_duration_ms(durations: &[u128]) -> f64 {
    if durations.is_empty() {
        return 0.0;
    }
    durations.iter().sum::<u128>() as f64 / durations.len() as f64
}

#[allow(clippy::too_many_arguments)]
fn find_identifier_locations(
    content: &str,
    path: &str,
    absolute_path: &str,
    symbol: &str,
    limit: usize,
    line_range: Option<(u32, u32)>,
    exclude_shadowed_locals: bool,
    namespace_filter: Option<&str>,
    qualifier_filter: Option<&str>,
) -> Vec<ProjectIndexedLocation> {
    let mut locations = Vec::new();
    for (line_index, line) in content.lines().enumerate() {
        if locations.len() >= limit {
            break;
        }
        let zero_based_line = u32::try_from(line_index).unwrap_or(u32::MAX);
        if let Some((start, end)) = line_range {
            if zero_based_line < start || zero_based_line > end {
                continue;
            }
        }
        let mut search_start = 0;
        while search_start < line.len() && locations.len() < limit {
            let Some(relative_index) = line[search_start..].find(symbol) else {
                break;
            };
            let column = search_start + relative_index;
            if is_word_boundary(line, column, symbol.len()) {
                if let Some(namespace) = namespace_filter {
                    if !occurrence_matches_namespace(line, column, symbol, namespace) {
                        search_start = column + symbol.len();
                        continue;
                    }
                }
                if !occurrence_matches_qualifier(line, column, qualifier_filter) {
                    search_start = column + symbol.len();
                    continue;
                }
                if exclude_shadowed_locals
                    && is_shadowed_local_occurrence(content, zero_based_line, symbol)
                {
                    search_start = column + symbol.len();
                    continue;
                }
                locations.push(ProjectIndexedLocation {
                    uri: file_uri(absolute_path),
                    path: path.to_string(),
                    range: ProjectIndexedRange {
                        start: ProjectIndexedPosition {
                            line: u32::try_from(line_index).unwrap_or(u32::MAX),
                            character: u32::try_from(column).unwrap_or(u32::MAX),
                        },
                        end: ProjectIndexedPosition {
                            line: u32::try_from(line_index).unwrap_or(u32::MAX),
                            character: u32::try_from(column + symbol.len()).unwrap_or(u32::MAX),
                        },
                    },
                });
            }
            search_start = column + symbol.len();
        }
    }
    locations
}

fn append_qualified_target_definitions(
    snapshot: &ProjectIndexSnapshot,
    symbol: &str,
    namespace: Option<&str>,
    limit: usize,
    locations: &mut Vec<ProjectIndexedLocation>,
) {
    let Some(namespace) = namespace else {
        return;
    };
    if !matches!(namespace, "type" | "variant" | "constructor") {
        return;
    }
    for item in &snapshot.symbols {
        if locations.len() >= limit {
            break;
        }
        if item.name != symbol || item.namespace != namespace {
            continue;
        }
        let zero_based_line = item.line.saturating_sub(1);
        let zero_based_column = item.column.saturating_sub(1);
        if locations.iter().any(|location| {
            location.path == item.path
                && location.range.start.line == zero_based_line
                && location.range.start.character == zero_based_column
        }) {
            continue;
        }
        locations.push(ProjectIndexedLocation {
            uri: file_uri(&format!(
                "{}/{}",
                snapshot.root_path.trim_end_matches('/'),
                item.path
            )),
            path: item.path.clone(),
            range: ProjectIndexedRange {
                start: ProjectIndexedPosition {
                    line: zero_based_line,
                    character: zero_based_column,
                },
                end: ProjectIndexedPosition {
                    line: zero_based_line,
                    character: zero_based_column
                        .saturating_add(u32::try_from(symbol.len()).unwrap_or(u32::MAX)),
                },
            },
        });
    }
}

fn resolve_target_qualifier(
    root: &Path,
    symbol: &str,
    target_path: Option<&str>,
    target_line: Option<u32>,
    target_character: Option<u32>,
) -> Option<String> {
    let target_path = target_path?;
    let target_line = target_line?;
    let target_character = target_character?;
    let relative_path = normalize_index_path(root, target_path);
    let content = std::fs::read_to_string(root.join(relative_path)).ok()?;
    let line = content.lines().nth(usize::try_from(target_line).ok()?)?;
    let target_column = usize::try_from(target_character).ok()?;
    let column = symbol_column_at_or_after(line, symbol, target_column)?;
    qualifier_before(line, column)
}

#[derive(Debug, Clone)]
enum ReferenceScope {
    Workspace,
    Local {
        path: String,
        start_line: u32,
        end_line: u32,
    },
}

fn resolve_target_namespace(
    snapshot: &ProjectIndexSnapshot,
    root: &Path,
    symbol: &str,
    target_path: Option<&str>,
    target_line: Option<u32>,
    target_character: Option<u32>,
) -> Option<String> {
    let target_path = target_path?;
    let target_line = target_line?;
    let relative_path = normalize_index_path(root, target_path);
    snapshot
        .symbols
        .iter()
        .find(|item| {
            item.name == symbol
                && item.path == relative_path
                && item.line == target_line.saturating_add(1)
        })
        .map(|item| item.namespace.clone())
        .or_else(|| {
            let target_character = target_character?;
            let content = std::fs::read_to_string(root.join(&relative_path)).ok()?;
            let line = content.lines().nth(usize::try_from(target_line).ok()?)?;
            let target_column = usize::try_from(target_character).ok()?;
            let column = symbol_column_at_or_after(line, symbol, target_column)?;
            if snapshot.symbols.iter().any(|item| {
                item.name == symbol
                    && item.namespace == "constructor"
                    && occurrence_matches_namespace(line, column, symbol, "constructor")
            }) {
                return Some("constructor".to_string());
            }
            Some(classify_occurrence_namespace(line, column, symbol).to_string())
        })
        .or_else(|| {
            if symbol.chars().next().is_some_and(char::is_uppercase) {
                Some("type".to_string())
            } else {
                Some("value".to_string())
            }
        })
}

impl ReferenceScope {
    fn files<'a>(&'a self, snapshot: &'a ProjectIndexSnapshot) -> Vec<&'a String> {
        match self {
            ReferenceScope::Workspace => snapshot.files.iter().collect(),
            ReferenceScope::Local { path, .. } => snapshot
                .files
                .iter()
                .filter(|candidate| *candidate == path)
                .collect(),
        }
    }

    fn line_range_for(&self, path: &str) -> Option<(u32, u32)> {
        match self {
            ReferenceScope::Local {
                path: scope_path,
                start_line,
                end_line,
            } if scope_path == path => Some((*start_line, *end_line)),
            _ => None,
        }
    }
}

fn resolve_reference_scope(
    snapshot: &ProjectIndexSnapshot,
    root: &Path,
    symbol: &str,
    target_path: Option<&str>,
    target_line: Option<u32>,
    _target_character: Option<u32>,
) -> ReferenceScope {
    let Some(target_path) = target_path else {
        return ReferenceScope::Workspace;
    };
    let Some(line) = target_line else {
        return ReferenceScope::Workspace;
    };
    let relative_path = normalize_index_path(root, target_path);
    if is_top_level_symbol_at(snapshot, symbol, &relative_path, line) {
        return ReferenceScope::Workspace;
    }

    let absolute_path = root.join(&relative_path);
    let Ok(content) = std::fs::read_to_string(&absolute_path) else {
        return ReferenceScope::Workspace;
    };
    match resolve_local_reference_scope(
        &content,
        symbol,
        line,
        is_top_level_symbol_at(snapshot, symbol, &relative_path, line),
    ) {
        SyntaxReferenceScope::Workspace => ReferenceScope::Workspace,
        SyntaxReferenceScope::Local {
            start_line,
            end_line,
        } => ReferenceScope::Local {
            path: relative_path,
            start_line,
            end_line,
        },
    }
}

fn is_top_level_symbol_at(
    snapshot: &ProjectIndexSnapshot,
    symbol: &str,
    path: &str,
    zero_based_line: u32,
) -> bool {
    snapshot.symbols.iter().any(|item| {
        item.name == symbol
            && item.path == path
            && item.kind != "let"
            && item.line == zero_based_line.saturating_add(1)
    })
}

fn normalize_index_path(root: &Path, path: &str) -> String {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
            .strip_prefix(root)
            .unwrap_or(&candidate)
            .to_string_lossy()
            .replace('\\', "/")
    } else {
        path.replace('\\', "/")
    }
}

#[cfg(test)]
fn extract_symbols(content: &str, path: &str) -> Vec<ProjectIndexedSymbol> {
    extract_index_file(content, path).symbols
}

#[cfg(test)]
fn extract_module_dependencies(content: &str, path: &str) -> Vec<ProjectModuleDependency> {
    extract_index_file(content, path).module_dependencies
}

struct ExtractedProjectIndexFile {
    symbols: Vec<ProjectIndexedSymbol>,
    module_dependencies: Vec<ProjectModuleDependency>,
    syntax_file: SyntaxIndexFile,
}

fn extract_index_file(content: &str, path: &str) -> ExtractedProjectIndexFile {
    #[cfg(feature = "frontend_ast_index")]
    {
        let parsed = ParserDriver::parse(content);
        if let Some(module) = parsed.value {
            let syntax_file = extract_project_items_from_ast(
                content,
                syntax_index_input_from_module(path, &module),
            );
            return ExtractedProjectIndexFile {
                symbols: syntax_file
                    .symbols
                    .iter()
                    .cloned()
                    .map(ProjectIndexedSymbol::from)
                    .collect(),
                module_dependencies: syntax_file
                    .module_dependencies
                    .iter()
                    .cloned()
                    .map(ProjectModuleDependency::from)
                    .collect(),
                syntax_file,
            };
        }
    }
    let syntax_file = extract_project_items(content, path);
    ExtractedProjectIndexFile {
        symbols: syntax_file
            .symbols
            .iter()
            .cloned()
            .map(ProjectIndexedSymbol::from)
            .collect(),
        module_dependencies: syntax_file
            .module_dependencies
            .iter()
            .cloned()
            .map(ProjectModuleDependency::from)
            .collect(),
        syntax_file,
    }
}

fn shared_module_dependencies(files: &[SyntaxIndexFile]) -> Vec<ProjectModuleDependency> {
    build_project_graph(files.to_vec())
        .edges
        .into_iter()
        .map(|edge| ProjectModuleDependency {
            from_module: edge.from_module,
            to_module: edge.to_module,
            from_path: edge.from_path,
            line: edge.line,
            column: edge.column,
            kind: edge.kind,
            alias: edge.alias,
        })
        .collect()
}

impl From<SyntaxIndexSymbol> for ProjectIndexedSymbol {
    fn from(symbol: SyntaxIndexSymbol) -> Self {
        Self {
            name: symbol.name,
            kind: symbol.kind,
            namespace: symbol.namespace,
            qualified_name: symbol.qualified_name,
            path: symbol.path,
            line: symbol.line,
            column: symbol.column,
            container_name: symbol.container_name,
        }
    }
}

impl From<SyntaxModuleDependency> for ProjectModuleDependency {
    fn from(dependency: SyntaxModuleDependency) -> Self {
        Self {
            from_module: dependency.from_module,
            to_module: dependency.to_module,
            from_path: dependency.from_path,
            line: dependency.line,
            column: dependency.column,
            kind: dependency.kind,
            alias: dependency.alias,
        }
    }
}

fn symbol_score(symbol: &ProjectIndexedSymbol, query: &str) -> u32 {
    if query.is_empty() {
        return 1;
    }
    let name = symbol.name.to_lowercase();
    if name == query {
        100
    } else if name.starts_with(query) {
        75
    } else if name.contains(query) {
        50
    } else {
        0
    }
}

fn validate_workspace_root(root_path: &str) -> Result<PathBuf, String> {
    let trimmed = root_path.trim();
    if trimmed.is_empty() {
        return Err("ワークスペースのパスが空です。".to_string());
    }

    let candidate = PathBuf::from(trimmed);
    let metadata = std::fs::metadata(&candidate)
        .map_err(|err| format!("ワークスペースを参照できません: {trimmed} ({err})"))?;
    if !metadata.is_dir() {
        return Err(format!(
            "ワークスペースはディレクトリである必要があります: {trimmed}"
        ));
    }

    candidate
        .canonicalize()
        .map_err(|err| format!("ワークスペースの絶対パス解決に失敗しました: {trimmed} ({err})"))
}

fn sorted_dir_entries(dir: &Path) -> Result<Vec<(String, PathBuf, bool)>, String> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)
        .map_err(|err| format!("ディレクトリを読めません: {} ({err})", dir.display()))?
    {
        let entry = entry.map_err(|err| format!("ディレクトリエントリを読めません: {err}"))?;
        let path = entry.path();
        let metadata = entry
            .metadata()
            .map_err(|err| format!("メタデータを読めません: {} ({err})", path.display()))?;
        let name = entry.file_name().to_string_lossy().to_string();
        entries.push((name, path, metadata.is_dir()));
    }
    entries.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.0.cmp(&right.0)));
    Ok(entries)
}

fn relative_path_string(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn file_uri(path: &str) -> String {
    format!("file:///{path}")
}

fn current_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_core_reml_symbols() {
        let symbols = extract_symbols(
            "module samples.main\n\npub fn run() -> Unit {}\ntype Result = Ok\ntrait Show\n",
            "samples/main.reml",
        );
        let names: Vec<_> = symbols.iter().map(|symbol| symbol.name.as_str()).collect();
        assert_eq!(names, vec!["samples.main", "run", "Result", "Ok", "Show"]);
        assert_eq!(symbols[1].container_name.as_deref(), Some("samples.main"));
        assert_eq!(symbols[3].namespace, "variant");
        assert_eq!(symbols[3].qualified_name, "samples.main.Result.Ok");
    }

    #[test]
    fn extracts_module_dependencies_from_use_decls() {
        let deps = extract_module_dependencies(
            [
                "module samples.main",
                "use std.text as Text",
                "use std.collections.{list, map as Map}",
                "",
            ]
            .join("\n")
            .as_str(),
            "samples/main.reml",
        );
        let targets: Vec<_> = deps
            .iter()
            .map(|dependency| {
                (
                    dependency.from_module.as_str(),
                    dependency.to_module.as_str(),
                    dependency.alias.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            targets,
            vec![
                ("samples.main", "std.text", Some("Text")),
                ("samples.main", "std.collections.list", None),
                ("samples.main", "std.collections.map", Some("Map")),
            ]
        );
    }

    #[test]
    fn extracts_import_alias_symbols_without_ast_feature() {
        let symbols = extract_symbols(
            [
                "module samples.main",
                "use std.text as Text",
                "use std.collections.{list, map as Map}",
                "",
                "fn run() -> Unit {",
                "  Text.length(\"x\")",
                "}",
            ]
            .join("\n")
            .as_str(),
            "samples/main.reml",
        );
        let imports: Vec<_> = symbols
            .iter()
            .filter(|symbol| symbol.kind == "use")
            .map(|symbol| {
                (
                    symbol.name.as_str(),
                    symbol.namespace.as_str(),
                    symbol.qualified_name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            imports,
            vec![
                ("Text", "import", "std.text"),
                ("list", "import", "std.collections.list"),
                ("Map", "import", "std.collections.map"),
            ]
        );
    }

    #[test]
    fn searches_symbols_by_prefix_first() {
        let mut state = ProjectIndexState::default();
        state.latest = Some(ProjectIndexSnapshot {
            root_path: "/tmp/reml".to_string(),
            state: "ready".to_string(),
            file_count: 1,
            reml_file_count: 1,
            symbol_count: 2,
            skipped_large_files: 0,
            truncated: false,
            duration_ms: 1,
            built_at_unix_ms: 1,
            files: vec![],
            module_dependencies: vec![],
            architecture_files: vec![],
            symbols: vec![
                ProjectIndexedSymbol {
                    name: "parse_expr".to_string(),
                    kind: "fn".to_string(),
                    namespace: "value".to_string(),
                    qualified_name: "a.parse_expr".to_string(),
                    path: "a.reml".to_string(),
                    line: 1,
                    column: 1,
                    container_name: None,
                },
                ProjectIndexedSymbol {
                    name: "expr_parse".to_string(),
                    kind: "fn".to_string(),
                    namespace: "value".to_string(),
                    qualified_name: "b.expr_parse".to_string(),
                    path: "b.reml".to_string(),
                    line: 1,
                    column: 1,
                    container_name: None,
                },
            ],
        });
        let results = state.search_symbols("parse", 10);
        assert_eq!(results.symbols[0].name, "parse_expr");
    }

    #[test]
    fn finds_identifier_locations_on_word_boundaries() {
        let locations = find_identifier_locations(
            "fn parse() {}\nfn parser() { parse() }\nlet x = parse\n",
            "main.reml",
            "/tmp/reml/main.reml",
            "parse",
            10,
            None,
            false,
            None,
            None,
        );
        assert_eq!(locations.len(), 3);
        assert_eq!(locations[0].range.start.line, 0);
        assert_eq!(locations[1].range.start.line, 1);
        assert_eq!(locations[2].range.start.line, 2);
    }

    #[test]
    fn local_scope_limits_identifier_locations() {
        let content = [
            "fn first(value: int) -> int {",
            "  let item = value",
            "  item",
            "}",
            "",
            "fn second() -> int {",
            "  let item = 1",
            "  item",
            "}",
        ]
        .join("\n");
        let range =
            reml_syntax::index::enclosing_fn_range(&content, 2).expect("first function range");
        let locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "item",
            10,
            Some(range),
            false,
            None,
            None,
        );
        assert_eq!(locations.len(), 2);
        assert!(locations
            .iter()
            .all(|location| location.range.start.line < 4));
    }

    #[test]
    fn local_let_scope_starts_at_binding_and_stays_in_block() {
        let content = [
            "fn scoped() -> int {",
            "  item",
            "  if ready {",
            "    let item = 1",
            "    item",
            "  }",
            "  item",
            "}",
        ]
        .join("\n");
        let scope = reml_syntax::index::local_let_scope_range(&content, 0, 7, 4, "item")
            .expect("let scope");
        assert_eq!(scope, (3, 5));
        let locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "item",
            10,
            Some(scope),
            false,
            None,
            None,
        );
        let lines: Vec<_> = locations
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        assert_eq!(lines, vec![3, 4]);
    }

    #[test]
    fn workspace_scope_excludes_shadowed_local_occurrences() {
        let content = [
            "fn top() -> int { 0 }",
            "fn caller() -> int { top() }",
            "fn shadow() -> int {",
            "  let top = 1",
            "  top",
            "}",
        ]
        .join("\n");
        let locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "top",
            10,
            None,
            true,
            None,
            None,
        );
        assert_eq!(locations.len(), 2);
        assert_eq!(locations[0].range.start.line, 0);
        assert_eq!(locations[1].range.start.line, 1);
    }

    #[test]
    fn namespace_filter_splits_type_and_value_occurrences() {
        let content = [
            "type Result = Ok | Err",
            "fn build(value: Result) -> Result {",
            "  Result",
            "}",
        ]
        .join("\n");
        let type_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Result",
            10,
            None,
            false,
            Some("type"),
            None,
        );
        let value_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Result",
            10,
            None,
            false,
            Some("value"),
            None,
        );
        assert_eq!(type_locations.len(), 3);
        assert_eq!(value_locations.len(), 1);
        assert_eq!(value_locations[0].range.start.line, 2);
    }

    #[test]
    fn namespace_filter_splits_import_and_value_occurrences() {
        let content = [
            "use std.text as Text",
            "fn Text() -> int { 0 }",
            "fn run() -> int {",
            "  Text.length(\"a\")",
            "  Text()",
            "}",
        ]
        .join("\n");
        let import_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Text",
            10,
            None,
            false,
            Some("import"),
            None,
        );
        let value_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Text",
            10,
            None,
            false,
            Some("value"),
            None,
        );
        let import_lines: Vec<_> = import_locations
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        let value_lines: Vec<_> = value_locations
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        assert_eq!(import_lines, vec![0, 3]);
        assert_eq!(value_lines, vec![1, 4]);
    }

    #[test]
    fn qualifier_filter_limits_identifier_locations() {
        let content = [
            "fn run() -> int {",
            "  Text.length(\"a\")",
            "  Other.length(\"b\")",
            "  length(\"c\")",
            "}",
        ]
        .join("\n");
        let locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "length",
            10,
            None,
            false,
            None,
            Some("Text"),
        );
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0].range.start.line, 1);
    }

    #[test]
    fn namespace_filter_splits_variants_constructors_and_pattern_bindings() {
        let content = [
            "type Msg =",
            "  | Ping(Str)",
            "  | Stop",
            "fn decode(input: Msg) -> int {",
            "  match input with",
            "  | Ping(value) -> value",
            "  | Msg.Stop -> 0",
            "  Ok(value)",
            "}",
        ]
        .join("\n");
        let constructor_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Ping",
            10,
            None,
            false,
            Some("constructor"),
            None,
        );
        let variant_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Stop",
            10,
            None,
            false,
            Some("variant"),
            None,
        );
        let pattern_value_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "value",
            10,
            Some((5, 5)),
            false,
            Some("value"),
            None,
        );
        let constructor_lines: Vec<_> = constructor_locations
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        let variant_lines: Vec<_> = variant_locations
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        let value_columns: Vec<_> = pattern_value_locations
            .iter()
            .map(|location| location.range.start.character)
            .collect();
        assert_eq!(constructor_lines, vec![1, 5]);
        assert_eq!(variant_lines, vec![2, 6]);
        assert_eq!(value_columns, vec![9, 19]);

        let expression_constructor_locations = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Ok",
            10,
            None,
            false,
            Some("constructor"),
            None,
        );
        assert_eq!(expression_constructor_locations.len(), 1);
        assert_eq!(expression_constructor_locations[0].range.start.line, 7);
    }

    #[test]
    fn namespace_filter_handles_qualified_constructors_and_nested_patterns() {
        let content = [
            "type Shape =",
            "  | Circle(Int)",
            "  | Square",
            "fn area(input: Shape) -> int {",
            "  match input with",
            "  | Circle(radius) ->",
            "      match radius with",
            "      | Square -> 0",
            "      | other -> other",
            "  | Shape.Square -> 1",
            "  Types.Circle(1)",
            "}",
        ]
        .join("\n");

        let constructors = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Circle",
            20,
            None,
            false,
            Some("constructor"),
            None,
        );
        let qualified_constructors = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Circle",
            20,
            None,
            false,
            Some("constructor"),
            Some("Types"),
        );
        let variants = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "Square",
            20,
            None,
            false,
            Some("variant"),
            None,
        );
        let other_scope =
            reml_syntax::index::local_pattern_scope_range(&content, 3, 11, 8, "other")
                .expect("pattern scope");
        let pattern_bindings = find_identifier_locations(
            &content,
            "main.reml",
            "/tmp/reml/main.reml",
            "other",
            20,
            Some(other_scope),
            false,
            Some("value"),
            None,
        );

        let constructor_lines: Vec<_> = constructors
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        let variant_lines: Vec<_> = variants
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        let pattern_columns: Vec<_> = pattern_bindings
            .iter()
            .map(|location| location.range.start.character)
            .collect();

        assert_eq!(constructor_lines, vec![1, 5, 10]);
        assert_eq!(qualified_constructors.len(), 1);
        assert_eq!(qualified_constructors[0].range.start.line, 10);
        assert_eq!(variant_lines, vec![2, 9]);
        assert_eq!(pattern_columns, vec![8, 17]);
    }

    #[test]
    fn search_symbols_matches_qualified_name() {
        let mut state = ProjectIndexState::default();
        state.latest = Some(ProjectIndexSnapshot {
            root_path: "/tmp/reml".to_string(),
            state: "ready".to_string(),
            file_count: 1,
            reml_file_count: 1,
            symbol_count: 1,
            skipped_large_files: 0,
            truncated: false,
            duration_ms: 1,
            built_at_unix_ms: 1,
            files: vec![],
            module_dependencies: vec![],
            architecture_files: vec![],
            symbols: vec![ProjectIndexedSymbol {
                name: "length".to_string(),
                kind: "fn".to_string(),
                namespace: "value".to_string(),
                qualified_name: "std.text.length".to_string(),
                path: "text.reml".to_string(),
                line: 1,
                column: 1,
                container_name: None,
            }],
        });
        let results = state.search_symbols("std.text.length", 10);
        assert_eq!(results.symbols.len(), 1);
        assert_eq!(results.symbols[0].name, "length");
    }

    #[test]
    fn expression_constructor_target_uses_constructor_namespace_for_references_and_rename() {
        let root = std::env::temp_dir().join(format!(
            "reml-project-index-constructor-{}",
            current_unix_ms()
        ));
        std::fs::create_dir_all(&root).expect("create temp workspace");
        let path = root.join("main.reml");
        std::fs::write(
            &path,
            [
                "module sample.main",
                "type Result = Ok(int) | Err(string)",
                "fn Ok(value: int) -> int { value }",
                "fn run(value: int) -> Result {",
                "  Ok(value)",
                "}",
            ]
            .join("\n"),
        )
        .expect("write sample");

        let mut state = ProjectIndexState::default();
        state
            .build(root.to_str().expect("utf8 root"))
            .expect("build index");
        let references = state
            .search_references(
                root.to_str().expect("utf8 root"),
                "Ok",
                20,
                Some(path.to_str().expect("utf8 path")),
                Some(4),
                Some(3),
            )
            .expect("references");
        let lines: Vec<_> = references
            .locations
            .iter()
            .map(|location| location.range.start.line)
            .collect();
        assert_eq!(lines, vec![1, 4]);

        let rename = state
            .rename_preview(
                root.to_str().expect("utf8 root"),
                "Ok",
                "Okay",
                20,
                Some(path.to_str().expect("utf8 path")),
                Some(4),
                Some(3),
            )
            .expect("rename preview");
        assert_eq!(rename.location_count, 2);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn qualified_constructor_alias_target_reaches_definition_and_usage_across_files() {
        let root = std::env::temp_dir().join(format!(
            "reml-project-index-constructor-alias-{}",
            current_unix_ms()
        ));
        std::fs::create_dir_all(&root).expect("create temp workspace");
        let types_path = root.join("types.reml");
        let main_path = root.join("main.reml");
        std::fs::write(
            &types_path,
            ["module sample.types", "type Shape = Circle(int) | Square"].join("\n"),
        )
        .expect("write types sample");
        std::fs::write(
            &main_path,
            [
                "module sample.main",
                "use sample.types as Types",
                "fn run() -> Types.Shape {",
                "  Types.Circle(1)",
                "}",
            ]
            .join("\n"),
        )
        .expect("write main sample");

        let mut state = ProjectIndexState::default();
        state
            .build(root.to_str().expect("utf8 root"))
            .expect("build index");
        let references = state
            .search_references(
                root.to_str().expect("utf8 root"),
                "Circle",
                20,
                Some(main_path.to_str().expect("utf8 main path")),
                Some(3),
                Some(9),
            )
            .expect("references");
        let locations: Vec<_> = references
            .locations
            .iter()
            .map(|location| (location.path.as_str(), location.range.start.line))
            .collect();
        assert_eq!(locations, vec![("main.reml", 3), ("types.reml", 1)]);

        let rename = state
            .rename_preview(
                root.to_str().expect("utf8 root"),
                "Circle",
                "Round",
                20,
                Some(main_path.to_str().expect("utf8 main path")),
                Some(3),
                Some(9),
            )
            .expect("rename preview");
        assert_eq!(rename.location_count, 2);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn benchmark_rebuilds_workspace_and_reports_counts() {
        let root = std::env::temp_dir().join(format!(
            "reml-project-index-benchmark-{}",
            current_unix_ms()
        ));
        std::fs::create_dir_all(&root).expect("create temp workspace");
        std::fs::write(
            root.join("main.reml"),
            [
                "module benchmark.main",
                "use benchmark.types as Types",
                "",
                "type Item = Value",
                "fn run() -> int {",
                "  1",
                "}",
                "",
            ]
            .join("\n"),
        )
        .expect("write sample");

        let mut state = ProjectIndexState::default();
        let benchmark = state
            .benchmark(root.to_string_lossy().as_ref(), 2)
            .expect("benchmark result");

        assert_eq!(benchmark.iterations, 2);
        assert_eq!(benchmark.rebuild_durations_ms.len(), 2);
        assert_eq!(benchmark.last_reml_file_count, 1);
        assert!(benchmark.last_symbol_count >= 3);
        assert!(benchmark.last_dependency_count >= 1);

        std::fs::remove_dir_all(root).expect("cleanup temp workspace");
    }

    #[test]
    fn update_and_remove_file_mutate_existing_snapshot() {
        let root = std::env::temp_dir().join(format!(
            "reml-project-index-incremental-{}",
            current_unix_ms()
        ));
        std::fs::create_dir_all(&root).expect("create temp workspace");
        std::fs::write(
            root.join("main.reml"),
            [
                "module incremental.main",
                "",
                "type Item = Value",
                "fn run() -> Item {",
                "  Value",
                "}",
                "",
            ]
            .join("\n"),
        )
        .expect("write sample");

        let mut state = ProjectIndexState::default();
        let initial = state
            .build(root.to_string_lossy().as_ref())
            .expect("initial build");
        let updated = state
            .update_file(
                root.to_string_lossy().as_ref(),
                "main.reml",
                Some(
                    [
                        "module incremental.main",
                        "",
                        "type Item = Value",
                        "fn run() -> Item {",
                        "  Value",
                        "}",
                        "fn extra() -> Item {",
                        "  Value",
                        "}",
                        "",
                    ]
                    .join("\n")
                    .as_str(),
                ),
            )
            .expect("update file");
        assert_eq!(updated.reml_file_count, initial.reml_file_count);
        assert!(updated.symbol_count > initial.symbol_count);

        let removed = state
            .remove_file(root.to_string_lossy().as_ref(), "main.reml")
            .expect("remove file");
        assert_eq!(removed.reml_file_count, 0);
        assert_eq!(removed.symbol_count, 0);

        std::fs::remove_dir_all(root).expect("cleanup temp workspace");
    }
}
