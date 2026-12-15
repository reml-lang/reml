//! Handles format-document arguments, stdin and file input, reporting, and checks in the public entry point's order.
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::{env, fs, io};

pub fn try_run_format_command(
    validate_public_cli_protocol: impl FnOnce() -> Result<(), Box<dyn std::error::Error>>,
) -> Result<bool, Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("--format-document") {
        return Ok(false);
    }
    validate_public_cli_protocol()?;
    run(&args[1..])?;
    Ok(true)
}

/// 整形専用のコマンドからも同じ入力、整形器、終了条件を使う。
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut check = false;
    let mut stdin = false;
    let mut report_json = false;
    let mut canonical_profile = false;
    let mut paths = Vec::new();
    let mut index = 0usize;
    if parse_arguments(
        args,
        &mut index,
        &mut check,
        &mut stdin,
        &mut report_json,
        &mut canonical_profile,
        &mut paths,
    )? {
        return Ok(());
    }
    if stdin && !paths.is_empty() || !stdin && paths.is_empty() {
        return Err("fmt.input.invalid: specify --stdin or at least one path".into());
    }
    if stdin {
        format_stdin(check, report_json, canonical_profile)?;
        return Ok(());
    }
    format_files(paths, check, report_json, canonical_profile)
}

fn parse_arguments(
    args: &[String],
    index: &mut usize,
    check: &mut bool,
    stdin: &mut bool,
    report_json: &mut bool,
    canonical_profile: &mut bool,
    paths: &mut Vec<PathBuf>,
) -> Result<bool, Box<dyn std::error::Error>> {
    while *index < args.len() {
        match args[*index].as_str() {
            "--check" => *check = true,
            "--stdin" => *stdin = true,
            "--report" => {
                *index += 1;
                if args.get(*index).map(String::as_str) != Some("json") {
                    return Err("fmt.report.invalid: expected --report json".into());
                }
                *report_json = true;
            }
            "--profile" => {
                *index += 1;
                if args.get(*index).map(String::as_str) != Some("canonical") {
                    return Err("fmt.profile.invalid: expected --profile canonical".into());
                }
                *canonical_profile = true;
            }
            "--help" | "-h" => {
                println!(
                    "usage: reml fmt [--check] [--profile canonical] [--report json] [--stdin|PATH ...]"
                );
                return Ok(true);
            }
            value if value.starts_with('-') => {
                return Err(format!("cli.option.unknown: {value}").into())
            }
            value => paths.push(PathBuf::from(value)),
        }
        *index += 1;
    }
    Ok(false)
}

fn format_stdin(
    check: bool,
    report_json: bool,
    canonical_profile: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if report_json {
        return Err("fmt.report.stdin_conflict: JSON report requires file input".into());
    }
    let mut source = String::new();
    io::stdin().read_to_string(&mut source)?;
    let outcome = super::format_document(&source);
    if check && (outcome.formatted != source || canonical_profile && !outcome.semantic_preserved) {
        eprintln!("fmt.check.failed: stdin is not proven canonical");
        std::process::exit(1);
    }
    if !check {
        print!("{}", outcome.formatted);
    }
    Ok(())
}

fn format_files(
    paths: Vec<PathBuf>,
    check: bool,
    report_json: bool,
    canonical_profile: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut changed = Vec::new();
    let mut canonical_failures = Vec::new();
    let mut reports = Vec::new();
    format_paths(
        paths,
        check,
        canonical_profile,
        &mut changed,
        &mut canonical_failures,
        &mut reports,
    )?;
    if report_json {
        emit_report(&reports)?;
    }
    if check && !changed.is_empty() {
        for path in changed {
            eprintln!("fmt.check.failed: {} requires formatting", path.display());
        }
        std::process::exit(1);
    }
    if check && !canonical_failures.is_empty() {
        for path in canonical_failures {
            eprintln!(
                "fmt.check.failed: {} cannot be proven canonical",
                path.display()
            );
        }
        std::process::exit(1);
    }
    Ok(())
}

fn format_paths(
    paths: Vec<PathBuf>,
    check: bool,
    canonical_profile: bool,
    changed: &mut Vec<PathBuf>,
    canonical_failures: &mut Vec<PathBuf>,
    reports: &mut Vec<Value>,
) -> Result<(), Box<dyn std::error::Error>> {
    for path in paths {
        let source = fs::read_to_string(&path)?;
        let outcome = super::format_document(&source);
        let is_changed = outcome.formatted != source;
        if canonical_profile && !outcome.semantic_preserved {
            canonical_failures.push(path.clone());
        }
        reports.push(json!({
            "path": path.display().to_string(),
            "changed": is_changed,
            "mode": outcome.plan.mode,
            "semantic_preserved": outcome.semantic_preserved,
            "source_sha256": outcome.plan.source_sha256.clone(),
            "edit_count": outcome.plan.edits.len(),
            "static_import_migration": super::static_import_migration_report(&source),
        }));
        if is_changed {
            changed.push(path.clone());
            if !check {
                fs::write(&path, outcome.formatted)?;
            }
        }
    }
    Ok(())
}

fn emit_report(reports: &[Value]) -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "{}",
        serde_json::to_string(&json!({
            "schema_version": super::FORMATTER_VERSION,
            "profile_id": super::canonical_profile().profile().profile_id,
            "profile_version": super::canonical_profile().profile().version,
            "files": reports,
        }))?
    );
    Ok(())
}
