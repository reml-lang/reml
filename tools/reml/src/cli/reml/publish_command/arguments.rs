//! Parses the three plan values, three transport values, two storage values, dry-run, and output format.
use super::super::{fail, take_value};
use reml_execution::registry::discovery::CompatibilityLevel;
use std::path::PathBuf;

pub(super) struct PlanOptions {
    pub project: Option<PathBuf>,
    pub metadata: Option<PathBuf>,
    pub signing_key: Option<String>,
    pub compatibility: Option<CompatibilityLevel>,
}
pub(super) struct TransportOptions {
    pub registry: Option<String>,
    pub registry_config: Option<PathBuf>,
    pub registry_dir: Option<PathBuf>,
    pub token: Option<String>,
    pub network_capability: bool,
}
pub(super) struct PersistenceOptions {
    pub receipt_path: Option<PathBuf>,
    pub audit_log: Option<PathBuf>,
}
pub(super) struct Arguments {
    pub plan: PlanOptions,
    pub transport: TransportOptions,
    pub persistence: PersistenceOptions,
    pub dry_run: bool,
    pub output: &'static str,
    pub license: LicenseOptions,
    pub release: ReleaseOptions,
}

#[derive(Default)]
pub(super) struct ReleaseOptions {
    pub policy: Option<PathBuf>,
    pub evidence: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct LicenseOptions {
    pub saved_policy: Option<PathBuf>,
    pub trust: Option<PathBuf>,
    pub previous_check: Option<PathBuf>,
    pub check_registry: bool,
}

pub(super) fn parse(args: &[String]) -> Arguments {
    let mut project = None;
    let mut metadata = None;
    let mut signing_key = None;
    let mut compatibility = None;
    let mut registry = None;
    let mut registry_config = None;
    let mut registry_dir = None;
    let mut token = None;
    let mut receipt_path = None;
    let mut audit_log = None;
    let mut dry_run = false;
    let mut network_capability = false;
    let mut output = "human";
    let mut license = LicenseOptions::default();
    let mut release = ReleaseOptions::default();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--project" => {
                project = Some(PathBuf::from(
                    take_value(args, &mut index, "--project").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--metadata" => {
                metadata = Some(PathBuf::from(
                    take_value(args, &mut index, "--metadata").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--signing-key" => {
                signing_key = Some(
                    take_value(args, &mut index, "--signing-key")
                        .unwrap_or_else(|error| fail(error)),
                )
            }
            "--compatibility-level" => {
                let level = take_value(args, &mut index, "--compatibility-level")
                    .unwrap_or_else(|error| fail(error));
                compatibility =
                    Some(CompatibilityLevel::parse(&level).unwrap_or_else(|error| fail(error)));
            }
            "--registry" => {
                registry = Some(
                    take_value(args, &mut index, "--registry").unwrap_or_else(|error| fail(error)),
                )
            }
            "--registry-dir" => {
                registry_dir = Some(PathBuf::from(
                    take_value(args, &mut index, "--registry-dir")
                        .unwrap_or_else(|error| fail(error)),
                ))
            }
            "--registry-config" => {
                registry_config = Some(PathBuf::from(
                    take_value(args, &mut index, "--registry-config")
                        .unwrap_or_else(|error| fail(error)),
                ));
            }
            "--token" => {
                token = Some(
                    take_value(args, &mut index, "--token").unwrap_or_else(|error| fail(error)),
                )
            }
            "--receipt" => {
                receipt_path = Some(PathBuf::from(
                    take_value(args, &mut index, "--receipt").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--audit-log" => {
                audit_log = Some(PathBuf::from(
                    take_value(args, &mut index, "--audit-log").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--dry-run" => dry_run = true,
            "--network-capability" => network_capability = true,
            "--check-registry" => license.check_registry = true,
            "--release-policy" => {
                release.policy = Some(
                    take_value(args, &mut index, "--release-policy")
                        .unwrap_or_else(|error| fail(error))
                        .into(),
                );
            }
            "--release-evidence" => {
                release.evidence = Some(
                    take_value(args, &mut index, "--release-evidence")
                        .unwrap_or_else(|error| fail(error))
                        .into(),
                );
            }
            option @ ("--license-policy" | "--license-trust" | "--previous-license-check") => {
                let file = PathBuf::from(
                    take_value(args, &mut index, option).unwrap_or_else(|error| fail(error)),
                );
                match option {
                    "--license-policy" => license.saved_policy = Some(file),
                    "--license-trust" => license.trust = Some(file),
                    _ => license.previous_check = Some(file),
                }
            }
            "--output" => {
                let selected =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                output = match selected.as_str() {
                    "human" => "human",
                    "json" => "json",
                    _ => fail("publish.output.unsupported".into()),
                };
            }
            "--help" | "-h" => {
                println!("usage: reml publish --project PATH --metadata PATH --signing-key HEX [--compatibility-level Stable|Preview|Experimental] [--dry-run [--check-registry] | --registry-dir PATH --token TOKEN | --registry URL|ALIAS [--registry-config PATH] --network-capability --audit-log PATH] [--license-policy PATH --license-trust PATH] [--previous-license-check PATH] [--release-policy PATH --release-evidence PATH] [--receipt PATH]");
                std::process::exit(0);
            }
            value => fail(format!("publish.option.unknown: {value}")),
        }
        index += 1;
    }
    Arguments {
        plan: PlanOptions {
            project,
            metadata,
            signing_key,
            compatibility,
        },
        transport: TransportOptions {
            registry,
            registry_config,
            registry_dir,
            token,
            network_capability,
        },
        persistence: PersistenceOptions {
            receipt_path,
            audit_log,
        },
        dry_run,
        output,
        license,
        release,
    }
}
