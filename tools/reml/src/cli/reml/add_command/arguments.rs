//! Parses the three dependency values, dry-run flag, and output format in the existing default, help, and rejection order.
use super::super::{fail, take_value};
use reml_runtime_core::package_resolution::Policy;
use std::path::PathBuf;

pub(super) struct DependencyOptions {
    pub package_spec: Option<String>,
    pub project: Option<PathBuf>,
    pub offline_index: Option<PathBuf>,
}
pub(super) struct Arguments {
    pub dependency: DependencyOptions,
    pub replace: Option<String>,
    pub dry_run: bool,
    pub output: &'static str,
    pub audit_log: Option<PathBuf>,
    pub timings: bool,
    pub expected_lock_sha256: Option<String>,
    pub policy: Policy,
}

pub(super) fn parse(args: &[String], command: &str) -> Arguments {
    let mut package_spec = None;
    let mut project = None;
    let mut offline_index = None;
    let mut dry_run = false;
    let mut replace = None;
    let mut output = "human";
    let mut audit_log = None;
    let mut timings = false;
    let mut expected_lock_sha256 = None;
    let mut policy = Policy::default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--project" => {
                project = Some(PathBuf::from(
                    take_value(args, &mut index, "--project").unwrap_or_else(|error| fail(error)),
                ));
            }
            "--offline-index" => {
                offline_index = Some(PathBuf::from(
                    take_value(args, &mut index, "--offline-index")
                        .unwrap_or_else(|error| fail(error)),
                ));
            }
            "--dry-run" => dry_run = true,
            "--timings" => timings = true,
            "--expected-lock-sha256" if command == "update" => {
                let digest = take_value(args, &mut index, "--expected-lock-sha256")
                    .unwrap_or_else(|error| fail(error));
                if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    fail("manifest.lock.expected_sha256_invalid".into());
                }
                expected_lock_sha256 = Some(digest.to_ascii_lowercase());
            }
            "--audit-log" => {
                audit_log = Some(PathBuf::from(
                    take_value(args, &mut index, "--audit-log").unwrap_or_else(|error| fail(error)),
                ));
            }
            "--replace" if command == "add" => {
                replace = Some(
                    take_value(args, &mut index, "--replace").unwrap_or_else(|error| fail(error)),
                )
            }
            "--allow-prerelease" => policy.allow_prerelease = true,
            "--allow-downgrade" => policy.allow_downgrade = true,
            "--max-candidates" => {
                policy.max_candidates = count(args, &mut index, "--max-candidates")
            }
            "--max-backtracks" => {
                policy.max_backtracks = count(args, &mut index, "--max-backtracks")
            }
            "--output" => {
                let value =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                output = match value.as_str() {
                    "human" => "human",
                    "json" => "json",
                    _ => fail(format!("{command}.output.unsupported")),
                };
            }
            "--help" | "-h" => {
                let replacement = if command == "add" {
                    " [--replace OLD]"
                } else {
                    " [--expected-lock-sha256 SHA256]"
                };
                println!("usage: reml {command} PACKAGE[@REQUIREMENT] --offline-index PATH [--project PATH]{replacement} [--dry-run] [--allow-prerelease] [--allow-downgrade] [--max-candidates N] [--max-backtracks N] [--audit-log PATH] [--timings] [--output human|json]");
                if command == "add" {
                    println!("       reml add --suggest [検索語] --offline-index PATH [--capability ID] [--output human|json]");
                }
                std::process::exit(0);
            }
            value if value.starts_with('-') => fail(format!("{command}.option.unknown: {value}")),
            value if package_spec.is_none() => package_spec = Some(value.to_string()),
            value => fail(format!("{command}.argument.unexpected: {value}")),
        }
        index += 1;
    }
    Arguments {
        dependency: DependencyOptions {
            package_spec,
            project,
            offline_index,
        },
        replace,
        dry_run,
        output,
        audit_log,
        timings,
        expected_lock_sha256,
        policy,
    }
}

fn count(args: &[String], index: &mut usize, flag: &str) -> usize {
    take_value(args, index, flag)
        .unwrap_or_else(|error| fail(error))
        .parse()
        .unwrap_or_else(|_| fail(format!("resolver.limit.invalid: {flag}")))
}
