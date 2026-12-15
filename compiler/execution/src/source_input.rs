use reml_contracts::execution::ExecutionContentIdentity;
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const COMMAND_LINE_SOURCE_LABEL: &str = "<command-line>";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CliSourceInput {
    File(PathBuf),
    Inline(String),
}

#[derive(Debug)]
pub struct PreparedExecutionSource {
    physical_path: PathBuf,
    display_name: String,
    workspace: PathBuf,
    identity: ExecutionContentIdentity,
    inline_bytes: Option<Vec<u8>>,
    temporary: Option<tempfile::TempDir>,
}

impl PreparedExecutionSource {
    pub fn prepare(input: CliSourceInput, workspace: PathBuf) -> io::Result<Self> {
        match input {
            CliSourceInput::File(path) => {
                let bytes = fs::read(&path).ok();
                let display_name = path.to_string_lossy().into_owned();
                let identity = ExecutionContentIdentity {
                    logical_id: path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(str::to_owned),
                    sha256: bytes.as_deref().map(sha256),
                };
                Ok(Self {
                    physical_path: path,
                    display_name,
                    workspace,
                    identity,
                    inline_bytes: None,
                    temporary: None,
                })
            }
            CliSourceInput::Inline(source) => {
                let temporary = tempfile::Builder::new().prefix("reml-inline-").tempdir()?;
                let physical_path = temporary.path().join("command-line.reml");
                let bytes = source.into_bytes();
                fs::write(&physical_path, &bytes)?;
                Ok(Self {
                    physical_path,
                    display_name: COMMAND_LINE_SOURCE_LABEL.into(),
                    workspace,
                    identity: ExecutionContentIdentity {
                        logical_id: Some(COMMAND_LINE_SOURCE_LABEL.into()),
                        sha256: Some(sha256(&bytes)),
                    },
                    inline_bytes: Some(bytes),
                    temporary: Some(temporary),
                })
            }
        }
    }

    pub fn physical_path(&self) -> &Path {
        &self.physical_path
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    pub fn identity(&self) -> &ExecutionContentIdentity {
        &self.identity
    }

    pub fn inline_bytes(&self) -> Option<&[u8]> {
        self.inline_bytes.as_deref()
    }

    pub fn is_inline(&self) -> bool {
        self.temporary.is_some()
    }

    pub fn temporary_directory(&self) -> Option<&Path> {
        self.temporary.as_ref().map(tempfile::TempDir::path)
    }
}

fn sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_source_identity_includes_the_logical_name_and_bytes() {
        let workspace = std::env::current_dir().expect("current directory");
        let prepared = PreparedExecutionSource::prepare(
            CliSourceInput::Inline("fn main() -> Int { 0 }".into()),
            workspace.clone(),
        )
        .expect("prepare inline source");

        assert!(prepared.physical_path().is_file());
        assert!(prepared.is_inline());
        assert_eq!(prepared.display_name(), COMMAND_LINE_SOURCE_LABEL);
        assert_eq!(prepared.workspace(), workspace);
        assert_eq!(
            prepared.identity().logical_id.as_deref(),
            Some(COMMAND_LINE_SOURCE_LABEL)
        );
        assert_eq!(
            prepared.identity().sha256.as_deref(),
            Some("2593be66b1a34c490743c2f89ac2b401617972516c840b016050b495fd43142c")
        );
        assert_eq!(
            prepared.inline_bytes(),
            Some("fn main() -> Int { 0 }".as_bytes())
        );
    }

    #[test]
    fn dropping_inline_source_removes_its_temporary_directory() {
        let workspace = std::env::current_dir().expect("current directory");
        let path = {
            let prepared = PreparedExecutionSource::prepare(
                CliSourceInput::Inline("fn main() {}".into()),
                workspace,
            )
            .expect("prepare inline source");
            prepared.physical_path().to_path_buf()
        };
        assert!(!path.exists());
        assert!(!path.parent().expect("temporary parent").exists());
    }

    #[test]
    fn file_source_preserves_the_file_name_identity() {
        let directory = tempfile::tempdir().expect("tempdir");
        let path = directory.path().join("sample.reml");
        fs::write(&path, "fn main() {}").expect("write source");
        let prepared = PreparedExecutionSource::prepare(
            CliSourceInput::File(path.clone()),
            directory.path().to_path_buf(),
        )
        .expect("prepare file source");

        assert!(!prepared.is_inline());
        assert_eq!(prepared.physical_path(), path);
        assert_eq!(
            prepared.identity().logical_id.as_deref(),
            Some("sample.reml")
        );
        assert!(prepared.inline_bytes().is_none());
    }

    #[test]
    fn missing_files_use_the_engines_existing_diagnostics() {
        let workspace = std::env::current_dir().expect("current directory");
        let prepared = PreparedExecutionSource::prepare(
            CliSourceInput::File(PathBuf::from("missing.reml")),
            workspace,
        )
        .expect("missing file is normalized without preempting the engine");
        assert_eq!(
            prepared.identity().logical_id.as_deref(),
            Some("missing.reml")
        );
        assert!(prepared.identity().sha256.is_none());
    }
}
