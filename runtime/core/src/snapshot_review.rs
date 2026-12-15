//! スナップショットの読み取り、差分のレビュー、承認後の原子的な適用。

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use reml_contracts::testing::{stable_sha256, value_runner::valid_explicit_id};
use serde::{Deserialize, Serialize};

pub const CAPTURE_NAME: &str = "REML_TEST_SNAPSHOT_NAME";
pub const MIR_CAPTURE: &str = "REML_TEST_SNAPSHOT_MIR";
pub const NATIVE_CAPTURE: &str = "REML_TEST_SNAPSHOT_NATIVE";
pub const OFFICIAL_CANDIDATE: &str = "REML_SNAPSHOT_CANDIDATE";
pub const OFFICIAL_CASE: &str = "REML_SNAPSHOT_CASE_ID";
const TEXT_LIMIT: usize = 1024 * 1024;
const DOCUMENT_LIMIT: usize = 32 * TEXT_LIMIT;
const SCHEMA: &str = "reml.snapshot-candidate/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Tools,
    Official,
}

impl Scope {
    pub fn root(self, configured: Option<&Path>) -> Result<PathBuf, Error> {
        let root = match (self, configured) {
            (_, Some(path)) => path.to_path_buf(),
            (Self::Tools, None) => PathBuf::from("snapshots"),
            (Self::Official, None) => std::env::temp_dir()
                .canonicalize()
                .map_err(|cause| Error::io("snapshot.root_unavailable", cause))?
                .join("reml-official-testing-v1/snapshots"),
        };
        if root.as_os_str().is_empty() {
            return Err(Error::new(
                "snapshot.root_unavailable",
                "snapshot root is empty",
            ));
        }
        std::path::absolute(root).map_err(|cause| Error::io("snapshot.root_unavailable", cause))
    }

    pub fn root_from_environment(self) -> Result<PathBuf, Error> {
        let name = match self {
            Self::Tools => "REML_SNAPSHOT_ROOT",
            Self::Official => "REML_OFFICIAL_SNAPSHOT_ROOT",
        };
        self.root(std::env::var_os(name).as_deref().map(Path::new))
    }

    fn proposed(self, value: &str) -> String {
        if self == Self::Tools {
            let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
            format!("{}\n", normalized.trim_end_matches('\n'))
        } else {
            value.to_owned()
        }
    }

    pub fn filename(self, name: &str) -> Result<String, Error> {
        let valid = !matches!(name, "" | "." | "..")
            && name.len() <= 240
            && match self {
                Self::Tools => name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)),
                Self::Official => !name.contains(['/', '\\', '\0']),
            };
        if !valid {
            return Err(Error::new("snapshot.path_invalid", "invalid snapshot name"));
        }
        Ok(format!("{name}.snap"))
    }
}

#[derive(Debug)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn io(code: &'static str, cause: io::Error) -> Self {
        Self::new(code, cause.to_string())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "{}: {}", self.code, self.message)
    }
}

pub fn require_review_allowed() -> Result<(), Error> {
    if std::env::var_os("CI").is_some() {
        return Err(Error::new(
            "snapshot.update_ci_denied",
            "snapshot updates are forbidden when CI is set",
        ));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub scope: Scope,
    pub root: PathBuf,
    pub name: String,
    pub before: Option<String>,
    pub after: String,
}

impl Observation {
    pub fn read(scope: Scope, root: PathBuf, name: &str, actual: &str) -> Result<Self, Error> {
        let filename = scope.filename(name)?;
        let after = scope.proposed(actual);
        check_size(&after)?;
        let before = read_current(&root, &filename)?;
        Ok(Self {
            scope,
            root,
            name: name.to_owned(),
            before,
            after,
        })
    }

    pub fn matches(&self) -> bool {
        self.before
            .as_ref()
            .is_some_and(|value| self.scope.proposed(value) == self.after)
    }

    pub fn capture(&self, path: &Path) -> Result<(), Error> {
        require_review_allowed()?;
        reject_storage_artifact(path, &self.root)?;
        let bytes = serde_json::to_vec(self)
            .map_err(|error| Error::new("snapshot.capture_failed", error.to_string()))?;
        match write_artifact(path, &bytes) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                // 二度実行された対象から、どちらか一方を暗黙に選ばない。
                if let Err(error) = write_artifact(&path.with_extension("duplicate"), b"") {
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(Error::io("snapshot.capture_failed", error));
                    }
                }
                Err(Error::new(
                    "snapshot.capture_ambiguous",
                    "snapshot was observed more than once",
                ))
            }
            result => result.map_err(|error| Error::io("snapshot.capture_failed", error)),
        }
    }

    pub fn load(path: &Path) -> Result<Self, Error> {
        if path.with_extension("duplicate").exists() {
            return Err(Error::new(
                "snapshot.capture_ambiguous",
                "snapshot was observed more than once",
            ));
        }
        serde_json::from_slice(&load_document(path)?)
            .map_err(|error| Error::new("snapshot.capture_invalid", error.to_string()))
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    schema: String,
    pub case_id: String,
    pub snapshot: Observation,
    pub diff: String,
}

impl Candidate {
    pub fn new(case_id: &str, snapshot: Observation) -> Result<Self, Error> {
        if !valid_explicit_id(case_id) || !snapshot.root.is_absolute() {
            return Err(Error::new(
                "snapshot.candidate_invalid",
                "case ID or snapshot root is invalid",
            ));
        }
        let filename = snapshot.scope.filename(&snapshot.name)?;
        if let Some(before) = &snapshot.before {
            check_size(before)?;
        }
        check_size(&snapshot.after)?;
        let diff = difference(&filename, snapshot.before.as_deref(), &snapshot.after);
        Ok(Self {
            schema: SCHEMA.into(),
            case_id: case_id.into(),
            snapshot,
            diff,
        })
    }

    pub fn save(&self, path: &Path) -> Result<String, Error> {
        require_review_allowed()?;
        reject_storage_artifact(path, &self.snapshot.root)?;
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|error| Error::new("snapshot.candidate_invalid", error.to_string()))?;
        write_artifact(path, &bytes)
            .map_err(|error| Error::io("snapshot.candidate_write_failed", error))?;
        Ok(stable_sha256(&bytes))
    }

    pub fn load_approved(path: &Path, approval: &str) -> Result<Self, Error> {
        require_review_allowed()?;
        let bytes = load_document(path)?;
        if stable_sha256(&bytes) != approval {
            return Err(Error::new(
                "snapshot.approval_mismatch",
                "approval digest does not match the candidate",
            ));
        }
        let candidate: Self = serde_json::from_slice(&bytes)
            .map_err(|error| Error::new("snapshot.candidate_invalid", error.to_string()))?;
        let expected = Self::new(&candidate.case_id, candidate.snapshot)?;
        if candidate.schema != SCHEMA || expected.diff != candidate.diff {
            return Err(Error::new(
                "snapshot.candidate_invalid",
                "candidate schema or diff is invalid",
            ));
        }
        Ok(expected)
    }

    pub fn apply(&self) -> Result<Applied, Error> {
        require_review_allowed()?;
        let allowed_root = self.snapshot.scope.root_from_environment()?;
        if allowed_root != self.snapshot.root {
            return Err(Error::new(
                "snapshot.root_changed",
                "candidate belongs to another snapshot root",
            ));
        }
        let filename = self.snapshot.scope.filename(&self.snapshot.name)?;
        apply_at(&allowed_root, &filename, &self.snapshot)
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Applied {
    Applied,
    AlreadyApplied,
}

fn check_size(value: &str) -> Result<(), Error> {
    if value.len() > TEXT_LIMIT {
        Err(Error::new(
            "snapshot.output_limit",
            "snapshot size exceeded",
        ))
    } else {
        Ok(())
    }
}

fn reject_storage_artifact(path: &Path, root: &Path) -> Result<(), Error> {
    let absolute =
        std::path::absolute(path).map_err(|error| Error::io("snapshot.path_invalid", error))?;
    if absolute.starts_with(root) {
        return Err(Error::new(
            "snapshot.artifact_in_storage",
            "review artifacts must be outside the snapshot root",
        ));
    }
    Ok(())
}

fn read_text(file: File) -> Result<String, Error> {
    let mut text = String::new();
    file.take(TEXT_LIMIT as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|error| Error::io("snapshot.read_failed", error))?;
    check_size(&text)?;
    Ok(text)
}

fn load_document(path: &Path) -> Result<Vec<u8>, Error> {
    let file = open_artifact(path)?;
    let mut bytes = Vec::new();
    file.take(DOCUMENT_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Error::io("snapshot.artifact_unavailable", error))?;
    if bytes.len() > DOCUMENT_LIMIT {
        return Err(Error::new(
            "snapshot.artifact_limit",
            "snapshot artifact is too large",
        ));
    }
    Ok(bytes)
}

fn difference(name: &str, before: Option<&str>, after: &str) -> String {
    use std::fmt::Write;

    if before == Some(after) {
        return String::new();
    }
    let old = before
        .unwrap_or_default()
        .split_inclusive('\n')
        .collect::<Vec<_>>();
    let new = after.split_inclusive('\n').collect::<Vec<_>>();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let old = &old[prefix..old.len() - suffix];
    let new = &new[prefix..new.len() - suffix];
    let header_path = |prefix| {
        let path = format!("{prefix}/{name}");
        if path.chars().any(char::is_control) || path.contains('"') {
            format!("{path:?}")
        } else {
            path
        }
    };
    let old_path = before.map_or_else(|| "/dev/null".into(), |_| header_path("a"));
    let mut diff = format!("--- {old_path}\n+++ {}\n", header_path("b"));
    let old_start = prefix + usize::from(!old.is_empty());
    let new_start = prefix + usize::from(!new.is_empty());
    writeln!(
        diff,
        "@@ -{old_start},{} +{new_start},{} @@",
        old.len(),
        new.len()
    )
    .expect("String の整形");
    for (mark, lines) in [('-', old), ('+', new)] {
        for line in lines {
            diff.push(mark);
            diff.push_str(line);
            if !line.ends_with('\n') {
                diff.push_str("\n\\ No newline at end of file\n");
            }
        }
    }
    diff
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;

#[cfg(any(target_os = "macos", target_os = "linux"))]
use unix::{apply_at, open_artifact, read_current, write_artifact};

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_current(root: &Path, filename: &str) -> Result<Option<String>, Error> {
    let path = root.join(filename);
    match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(info) if info.is_file() => {
            let file =
                File::open(path).map_err(|error| Error::io("snapshot.read_failed", error))?;
            read_text(file).map(Some)
        }
        Ok(_) => Err(Error::new(
            "snapshot.path_invalid",
            "expected a regular snapshot file",
        )),
        Err(error) => Err(Error::io("snapshot.read_failed", error)),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn write_artifact(_: &Path, _: &[u8]) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn open_artifact(_: &Path) -> Result<File, Error> {
    Err(Error::new(
        "snapshot.apply_unsupported",
        "rooted artifact reading is unavailable",
    ))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn apply_at(_: &Path, _: &str, _: &Observation) -> Result<Applied, Error> {
    Err(Error::new(
        "snapshot.apply_unsupported",
        "rooted replacement is unavailable",
    ))
}
