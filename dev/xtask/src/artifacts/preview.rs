//! 台帳を毎回読み直して判定する。実行の直前にも同じ判定を使う。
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
    "clean-artifacts --expired (--dry-run | --allow-root <dir> --device <id>) [--ledger <json>] [--catalog <json>] [--policy <toml>] [--as-of <RFC3339>]\n  clean-artifacts --expired --pressure [--dry-run] --allow-root <dir> --device <id> --policy <toml> [--reserved-bytes <n>] [--required-bytes <n>] [--ledger <json> ...] [--catalog <json>]";

#[derive(Deserialize)]
#[serde(tag = "schema", deny_unknown_fields)]
pub(super) enum Ledger {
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
pub(super) struct Item {
    id: String,
    pub path: PathBuf,
    purpose: String,
    pub rules: Vec<String>,
    #[serde(flatten)]
    pub decision: Decision,
    measurement: Option<Measurement>,
}

#[derive(Serialize)]
pub(super) struct Report {
    schema: &'static str,
    dry_run: bool,
    as_of: String,
    policy: Policy,
    ledger_supplied: bool,
    pub candidates: usize,
    pub estimated_reclaim_bytes: u64,
    protected_bytes: u64,
    pub items: Vec<Item>,
}

pub(super) fn evaluate(
    ledger: Option<&Path>,
    policy: Policy,
    now: OffsetDateTime,
    catalog: Option<&Path>,
) -> Result<Report> {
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
    let mut hold = None;
    let mut entries = match serde_json::from_reader(fs::File::open(&file)?)? {
        Ledger::Manual { entries } => entries,
        Ledger::Run { run } => {
            let entry = if run.cache.is_some() {
                match super::cache::classify(&file, &run, catalog) {
                    Ok(entry) => entry,
                    Err(err) => {
                        let mut entry = run.entry(&file);
                        entry.purpose = "reusable".into();
                        entry.events.clear();
                        hold = Some(err.to_string());
                        entry
                    }
                }
            } else {
                run.entry(&file)
            };
            #[cfg(unix)]
            if hold.is_none() && !run.keep {
                if let Ok(Some(result)) = run.completion(&file) {
                    if let Some(expected) = result.tree {
                        if !super::expire::snapshot(&base.join("target"))
                            .is_ok_and(|s| s.hash == expected)
                        {
                            hold = Some("output_changed".to_string());
                        }
                    }
                }
            }
            vec![entry]
        }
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
        if let Some(reason) = &hold {
            decision = if matches!(
                reason.as_str(),
                "current_or_protected"
                    | "current_reference"
                    | "active_configuration"
                    | "protected_or_failed"
            ) {
                Decision::new(Outcome::Protected, reason)
            } else {
                Decision::unknown(reason)
            };
        }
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
    let mut ledgers = Vec::new();
    let (mut policy, mut as_of) = (None, None);
    let (mut pressure, mut reserved, mut required) = (false, None, None);
    let (mut catalog, mut root, mut device) = (None, None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--expired" if cleanup && !expired => expired = true,
            "--dry-run" if cleanup && !dry_run => dry_run = true,
            "--catalog" if catalog.is_none() => {
                catalog = Some(Path::new(args.next().ok_or(PREVIEW_USAGE)?))
            }
            "--allow-root" if cleanup && root.is_none() => {
                root = Some(Path::new(args.next().ok_or(PREVIEW_USAGE)?))
            }
            "--device" if cleanup && device.is_none() => {
                device = Some(args.next().ok_or(PREVIEW_USAGE)?.parse::<u64>()?)
            }
            "--ledger" => ledgers.push(Path::new(args.next().ok_or(PREVIEW_USAGE)?)),
            "--pressure" if cleanup && !pressure => pressure = true,
            "--reserved-bytes" if reserved.is_none() => {
                reserved = Some(args.next().ok_or(PREVIEW_USAGE)?.parse::<u64>()?)
            }
            "--required-bytes" if required.is_none() => {
                required = Some(args.next().ok_or(PREVIEW_USAGE)?.parse::<u64>()?)
            }
            "--policy" if policy.is_none() => {
                policy = Some(Path::new(args.next().ok_or(PREVIEW_USAGE)?))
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
    if cleanup && !expired {
        return Err(PREVIEW_USAGE.into());
    }
    if pressure {
        if !dry_run && as_of.is_some() {
            return Err("実行時に時刻は指定できません".into());
        }
        #[cfg(unix)]
        return super::expire::pressure::Batch {
            root: root.ok_or(PREVIEW_USAGE)?,
            device: device.ok_or(PREVIEW_USAGE)?,
            policy: policy.ok_or(PREVIEW_USAGE)?,
            catalog,
            now: as_of.unwrap_or_else(OffsetDateTime::now_utc),
            reserved: reserved.unwrap_or(0),
            required: required.unwrap_or(0),
        }
        .run(&ledgers, dry_run);
        #[cfg(not(unix))]
        return Err("空き容量による制御には Unix が必要です".into());
    }
    if ledgers.len() > 1 || reserved.is_some() || required.is_some() {
        return Err(PREVIEW_USAGE.into());
    }
    let ledger = ledgers.pop();
    if cleanup && !dry_run {
        if as_of.is_some() {
            return Err("実行時に時刻は指定できません".into());
        }
        #[cfg(unix)]
        return super::expire::execute(
            ledger.ok_or(PREVIEW_USAGE)?,
            root.ok_or(PREVIEW_USAGE)?,
            device.ok_or(PREVIEW_USAGE)?,
            policy,
            catalog,
        );
        #[cfg(not(unix))]
        return Err("この環境では試行のみ対応しています".into());
    }
    if root.is_some() || device.is_some() {
        return Err(PREVIEW_USAGE.into());
    }
    let text = policy.map(fs::read_to_string).transpose()?;
    let report = evaluate(
        ledger,
        Policy::load(text.as_deref())?,
        as_of.unwrap_or_else(OffsetDateTime::now_utc),
        catalog,
    )?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
