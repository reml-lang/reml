//! Parses three common values, two login values, and three index values in the existing default, option, and help order.
use super::super::{fail, take_value};
use std::path::PathBuf;

pub(super) struct IndexOptions {
    pub registry: Option<String>,
    pub config: Option<PathBuf>,
    pub cache: Option<PathBuf>,
    pub network_capability: bool,
    pub license_trust: Option<PathBuf>,
}
pub(super) struct Arguments<'a> {
    pub action: &'a str,
    pub token: Option<String>,
    pub audit_log: Option<PathBuf>,
    pub index: IndexOptions,
}

pub(super) fn parse(args: &[String]) -> Arguments<'_> {
    let Some(action) = args.first().map(String::as_str) else {
        fail("registry.action.missing".into());
    };
    let mut alias = None;
    let mut token = None;
    let mut registry = None;
    let mut config = None;
    let mut cache = None;
    let mut audit_log = None;
    let mut network_capability = false;
    let mut license_trust = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--token" => {
                token = Some(
                    take_value(args, &mut index, "--token").unwrap_or_else(|error| fail(error)),
                )
            }
            "--registry" => {
                registry = Some(
                    take_value(args, &mut index, "--registry").unwrap_or_else(|error| fail(error)),
                )
            }
            "--cache" => {
                cache = Some(PathBuf::from(
                    take_value(args, &mut index, "--cache").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--config" => {
                config = Some(PathBuf::from(
                    take_value(args, &mut index, "--config").unwrap_or_else(|error| fail(error)),
                ));
            }
            "--audit-log" => {
                audit_log = Some(PathBuf::from(
                    take_value(args, &mut index, "--audit-log").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--network-capability" => network_capability = true,
            "--license-trust" if action == "sync-license-policy" => {
                license_trust = Some(PathBuf::from(
                    take_value(args, &mut index, "--license-trust")
                        .unwrap_or_else(|error| fail(error)),
                ));
            }
            "--help" | "-h" => {
                println!("usage: reml registry login|list|search|sync|sync-license-policy|init|inspect|propose-transfer|accept-transfer|fetch|update-release|mutation-result [OPTIONS]");
                std::process::exit(0);
            }
            value if value.starts_with('-') => fail(format!("registry.option.unknown: {value}")),
            value if alias.is_none() => alias = Some(value.to_string()),
            value => fail(format!("registry.argument.unexpected: {value}")),
        }
        index += 1;
    }
    Arguments {
        action,
        token,
        audit_log,
        index: IndexOptions {
            registry,
            config,
            cache,
            network_capability,
            license_trust,
        },
    }
}
