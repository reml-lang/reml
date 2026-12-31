use serde::Deserialize;
use std::{
    collections::HashSet,
    env,
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

mod artifacts;
mod distribution;
mod local_info;
mod mlir_compare;
mod native_notices;
mod native_sources;
mod net_http_audit;
mod parity;
mod parse_evidence;
mod stdlib_contract;
mod structure_check;
mod target_usage;
mod test_selection;
mod workflow;

fn main() {
    if let Err(err) = run() {
        eprintln!("xtask エラー: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_usage();
        return Ok(());
    };
    let rest: Vec<String> = args.collect();
    match cmd.as_str() {
        "check" | "test" | "docs" | "distribution" => {
            workflow::run(&find_repo_root()?, &cmd, &rest)
        }

        "mlir-compare" => mlir_compare::run(&rest),
        "--mir" | "--version" | "--verify-each" if env::var_os("REML_COMPARE_DRIVER").is_some() => {
            mlir_compare::forward()
        }
        "native-notices" => native_notices::run(&rest),
        "native-sources" => native_sources::run(&rest),
        "parse-evidence" => parse_evidence::run(&rest),
        "prelude-audit" => run_prelude_audit(rest.into_iter()),
        "artifacts" => artifacts::run(&find_repo_root()?, &rest),
        // 期限の試行は従来の一括整理やフォールバックを一切呼び出さない。
        "clean-artifacts" if rest.iter().any(|arg| arg == "--expired") => artifacts::preview(&rest),
        "clean-artifacts" => run_clean_artifacts(rest.into_iter()),
        "stdlib-contract" => stdlib_contract::run(rest.into_iter()),
        "net-http-audit" => net_http_audit::run(rest.into_iter()),
        "check-local-info" if rest.is_empty() => local_info::run(&find_repo_root()?),
        "structure-check" if rest.is_empty() => structure_check::run(),
        "structure-check" if rest == ["executables"] => {
            structure_check::check_executables(&find_repo_root()?)
        }
        "structure-check" => Err("structure-check の引数は executables だけです".into()),
        _ => {
            eprintln!("未知のサブコマンド: {cmd}");
            print_usage();
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    eprintln!("  check");
    eprintln!("  test <spec/分野|libraries/std/parse|tests/parity|tools/fmt|tools/lsp|compiler/analysis|tests/compatibility/documents|compiler/frontend/tests/regression/documents>");
    eprintln!("  {}", test_selection::USAGE);
    eprintln!("  docs <check|build|test>");
    eprintln!("  distribution check");
    eprintln!("usage: cargo xtask <subcommand>");
    eprintln!("  mlir-compare <smoke|all|public-smoke|public|routes|reject|abi|extended|general|values|public-bench|examples|checks|bounds|unit|bench|poll|ssa|reuse|reuse-checks|cancellation|replay|入力名> <実行ディレクトリ>");
    eprintln!("  native-notices <cli|gui> <ターゲット> <新規ディレクトリ>");
    eprintln!("  native-notices accesskit aarch64-unknown-linux-gnu <新規ディレクトリ> <ソース>");
    eprintln!("  native-sources check [元リポジトリの親ディレクトリ]");
    eprintln!("  native-sources patch <ライブラリ名> <取り込み時のコミット>");
    eprintln!(
        "  prelude-audit --inventory <path> [--wbs <id>] [--baseline <path>] \
         [--section <Option|Result|Iter|Collector>] [--module <name>] [--strict]"
    );
    eprintln!("  {}", artifacts::USAGE);
    eprintln!("  {}", artifacts::RUN_USAGE);
    eprintln!("  {}", artifacts::PREVIEW_USAGE);
    eprintln!(
        "  clean-artifacts [--runtime-ttl <hours>] [--snapshot-ttl <hours>] \
         [--sweep-days <days>] [--target-total-gb <gb>] [--targets <list>] [--dry-run]"
    );
    eprintln!("  stdlib-contract <generate|check> [--inventory <path>]");
    eprintln!("  stdlib-contract artifact-scan --artifact <path> [--output <path>]");
    eprintln!("  net-http-audit --log <path> [--log <path> ...] --observation-ms <ms> [--as-of <RFC3339>]");
    eprintln!("  check-local-info");
    eprintln!("  structure-check [executables]");
    eprintln!("  parse-evidence <check|generate>");
}

fn run_prelude_audit<I>(args: I) -> Result<(), Box<dyn Error>>
where
    I: Iterator<Item = String>,
{
    let mut inventory_path = None;
    let mut strict = false;
    let mut wbs_filter: Option<String> = None;
    let mut baseline: Option<String> = None;
    let mut section_filter: Option<SectionFilter> = None;
    let mut module_filters: Vec<String> = Vec::new();

    let mut iter = args.peekable();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--inventory" => {
                let Some(value) = iter.next() else {
                    return Err("`--inventory` にパスが指定されていません".into());
                };
                inventory_path = Some(PathBuf::from(value));
            }
            "--wbs" => {
                let Some(value) = iter.next() else {
                    return Err("`--wbs` に ID が指定されていません".into());
                };
                wbs_filter = Some(value);
            }
            "--baseline" => {
                let Some(value) = iter.next() else {
                    return Err("`--baseline` にパスが指定されていません".into());
                };
                baseline = Some(value);
            }
            "--section" => {
                let Some(value) = iter.next() else {
                    return Err("`--section` に値が指定されていません".into());
                };
                section_filter = Some(
                    SectionFilter::parse(&value)
                        .map_err(|msg| format!("`--section` の値が不正です: {msg}"))?,
                );
            }
            "--module" => {
                let Some(value) = iter.next() else {
                    return Err("`--module` に値が指定されていません".into());
                };
                module_filters.push(value);
            }
            "--strict" => strict = true,
            other => {
                return Err(format!("未対応の引数: {other}").into());
            }
        }
    }

    let inventory_path = inventory_path.ok_or(
        "旧 Prelude の検査には --inventory で対象の TOML を指定してください。現行の検査は cargo xtask stdlib-contract check です。",
    )?;
    let inventory_text = fs::read_to_string(&inventory_path)?;
    let inventory: Inventory = toml::from_str(&inventory_text)?;
    let mut entries: Vec<&ApiEntry> = inventory.api.iter().collect();
    if let Some(filter) = &wbs_filter {
        entries.retain(|entry| entry.wbs.as_deref() == Some(filter.as_str()));
    }
    if let Some(section) = &section_filter {
        entries.retain(|entry| section.matches(&entry.module));
    }
    if !module_filters.is_empty() {
        entries.retain(|entry| {
            let module_name = entry.module.to_ascii_lowercase();
            module_filters
                .iter()
                .any(|filter| module_name == filter.to_ascii_lowercase())
        });
    }

    println!("== Core Prelude API Audit ==");
    println!("inventory : {}", display_rel(&inventory_path));
    if let Some(baseline_path) = &baseline {
        println!("baseline  : {baseline_path}");
    }
    if let Some(section) = &section_filter {
        println!("section   : {}", section.label());
    }
    if !module_filters.is_empty() {
        println!("modules   : {}", module_filters.join(", "));
    }
    if let Some(filter) = &wbs_filter {
        println!("wbs filter: {filter}");
    }
    println!("---");

    if entries.is_empty() {
        println!("検査対象の API が見つかりませんでした。");
        return Ok(());
    }

    let total = entries.len();
    let mut missing = Vec::new();
    for entry in entries {
        let effect = entry.effect.as_deref().unwrap_or("n/a");
        let rust_status = entry.rust_status.as_deref().unwrap_or("unknown");
        println!(
            "- {}/{} (effect={}) => rust_status={}",
            entry.module, entry.name, effect, rust_status
        );
        if rust_status != "implemented" {
            missing.push(format!("{}::{}", entry.module, entry.name));
        }
    }

    println!("---");
    let completed = total.saturating_sub(missing.len());
    println!(
        "対象 {} 件 / 実装済み {} 件 / 未完 {} 件",
        total,
        completed,
        missing.len()
    );

    if strict && !missing.is_empty() {
        eprintln!("未実装 API: {}", missing.join(", "));
        std::process::exit(1);
    }

    Ok(())
}

fn display_rel(path: &Path) -> String {
    path.strip_prefix(env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

fn run_clean_artifacts<I>(args: I) -> Result<(), Box<dyn Error>>
where
    I: Iterator<Item = String>,
{
    let mut runtime_ttl_hours = 1_u64;
    let mut snapshot_ttl_hours = 24_u64;
    let mut sweep_days = 7_u64;
    let mut target_total_gb = 30_u64;
    let mut targets: Vec<String> = Vec::new();
    let mut dry_run = false;

    let mut iter = args.peekable();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--runtime-ttl" => {
                let Some(value) = iter.next() else {
                    return Err("`--runtime-ttl` に値が指定されていません".into());
                };
                runtime_ttl_hours = value
                    .parse()
                    .map_err(|_| format!("`--runtime-ttl` の値が不正です: {value}"))?;
            }
            "--snapshot-ttl" => {
                let Some(value) = iter.next() else {
                    return Err("`--snapshot-ttl` に値が指定されていません".into());
                };
                snapshot_ttl_hours = value
                    .parse()
                    .map_err(|_| format!("`--snapshot-ttl` の値が不正です: {value}"))?;
            }
            "--sweep-days" => {
                let Some(value) = iter.next() else {
                    return Err("`--sweep-days` に値が指定されていません".into());
                };
                sweep_days = value
                    .parse()
                    .map_err(|_| format!("`--sweep-days` の値が不正です: {value}"))?;
            }
            "--target-total-gb" => {
                let Some(value) = iter.next() else {
                    return Err("`--target-total-gb` に値が指定されていません".into());
                };
                target_total_gb = value
                    .parse()
                    .map_err(|_| format!("`--target-total-gb` の値が不正です: {value}"))?;
            }
            "--targets" => {
                let Some(value) = iter.next() else {
                    return Err("`--targets` に値が指定されていません".into());
                };
                targets.extend(parse_targets(&value));
            }
            "--dry-run" => dry_run = true,
            other => return Err(format!("未対応の引数: {other}").into()),
        }
    }

    let repo_root = find_repo_root()?;
    // メンバー名だけで共有 target 全体を掃除してしまわないようにする。
    if !targets.is_empty()
        && !crate_matches_targets(&repo_root, &repo_root, &targets)
        && workspace_members(&repo_root)?
            .iter()
            .any(|member| crate_matches_targets(&repo_root, member, &targets))
    {
        return Err("ルートのメンバーは出力先を共有します。まとめて整理する場合は --targets . を指定してください。".into());
    }
    let started_at = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    println!("== Clean Artifacts ==");
    println!("repo root : {}", display_rel(&repo_root));
    println!("dry run   : {}", if dry_run { "yes" } else { "no" });
    println!("sweep days: {}", sweep_days);
    println!(
        "target cap: {}",
        if target_total_gb == 0 {
            "disabled".to_string()
        } else {
            format!("{target_total_gb} GiB")
        }
    );
    println!("targets   : {}", format_targets(&targets));
    println!("---");

    let cargo_sweep = cargo_sweep_available();
    let cargo_stats = if cargo_sweep {
        clean_cargo_artifacts(&repo_root, sweep_days, dry_run, &targets)?
    } else {
        eprintln!("warning: cargo-sweep が見つかりません。cargo clean に切り替えます。");
        clean_cargo_artifacts_fallback(&repo_root, dry_run, &targets)?
    };

    let prune_stats = prune_target_artifacts(&repo_root, &targets, target_total_gb, dry_run)?;
    let temp_stats = clean_temp_artifacts(runtime_ttl_hours, snapshot_ttl_hours, dry_run)?;
    let ended_at = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());

    let stats = CleanArtifactsStats {
        cargo_sweep_available: cargo_sweep,
        fallback_mode: if cargo_sweep {
            None
        } else {
            Some("cargo clean".to_string())
        },
        crate_roots_total: cargo_stats.crate_roots_total,
        crate_roots_selected: cargo_stats.crate_roots_selected,
        cargo_sweep_runs: cargo_stats.cargo_sweep_runs,
        cargo_sweep_failures: cargo_stats.cargo_sweep_failures,
        cargo_clean_runs: cargo_stats.cargo_clean_runs,
        target_total_limit_bytes: prune_stats.target_total_limit_bytes,
        target_total_before_bytes: prune_stats.target_total_before_bytes,
        target_protected_bytes: prune_stats.target_protected_bytes,
        target_total_after_bytes: prune_stats.target_total_after_bytes,
        target_pruned_dirs: prune_stats.target_pruned_dirs,
        target_pruned_bytes: prune_stats.target_pruned_bytes,
        temp_runtime_candidates: temp_stats.runtime_candidates,
        temp_snapshot_candidates: temp_stats.snapshot_candidates,
        temp_removed_bytes: temp_stats.removed_bytes,
    };

    if let Err(err) = write_clean_artifacts_log(
        &repo_root,
        started_at,
        ended_at,
        &CleanArtifactsConfig {
            runtime_ttl_hours,
            snapshot_ttl_hours,
            sweep_days,
            target_total_gb,
            targets,
            dry_run,
        },
        &stats,
    ) {
        eprintln!("warning: clean-artifacts のログ出力に失敗しました: {err}");
    }
    Ok(())
}

fn find_repo_root() -> Result<PathBuf, Box<dyn Error>> {
    let mut current = env::current_dir()?;
    loop {
        if current.join("Cargo.toml").is_file()
            && current.join("dev/xtask/Cargo.toml").is_file()
            && current.join("compiler/contracts/Cargo.toml").is_file()
        {
            return Ok(current);
        }
        if !current.pop() {
            break;
        }
    }
    Err("リポジトリのルートが見つかりません".into())
}

fn cargo_sweep_available() -> bool {
    Command::new("cargo")
        .arg("sweep")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn clean_cargo_artifacts(
    repo_root: &Path,
    sweep_days: u64,
    dry_run: bool,
    targets: &[String],
) -> Result<CargoCleanStats, Box<dyn Error>> {
    let crate_roots = find_cargo_crate_roots(repo_root)?;
    let crate_roots_total = crate_roots.len();
    let crate_roots: Vec<PathBuf> = crate_roots
        .into_iter()
        .filter(|path| crate_matches_targets(repo_root, path, targets))
        .collect();
    if crate_roots.is_empty() {
        println!("cargo sweep: 対象の Cargo.toml が見つかりませんでした。");
        return Ok(CargoCleanStats {
            crate_roots_total,
            crate_roots_selected: 0,
            cargo_sweep_runs: 0,
            cargo_sweep_failures: 0,
            cargo_clean_runs: 0,
        });
    }

    println!("cargo sweep: 対象クレート {} 件", crate_roots.len());
    let mut cargo_sweep_runs = 0;
    let mut cargo_sweep_failures = 0;
    for crate_root in &crate_roots {
        let target_dir = crate_root.join("target");
        if !target_usage::can_clean(&target_dir) {
            continue;
        }
        cargo_sweep_failures += run_cargo_sweep(crate_root, sweep_days, dry_run)?;
        cargo_sweep_runs += 1;
    }

    Ok(CargoCleanStats {
        crate_roots_total,
        crate_roots_selected: crate_roots.len(),
        cargo_sweep_runs,
        cargo_sweep_failures,
        cargo_clean_runs: 0,
    })
}

fn workspace_members(repo_root: &Path) -> Result<HashSet<PathBuf>, Box<dyn Error>> {
    let manifest: toml::Value = toml::from_str(&fs::read_to_string(repo_root.join("Cargo.toml"))?)?;
    manifest
        .get("workspace")
        .and_then(|table| table.get("members"))
        .and_then(toml::Value::as_array)
        .ok_or("ルートの Cargo.toml に workspace.members が見つかりません")?
        .iter()
        .map(|member| {
            let path = repo_root.join(
                member
                    .as_str()
                    .ok_or("メンバー名は文字列で指定してください")?,
            );
            if !path.join("Cargo.toml").is_file() {
                return Err(format!("メンバーのパスを確認できません: {}", path.display()).into());
            }
            Ok(path)
        })
        .collect()
}

fn find_cargo_crate_roots(repo_root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut stack = vec![repo_root.to_path_buf()];
    let mut seen = workspace_members(repo_root)?;
    let mut roots = Vec::new();

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                if should_skip_dir(&path) {
                    continue;
                }
                stack.push(path);
            } else if file_type.is_file()
                && path.file_name().and_then(|name| name.to_str()) == Some("Cargo.toml")
            {
                if let Some(parent) = path.parent() {
                    let normalized = parent.to_path_buf();
                    if seen.insert(normalized.clone()) {
                        roots.push(normalized);
                    }
                }
            }
        }
    }

    roots.sort();
    Ok(roots)
}

fn should_skip_dir(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    // 入れ子の別リポジトリや worktree は、この作業コピーの整理対象から除く。
    matches!(
        name,
        Some(".git" | "target" | "node_modules" | ".hg" | ".svn")
    ) || path.join(".git").exists()
}

fn run_cargo_sweep(
    crate_root: &Path,
    sweep_days: u64,
    dry_run: bool,
) -> Result<usize, Box<dyn Error>> {
    let root_display = display_rel(crate_root);
    let time_arg = sweep_days.to_string();
    let time_args = ["sweep", "--time", time_arg.as_str()];
    let installed_toolchains = rustup_installed_toolchains();
    let toolchains_arg = installed_toolchains.join(",");
    let installed_args = if toolchains_arg.is_empty() {
        vec!["sweep", "--installed"]
    } else {
        vec!["sweep", "--toolchains", toolchains_arg.as_str()]
    };

    if dry_run {
        if installed_toolchains.len() > 1 {
            println!(
                "dry-run: cargo sweep skipped for multiple toolchains; capacity prune remains active (dir: {})",
                root_display
            );
        } else {
            println!(
                "dry-run: cargo {} (dir: {})",
                installed_args.join(" "),
                root_display
            );
            println!(
                "dry-run: cargo {} (dir: {})",
                time_args.join(" "),
                root_display
            );
        }
        return Ok(0);
    }

    // cargo-sweep 0.8.1 は複数 toolchain を内部で順に処理し、先の処理が
    // target を消すと後続で ENOENT を出す。複数 toolchain 環境では sweep を
    // 実行せず、下流の target 容量上限 prune に限定する。
    if installed_toolchains.len() > 1 {
        println!(
            "cargo sweep: multiple toolchains のため skip、capacity prune を使用 (dir: {})",
            root_display
        );
        return Ok(0);
    }

    let mut failures = 0;
    // `--time` may remove cargo-sweep's target metadata. Run the installed
    // toolchain cleanup first so the second command never observes metadata
    // that the TTL cleanup has just removed.
    let status_installed = Command::new("cargo")
        .args(&installed_args)
        .current_dir(crate_root)
        .status();
    if !status_installed
        .map(|status| status.success())
        .unwrap_or(false)
    {
        eprintln!("warning: cargo sweep --installed が失敗しました: {root_display}");
        failures += 1;
    }

    if !crate_root.join("target").exists() {
        return Ok(failures);
    }

    let status_time = Command::new("cargo")
        .args(time_args)
        .current_dir(crate_root)
        .status();
    if !status_time.map(|status| status.success()).unwrap_or(false) {
        eprintln!("warning: cargo sweep --time {sweep_days} が失敗しました: {root_display}");
        failures += 1;
    }

    Ok(failures)
}

fn rustup_installed_toolchains() -> Vec<String> {
    let Ok(output) = Command::new("rustup").args(["toolchain", "list"]).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn clean_temp_artifacts(
    runtime_ttl_hours: u64,
    snapshot_ttl_hours: u64,
    dry_run: bool,
) -> Result<TempCleanStats, Box<dyn Error>> {
    let now = SystemTime::now();
    let runtime_ttl = Duration::from_secs(runtime_ttl_hours.saturating_mul(3600));
    let snapshot_ttl = Duration::from_secs(snapshot_ttl_hours.saturating_mul(3600));
    let check_snapshots = cfg!(target_os = "macos");
    let mut stats = TempCleanStats::default();

    let temp_dirs = collect_temp_dirs(check_snapshots);
    println!("temp dirs :");
    for dir in &temp_dirs {
        println!("  - {}", dir.display());
    }
    println!("---");

    for temp_dir in temp_dirs {
        let entries = match fs::read_dir(&temp_dir) {
            Ok(entries) => entries,
            Err(err) => {
                eprintln!(
                    "warning: temp dir を読み取れません: {} ({})",
                    temp_dir.display(),
                    err
                );
                continue;
            }
        };

        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    eprintln!("warning: temp dir のエントリ取得に失敗: {err}");
                    continue;
                }
            };
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(err) => {
                    eprintln!("warning: {:?} の属性取得に失敗: {err}", path.display());
                    continue;
                }
            };
            let name = match path.file_name().and_then(|name| name.to_str()) {
                Some(name) => name,
                None => continue,
            };

            if file_type.is_file() && is_runtime_object(name) {
                if is_older_than(&path, now, runtime_ttl) {
                    stats.runtime_candidates += 1;
                    stats.removed_bytes = stats
                        .removed_bytes
                        .saturating_add(estimate_path_bytes(&path));
                    remove_path(&path, dry_run, false);
                }
                continue;
            }

            if check_snapshots
                && file_type.is_dir()
                && is_ld_snapshot_dir(name)
                && is_older_than(&path, now, snapshot_ttl)
            {
                stats.snapshot_candidates += 1;
                stats.removed_bytes = stats
                    .removed_bytes
                    .saturating_add(estimate_path_bytes(&path));
                remove_path(&path, dry_run, true);
            }
        }
    }

    Ok(stats)
}

fn collect_temp_dirs(check_snapshots: bool) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();

    let mut push_dir = |path: PathBuf| {
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        if seen.insert(canonical.clone()) {
            dirs.push(canonical);
        }
    };

    push_dir(env::temp_dir());
    if check_snapshots {
        push_dir(PathBuf::from("/tmp"));
    }

    dirs
}

fn is_runtime_object(name: &str) -> bool {
    name.starts_with("reml_runtime_") && name.ends_with(".o")
}

fn is_ld_snapshot_dir(name: &str) -> bool {
    (name.starts_with("reml_frontend-") || name.starts_with("remlc-"))
        && name.ends_with(".ld-snapshot")
}

fn is_older_than(path: &Path, now: SystemTime, ttl: Duration) -> bool {
    match fs::metadata(path).and_then(|meta| meta.modified()) {
        Ok(modified) => now
            .duration_since(modified)
            .map(|elapsed| elapsed > ttl)
            .unwrap_or(false),
        Err(_) => false,
    }
}

fn remove_path(path: &Path, dry_run: bool, is_dir: bool) {
    if dry_run {
        println!("dry-run: remove {}", path.display());
        return;
    }
    let result = if is_dir {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(err) = result {
        eprintln!("warning: {} の削除に失敗: {err}", path.display());
    }
}

fn estimate_path_bytes(path: &Path) -> u64 {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(_) => return 0,
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0_u64;
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => return 0,
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        total = total.saturating_add(estimate_path_bytes(&entry.path()));
    }
    total
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;
    if bytes >= GB {
        format!("{:.1} GiB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MiB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KiB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

fn prune_target_artifacts(
    repo_root: &Path,
    targets: &[String],
    target_total_gb: u64,
    dry_run: bool,
) -> Result<TargetPruneStats, Box<dyn Error>> {
    let mut stats = TargetPruneStats::default();
    if target_total_gb == 0 {
        println!("target prune: disabled");
        return Ok(stats);
    }

    let limit_bytes = target_total_gb.saturating_mul(1024 * 1024 * 1024);
    stats.target_total_limit_bytes = limit_bytes;

    let mut target_dirs = collect_target_dirs(repo_root, targets)?;
    if target_dirs.is_empty() {
        println!("target prune: 対象の target ディレクトリが見つかりませんでした。");
        return Ok(stats);
    }
    stats.target_dirs_scanned = target_dirs.len();

    let total_before: u64 = target_dirs.iter().map(|info| info.bytes).sum();
    stats.target_total_before_bytes = total_before;
    for info in &target_dirs {
        if info.protected {
            stats.target_protected_bytes += info.bytes;
        }
        println!(
            "target: {} {}{}",
            display_rel(&info.path),
            format_bytes(info.bytes),
            if info.protected {
                " (計測のみ)"
            } else {
                ""
            }
        );
    }

    println!(
        "target total: {} (limit: {})",
        format_bytes(total_before),
        format_bytes(limit_bytes)
    );
    // リンク先や共有出力の容量を理由に、無関係なローカル出力を削除しない。
    let mut remaining = total_before - stats.target_protected_bytes;
    if stats.target_protected_bytes > 0 && total_before > limit_bytes {
        println!(
            "target prune: 上限超過。リンク先・出力先指定分 {} は計測のみです。",
            format_bytes(stats.target_protected_bytes)
        );
    }
    if remaining <= limit_bytes {
        println!("target prune: skip");
        stats.target_total_after_bytes = total_before;
        return Ok(stats);
    }

    target_dirs.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    for info in target_dirs {
        if info.protected {
            continue;
        }
        if remaining <= limit_bytes {
            break;
        }
        let (dirs_pruned, bytes_pruned) = prune_target_dir(&info, dry_run)?;
        if dirs_pruned == 0 {
            continue;
        }
        stats.target_pruned_dirs += dirs_pruned;
        stats.target_pruned_bytes = stats.target_pruned_bytes.saturating_add(bytes_pruned);
        remaining = remaining.saturating_sub(bytes_pruned);
    }

    stats.target_total_after_bytes = total_before.saturating_sub(stats.target_pruned_bytes);
    Ok(stats)
}

fn collect_target_dirs(
    repo_root: &Path,
    targets: &[String],
) -> Result<Vec<TargetDirInfo>, Box<dyn Error>> {
    let crate_roots = find_cargo_crate_roots(repo_root)?;
    let roots = crate_roots
        .into_iter()
        .filter(|root| crate_matches_targets(repo_root, root, targets))
        .map(|root| root.join("target"))
        .collect();
    Ok(target_usage::measure(roots)?)
}

fn prune_target_dir(info: &TargetDirInfo, dry_run: bool) -> std::io::Result<(usize, u64)> {
    let target_dir = &info.path;
    if info.protected || target_dir.is_symlink() {
        return Ok((0, 0));
    }
    let mut removed = Vec::new();
    let profiles = ["debug", "release"];
    let subdirs = ["deps", "incremental", "build"];

    for profile in profiles {
        for subdir in subdirs {
            let path = target_dir.join(profile).join(subdir);
            if !path.is_dir() || path.is_symlink() || target_dir.join(profile).is_symlink() {
                continue;
            }
            remove_path(&path, dry_run, true);
            if dry_run || !path.try_exists()? {
                removed.push(path);
            }
        }
    }

    let after = target_usage::remaining_bytes(target_dir, &removed)?;
    Ok((removed.len(), info.bytes.saturating_sub(after)))
}

fn parse_targets(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|item| item.trim())
        .filter(|item| !item.is_empty())
        .map(|item| item.to_string())
        .collect()
}

fn format_targets(targets: &[String]) -> String {
    if targets.is_empty() {
        return "all".to_string();
    }
    targets.join(", ")
}

fn crate_matches_targets(repo_root: &Path, crate_root: &Path, targets: &[String]) -> bool {
    if targets.is_empty() {
        return true;
    }
    if crate_root == repo_root {
        return targets.iter().any(|target| target == ".");
    }
    let rel = crate_root
        .strip_prefix(repo_root)
        .unwrap_or(crate_root)
        .to_path_buf();
    let rel_display = rel.display().to_string();
    let file_name = crate_root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    targets.iter().any(|target| {
        target == file_name
            || rel_display == *target
            || rel_display.ends_with(&format!("/{}", target))
            || rel_display.ends_with(&format!("\\{}", target))
    })
}

fn clean_cargo_artifacts_fallback(
    repo_root: &Path,
    dry_run: bool,
    targets: &[String],
) -> Result<CargoCleanStats, Box<dyn Error>> {
    let crate_roots = find_cargo_crate_roots(repo_root)?;
    let crate_roots_total = crate_roots.len();
    let crate_roots: Vec<PathBuf> = crate_roots
        .into_iter()
        .filter(|path| crate_matches_targets(repo_root, path, targets))
        .collect();
    if crate_roots.is_empty() {
        println!("cargo clean: 対象の Cargo.toml が見つかりませんでした。");
        return Ok(CargoCleanStats {
            crate_roots_total,
            crate_roots_selected: 0,
            cargo_sweep_runs: 0,
            cargo_sweep_failures: 0,
            cargo_clean_runs: 0,
        });
    }

    println!("cargo clean: 対象クレート {} 件", crate_roots.len());
    let mut cargo_clean_runs = 0;
    for crate_root in &crate_roots {
        let target_dir = crate_root.join("target");
        if !target_usage::can_clean(&target_dir) {
            continue;
        }
        run_cargo_clean(crate_root, dry_run)?;
        cargo_clean_runs += 1;
    }

    Ok(CargoCleanStats {
        crate_roots_total,
        crate_roots_selected: crate_roots.len(),
        cargo_sweep_runs: 0,
        cargo_sweep_failures: 0,
        cargo_clean_runs,
    })
}

fn run_cargo_clean(crate_root: &Path, dry_run: bool) -> Result<(), Box<dyn Error>> {
    let root_display = display_rel(crate_root);
    let manifest_path = crate_root.join("Cargo.toml");

    if dry_run {
        println!(
            "dry-run: cargo clean --manifest-path {}",
            display_rel(&manifest_path)
        );
        return Ok(());
    }

    let status = Command::new("cargo")
        .arg("clean")
        .arg("--manifest-path")
        .arg(&manifest_path)
        .current_dir(crate_root)
        .status();
    if !status.map(|status| status.success()).unwrap_or(false) {
        eprintln!("warning: cargo clean が失敗しました: {root_display}");
    }
    Ok(())
}

fn write_clean_artifacts_log(
    repo_root: &Path,
    started_at: OffsetDateTime,
    ended_at: OffsetDateTime,
    config: &CleanArtifactsConfig,
    stats: &CleanArtifactsStats,
) -> Result<PathBuf, Box<dyn Error>> {
    let log_dir = repo_root.join("reports").join("build-artifacts");
    fs::create_dir_all(&log_dir)?;

    let file_suffix = started_at.format(&time::format_description::parse(
        "[year][month][day]-[hour][minute][second]-[subsecond digits:9]",
    )?)?;
    let log_path = log_dir.join(format!("clean-artifacts-{}.log", file_suffix));

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&log_path)?;
    writeln!(file, "started_at: {}", started_at.format(&Rfc3339)?)?;
    writeln!(file, "ended_at: {}", ended_at.format(&Rfc3339)?)?;
    writeln!(
        file,
        "dry_run: {}",
        if config.dry_run { "yes" } else { "no" }
    )?;
    writeln!(file, "runtime_ttl_hours: {}", config.runtime_ttl_hours)?;
    writeln!(file, "snapshot_ttl_hours: {}", config.snapshot_ttl_hours)?;
    writeln!(file, "sweep_days: {}", config.sweep_days)?;
    writeln!(file, "target_total_gb: {}", config.target_total_gb)?;
    writeln!(file, "targets: {}", format_targets(&config.targets))?;
    writeln!(
        file,
        "cargo_sweep_available: {}",
        if stats.cargo_sweep_available {
            "yes"
        } else {
            "no"
        }
    )?;
    writeln!(
        file,
        "fallback_mode: {}",
        stats.fallback_mode.as_deref().unwrap_or("none")
    )?;
    writeln!(file, "crate_roots_total: {}", stats.crate_roots_total)?;
    writeln!(file, "crate_roots_selected: {}", stats.crate_roots_selected)?;
    writeln!(file, "cargo_sweep_runs: {}", stats.cargo_sweep_runs)?;
    writeln!(file, "cargo_sweep_failures: {}", stats.cargo_sweep_failures)?;
    writeln!(file, "cargo_clean_runs: {}", stats.cargo_clean_runs)?;
    writeln!(
        file,
        "target_total_limit_bytes: {}",
        stats.target_total_limit_bytes
    )?;
    writeln!(
        file,
        "target_total_before_bytes: {}",
        stats.target_total_before_bytes
    )?;
    writeln!(
        file,
        "target_protected_bytes: {}",
        stats.target_protected_bytes
    )?;
    writeln!(
        file,
        "target_total_after_bytes: {}",
        stats.target_total_after_bytes
    )?;
    writeln!(file, "target_pruned_dirs: {}", stats.target_pruned_dirs)?;
    writeln!(file, "target_pruned_bytes: {}", stats.target_pruned_bytes)?;
    writeln!(
        file,
        "temp_runtime_candidates: {}",
        stats.temp_runtime_candidates
    )?;
    writeln!(
        file,
        "temp_snapshot_candidates: {}",
        stats.temp_snapshot_candidates
    )?;
    writeln!(file, "temp_removed_bytes: {}", stats.temp_removed_bytes)?;

    println!("log output: {}", display_rel(&log_path));
    Ok(log_path)
}

struct CleanArtifactsConfig {
    runtime_ttl_hours: u64,
    snapshot_ttl_hours: u64,
    sweep_days: u64,
    target_total_gb: u64,
    targets: Vec<String>,
    dry_run: bool,
}

struct CleanArtifactsStats {
    cargo_sweep_available: bool,
    fallback_mode: Option<String>,
    crate_roots_total: usize,
    crate_roots_selected: usize,
    cargo_sweep_runs: usize,
    cargo_sweep_failures: usize,
    cargo_clean_runs: usize,
    target_total_limit_bytes: u64,
    target_total_before_bytes: u64,
    target_protected_bytes: u64,
    target_total_after_bytes: u64,
    target_pruned_dirs: usize,
    target_pruned_bytes: u64,
    temp_runtime_candidates: usize,
    temp_snapshot_candidates: usize,
    temp_removed_bytes: u64,
}

struct CargoCleanStats {
    crate_roots_total: usize,
    crate_roots_selected: usize,
    cargo_sweep_runs: usize,
    cargo_sweep_failures: usize,
    cargo_clean_runs: usize,
}

#[derive(Default)]
struct TargetPruneStats {
    target_total_limit_bytes: u64,
    target_total_before_bytes: u64,
    target_protected_bytes: u64,
    target_total_after_bytes: u64,
    target_pruned_dirs: usize,
    target_pruned_bytes: u64,
    target_dirs_scanned: usize,
}

struct TargetDirInfo {
    path: PathBuf,
    bytes: u64,
    protected: bool,
}

#[derive(Default)]
struct TempCleanStats {
    runtime_candidates: usize,
    snapshot_candidates: usize,
    removed_bytes: u64,
}

#[derive(Deserialize)]
struct Inventory {
    #[allow(dead_code)]
    meta: Option<Meta>,
    api: Vec<ApiEntry>,
}

#[derive(Deserialize)]
struct Meta {
    #[allow(dead_code)]
    schema: Option<String>,
    #[allow(dead_code)]
    spec: Option<String>,
    #[allow(dead_code)]
    last_updated: Option<String>,
}

#[derive(Deserialize)]
struct ApiEntry {
    module: String,
    name: String,
    effect: Option<String>,
    rust_status: Option<String>,
    wbs: Option<String>,
    #[allow(dead_code)]
    notes: Option<String>,
}

#[derive(Clone, Copy, Debug)]
enum SectionFilter {
    Option,
    Result,
    Iter,
    Collector,
}

impl SectionFilter {
    fn parse(value: &str) -> Result<Self, String> {
        let normalized = value.to_ascii_lowercase();
        match normalized.as_str() {
            "option" | "options" => Ok(Self::Option),
            "result" | "results" => Ok(Self::Result),
            "iter" | "iters" | "iterator" | "iteration" => Ok(Self::Iter),
            "collector" | "collectors" => Ok(Self::Collector),
            other => Err(format!(
                "{other}（許可されている値: Option, Result, Iter, Collector）"
            )),
        }
    }

    fn matches(&self, module: &str) -> bool {
        let module_lower = module.to_ascii_lowercase();
        self.modules()
            .iter()
            .any(|candidate| module_lower == candidate.to_ascii_lowercase())
    }

    fn modules(&self) -> &'static [&'static str] {
        match self {
            SectionFilter::Option => &["Option"],
            SectionFilter::Result => &["Result"],
            SectionFilter::Iter => &["Iter", "Collector"],
            SectionFilter::Collector => &["Collector"],
        }
    }

    fn label(&self) -> &'static str {
        match self {
            SectionFilter::Option => "Option",
            SectionFilter::Result => "Result",
            SectionFilter::Iter => "Iter (Iter + Collector)",
            SectionFilter::Collector => "Collector",
        }
    }
}
