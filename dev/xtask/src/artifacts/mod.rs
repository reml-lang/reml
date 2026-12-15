//! 計測と期限の試行は読み取り専用。run は新規の専用領域に実行記録を保存する。
use crate::target_usage;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

mod cache;
#[cfg(unix)]
mod expire;
mod preview;
mod retention;
mod run;
pub(super) use preview::{preview, PREVIEW_USAGE};
pub(super) use run::RUN_USAGE;

#[cfg(test)]
mod tests;

pub(super) const USAGE: &str = "artifacts status [--all-cargo | --manifest-path Cargo.toml] [--root <cargo|run|archive|other> <id> <dir>] [--previous <json>]";
const SCHEMA: &str = "reml.artifacts.status/1";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Cargo,
    Run,
    Archive,
    Other,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Source {
    kind: Kind,
    id: String,
    path: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct Output {
    path: PathBuf,
    sources: BTreeSet<Source>,
    device: Option<u64>,
    logical_bytes: u64,
    allocated_bytes: Option<u64>,
    available_bytes: Option<u64>,
    delta_bytes: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Failure {
    path: PathBuf,
    sources: BTreeSet<Source>,
    reason: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    measured_at: String,
    outputs: Vec<Output>,
    missing: Vec<Source>,
    errors: Vec<Failure>,
    measured_bytes: u64,
}

#[derive(Default)]
struct Inventory {
    roots: BTreeMap<PathBuf, BTreeSet<Source>>,
    missing: Vec<Source>,
    errors: Vec<Failure>,
}

#[derive(Deserialize)]
struct CargoPaths {
    target_directory: PathBuf,
    build_directory: Option<PathBuf>,
}

impl Inventory {
    fn register(&mut self, source: Source, from_metadata: bool) {
        match source.path.canonicalize() {
            Ok(path) => {
                self.roots.entry(path).or_default().insert(source);
            }
            Err(e)
                if from_metadata
                    && e.kind() == io::ErrorKind::NotFound
                    && !source.path.is_symlink() =>
            {
                self.missing.push(source)
            }
            Err(e) => self.errors.push(Failure {
                path: source.path.clone(),
                sources: BTreeSet::from([source]),
                reason: e.to_string(),
            }),
        }
    }

    fn cargo(&mut self, repo: &Path, manifest: &Path) -> Result<()> {
        let result = Command::new("cargo")
            .current_dir(repo)
            .args([
                "metadata",
                "--offline",
                "--locked",
                "--no-deps",
                "--format-version",
                "1",
                "--manifest-path",
            ])
            .arg(manifest)
            .output()?;
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr)
                .trim()
                .to_owned()
                .into());
        }
        let dirs: CargoPaths = serde_json::from_slice(&result.stdout)?;
        let paths = BTreeSet::from_iter(
            [Some(dirs.target_directory), dirs.build_directory]
                .into_iter()
                .flatten(),
        );
        for path in paths {
            self.register(
                Source {
                    kind: Kind::Cargo,
                    id: manifest.display().to_string(),
                    path,
                },
                true,
            );
        }
        Ok(())
    }

    fn measure(mut self, previous: Option<Snapshot>) -> Result<Snapshot> {
        let mut prior = BTreeMap::new();
        if let Some(snapshot) = previous {
            if snapshot.schema != SCHEMA {
                return Err("前回の計測形式が異なります".into());
            }
            for output in snapshot.outputs {
                if prior
                    .insert(output.path, (output.device, output.logical_bytes))
                    .is_some()
                {
                    return Err("前回の計測に出力先の重複があります".into());
                }
            }
        }
        let mut seen = HashSet::new();
        let paths: BTreeSet<_> = self.roots.keys().cloned().collect();
        let mut outputs = Vec::new();
        let mut measured_bytes = 0;
        // 引数の順に依存させず、複数の出力にまたがるハードリンクを一度だけ数える。
        for (path, sources) in self.roots {
            #[cfg(unix)]
            let space = || -> io::Result<_> {
                use std::os::unix::fs::MetadataExt;
                let device = fs::metadata(&path)?.dev();
                let stats = rustix::fs::statvfs(&path)?;
                Ok((Some(device), Some(stats.f_bavail * stats.f_frsize)))
            };
            #[cfg(not(unix))]
            let space = || -> io::Result<_> { Ok((None, None)) };
            let result = space().and_then(|(device, free)| {
                target_usage::measure_directory(&path, &mut seen, |p| paths.contains(p), false)
                    .map(|usage| (usage, device, free))
            });
            let (usage, device, available_bytes) = match result {
                Ok(value) => value,
                Err(err) => {
                    self.errors.push(Failure {
                        path,
                        sources,
                        reason: err.to_string(),
                    });
                    continue;
                }
            };
            #[cfg(unix)]
            let allocated_bytes = Some(usage.allocated);
            #[cfg(not(unix))]
            let allocated_bytes = None;
            let delta_bytes = prior
                .get(&path)
                .filter(|(dev, _)| *dev == device)
                .map(|(_, old)| i64::try_from(i128::from(usage.logical) - i128::from(*old)))
                .transpose()?;
            measured_bytes += usage.logical;
            outputs.push(Output {
                path,
                sources,
                device,
                logical_bytes: usage.logical,
                allocated_bytes,
                available_bytes,
                delta_bytes,
            });
        }
        Ok(Snapshot {
            schema: SCHEMA.into(),
            measured_at: OffsetDateTime::now_utc().format(&Rfc3339)?,
            outputs,
            missing: self.missing,
            errors: self.errors,
            measured_bytes,
        })
    }
}

fn status(repo: &Path, args: &[String]) -> Result<Snapshot> {
    let mut inventory = Inventory::default();
    let mut previous = None;
    let mut all = false;
    let mut manifests = BTreeSet::new();
    let mut args = args.iter();
    let mut explicit = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--previous" if previous.is_none() => {
                let file = fs::File::open(args.next().ok_or(USAGE)?)?;
                previous = Some(serde_json::from_reader(file)?);
            }
            "--all-cargo" => all = true,
            "--manifest-path" => {
                manifests.insert(PathBuf::from(args.next().ok_or(USAGE)?));
            }
            "--root" => {
                let kind = match args.next().map(String::as_str) {
                    Some("cargo") => Kind::Cargo,
                    Some("run") => Kind::Run,
                    Some("archive") => Kind::Archive,
                    Some("other") => Kind::Other,
                    _ => return Err(USAGE.into()),
                };
                let id = args.next().filter(|s| !s.is_empty()).ok_or(USAGE)?.clone();
                let path = args.next().filter(|s| !s.is_empty()).ok_or(USAGE)?;
                explicit = true;
                inventory.register(
                    Source {
                        kind,
                        id,
                        path: repo.join(path),
                    },
                    false,
                );
            }
            _ => return Err(USAGE.into()),
        }
    }
    if all || (!explicit && manifests.is_empty()) {
        let list = Command::new("git")
            .current_dir(repo)
            .args(["ls-files", "-z", "--", "Cargo.toml", "*/Cargo.toml"])
            .output()?;
        if !list.status.success() {
            return Err("Cargo.toml の一覧を取得できません".into());
        }
        manifests.extend(
            std::str::from_utf8(&list.stdout)?
                .split_terminator('\0')
                .map(PathBuf::from),
        );
        if manifests.is_empty() {
            return Err("計測する Cargo.toml がありません".into());
        }
    }
    for path in manifests {
        if let Err(err) = inventory.cargo(repo, &path) {
            inventory.errors.push(Failure {
                path,
                sources: BTreeSet::new(),
                reason: err.to_string(),
            });
        }
    }
    inventory.measure(previous)
}

pub(super) fn run(repo: &Path, args: &[String]) -> Result<()> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(USAGE.into());
    };
    if cmd == "run" {
        return run::execute(repo, rest);
    }
    if cmd != "status" {
        return Err(USAGE.into());
    }
    if rest.iter().any(|arg| arg == "--ledger") {
        return preview::status(rest);
    }
    let report = status(repo, rest)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.errors.is_empty() {
        return Err(format!("{} 件の計測に失敗しました", report.errors.len()).into());
    }
    Ok(())
}
