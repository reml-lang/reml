//! 明示した登録を一件ずつ再照合する。試行 JSON や手動台帳は実行に使わない。
use super::{
    cache,
    preview::{self, Ledger, Report},
    retention::Policy,
    Result,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    process::Command,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub(super) mod pressure;
#[cfg(test)]
mod tests;

pub(super) struct Snapshot {
    pub hash: String,
    locks: Vec<PathBuf>,
}

// ファイル名に加えて実体・リンク数・サイズ・更新時刻・状態変更時刻を固定する。
// 読み取りによる atime と、退避時に変わる最上位ディレクトリの ctime は除く。
pub(super) fn snapshot(root: &Path) -> Result<Snapshot> {
    let top = root.symlink_metadata()?;
    if !top.is_dir() || root.canonicalize()? != root {
        return Err("invalid_output".into());
    }
    let mut hash = Sha256::new();
    let mut stack = vec![root.to_owned()];
    let mut locks = Vec::new();
    let mut links = BTreeMap::new();
    while let Some(path) = stack.pop() {
        let m = path.symlink_metadata()?;
        if m.dev() != top.dev() || !(m.is_file() || m.is_dir()) {
            return Err("foreign_or_special".into());
        }
        let name = path.strip_prefix(root)?.as_os_str().as_bytes();
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        for n in [
            m.dev(),
            m.ino(),
            u64::from(m.mode()),
            m.nlink(),
            m.len(),
            m.mtime() as u64,
            m.mtime_nsec() as u64,
        ] {
            hash.update(n.to_le_bytes());
        }
        if path != root {
            hash.update(m.ctime().to_le_bytes());
            hash.update(m.ctime_nsec().to_le_bytes());
        }
        if m.is_dir() {
            let mut paths = fs::read_dir(path)?
                .map(|e| e.map(|e| e.path()))
                .collect::<std::io::Result<Vec<_>>>()?;
            paths.sort();
            stack.extend(paths);
        } else {
            if m.nlink() > 1 {
                let pending = links.entry(m.ino()).or_insert(m.nlink());
                *pending = pending.checked_sub(1).ok_or("link_changed")?;
            }
            if matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some(".cargo-lock" | ".cargo-build-lock" | ".cargo-artifact-lock")
            ) {
                locks.push(path);
            }
        }
    }
    if links.values().any(|&n| n != 0) {
        return Err("external_hardlink".into());
    }
    Ok(Snapshot {
        hash: format!("{:x}", hash.finalize()),
        locks,
    })
}

fn acquire(locks: &[PathBuf]) -> Result<Vec<File>> {
    if locks.is_empty() {
        return Err("missing_cargo_lock".into());
    }
    locks
        .iter()
        .map(|path| {
            let f = File::options().read(true).write(true).open(path)?;
            if !f.metadata()?.is_file() || f.metadata()?.nlink() != 1 {
                return Err("invalid_lock".into());
            }
            f.try_lock().map_err(|_| "cargo_busy")?;
            // Linux では flock と POSIX ロックが独立。macOS は同じ所有者でも競合する。
            #[cfg(target_os = "linux")]
            rustix::fs::fcntl_lock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive)
                .map_err(|_| "cargo_busy")?;
            Ok(f)
        })
        .collect()
}

fn idle(target: &Path) -> Result<()> {
    let output = Command::new("lsof")
        .args(["-nP", "-F0pn"])
        .output()
        .map_err(|_| "usage_unavailable")?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err("usage_unavailable".into());
    }
    let own = format!("p{}", std::process::id());
    let mut mine = false;
    let mut confirmed = false;
    for field in output.stdout.split(|&b| b == 0) {
        let field = field.strip_prefix(b"\n").unwrap_or(field);
        if field.starts_with(b"p") {
            mine = field == own.as_bytes();
        }
        if let Some(name) = field.strip_prefix(b"n") {
            let path = Path::new(std::ffi::OsStr::from_bytes(name));
            if path.starts_with(target) {
                if !mine {
                    return Err("in_use".into());
                }
                confirmed = true;
            }
        }
    }
    if !confirmed {
        return Err("usage_unavailable".into());
    }
    Ok(())
}

struct Request<'a> {
    ledger: &'a Path,
    root: &'a Path,
    device: u64,
    policy: Option<&'a Path>,
    catalog: Option<&'a Path>,
    now: OffsetDateTime,
}

fn ensure_dir(path: &Path, dev: u64) -> Result<fs::Metadata> {
    let m = path.symlink_metadata()?;
    if !m.is_dir() || m.dev() != dev || path.canonicalize()? != path {
        return Err("volume_or_path_changed".into());
    }
    Ok(m)
}

fn available(path: &Path) -> Result<u64> {
    let stat = rustix::fs::statvfs(path)?;
    stat.f_bavail
        .checked_mul(stat.f_frsize)
        .ok_or_else(|| "invalid_capacity".into())
}

fn emit(log: &mut File, event: serde_json::Value) -> Result<()> {
    writeln!(log, "{event}")?;
    log.sync_all()?;
    println!("{event}");
    Ok(())
}

impl Request<'_> {
    fn evidence(&self) -> Result<Vec<String>> {
        let result = self.location()?.join("result.json");
        [
            Some(self.ledger),
            Some(result.as_path()),
            self.catalog,
            self.policy,
        ]
        .into_iter()
        .flatten()
        .map(super::run::digest)
        .collect()
    }

    fn location(&self) -> Result<&Path> {
        let dir = self.ledger.parent().ok_or("invalid_ledger")?;
        if !self.root.is_absolute()
            || dir.parent() != Some(self.root)
            || self.ledger.file_name().and_then(|s| s.to_str()) != Some("ledger.json")
            || !dir
                .file_name()
                .is_some_and(|n| n.as_bytes().starts_with(b"reml-check."))
        {
            return Err("outside_allowed_root".into());
        }
        ensure_dir(self.root, self.device)?;
        ensure_dir(dir, self.device)?;
        let m = self.ledger.symlink_metadata()?;
        if !m.is_file() || m.dev() != self.device || self.ledger.canonicalize()? != self.ledger {
            return Err("invalid_ledger".into());
        }
        Ok(dir)
    }

    fn evaluate(&self) -> Result<Report> {
        self.location()?;
        let text = self.policy.map(fs::read_to_string).transpose()?;
        let policy = Policy::load(text.as_deref())?;
        preview::evaluate(Some(self.ledger), policy, self.now, self.catalog)
    }

    fn check_saved(&self, path: &Path) -> Result<()> {
        let dir = self.location()?;
        for config in [self.catalog, self.policy].into_iter().flatten() {
            if config.canonicalize()?.starts_with(path) {
                return Err("configuration_in_output".into());
            }
        }
        for name in ["bin", "lib"] {
            let saved = dir.join(name);
            ensure_dir(&saved, self.device)?;
            for entry in fs::read_dir(&saved)? {
                if cache::references(&entry?.path(), path)? {
                    return Err("saved_reference".into());
                }
            }
        }
        Ok(())
    }

    fn process(
        &self,
        log: &mut File,
        before_commit: impl FnOnce(),
        allow_move: impl FnOnce(&Report, &[String]) -> Result<bool>,
    ) -> Result<bool> {
        let dir = self.location()?;
        let Ledger::Run { run } = serde_json::from_reader(File::open(self.ledger)?)? else {
            return Err("manual_ledger".into());
        };
        let target = dir.join("target");
        for entry in fs::read_dir(dir)? {
            if entry?.file_name().as_bytes().starts_with(b"pending-") {
                return Err("pending_review".into());
            }
        }
        if !target.try_exists()? {
            emit(log, json!({"status":"skipped","reason":"absent"}))?;
            return Ok(false);
        }
        ensure_dir(&target, self.device)?;
        let evidence = self.evidence()?;
        let report = self.evaluate()?;
        emit(log, json!({"status":"evaluated","report":report}))?;
        if report.candidates != 1 || report.items.len() != 1 {
            emit(log, json!({"status":"skipped","reason":"not_eligible"}))?;
            return Ok(false);
        }
        let item = &report.items[0];
        let path = dir.join(&item.path);
        if !item.path.starts_with("target") {
            return Err("invalid_scope".into());
        }
        ensure_dir(&path, self.device)?;
        let registered = run
            .completion(self.ledger)?
            .and_then(|r| r.tree)
            .ok_or("missing_snapshot")?;
        let tree = snapshot(&target)?;
        if tree.hash != registered {
            return Err("output_changed".into());
        }
        let _locks = acquire(&tree.locks)?;
        let unit = snapshot(&path)?;
        run.check_inputs()?;
        self.check_saved(&path)?;
        let initial = available(dir)?;
        let holding = dir.join(format!("pending-{}", std::process::id()));
        let moved = holding.join("output");
        emit(
            log,
            json!({"status":"pending","id":run.id,"path":item.path,
            "snapshot":unit.hash,"available_before":initial,"holding":holding.file_name()}),
        )?;
        before_commit();
        let final_report = self.evaluate()?;
        run.check_inputs()?;
        self.check_saved(&path)?;
        idle(&target)?;
        if self.evidence()? != evidence
            || serde_json::to_vec(&report)? != serde_json::to_vec(&final_report)?
            || snapshot(&target)?.hash != registered
            || snapshot(&path)?.hash != unit.hash
        {
            return Err("candidate_changed".into());
        }
        self.location()?;
        ensure_dir(&path, self.device)?;
        if !allow_move(&report, &evidence)? {
            emit(log, json!({"status":"skipped","reason":"space_recovered"}))?;
            return Ok(false);
        }
        // 退避後に不一致や中断があれば、ログに記録した場所に残す。
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&holding)?;
        ensure_dir(&holding, self.device)?;
        fs::rename(&path, &moved)?;
        self.location()?;
        ensure_dir(&holding, self.device)?;
        if self.evidence()? != evidence || snapshot(&moved)?.hash != unit.hash {
            return Err("changed_after_move".into());
        }
        let _sentinel = File::open(&moved)?;
        idle(&moved)?;
        self.location()?;
        if self.evidence()? != evidence || snapshot(&moved)?.hash != unit.hash {
            return Err("changed_before_unlink".into());
        }
        fs::remove_dir_all(&moved)?;
        fs::remove_dir(&holding)?;
        self.location()?;
        let after = available(dir)?;
        emit(
            log,
            json!({"status":"removed","id":run.id,"path":item.path,
            "available_before":initial,"available_after":after,"delta_bytes":i128::from(after)-i128::from(initial)}),
        )?;
        Ok(true)
    }

    fn apply(&self, before_commit: impl FnOnce()) -> Result<()> {
        let dir = self.location()?;
        if !matches!(
            serde_json::from_reader(File::open(self.ledger)?)?,
            Ledger::Run { .. }
        ) {
            return Err("manual_ledger".into());
        }
        let lock = File::open(self.root)?;
        lock.try_lock().map_err(|_| "cleanup_busy")?;
        self.location()?;
        let (mut log, _) = tempfile::Builder::new()
            .prefix("cleanup-")
            .suffix(".jsonl")
            .tempfile_in(dir)?
            .keep()?;
        emit(
            &mut log,
            json!({"status":"started","at":self.now.format(&Rfc3339)?}),
        )?;
        if let Err(e) = self.process(&mut log, before_commit, |_, _| Ok(true)) {
            emit(&mut log, json!({"status":"stopped","reason":e.to_string()}))?;
            return Err(e);
        }
        Ok(())
    }
}

pub(super) fn execute(
    ledger: &Path,
    root: &Path,
    device: u64,
    policy: Option<&Path>,
    catalog: Option<&Path>,
) -> Result<()> {
    Request {
        ledger,
        root,
        device,
        policy,
        catalog,
        now: OffsetDateTime::now_utc(),
    }
    .apply(|| {})
}
