//! 検証ごとに新しい領域を確保する。登録と結果は別々に一度だけ公開し、
//! 中断時も登録を残す。候補にできるのは、この実行で作った target だけ。
use super::{retention::Entry, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Write},
    path::{Component, Path, PathBuf},
    process::Command,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub(crate) const RUN_USAGE: &str =
    "artifacts run --runs <dir> --input <file> [--require <relative-file>] [--keep] [--cache] -- <program> [args...]";

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Output {
    path: PathBuf,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

impl Output {
    fn inspect(dir: &Path) -> Result<Self> {
        let path = dir.join("target");
        let metadata = path.symlink_metadata()?;
        if !metadata.is_dir() || path.canonicalize()? != path {
            return Err("専用出力の実体を確認できません".into());
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            path,
            #[cfg(unix)]
            device: metadata.dev(),
            #[cfg(unix)]
            inode: metadata.ino(),
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registration {
    pub id: String,
    started_at: String,
    checkout: PathBuf,
    revision: String,
    inputs_sha256: BTreeMap<PathBuf, String>,
    required: BTreeSet<PathBuf>,
    command: Vec<String>,
    output: Output,
    pub purpose: String,
    pub keep: bool,
    #[serde(default)]
    pub cache: Option<super::cache::Build>,
    transcript: PathBuf,
    result: PathBuf,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Completion {
    ledger_sha256: String,
    transcript_sha256: String,
    results_sha256: BTreeMap<PathBuf, String>,
    pub exit_code: Option<i32>,
    pub ended_at: String,
    #[serde(default)]
    pub tree: Option<String>,
}

fn validate_required(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || !path.components().all(|c| matches!(c, Component::Normal(_)))
        || [
            "target",
            "tmp",
            "ledger.json",
            "result.json",
            "transcript.log",
        ]
        .iter()
        .any(|name| path.starts_with(name))
    {
        return Err("保存対象には専用出力と一時領域の外にある相対パスを指定してください".into());
    }
    Ok(())
}

pub(super) fn digest(path: &Path) -> Result<String> {
    if !path.symlink_metadata()?.is_file() {
        return Err("照合対象が通常ファイルではありません".into());
    }
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn save(dir: &Path, name: &str, data: &impl Serialize) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, data)?;
    writeln!(tmp)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(dir.join(name))?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

impl Registration {
    #[cfg(unix)]
    pub fn check_inputs(&self) -> Result<()> {
        if self.inputs_sha256.is_empty() || !self.checkout.is_dir() {
            return Err("missing_inputs".into());
        }
        for (path, expected) in &self.inputs_sha256 {
            if digest(&self.checkout.join(path))? != *expected {
                return Err("input_changed".into());
            }
        }
        Ok(())
    }

    fn results(&self, dir: &Path) -> Result<BTreeMap<PathBuf, String>> {
        let mut files = BTreeMap::new();
        for path in &self.required {
            validate_required(path)?;
            let mut file = dir.to_owned();
            for part in path.components() {
                file.push(part);
                if file.symlink_metadata()?.is_symlink() {
                    return Err("保存対象にリンクは使用できません".into());
                }
            }
            if file.canonicalize()? != file || file.metadata()?.len() == 0 {
                return Err("保存対象が空か、実体を確認できません".into());
            }
            files.insert(path.clone(), digest(&file)?);
        }
        Ok(files)
    }

    fn check_location(&self, dir: &Path) -> Result<()> {
        if self.purpose
            != if self.cache.is_some() {
                "reusable"
            } else {
                "temporary"
            }
            || dir.file_name().and_then(|s| s.to_str()) != Some(&self.id)
            || self.output != Output::inspect(dir)?
            || self.transcript != dir.join("transcript.log")
            || self.result != dir.join("result.json")
        {
            return Err("登録内容と実行領域が一致しません".into());
        }
        Ok(())
    }

    // 台帳内の任意のパスは読まない。照合できない場合は期限を与えない。
    pub fn completion(&self, ledger: &Path) -> Result<Option<Completion>> {
        let dir = ledger.parent().ok_or("台帳の位置が不明です")?;
        self.check_location(dir)?;
        match self.result.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Ok(meta) if meta.is_file() => {}
            _ => return Err("結果ファイルを確認できません".into()),
        }
        let result: Completion = serde_json::from_reader(File::open(&self.result)?)?;
        if result.ledger_sha256 != digest(ledger)?
            || result.transcript_sha256 != digest(&self.transcript)?
            || (result.exit_code == Some(0) && result.results_sha256 != self.results(dir)?)
            || OffsetDateTime::parse(&result.ended_at, &Rfc3339)?
                < OffsetDateTime::parse(&self.started_at, &Rfc3339)?
        {
            return Err("検証記録が一致しません".into());
        }
        Ok(Some(result))
    }

    pub fn entry(&self, ledger: &Path) -> Entry {
        let (state, end) = match self.completion(ledger) {
            Ok(Some(record)) => match record.exit_code {
                Some(0) => ("idle", Some(record.ended_at)),
                Some(_) => ("failed", None),
                None => ("interrupted", None),
            },
            Ok(None) => ("unfinished", None),
            Err(_) => ("invalid_evidence", None),
        };
        Entry::dedicated(self.id.clone(), state, end, self.keep)
    }
}

pub(super) fn execute(repo: &Path, args: &[String]) -> Result<()> {
    let mut args = args.iter();
    let mut runs = None;
    let mut inputs = BTreeMap::new();
    let mut required = BTreeSet::new();
    let mut keep = false;
    let mut cache = false;
    loop {
        match args.next().map(String::as_str) {
            Some("--runs") if runs.is_none() => {
                runs = Some(repo.join(args.next().ok_or(RUN_USAGE)?).canonicalize()?);
            }
            Some("--input") => {
                let path = PathBuf::from(args.next().ok_or(RUN_USAGE)?);
                inputs.insert(path.clone(), digest(&repo.join(path))?);
            }
            Some("--require") => {
                let path = PathBuf::from(args.next().ok_or(RUN_USAGE)?);
                validate_required(&path)?;
                required.insert(path);
            }
            Some("--keep") if !keep => keep = true,
            Some("--cache") if !cache => cache = true,
            Some("--") => break,
            _ => return Err(RUN_USAGE.into()),
        }
    }
    let command = args.as_slice();
    if inputs.is_empty() || command.first().is_none_or(String::is_empty) {
        return Err(RUN_USAGE.into());
    }
    let build = if cache {
        required.insert("cargo.jsonl".into());
        Some(super::cache::Build::capture(repo, command)?)
    } else {
        None
    };
    let rev = Command::new("git")
        .current_dir(repo)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()?;
    if !rev.status.success() {
        return Err("作業コピーのコミットを取得できません".into());
    }
    let dir = tempfile::Builder::new()
        .prefix("reml-check.")
        .tempdir_in(runs.ok_or(RUN_USAGE)?)?
        .keep();
    for name in ["target", "tmp", "bin", "lib"] {
        fs::create_dir(dir.join(name))?;
    }
    let registration = Registration {
        id: dir
            .file_name()
            .ok_or(RUN_USAGE)?
            .to_str()
            .ok_or(RUN_USAGE)?
            .into(),
        started_at: OffsetDateTime::now_utc().format(&Rfc3339)?,
        checkout: repo.canonicalize()?,
        revision: String::from_utf8(rev.stdout)?.trim().into(),
        inputs_sha256: inputs,
        required,
        command: command.to_vec(),
        output: Output::inspect(&dir)?,
        purpose: if cache { "reusable" } else { "temporary" }.into(),
        cache: build,
        keep,
        transcript: dir.join("transcript.log"),
        result: dir.join("result.json"),
    };
    let ledger = dir.join("ledger.json");
    save(
        &dir,
        "ledger.json",
        &serde_json::json!({"schema":"reml.artifacts.run/1","run":registration}),
    )?;
    let ledger_sha256 = digest(&ledger)?;
    let mut log = File::options()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&registration.transcript)?;
    eprintln!("検証記録: {}", dir.display());
    writeln!(log, "run {}", registration.id)?;
    let stdout = if cache {
        File::create_new(dir.join("cargo.jsonl"))?
    } else {
        log.try_clone()?
    };
    let status = Command::new(&command[0])
        .args(&command[1..])
        .current_dir(repo)
        .env("REML_RUN_DIR", &dir)
        .env("CARGO_TARGET_DIR", &registration.output.path)
        .env("CARGO_BUILD_TARGET_DIR", &registration.output.path)
        .env("CARGO_BUILD_BUILD_DIR", &registration.output.path)
        .env("TMPDIR", dir.join("tmp"))
        .stdout(stdout)
        .stderr(log.try_clone()?)
        .status()?;
    writeln!(log, "\n{status}")?;
    log.sync_all()?;
    if cache {
        File::open(dir.join("cargo.jsonl"))?.sync_all()?;
    }
    registration.check_location(&dir)?;
    let transcript_sha256 = digest(&registration.transcript)?;
    let mut written = Sha256::new();
    io::Seek::rewind(&mut log)?;
    io::copy(&mut log, &mut written)?;
    if transcript_sha256 != format!("{:x}", written.finalize()) || ledger_sha256 != digest(&ledger)?
    {
        return Err("台帳または実行ログが差し替えられました".into());
    }
    let result = Completion {
        ledger_sha256,
        transcript_sha256,
        #[cfg(unix)]
        tree: super::expire::snapshot(&dir.join("target"))
            .ok()
            .map(|s| s.hash),
        #[cfg(not(unix))]
        tree: None,
        results_sha256: if status.success() {
            registration.results(&dir)?
        } else {
            BTreeMap::new()
        },
        exit_code: status.code(),
        ended_at: OffsetDateTime::now_utc().format(&Rfc3339)?,
    };
    save(&dir, "result.json", &result)?;
    registration
        .completion(&ledger)?
        .ok_or("検証結果を保存できません")?;
    if !status.success() {
        return Err(format!("検証に失敗しました ({status})").into());
    }
    println!("{}", dir.display());
    Ok(())
}
