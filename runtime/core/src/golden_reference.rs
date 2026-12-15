use crate::rooted_io::{DirectoryRoot, RootedError, Symlinks};
use crate::snapshot_review::Error;
use serde_json::Value;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

pub const ROOT_ENV: &str = "REML_TEST_FIXTURE_ROOT";

pub struct Root {
    path: PathBuf,
    canonical: PathBuf,
    directory: DirectoryRoot,
}

impl Root {
    pub fn open(path: Option<&Path>) -> Result<Self, Error> {
        let path = path
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or_else(|| {
                Error::new("golden.root_unavailable", format!("{ROOT_ENV} is required"))
            })?;
        let path = std::path::absolute(path)
            .map_err(|error| Error::new("golden.root_unavailable", error.to_string()))?;
        let canonical = path
            .canonicalize()
            .map_err(|error| Error::new("golden.root_unavailable", error.to_string()))?;
        let directory = DirectoryRoot::open(&canonical)
            .map_err(|error| Error::new("golden.root_unavailable", format!("{error:?}")))?;
        Ok(Self {
            path,
            canonical,
            directory,
        })
    }

    pub fn read(&self, path: &Path) -> Result<String, Error> {
        let child = if path.is_absolute() {
            path.strip_prefix(&self.path)
                .or_else(|_| path.strip_prefix(&self.canonical))
                .map_err(|_| path_error(RootedError::OutsideRoot, path))?
        } else {
            path
        };
        let mut file = self
            .directory
            .open_under(child, Symlinks::Deny)
            .map_err(|error| path_error(error, path))?;
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|error| path_error(error.into(), path))?;
        Ok(text)
    }

    pub fn verify(&self, path: &Path, actual: &str, normalize: bool) -> Result<(), Error> {
        let expected = self.read(path)?;
        let normalized;
        let actual = if normalize {
            normalized = actual.replace("\r\n", "\n").replace('\r', "\n");
            normalized.as_str()
        } else {
            actual
        };
        if expected == actual {
            Ok(())
        } else {
            Err(Error::new("golden.mismatch", path.display().to_string()))
        }
    }
}

fn path_error(error: RootedError, path: &Path) -> Error {
    let code = match &error {
        RootedError::Io(error) if error.kind() == ErrorKind::NotFound => "golden.missing",
        RootedError::OutsideRoot | RootedError::SymlinkForbidden => "golden.path_invalid",
        _ => "golden.read_failed",
    };
    Error::new(code, format!("{}: {error:?}", path.display()))
}

pub fn diagnostics_json(input: &Path, diagnostics: Vec<Value>) -> String {
    serde_json::to_string_pretty(&serde_json::json!({
        "schema_version": "3.0.0-alpha",
        "scenario": input.display().to_string(),
        "diagnostics": diagnostics,
    }))
    .expect("JSON値は文字列に変換できる")
}
