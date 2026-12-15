use std::path::{Path, PathBuf};

use crate::protocol::{
    WorkspaceFileSearchResult, WorkspacePathResult, WorkspaceSelection, WorkspaceTextSearchResult,
    WorkspaceTreeNode,
};

const MAX_TREE_DEPTH: usize = 4;
const MAX_ENTRIES_PER_DIR: usize = 200;
const MAX_SEARCH_DEPTH: usize = 12;
const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;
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

pub fn open(path: &str) -> Result<WorkspaceSelection, String> {
    let trimmed = path.trim();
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

    let canonical = candidate
        .canonicalize()
        .map_err(|err| format!("ワークスペースの絶対パス解決に失敗しました: {trimmed} ({err})"))?;
    Ok(WorkspaceSelection {
        root_path: canonical.to_string_lossy().to_string(),
    })
}

pub fn list_tree(root_path: &str) -> Result<Vec<WorkspaceTreeNode>, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    collect_tree_nodes(&canonical_root, &canonical_root, 0)
}

pub fn list_children(root_path: &str, parent_path: &str) -> Result<Vec<WorkspaceTreeNode>, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let canonical_parent = resolve_existing_tree_path(&canonical_root, parent_path, true)?;
    collect_tree_nodes(&canonical_parent, &canonical_root, MAX_TREE_DEPTH - 1)
}

pub fn create_file(
    root_path: &str,
    parent_path: &str,
    name: &str,
) -> Result<WorkspacePathResult, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let canonical_parent = resolve_existing_tree_path(&canonical_root, parent_path, true)?;
    let entry_name = validate_entry_name(name)?;
    let target = canonical_parent.join(entry_name);
    ensure_within_root(&canonical_root, &target)?;

    if target.exists() {
        return Err(format!("すでに存在します: {}", target.display()));
    }

    std::fs::write(&target, "")
        .map_err(|err| format!("ファイル作成に失敗しました: {} ({err})", target.display()))?;

    Ok(WorkspacePathResult {
        path: relative_path_string(&target, &canonical_root),
    })
}

pub fn create_directory(
    root_path: &str,
    parent_path: &str,
    name: &str,
) -> Result<WorkspacePathResult, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let canonical_parent = resolve_existing_tree_path(&canonical_root, parent_path, true)?;
    let entry_name = validate_entry_name(name)?;
    let target = canonical_parent.join(entry_name);
    ensure_within_root(&canonical_root, &target)?;

    if target.exists() {
        return Err(format!("すでに存在します: {}", target.display()));
    }

    std::fs::create_dir(&target).map_err(|err| {
        format!(
            "ディレクトリ作成に失敗しました: {} ({err})",
            target.display()
        )
    })?;

    Ok(WorkspacePathResult {
        path: relative_path_string(&target, &canonical_root),
    })
}

pub fn delete_entry(root_path: &str, target_path: &str) -> Result<(), String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let canonical_target = resolve_existing_tree_path(&canonical_root, target_path, false)?;
    if canonical_target == canonical_root {
        return Err("ワークスペースのルートは削除できません。".to_string());
    }

    let metadata = std::fs::metadata(&canonical_target).map_err(|err| {
        format!(
            "対象を参照できません: {} ({err})",
            canonical_target.display()
        )
    })?;
    if metadata.is_dir() {
        std::fs::remove_dir_all(&canonical_target).map_err(|err| {
            format!(
                "ディレクトリ削除に失敗しました: {} ({err})",
                canonical_target.display()
            )
        })?;
    } else {
        std::fs::remove_file(&canonical_target).map_err(|err| {
            format!(
                "ファイル削除に失敗しました: {} ({err})",
                canonical_target.display()
            )
        })?;
    }

    Ok(())
}

pub fn rename_entry(
    root_path: &str,
    target_path: &str,
    new_name: &str,
) -> Result<WorkspacePathResult, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let canonical_target = resolve_existing_tree_path(&canonical_root, target_path, false)?;
    if canonical_target == canonical_root {
        return Err("ワークスペースのルート名は変更できません。".to_string());
    }

    let entry_name = validate_entry_name(new_name)?;
    let parent_dir = canonical_target.parent().ok_or_else(|| {
        format!(
            "親ディレクトリを解決できません: {}",
            canonical_target.display()
        )
    })?;
    let renamed = parent_dir.join(entry_name);
    ensure_within_root(&canonical_root, &renamed)?;

    if renamed.exists() {
        return Err(format!("同名のエントリが存在します: {}", renamed.display()));
    }

    std::fs::rename(&canonical_target, &renamed).map_err(|err| {
        format!(
            "名前変更に失敗しました: {} -> {} ({err})",
            canonical_target.display(),
            renamed.display()
        )
    })?;

    Ok(WorkspacePathResult {
        path: relative_path_string(&renamed, &canonical_root),
    })
}

pub fn search_files(
    root_path: &str,
    query: &str,
    max_results: usize,
) -> Result<Vec<WorkspaceFileSearchResult>, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let query = query.trim().to_lowercase();
    let limit = max_results.clamp(1, 500);
    let mut results = Vec::new();
    collect_file_search_results(
        &canonical_root,
        &canonical_root,
        &query,
        0,
        limit,
        &mut results,
    )?;
    results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    results.truncate(limit);
    Ok(results)
}

pub fn search_text(
    root_path: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    max_results: usize,
) -> Result<Vec<WorkspaceTextSearchResult>, String> {
    let canonical_root = validate_workspace_root(root_path)?;
    let needle = query.trim();
    if needle.is_empty() {
        return Ok(Vec::new());
    }

    let limit = max_results.clamp(1, 500);
    let mut results = Vec::new();
    collect_text_search_results(
        &canonical_root,
        &canonical_root,
        needle,
        case_sensitive,
        whole_word,
        0,
        limit,
        &mut results,
    )?;
    Ok(results)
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

fn collect_file_search_results(
    current_dir: &Path,
    root_dir: &Path,
    query: &str,
    depth: usize,
    limit: usize,
    results: &mut Vec<WorkspaceFileSearchResult>,
) -> Result<(), String> {
    if depth >= MAX_SEARCH_DEPTH || results.len() >= limit {
        return Ok(());
    }

    let entries = sorted_dir_entries(current_dir)?;
    for (name, path, is_dir) in entries {
        if is_dir {
            if is_ignored_dir(&name) {
                continue;
            }
            collect_file_search_results(&path, root_dir, query, depth + 1, limit, results)?;
            continue;
        }

        let relative_path = relative_path_string(&path, root_dir);
        let score = file_match_score(&name, &relative_path, query);
        if score == 0 {
            continue;
        }
        results.push(WorkspaceFileSearchResult {
            path: path.to_string_lossy().to_string(),
            name,
            score,
        });
        if results.len() >= limit {
            break;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::only_used_in_recursion)]
fn collect_text_search_results(
    current_dir: &Path,
    root_dir: &Path,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    depth: usize,
    limit: usize,
    results: &mut Vec<WorkspaceTextSearchResult>,
) -> Result<(), String> {
    if depth >= MAX_SEARCH_DEPTH || results.len() >= limit {
        return Ok(());
    }

    let entries = sorted_dir_entries(current_dir)?;
    for (name, path, is_dir) in entries {
        if is_dir {
            if is_ignored_dir(&name) {
                continue;
            }
            collect_text_search_results(
                &path,
                root_dir,
                query,
                case_sensitive,
                whole_word,
                depth + 1,
                limit,
                results,
            )?;
            continue;
        }

        if !is_searchable_text_file(&path) {
            continue;
        }
        collect_matches_in_file(&path, query, case_sensitive, whole_word, limit, results)?;
        if results.len() >= limit {
            break;
        }
    }
    Ok(())
}

fn collect_matches_in_file(
    path: &Path,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    limit: usize,
    results: &mut Vec<WorkspaceTextSearchResult>,
) -> Result<(), String> {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(_) => return Ok(()),
    };
    let query_cmp = if case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };

    for (line_index, line) in content.lines().enumerate() {
        let line_cmp = if case_sensitive {
            line.to_string()
        } else {
            line.to_lowercase()
        };
        let Some(column_index) = line_cmp.find(&query_cmp) else {
            continue;
        };
        if whole_word && !is_whole_word_match(&line_cmp, column_index, query_cmp.len()) {
            continue;
        }
        results.push(WorkspaceTextSearchResult {
            path: path.to_string_lossy().to_string(),
            line: u32::try_from(line_index + 1).unwrap_or(u32::MAX),
            column: u32::try_from(column_index + 1).unwrap_or(u32::MAX),
            preview: line.trim().chars().take(240).collect(),
        });
        if results.len() >= limit {
            break;
        }
    }
    Ok(())
}

fn sorted_dir_entries(current_dir: &Path) -> Result<Vec<(String, PathBuf, bool)>, String> {
    let read_dir = std::fs::read_dir(current_dir).map_err(|err| {
        format!(
            "ディレクトリ一覧を取得できません: {} ({err})",
            current_dir.display()
        )
    })?;

    let mut entries = Vec::new();
    for entry_result in read_dir {
        let entry = match entry_result {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        entries.push((name, path, metadata.is_dir()));
    }
    entries.sort_by(|a, b| match (a.2, b.2) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.0.to_lowercase().cmp(&b.0.to_lowercase()),
    });
    Ok(entries)
}

fn file_match_score(name: &str, relative_path: &str, query: &str) -> u32 {
    if query.is_empty() {
        return if name.ends_with(".reml") { 20 } else { 10 };
    }

    let name_lower = name.to_lowercase();
    let path_lower = relative_path.to_lowercase();
    if name_lower == query {
        return 120;
    }
    if name_lower.starts_with(query) {
        return 100;
    }
    if name_lower.contains(query) {
        return 80;
    }
    if path_lower.contains(query) {
        return 50;
    }
    if fuzzy_match(&path_lower, query) {
        return 30;
    }
    0
}

fn fuzzy_match(candidate: &str, query: &str) -> bool {
    let mut chars = candidate.chars();
    query
        .chars()
        .all(|needle| chars.any(|candidate| candidate == needle))
}

fn is_whole_word_match(line: &str, start: usize, len: usize) -> bool {
    let before = line[..start].chars().next_back();
    let after = line[start + len..].chars().next();
    !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
}

fn is_word_char(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphanumeric()
}

fn is_searchable_text_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if metadata.len() > MAX_TEXT_FILE_BYTES {
        return false;
    }
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("reml" | "md" | "txt" | "rs" | "toml" | "json" | "ts" | "tsx" | "js" | "css")
    )
}

fn is_ignored_dir(name: &str) -> bool {
    IGNORED_DIRS.iter().any(|ignored| ignored == &name)
}

fn resolve_existing_tree_path(
    root_dir: &Path,
    tree_path: &str,
    expect_directory: bool,
) -> Result<PathBuf, String> {
    let trimmed = tree_path.trim();
    let candidate = if trimmed.is_empty() {
        root_dir.to_path_buf()
    } else {
        let path = PathBuf::from(trimmed);
        if path.is_absolute() {
            path
        } else {
            root_dir.join(path)
        }
    };
    let canonical = candidate
        .canonicalize()
        .map_err(|err| format!("パスを解決できません: {} ({err})", candidate.display()))?;
    ensure_within_root(root_dir, &canonical)?;

    let metadata = std::fs::metadata(&canonical)
        .map_err(|err| format!("対象を参照できません: {} ({err})", canonical.display()))?;
    if expect_directory && !metadata.is_dir() {
        return Err(format!(
            "ディレクトリを指定してください: {}",
            canonical.display()
        ));
    }

    Ok(canonical)
}

fn ensure_within_root(root_dir: &Path, candidate: &Path) -> Result<(), String> {
    if candidate.starts_with(root_dir) {
        Ok(())
    } else {
        Err(format!(
            "ワークスペース外のパスは操作できません: {}",
            candidate.display()
        ))
    }
}

fn validate_entry_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("名前が空です。".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("`.` や `..` は名前に使えません。".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("名前にパス区切り文字は使えません。".to_string());
    }
    Ok(trimmed)
}

fn relative_path_string(path: &Path, root_dir: &Path) -> String {
    path.strip_prefix(root_dir)
        .map_or_else(
            |_| path.to_string_lossy().to_string(),
            |value| value.to_string_lossy().to_string(),
        )
        .replace('\\', "/")
}

fn collect_tree_nodes(
    current_dir: &Path,
    root_dir: &Path,
    depth: usize,
) -> Result<Vec<WorkspaceTreeNode>, String> {
    if depth >= MAX_TREE_DEPTH {
        return Ok(Vec::new());
    }

    let entries = sorted_dir_entries(current_dir)?;

    let mut nodes = Vec::new();
    for (index, (name, path, is_dir)) in entries.into_iter().enumerate() {
        if index >= MAX_ENTRIES_PER_DIR {
            break;
        }

        let relative_path = path
            .strip_prefix(root_dir)
            .map_or_else(
                |_| path.to_string_lossy().to_string(),
                |value| value.to_string_lossy().to_string(),
            )
            .replace('\\', "/");

        let children = if is_dir {
            collect_tree_nodes(&path, root_dir, depth + 1).unwrap_or_default()
        } else {
            Vec::new()
        };

        nodes.push(WorkspaceTreeNode {
            name,
            path: relative_path,
            is_dir,
            children,
        });
    }

    Ok(nodes)
}
