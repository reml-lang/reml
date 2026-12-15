//! 空き不足時だけの追加整理。最初に確認した台帳以外には進まない。
use super::{available, emit, ensure_dir, Ledger, Request, Result};
use crate::artifacts::{retention::Thresholds, run::digest};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    os::unix::fs::MetadataExt,
    path::Path,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[cfg(test)]
mod tests;

const GIB: u64 = 1 << 30;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Level {
    Critical,
    Recover,
    Inspect,
    Normal,
}

#[derive(Serialize)]
struct Reading {
    available_bytes: u64,
    effective_bytes: i128,
    level: Level,
    target_shortfall_bytes: i128,
    required_shortfall_bytes: i128,
}

pub(in crate::artifacts) struct Batch<'a> {
    pub root: &'a Path,
    pub device: u64,
    pub policy: &'a Path,
    pub catalog: Option<&'a Path>,
    pub now: OffsetDateTime,
    pub reserved: u64,
    pub required: u64,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum Priority {
    Temporary,
    Obsolete,
    Incremental,
}

impl Priority {
    fn from_rules(rules: &[String]) -> Result<Self> {
        if let [key] = rules {
            match key.as_str() {
                "temporary" => return Ok(Self::Temporary),
                "obsolete" => return Ok(Self::Obsolete),
                "incremental" => return Ok(Self::Incremental),
                _ => {}
            }
        }
        Err("unsupported_priority".into())
    }
}

struct Candidate<'a> {
    priority: Priority,
    request: Request<'a>,
    evidence: Vec<String>,
    report: Vec<u8>,
    estimate: u64,
}

impl Batch<'_> {
    fn reading(&self, limits: Thresholds, free: u64) -> Reading {
        // 予約超過を 0 に丸めると不足量を過小評価する。
        let effective = i128::from(free) - i128::from(self.reserved);
        let bytes = |gib: u32| i128::from(gib) * i128::from(GIB);
        let level = if effective < bytes(limits.critical_gib) {
            Level::Critical
        } else if effective < bytes(limits.recover_gib) {
            Level::Recover
        } else if effective < bytes(limits.normal_gib) {
            Level::Inspect
        } else {
            Level::Normal
        };
        Reading {
            available_bytes: free,
            effective_bytes: effective,
            level,
            target_shortfall_bytes: (bytes(limits.normal_gib) - effective).max(0),
            required_shortfall_bytes: (i128::from(self.required) - effective).max(0),
        }
    }

    pub fn run(&self, ledgers: &[&Path], dry_run: bool) -> Result<()> {
        if self.reserved > i64::MAX as u64 || self.required > i64::MAX as u64 {
            return Err("invalid_capacity".into());
        }
        let root = ensure_dir(self.root, self.device)?;
        let lock = File::open(self.root)?;
        if !dry_run {
            lock.try_lock().map_err(|_| "cleanup_busy")?;
        }
        let check = || {
            let current = ensure_dir(self.root, self.device)?;
            if current.ino() != root.ino()
                || lock.metadata()?.ino() != root.ino()
                || lock.metadata()?.dev() != self.device
            {
                return Err("root_changed".into());
            }
            available(self.root)
        };
        check()?;
        if dry_run {
            return self.control(ledgers, None, check).map(|_| ());
        }
        let (mut log, _) = tempfile::Builder::new()
            .prefix("pressure-")
            .suffix(".jsonl")
            .tempfile_in(self.root)?
            .keep()?;
        emit(
            &mut log,
            json!({"status":"started","at":self.now.format(&Rfc3339)?,"device":self.device}),
        )?;
        match self.control(ledgers, Some(&mut log), check) {
            Ok(0) => Ok(()),
            Ok(missing) => Err(format!(
                "{} の空きが {missing} バイト不足しています",
                self.root.display()
            )
            .into()),
            Err(e) => {
                emit(&mut log, json!({"status":"stopped","reason":e.to_string()}))?;
                Err(e)
            }
        }
    }

    fn select<'a>(
        &'a self,
        ledgers: &[&'a Path],
    ) -> Result<(Vec<super::Report>, Vec<Candidate<'a>>)> {
        let mut seen = BTreeSet::new();
        let mut reports = Vec::new();
        let mut queue = Vec::new();
        for &ledger in ledgers {
            let req = Request {
                ledger,
                root: self.root,
                device: self.device,
                policy: Some(self.policy),
                catalog: self.catalog,
                now: self.now,
            };
            let dir = req.location()?;
            if !seen.insert(dir.metadata()?.ino()) {
                return Err("duplicate_run".into());
            }
            if !matches!(
                serde_json::from_reader(File::open(ledger)?)?,
                Ledger::Run { .. }
            ) {
                return Err("manual_ledger".into());
            }
            let report = req.evaluate()?;
            if report.candidates == 1 && report.items.len() == 1 {
                queue.push(Candidate {
                    priority: Priority::from_rules(&report.items[0].rules)?,
                    evidence: req.evidence()?,
                    report: serde_json::to_vec(&report)?,
                    estimate: report.estimated_reclaim_bytes,
                    request: req,
                });
            }
            reports.push(report);
        }
        queue.sort_by(|a, b| (&a.priority, a.request.ledger).cmp(&(&b.priority, b.request.ledger)));
        Ok((reports, queue))
    }

    fn control(
        &self,
        ledgers: &[&Path],
        log: Option<&mut File>,
        mut free: impl FnMut() -> Result<u64>,
    ) -> Result<i128> {
        let policy_hash = digest(self.policy)?;
        let limits = super::Policy::load(Some(&fs::read_to_string(self.policy)?))?
            .space
            .ok_or("missing_space_policy")?;
        let (reports, queue) = self.select(ledgers)?;
        if digest(self.policy)? != policy_hash {
            return Err("policy_changed".into());
        }
        let order: Vec<_> = queue.iter().map(|c| json!({"priority":c.priority,"ledger":c.request.ledger,"estimated_reclaim_bytes":c.estimate})).collect();
        let mut warned = false;
        let mut measure = || -> Result<Reading> {
            let reading = self.reading(limits, free()?);
            if !warned && reading.level == Level::Critical {
                eprintln!("警告: 予約を差し引いた空き容量が警告値を下回っています");
                warned = true;
            }
            Ok(reading)
        };
        let mut reading = measure()?;
        let start = json!({"schema":"reml.artifacts.pressure/1","status":"assessed","dry_run":log.is_none(),
            "device":self.device,"space":limits,"reserved_bytes":self.reserved,"required_bytes":self.required,
            "reading":reading,"order":order,"reports":reports});
        let Some(log) = log else {
            println!("{start}");
            return Ok(reading.required_shortfall_bytes);
        };
        emit(log, start)?;
        let mut removed = 0;
        let urgent = matches!(reading.level, Level::Recover | Level::Critical);
        if urgent {
            for candidate in queue {
                reading = measure()?;
                if reading.level == Level::Normal {
                    break;
                }
                let req = candidate.request;
                let deleted = req.process(
                    log,
                    || {},
                    |report, evidence| {
                        if candidate.evidence != evidence
                            || serde_json::to_vec(report)? != candidate.report
                            || digest(self.policy)? != policy_hash
                        {
                            return Err("selection_changed".into());
                        }
                        reading = measure()?;
                        Ok(reading.level != Level::Normal)
                    },
                )?;
                if reading.level == Level::Normal {
                    break;
                }
                if !deleted {
                    return Err("selection_changed".into());
                }
                removed += 1;
                let before = reading.available_bytes;
                reading = measure()?;
                let delta = i128::from(reading.available_bytes) - i128::from(before);
                emit(
                    log,
                    json!({"status":"remeasured","ledger":req.ledger,"available_before":before,
                    "reading":reading,"estimated_reclaim_bytes":candidate.estimate,"delta_bytes":delta,
                    "actual_minus_estimate_bytes":delta-i128::from(candidate.estimate)}),
                )?;
                if reading.level == Level::Normal {
                    break;
                }
            }
        }
        let reason = match (urgent, &reading.level) {
            (false, Level::Normal) => "normal",
            (false, _) => "inspect_only",
            (true, Level::Normal) => "recovered",
            (true, _) => "exhausted",
        };
        emit(
            log,
            json!({"status":"finished","reason":reason,"removed":removed,"reading":reading,"root":self.root}),
        )?;
        Ok(reading.required_shortfall_bytes)
    }
}
