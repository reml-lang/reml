use std::io::Write;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusResult {
    pub is_repository: bool,
    pub branch: Option<String>,
    pub branch_detail: GitBranchDetail,
    pub counts: GitStatusCounts,
    pub entries: Vec<GitStatusEntry>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchDetail {
    pub name: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub detached: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusCounts {
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
    pub conflicted: usize,
    pub renamed: usize,
    pub deleted: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusEntry {
    pub path: String,
    pub index_status: String,
    pub worktree_status: String,
    pub original_path: Option<String>,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
    pub renamed: bool,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffResult {
    pub path: String,
    pub diff: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFileContentResult {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommandResult {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitGraphOptions {
    pub max_count: Option<usize>,
    pub all: Option<bool>,
    pub branch: Option<String>,
    pub include_remotes: Option<bool>,
    pub include_tags: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitGraphResult {
    pub root_path: String,
    pub head: Option<String>,
    pub current_branch: Option<String>,
    pub commits: Vec<GitGraphCommit>,
    pub truncated: bool,
    pub max_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitGraphCommit {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub author_date: String,
    pub subject: String,
    pub refs: Vec<GitGraphRef>,
    pub is_head: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitGraphRef {
    pub name: String,
    pub full_name: String,
    pub kind: GitGraphRefKind,
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GitGraphRefKind {
    Head,
    Remote,
    Tag,
    Stash,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitFilesResult {
    pub commit_hash: String,
    pub files: Vec<GitCommitFileChange>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitFileChange {
    pub path: String,
    pub original_path: Option<String>,
    pub status: GitCommitFileChangeStatus,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GitCommitFileChangeStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Typechange,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitFileDiffResult {
    pub commit_hash: String,
    pub path: String,
    pub diff: String,
}

pub fn status(root_path: &str) -> Result<GitStatusResult, String> {
    let output = Command::new("git")
        .args(["-C", root_path, "status", "--porcelain=v1", "-z", "-b"])
        .output()
        .map_err(|error| format!("git status を実行できません: {error}"))?;

    if !output.status.success() {
        return Ok(GitStatusResult {
            is_repository: false,
            branch: None,
            branch_detail: GitBranchDetail::default(),
            counts: GitStatusCounts::default(),
            entries: Vec::new(),
        });
    }

    Ok(parse_status_z_output(&output.stdout))
}

pub fn graph(root_path: &str, options: GitGraphOptions) -> Result<GitGraphResult, String> {
    let max_count = options.max_count.unwrap_or(200).clamp(1, 2000);
    if !is_git_repository(root_path)? {
        return Ok(empty_graph_result(root_path, max_count));
    }

    let head = optional_git_stdout(&["-C", root_path, "rev-parse", "HEAD"])?;
    let current_branch = optional_git_stdout(&["-C", root_path, "branch", "--show-current"])?;
    let mut args: Vec<String> = vec![
        "-C".to_string(),
        root_path.to_string(),
        "log".to_string(),
        "--date=iso-strict".to_string(),
        "--decorate=full".to_string(),
        "--parents".to_string(),
        "--topo-order".to_string(),
        format!("--max-count={}", max_count + 1),
        "--pretty=format:%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%ad%x1f%D%x1f%s%x1e".to_string(),
    ];
    if options.all.unwrap_or(false) {
        args.push("--all".to_string());
    } else if let Some(branch) = options
        .branch
        .as_deref()
        .filter(|branch| !branch.is_empty())
    {
        args.push(branch.to_string());
    } else {
        args.push("HEAD".to_string());
    }
    if options.include_remotes.unwrap_or(false) {
        args.push("--remotes".to_string());
    }
    if options.include_tags.unwrap_or(false) {
        args.push("--tags".to_string());
    }

    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(|error| format!("git log を実行できません: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("does not have any commits yet")
            || stderr.contains("bad revision 'HEAD'")
            || stderr.contains("ambiguous argument 'HEAD'")
        {
            return Ok(empty_graph_result(root_path, max_count));
        }
        return Err(format!("git log に失敗しました: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut commits = parse_graph_log_output(&stdout);
    let truncated = commits.len() > max_count;
    commits.truncate(max_count);
    let head_ref = head.as_deref();
    for commit in &mut commits {
        commit.is_head = head_ref == Some(commit.hash.as_str())
            || commit
                .refs
                .iter()
                .any(|reference| reference.kind == GitGraphRefKind::Head);
    }

    Ok(GitGraphResult {
        root_path: root_path.to_string(),
        head,
        current_branch,
        commits,
        truncated,
        max_count,
    })
}

pub fn commit_files(root_path: &str, commit_hash: &str) -> Result<GitCommitFilesResult, String> {
    let output = run_git(&[
        "-C",
        root_path,
        "show",
        "--name-status",
        "--format=",
        "--find-renames",
        commit_hash,
    ])?;
    if !output.success {
        return Err(format!(
            "commit files を取得できません: {}",
            output.stderr.trim()
        ));
    }
    Ok(GitCommitFilesResult {
        commit_hash: commit_hash.to_string(),
        files: parse_commit_files_output(&output.stdout),
    })
}

pub fn commit_file_diff(
    root_path: &str,
    commit_hash: &str,
    path: &str,
) -> Result<GitCommitFileDiffResult, String> {
    let output = run_git(&[
        "-C",
        root_path,
        "show",
        "--format=",
        "--find-renames",
        "--patch",
        commit_hash,
        "--",
        path,
    ])?;
    if !output.success {
        return Err(format!(
            "commit file diff を取得できません: {}",
            output.stderr.trim()
        ));
    }
    Ok(GitCommitFileDiffResult {
        commit_hash: commit_hash.to_string(),
        path: path.to_string(),
        diff: output.stdout,
    })
}

pub fn diff(root_path: &str, path: &str, staged: bool) -> Result<GitDiffResult, String> {
    let mut args = vec!["-C", root_path, "diff", "--no-ext-diff"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--", path]);
    let output = run_git(&args)?;
    Ok(GitDiffResult {
        path: path.to_string(),
        diff: output.stdout,
    })
}

pub fn show_file(
    root_path: &str,
    path: &str,
    revision: &str,
) -> Result<GitFileContentResult, String> {
    let spec = format!("{revision}:{path}");
    let output = run_git(&["-C", root_path, "show", &spec])?;
    Ok(GitFileContentResult {
        path: path.to_string(),
        content: if output.success {
            output.stdout
        } else {
            String::new()
        },
    })
}

pub fn stage(root_path: &str, path: &str) -> Result<GitCommandResult, String> {
    run_git(&["-C", root_path, "add", "--", path])
}

pub fn stage_all(root_path: &str) -> Result<GitCommandResult, String> {
    run_git(&["-C", root_path, "add", "-A"])
}

pub fn unstage(root_path: &str, path: &str) -> Result<GitCommandResult, String> {
    run_git(&["-C", root_path, "restore", "--staged", "--", path])
}

pub fn unstage_all(root_path: &str) -> Result<GitCommandResult, String> {
    run_git(&["-C", root_path, "restore", "--staged", "--", "."])
}

pub fn discard(root_path: &str, path: &str, _untracked: bool) -> Result<GitCommandResult, String> {
    let reset = run_git(&["-C", root_path, "reset", "-q", "HEAD", "--", path])?;
    if !reset.success {
        return run_git(&["-C", root_path, "clean", "-f", "--", path]);
    }
    let checkout = run_git(&["-C", root_path, "checkout", "-q", "--", path])?;
    if checkout.success {
        return Ok(checkout);
    }
    run_git(&["-C", root_path, "clean", "-f", "--", path])
}

pub fn apply_patch(
    root_path: &str,
    patch: &str,
    staged: bool,
    reverse: bool,
) -> Result<GitCommandResult, String> {
    let mut args = vec!["-C", root_path, "apply"];
    if staged {
        args.push("--cached");
    }
    if reverse {
        args.push("--reverse");
    }
    run_git_with_stdin(&args, patch)
}

pub fn commit(root_path: &str, message: &str) -> Result<GitCommandResult, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err("commit message が空です".to_string());
    }
    run_git(&["-C", root_path, "commit", "-m", trimmed])
}

fn run_git_with_stdin(args: &[&str], stdin_text: &str) -> Result<GitCommandResult, String> {
    let mut child = Command::new("git")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("git を実行できません: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_text.as_bytes())
            .map_err(|error| format!("git stdin に書き込めません: {error}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("git の終了待機に失敗しました: {error}"))?;
    Ok(GitCommandResult {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    })
}

fn run_git(args: &[&str]) -> Result<GitCommandResult, String> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(|error| format!("git を実行できません: {error}"))?;
    Ok(GitCommandResult {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
    })
}

fn is_git_repository(root_path: &str) -> Result<bool, String> {
    let output = Command::new("git")
        .args(["-C", root_path, "rev-parse", "--is-inside-work-tree"])
        .output()
        .map_err(|error| format!("git repository 判定を実行できません: {error}"))?;
    Ok(output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "true")
}

fn optional_git_stdout(args: &[&str]) -> Result<Option<String>, String> {
    let output = Command::new("git")
        .args(args)
        .output()
        .map_err(|error| format!("git を実行できません: {error}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(if value.is_empty() { None } else { Some(value) })
}

fn empty_graph_result(root_path: &str, max_count: usize) -> GitGraphResult {
    GitGraphResult {
        root_path: root_path.to_string(),
        head: None,
        current_branch: None,
        commits: Vec::new(),
        truncated: false,
        max_count,
    }
}

fn parse_graph_log_output(stdout: &str) -> Vec<GitGraphCommit> {
    stdout
        .split('\x1e')
        .filter_map(|record| {
            let trimmed = record.trim_matches('\n');
            if trimmed.is_empty() {
                None
            } else {
                parse_graph_log_record(trimmed)
            }
        })
        .collect()
}

fn parse_graph_log_record(record: &str) -> Option<GitGraphCommit> {
    let mut fields = record.split('\x1f');
    let hash = fields.next()?.to_string();
    let short_hash = fields.next()?.to_string();
    let parents = fields
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .filter(|parent| !parent.is_empty())
        .map(ToString::to_string)
        .collect();
    let author_name = fields.next().unwrap_or_default().to_string();
    let author_email = fields.next().unwrap_or_default().to_string();
    let author_date = fields.next().unwrap_or_default().to_string();
    let refs = parse_graph_decorations(fields.next().unwrap_or_default());
    let subject = fields.collect::<Vec<_>>().join("\x1f");
    let is_head = refs
        .iter()
        .any(|reference| reference.kind == GitGraphRefKind::Head);
    Some(GitGraphCommit {
        hash,
        short_hash,
        parents,
        author_name,
        author_email,
        author_date,
        subject,
        refs,
        is_head,
    })
}

fn parse_graph_decorations(decorations: &str) -> Vec<GitGraphRef> {
    let mut refs = Vec::new();
    for decoration in decorations
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        if let Some((left, right)) = decoration.split_once(" -> ") {
            refs.push(normalize_graph_ref(left, true));
            refs.push(normalize_graph_ref(right, false));
        } else {
            let current = decoration == "HEAD";
            refs.push(normalize_graph_ref(decoration, current));
        }
    }
    refs
}

fn normalize_graph_ref(raw: &str, current: bool) -> GitGraphRef {
    let full_name = raw.strip_prefix("tag: ").unwrap_or(raw).to_string();
    let kind = classify_graph_ref_kind(&full_name);
    GitGraphRef {
        name: display_graph_ref_name(&full_name, &kind),
        full_name,
        kind,
        current,
    }
}

fn classify_graph_ref_kind(full_name: &str) -> GitGraphRefKind {
    if full_name == "HEAD" {
        GitGraphRefKind::Head
    } else if full_name.starts_with("refs/remotes/") {
        GitGraphRefKind::Remote
    } else if full_name.starts_with("refs/tags/") {
        GitGraphRefKind::Tag
    } else if full_name.starts_with("refs/stash") {
        GitGraphRefKind::Stash
    } else {
        GitGraphRefKind::Other
    }
}

fn display_graph_ref_name(full_name: &str, kind: &GitGraphRefKind) -> String {
    match kind {
        GitGraphRefKind::Head => "HEAD".to_string(),
        GitGraphRefKind::Remote => full_name
            .strip_prefix("refs/remotes/")
            .unwrap_or(full_name)
            .to_string(),
        GitGraphRefKind::Tag => full_name
            .strip_prefix("refs/tags/")
            .unwrap_or(full_name)
            .to_string(),
        GitGraphRefKind::Stash => full_name
            .strip_prefix("refs/")
            .unwrap_or(full_name)
            .to_string(),
        GitGraphRefKind::Other => full_name
            .strip_prefix("refs/heads/")
            .unwrap_or(full_name)
            .to_string(),
    }
}

fn parse_commit_files_output(stdout: &str) -> Vec<GitCommitFileChange> {
    stdout
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            parse_commit_file_line(trimmed)
        })
        .collect()
}

fn parse_commit_file_line(line: &str) -> Option<GitCommitFileChange> {
    let parts: Vec<&str> = line.split('\t').collect();
    let raw_status = parts.first()?.trim();
    let status = commit_file_status(raw_status);
    match status {
        GitCommitFileChangeStatus::Renamed | GitCommitFileChangeStatus::Copied => {
            if parts.len() < 3 {
                return None;
            }
            Some(GitCommitFileChange {
                path: parts[2].to_string(),
                original_path: Some(parts[1].to_string()),
                status,
            })
        }
        _ => {
            let path = parts.get(1)?;
            Some(GitCommitFileChange {
                path: (*path).to_string(),
                original_path: None,
                status,
            })
        }
    }
}

fn commit_file_status(raw_status: &str) -> GitCommitFileChangeStatus {
    match raw_status.chars().next().unwrap_or(' ') {
        'A' => GitCommitFileChangeStatus::Added,
        'M' => GitCommitFileChangeStatus::Modified,
        'D' => GitCommitFileChangeStatus::Deleted,
        'R' => GitCommitFileChangeStatus::Renamed,
        'C' => GitCommitFileChangeStatus::Copied,
        'T' => GitCommitFileChangeStatus::Typechange,
        _ => GitCommitFileChangeStatus::Unknown,
    }
}

fn parse_status_z_output(stdout: &[u8]) -> GitStatusResult {
    let parts: Vec<String> = stdout
        .split(|byte| *byte == b'\0')
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).to_string())
        .collect();
    parse_status_records(&parts, true)
}

#[allow(dead_code)]
fn parse_status_output(stdout: &str) -> GitStatusResult {
    let records: Vec<String> = stdout
        .lines()
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect();
    parse_status_records(&records, false)
}

fn parse_status_records(records: &[String], z_mode: bool) -> GitStatusResult {
    let mut branch_detail = GitBranchDetail::default();
    let mut entries = Vec::new();
    let mut index = 0;
    while index < records.len() {
        let line = &records[index];
        if let Some(header) = line.strip_prefix("## ") {
            branch_detail = parse_branch_header(header);
            index += 1;
            continue;
        }
        if line.len() < 4 {
            index += 1;
            continue;
        }
        let index_status = line[0..1].to_string();
        let worktree_status = line[1..2].to_string();
        let path_text = line[3..].to_string();
        let mut original_path = None;
        let path = if z_mode {
            if is_renamed_status(&index_status, &worktree_status) && index + 1 < records.len() {
                index += 1;
                original_path = Some(records[index].clone());
            }
            path_text
        } else if path_text.contains(" -> ") {
            let mut parts = path_text.splitn(2, " -> ");
            original_path = parts.next().map(ToString::to_string);
            parts.next().unwrap_or(&path_text).to_string()
        } else {
            path_text
        };
        entries.push(classify_status_entry(
            path,
            index_status,
            worktree_status,
            original_path,
        ));
        index += 1;
    }
    let counts = count_status_entries(&entries);
    let branch = branch_detail.name.clone();

    GitStatusResult {
        is_repository: true,
        branch,
        branch_detail,
        counts,
        entries,
    }
}

fn parse_branch_header(header: &str) -> GitBranchDetail {
    let (main, flags) = match header.split_once(" [") {
        Some((main, rest)) => (main, rest.trim_end_matches(']')),
        None => (header, ""),
    };
    let (name, upstream) = match main.split_once("...") {
        Some((name, upstream)) => (Some(name.to_string()), Some(upstream.to_string())),
        None => (Some(main.to_string()), None),
    };
    let mut detail = GitBranchDetail {
        name,
        upstream,
        detached: main.starts_with("(HEAD detached"),
        ..GitBranchDetail::default()
    };
    for flag in flags.split(',').map(str::trim) {
        if let Some(value) = flag.strip_prefix("ahead ") {
            detail.ahead = value.parse().unwrap_or(0);
        } else if let Some(value) = flag.strip_prefix("behind ") {
            detail.behind = value.parse().unwrap_or(0);
        }
    }
    detail
}

fn classify_status_entry(
    path: String,
    index_status: String,
    worktree_status: String,
    original_path: Option<String>,
) -> GitStatusEntry {
    let untracked = index_status == "?" && worktree_status == "?";
    let conflicted = is_conflicted_status(&index_status, &worktree_status);
    let staged = !untracked && index_status != " " && !conflicted;
    let unstaged = !untracked && worktree_status != " " && !conflicted;
    let renamed = is_renamed_status(&index_status, &worktree_status);
    let deleted = index_status == "D" || worktree_status == "D";
    GitStatusEntry {
        path,
        index_status,
        worktree_status,
        original_path,
        staged,
        unstaged,
        untracked,
        conflicted,
        renamed,
        deleted,
    }
}

fn count_status_entries(entries: &[GitStatusEntry]) -> GitStatusCounts {
    let mut counts = GitStatusCounts::default();
    for entry in entries {
        counts.staged += usize::from(entry.staged);
        counts.unstaged += usize::from(entry.unstaged);
        counts.untracked += usize::from(entry.untracked);
        counts.conflicted += usize::from(entry.conflicted);
        counts.renamed += usize::from(entry.renamed);
        counts.deleted += usize::from(entry.deleted);
    }
    counts
}

fn is_renamed_status(index_status: &str, worktree_status: &str) -> bool {
    index_status == "R" || worktree_status == "R"
}

fn is_conflicted_status(index_status: &str, worktree_status: &str) -> bool {
    matches!(
        (index_status, worktree_status),
        ("D", "D") | ("A", "U") | ("U", "D") | ("U", "A") | ("D", "U") | ("A", "A") | ("U", "U")
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{
        classify_graph_ref_kind, graph, parse_commit_files_output, parse_graph_decorations,
        parse_graph_log_output, parse_status_output, parse_status_z_output,
        GitCommitFileChangeStatus, GitGraphOptions, GitGraphRefKind,
    };

    #[test]
    fn parses_branch_and_status_entries() {
        let result = parse_status_output(
            "## main...origin/main\n M src/main.rs\nA  README.md\n?? notes.md\nR  old.rs -> new.rs\n",
        );

        assert!(result.is_repository);
        assert_eq!(result.branch.as_deref(), Some("main"));
        assert_eq!(result.entries.len(), 4);
        assert_eq!(result.entries[0].path, "src/main.rs");
        assert_eq!(result.entries[0].index_status, " ");
        assert_eq!(result.entries[0].worktree_status, "M");
        assert!(result.entries[0].unstaged);
        assert_eq!(result.entries[2].path, "notes.md");
        assert_eq!(result.entries[3].path, "new.rs");
        assert_eq!(result.entries[3].original_path.as_deref(), Some("old.rs"));
        assert_eq!(result.counts.staged, 2);
        assert_eq!(result.counts.unstaged, 1);
        assert_eq!(result.counts.untracked, 1);
        assert_eq!(result.counts.renamed, 1);
    }

    #[test]
    fn parses_z_status_entries_with_spaces_and_renames() {
        let output = b"## main...origin/main [ahead 1, behind 2]\0 M src/has space.reml\0R  src/new name.reml\0src/old name.reml\0?? scratch file.reml\0";
        let result = parse_status_z_output(output);

        assert_eq!(result.branch.as_deref(), Some("main"));
        assert_eq!(
            result.branch_detail.upstream.as_deref(),
            Some("origin/main")
        );
        assert_eq!(result.branch_detail.ahead, 1);
        assert_eq!(result.branch_detail.behind, 2);
        assert_eq!(result.entries.len(), 3);
        assert_eq!(result.entries[0].path, "src/has space.reml");
        assert_eq!(result.entries[1].path, "src/new name.reml");
        assert_eq!(
            result.entries[1].original_path.as_deref(),
            Some("src/old name.reml")
        );
        assert_eq!(result.entries[2].path, "scratch file.reml");
        assert_eq!(result.counts.staged, 1);
        assert_eq!(result.counts.unstaged, 1);
        assert_eq!(result.counts.untracked, 1);
        assert_eq!(result.counts.renamed, 1);
    }

    #[test]
    fn classifies_conflicted_and_deleted_entries() {
        let result =
            parse_status_output("## main\nUU both.reml\n D deleted.reml\nD  staged_deleted.reml\n");

        assert!(result.entries[0].conflicted);
        assert!(result.entries[1].deleted);
        assert!(result.entries[2].deleted);
        assert_eq!(result.counts.conflicted, 1);
        assert_eq!(result.counts.deleted, 2);
        assert_eq!(result.counts.staged, 1);
        assert_eq!(result.counts.unstaged, 1);
    }

    #[test]
    fn parses_graph_log_records_with_parents_and_decorations() {
        let output = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\x1faa\x1fbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb cccccccccccccccccccccccccccccccccccccccc\x1fAda\x1fada@example.com\x1f2026-05-24T10:00:00+09:00\x1fHEAD -> refs/heads/main, tag: refs/tags/v1, refs/remotes/origin/main\x1fMerge feature\x1e";
        let commits = parse_graph_log_output(output);

        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].hash, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert_eq!(commits[0].parents.len(), 2);
        assert_eq!(commits[0].author_name, "Ada");
        assert_eq!(commits[0].subject, "Merge feature");
        assert!(commits[0].is_head);
        assert_eq!(commits[0].refs[0].kind, GitGraphRefKind::Head);
        assert_eq!(commits[0].refs[1].name, "main");
        assert_eq!(commits[0].refs[2].kind, GitGraphRefKind::Tag);
        assert_eq!(commits[0].refs[2].name, "v1");
        assert_eq!(commits[0].refs[3].kind, GitGraphRefKind::Remote);
        assert_eq!(commits[0].refs[3].name, "origin/main");
    }

    #[test]
    fn parses_graph_decorations_and_classifies_ref_kinds() {
        let refs = parse_graph_decorations(
            "HEAD -> refs/heads/main, refs/remotes/origin/main, tag: refs/tags/v1, refs/stash",
        );

        assert_eq!(refs.len(), 5);
        assert_eq!(refs[0].name, "HEAD");
        assert!(refs[0].current);
        assert_eq!(refs[1].name, "main");
        assert_eq!(refs[2].kind, GitGraphRefKind::Remote);
        assert_eq!(refs[3].kind, GitGraphRefKind::Tag);
        assert_eq!(refs[4].kind, GitGraphRefKind::Stash);
        assert_eq!(
            classify_graph_ref_kind("refs/heads/main"),
            GitGraphRefKind::Other
        );
    }

    #[test]
    fn graph_returns_empty_for_empty_repository() {
        let repo = TempGitRepo::new("empty");
        run_git_command(repo.path(), &["init"]);

        let result = graph(repo.path(), graph_options(10)).expect("graph should succeed");

        assert_eq!(result.root_path, repo.path());
        assert!(result.head.is_none());
        assert!(result.current_branch.is_none());
        assert!(result.commits.is_empty());
        assert!(!result.truncated);
    }

    #[test]
    fn graph_reads_fixture_repository_and_marks_truncated() {
        let repo = TempGitRepo::new("history");
        run_git_command(repo.path(), &["init", "-b", "main"]);
        run_git_command(repo.path(), &["config", "user.name", "Reml Test"]);
        run_git_command(repo.path(), &["config", "user.email", "reml@example.com"]);
        for index in 1..=3 {
            fs::write(
                format!("{}/file.txt", repo.path()),
                format!("commit {index}\n"),
            )
            .expect("write fixture file");
            run_git_command(repo.path(), &["add", "file.txt"]);
            run_git_command(repo.path(), &["commit", "-m", &format!("commit {index}")]);
        }

        let result = graph(repo.path(), graph_options(2)).expect("graph should succeed");

        assert_eq!(result.max_count, 2);
        assert!(result.truncated);
        assert_eq!(result.commits.len(), 2);
        assert_eq!(result.current_branch.as_deref(), Some("main"));
        assert!(result.head.is_some());
        assert_eq!(result.commits[0].subject, "commit 3");
        assert!(result.commits[0].is_head);
    }

    #[test]
    fn parses_commit_file_statuses() {
        let files = parse_commit_files_output(
            "M\tsrc/main.reml\nA\tdocs/new.md\nD\told.reml\nR100\told-name.reml\tnew-name.reml\nC075\tsrc/a.reml\tsrc/b.reml\nT\tbin/tool\n",
        );

        assert_eq!(files.len(), 6);
        assert_eq!(files[0].status, GitCommitFileChangeStatus::Modified);
        assert_eq!(files[1].status, GitCommitFileChangeStatus::Added);
        assert_eq!(files[2].status, GitCommitFileChangeStatus::Deleted);
        assert_eq!(files[3].status, GitCommitFileChangeStatus::Renamed);
        assert_eq!(files[3].original_path.as_deref(), Some("old-name.reml"));
        assert_eq!(files[3].path, "new-name.reml");
        assert_eq!(files[4].status, GitCommitFileChangeStatus::Copied);
        assert_eq!(files[5].status, GitCommitFileChangeStatus::Typechange);
    }

    fn graph_options(max_count: usize) -> GitGraphOptions {
        GitGraphOptions {
            max_count: Some(max_count),
            all: None,
            branch: None,
            include_remotes: None,
            include_tags: None,
        }
    }

    fn run_git_command(root_path: &str, args: &[&str]) {
        let output = Command::new("git")
            .arg("-C")
            .arg(root_path)
            .args(args)
            .output()
            .expect("git should run");
        assert!(
            output.status.success(),
            "git command failed: {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    struct TempGitRepo {
        path: String,
    }

    impl TempGitRepo {
        fn new(name: &str) -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "reml-ide-git-graph-{name}-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp git repo");
            Self {
                path: path.to_string_lossy().to_string(),
            }
        }

        fn path(&self) -> &str {
            &self.path
        }
    }

    impl Drop for TempGitRepo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
