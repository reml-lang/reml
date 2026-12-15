//! 同じ親の下で明示された Cargo 生成記録を照合する。共有 target は扱わない。
use super::{preview::Ledger, retention::Entry, run::Registration, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::File,
    io::{BufRead, BufReader, Read},
    path::{Component, Path, PathBuf},
    process::Command,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Build {
    rustc: String,
    cargo: String,
    target: String,
    profile: String,
    incremental: bool,
    explicit_target: bool,
}

impl Build {
    pub fn capture(repo: &Path, args: &[String]) -> Result<Self> {
        if args.len() < 4 || args[..4] != ["cargo", "build", "--locked", "--message-format=json"] {
            return Err(
                "--cache では cargo build --locked --message-format=json を指定してください".into(),
            );
        }
        let version = |name: &str| -> Result<String> {
            let out = Command::new(name).current_dir(repo).arg("-vV").output()?;
            if !out.status.success() {
                return Err("ツールの版を取得できません".into());
            }
            Ok(String::from_utf8(out.stdout)?)
        };
        let rustc = version("rustc")?;
        let mut target = rustc
            .lines()
            .find_map(|s| s.strip_prefix("host: "))
            .ok_or("host")?
            .to_owned();
        let mut profile = "debug".to_owned();
        let mut flags = args[4..].iter();
        while let Some(arg) = flags.next() {
            match arg.as_str() {
                "--release" => profile = "release".into(),
                "--target" => target = flags.next().ok_or("target")?.clone(),
                "--features" | "--manifest-path" | "--bin" | "--package" | "-p" => {
                    flags.next().ok_or("value")?;
                }
                "--offline" | "--lib" | "--no-default-features" | "--all-features" => {}
                _ => return Err(format!("未対応の Cargo 引数: {arg}").into()),
            }
        }
        let incremental = match env::var("CARGO_INCREMENTAL").as_deref() {
            Ok("0") => false,
            Ok("1") => true,
            _ => {
                return Err(
                    "--cache では CARGO_INCREMENTAL を 0 または 1 に固定してください".into(),
                )
            }
        };
        if [
            "RUSTC",
            "RUSTC_WRAPPER",
            "RUSTC_WORKSPACE_WRAPPER",
            "CARGO_BUILD_TARGET",
        ]
        .iter()
        .any(|k| env::var_os(k).is_some_and(|s| !s.is_empty()))
        {
            return Err("コンパイラや対象の上書きは未対応です".into());
        }
        Ok(Self {
            rustc,
            cargo: version("cargo")?,
            target,
            profile,
            incremental,
            explicit_target: args[4..].iter().any(|arg| arg == "--target"),
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    version: u32,
    complete: bool,
    active: BTreeSet<String>,
    retired: BTreeMap<String, String>,
    protected: BTreeSet<String>,
    binaries: BTreeSet<PathBuf>,
}

struct Generation {
    units: BTreeSet<String>,
    binaries: BTreeSet<PathBuf>,
    incremental: PathBuf,
}

// ハッシュ名や Cargo 内部の fingerprint 値に依存しない。
fn generation(dir: &Path, build: &Build) -> Result<Generation> {
    let mut units = BTreeSet::new();
    let mut binaries = BTreeSet::new();
    let mut finished = false;
    for line in BufReader::new(File::open(dir.join("cargo.jsonl"))?).lines() {
        let record: Value = serde_json::from_str(&line?)?;
        if finished {
            return Err("trailing_record".into());
        }
        match record["reason"].as_str() {
            Some("compiler-artifact") => {
                let package = record["package_id"].as_str().ok_or("package")?;
                let name = record["target"]["name"].as_str().ok_or("target")?;
                let profile = &record["profile"];
                if !profile["opt_level"].is_string()
                    || !profile["debuginfo"].is_number()
                    || !profile["test"].is_boolean()
                    || !profile["debug_assertions"].is_boolean()
                {
                    return Err("unknown_profile".into());
                }
                let features =
                    serde_json::from_value::<BTreeSet<String>>(record["features"].clone())?;
                units.insert(serde_json::to_string(&(package, name, profile, features))?);
                for file in serde_json::from_value::<Vec<PathBuf>>(record["filenames"].clone())? {
                    if !file.starts_with(dir.join("target")) || file.canonicalize()? != file {
                        return Err("unverified_artifact".into());
                    }
                    binaries.insert(file);
                }
            }
            Some("compiler-message" | "build-script-executed") => {}
            Some("build-finished") if record["success"] == true => finished = true,
            _ => return Err("unknown_record".into()),
        }
    }
    if !finished || units.is_empty() || binaries.is_empty() {
        return Err("incomplete_generation".into());
    }
    let mut incremental = PathBuf::from("target");
    if build.explicit_target {
        incremental.push(&build.target);
    }
    incremental.push(&build.profile);
    incremental.push("incremental");
    if !incremental
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        || !incremental.starts_with("target")
    {
        return Err("invalid_incremental_path".into());
    }
    Ok(Generation {
        units,
        binaries,
        incremental,
    })
}

// 参照先をブロック境界でも見落とさない。明示した参照の保護指定も併用する。
pub(super) fn references(binary: &Path, target: &Path) -> Result<bool> {
    let key = target.to_str().ok_or("non_utf8_path")?.as_bytes();
    if binary.starts_with(target) {
        return Ok(true);
    }
    if !binary.is_file() || binary.canonicalize()? != binary {
        return Err("unknown_binary".into());
    }
    let mut file = File::open(binary)?;
    let mut buffer = vec![0; 65536 + key.len()];
    let mut carry = 0;
    loop {
        let n = file.read(&mut buffer[carry..])?;
        if n == 0 {
            return Ok(false);
        }
        let len = carry + n;
        if buffer[..len].windows(key.len()).any(|w| w == key) {
            return Ok(true);
        }
        carry = len.min(key.len() - 1);
        buffer.copy_within(len - carry..len, 0);
    }
}

pub(super) fn classify(file: &Path, run: &Registration, catalog: Option<&Path>) -> Result<Entry> {
    let dir = file.parent().ok_or("missing_directory")?;
    let root = dir.parent().ok_or("missing_root")?;
    let build = run.cache.as_ref().ok_or("missing_configuration")?;
    let result = run.completion(file)?.ok_or("unfinished")?;
    if result.exit_code != Some(0) || run.keep {
        return Err("protected_or_failed".into());
    }
    let catalog: Catalog =
        serde_json::from_reader(File::open(catalog.ok_or("catalog_required")?)?)?;
    if catalog.version != 1
        || !catalog.complete
        || catalog.active.is_empty()
        || catalog
            .active
            .iter()
            .any(|id| catalog.retired.contains_key(id))
    {
        return Err("incomplete_catalog".into());
    }
    if catalog.active.contains(&run.id) || catalog.protected.contains(&run.id) {
        return Err("current_or_protected".into());
    }
    let retired = catalog.retired.get(&run.id).ok_or("not_retired")?;
    let parse = |s: &str| OffsetDateTime::parse(s, &Rfc3339);
    if parse(retired)? < parse(&result.ended_at)? {
        return Err("invalid_retirement".into());
    }
    let old = generation(dir, build)?;
    let mut binaries = catalog.binaries;
    let mut same = false;
    let mut newer = false;
    for id in &catalog.active {
        if !id.starts_with("reml-check.")
            || Path::new(id).file_name().and_then(|n| n.to_str()) != Some(id)
        {
            return Err("invalid_active_id".into());
        }
        let active = root.join(id);
        let ledger = active.join("ledger.json");
        if ledger.canonicalize()? != ledger {
            return Err("active_link".into());
        }
        let Ledger::Run { run: current } = serde_json::from_reader(File::open(&ledger)?)? else {
            return Err("unknown_active_generation".into());
        };
        let current_build = current
            .cache
            .as_ref()
            .ok_or("missing_active_configuration")?;
        let completion = current.completion(&ledger)?.ok_or("unfinished_active")?;
        if completion.exit_code != Some(0) {
            return Err("failed_active".into());
        }
        #[cfg(unix)]
        if Some(super::expire::snapshot(&active.join("target"))?.hash) != completion.tree {
            return Err("active_generation_changed".into());
        }
        let other = generation(&active, current_build)?;
        if build == current_build && old.units == other.units {
            same = true;
            newer |= parse(&completion.ended_at)? > parse(&result.ended_at)?;
        }
        binaries.extend(other.binaries);
    }
    for binary in binaries {
        if references(&binary, &dir.join("target"))? {
            return Err("current_reference".into());
        }
    }
    if same {
        if !build.incremental || !newer || !dir.join(&old.incremental).is_dir() {
            return Err("active_configuration".into());
        }
        for binary in old.binaries {
            if references(&binary, &dir.join(&old.incremental))? {
                return Err("current_reference".into());
            }
        }
        Ok(Entry::cache(
            &run.id,
            old.incremental,
            "incremental",
            retired,
            &result.ended_at,
        ))
    } else {
        Ok(Entry::cache(
            &run.id,
            "target".into(),
            "obsolete",
            retired,
            &result.ended_at,
        ))
    }
}
