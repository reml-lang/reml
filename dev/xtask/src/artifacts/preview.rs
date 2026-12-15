//! 台帳を入力に読み取り専用の試行を行う。実行機能は持たない。
use super::{
    retention::{Decision, Entry, Outcome, Policy},
    target_usage, Result,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Component, Path, PathBuf},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

pub(crate) const PREVIEW_USAGE: &str =
    "clean-artifacts --expired --dry-run [--ledger <json>] [--policy <toml>] [--as-of <RFC3339>]";

#[derive(Deserialize)]
#[serde(tag = "schema", deny_unknown_fields)]
enum Ledger {
    #[serde(rename = "reml.artifacts.ledger/1")]
    Manual { entries: Vec<Entry> },
    #[serde(rename = "reml.artifacts.run/1")]
    Run { run: Box<super::run::Registration> },
}

#[derive(Serialize)]
struct Measurement {
    logical_bytes: u64,
    allocated_bytes: Option<u64>,
    modified_ns: u128,
    device: Option<u64>,
    inode: Option<u64>,
    shared_or_special: bool,
}

// 台帳と同じディレクトリを起点にする。途中のリンクもたどらない。
fn measure(base: &Path, relative: &Path) -> Result<Measurement> {
    let mut path = base.to_owned();
    for part in relative.components() {
        path.push(part);
        if fs::symlink_metadata(&path)?.is_symlink() {
            return Err("symlink".into());
        }
    }
    if path.canonicalize()? != path {
        return Err("alias".into());
    }
    let meta = path.metadata()?;
    let usage = if meta.is_dir() {
        target_usage::measure_directory(&path, &mut HashSet::new(), |_| false, false)?
    } else if meta.is_file() {
        target_usage::Usage {
            logical: meta.len(),
            #[cfg(unix)]
            allocated: std::os::unix::fs::MetadataExt::blocks(&meta) * 512,
            #[cfg(unix)]
            outside_links: std::os::unix::fs::MetadataExt::nlink(&meta).saturating_sub(1),
            special: false,
        }
    } else {
        return Err("special".into());
    };
    #[cfg(unix)]
    let (device, inode, allocated_bytes, shared_or_special) = {
        use std::os::unix::fs::MetadataExt;
        (
            Some(meta.dev()),
            Some(meta.ino()),
            Some(usage.allocated),
            usage.special || usage.outside_links != 0,
        )
    };
    #[cfg(not(unix))]
    let (device, inode, allocated_bytes, shared_or_special) = (None, None, None, true);
    Ok(Measurement {
        logical_bytes: usage.logical,
        allocated_bytes,
        modified_ns: meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos(),
        device,
        inode,
        shared_or_special,
    })
}

#[derive(Serialize)]
struct Item {
    id: String,
    path: PathBuf,
    purpose: String,
    rules: Vec<String>,
    #[serde(flatten)]
    decision: Decision,
    measurement: Option<Measurement>,
}

#[derive(Serialize)]
struct Report {
    schema: &'static str,
    dry_run: bool,
    as_of: String,
    policy: Policy,
    ledger_supplied: bool,
    candidates: usize,
    estimated_reclaim_bytes: u64,
    protected_bytes: u64,
    items: Vec<Item>,
}

fn evaluate(ledger: Option<&Path>, policy: Policy, now: OffsetDateTime) -> Result<Report> {
    let mut report = Report {
        schema: "reml.artifacts.preview/1",
        dry_run: true,
        as_of: now.format(&Rfc3339)?,
        policy,
        ledger_supplied: ledger.is_some(),
        candidates: 0,
        estimated_reclaim_bytes: 0,
        protected_bytes: 0,
        items: Vec::new(),
    };
    let Some(file) = ledger else {
        return Ok(report);
    };
    let file = file.canonicalize()?;
    let base = file.parent().ok_or("台帳の位置を確認してください")?;
    let mut entries = match serde_json::from_reader(fs::File::open(&file)?)? {
        Ledger::Manual { entries } => entries,
        Ledger::Run { run } => vec![run.entry(&file)],
    };
    // 不正な登録を黙って捨てると、同じ場所の保護指定を失う恐れがある。
    for e in &entries {
        if e.id.trim().is_empty()
            || e.path.as_os_str().is_empty()
            || e.path
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
            || base.join(&e.path) == file
        {
            return Err("実行 ID と台帳からの相対パスを確認してください".into());
        }
    }
    entries.sort_by(|a, b| (&a.path, &a.id).cmp(&(&b.path, &b.id)));
    // 親子・重複登録は全体を保留し、サイズも二重計上しない。
    let mut overlap = vec![false; entries.len()];
    let mut parents: Vec<usize> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        while let Some(&j) = parents.last() {
            if entry.path.starts_with(&entries[j].path) {
                overlap[i] = true;
                overlap[j] = true;
                break;
            }
            parents.pop();
        }
        parents.push(i);
    }
    let mut unresolved_protection = false;
    for (e, conflict) in entries.into_iter().zip(overlap) {
        let mut decision = e.decide(&report.policy, now);
        let measurement = if conflict {
            None
        } else {
            measure(base, &e.path).ok()
        };
        let blocked = match &measurement {
            None if conflict => Some("overlapping_registration"),
            None => Some("unverified_path"),
            Some(m) if m.shared_or_special => Some("shared_or_special"),
            _ => None,
        };
        if decision.outcome == Outcome::Protected {
            if let Some(m) = &measurement {
                if !m.shared_or_special {
                    report.protected_bytes += m.logical_bytes;
                }
            } else if !conflict {
                // 不明な保護先が別名で登録された候補と重なる可能性がある。
                unresolved_protection = true;
            }
        } else if let Some(reason) = blocked {
            decision = Decision::unknown(reason);
        }
        report.items.push(Item {
            id: e.id,
            path: e.path,
            purpose: e.purpose,
            rules: e.events.into_keys().collect(),
            decision,
            measurement,
        });
    }
    for item in &mut report.items {
        if matches!(item.decision.outcome, Outcome::Candidate | Outcome::Archive) {
            if unresolved_protection {
                item.decision = Decision::unknown("unresolved_protection");
            } else if item.decision.outcome == Outcome::Candidate {
                if let Some(bytes) = item.measurement.as_ref().and_then(|m| m.allocated_bytes) {
                    report.candidates += 1;
                    report.estimated_reclaim_bytes += bytes;
                }
            }
        }
    }
    Ok(report)
}

pub(crate) fn preview(args: &[String]) -> Result<()> {
    run(args, true)
}

pub(super) fn status(args: &[String]) -> Result<()> {
    run(args, false)
}

fn run(args: &[String], cleanup: bool) -> Result<()> {
    let (mut expired, mut dry_run) = (false, false);
    let (mut ledger, mut policy, mut as_of) = (None, None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--expired" if cleanup && !expired => expired = true,
            "--dry-run" if cleanup && !dry_run => dry_run = true,
            "--ledger" if ledger.is_none() => {
                ledger = Some(Path::new(args.next().ok_or(PREVIEW_USAGE)?))
            }
            "--policy" if policy.is_none() => {
                policy = Some(fs::read_to_string(args.next().ok_or(PREVIEW_USAGE)?)?)
            }
            "--as-of" if as_of.is_none() => {
                as_of = Some(OffsetDateTime::parse(
                    args.next().ok_or(PREVIEW_USAGE)?,
                    &Rfc3339,
                )?)
            }
            _ => return Err(PREVIEW_USAGE.into()),
        }
    }
    if cleanup && !(expired && dry_run) {
        return Err("期限判定には --expired と --dry-run の両方が必要です".into());
    }
    let report = evaluate(
        ledger,
        Policy::load(policy.as_deref())?,
        as_of.unwrap_or_else(OffsetDateTime::now_utc),
    )?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
