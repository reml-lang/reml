//! Parses four common, three install, and three cache values while preserving default, option, and help order.
use super::super::{fail, take_value};
use std::path::PathBuf;

pub(super) struct InstallOptions {
    pub manifest_source: Option<String>,
    pub public_key: Option<String>,
    pub allowed_capabilities: Vec<String>,
}

pub(super) struct CacheOptions {
    pub cache_root: Option<PathBuf>,
    pub keep_latest: usize,
    pub audit_log: Option<PathBuf>,
}

pub(super) struct Arguments<'a> {
    pub action: &'a str,
    pub value: Option<String>,
    pub home: Option<PathBuf>,
    pub output: &'static str,
    pub install: InstallOptions,
    pub cache: CacheOptions,
}

pub(super) fn parse(args: &[String]) -> Arguments<'_> {
    let Some(action) = args.first().map(String::as_str) else {
        fail("toolchain.action.missing".into());
    };
    if matches!(action, "--help" | "-h") {
        println!("usage: reml toolchain list|install|update|verify|prune [OPTIONS]");
        std::process::exit(0);
    }
    let mut value = None;
    let mut manifest_source = None;
    let mut public_key = None;
    let mut home = std::env::var_os("REML_TOOLCHAIN_HOME").map(PathBuf::from);
    let mut cache_root = None;
    let mut keep_latest = 1_usize;
    let mut allowed_capabilities = Vec::new();
    let mut audit_log = None;
    let mut output = "human";
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--manifest" => {
                manifest_source = Some(
                    take_value(args, &mut index, "--manifest").unwrap_or_else(|error| fail(error)),
                )
            }
            "--public-key" => {
                public_key = Some(
                    take_value(args, &mut index, "--public-key")
                        .unwrap_or_else(|error| fail(error)),
                )
            }
            "--home" => {
                home = Some(PathBuf::from(
                    take_value(args, &mut index, "--home").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--cache-root" => {
                cache_root = Some(PathBuf::from(
                    take_value(args, &mut index, "--cache-root")
                        .unwrap_or_else(|error| fail(error)),
                ))
            }
            "--keep-latest" => {
                keep_latest = take_value(args, &mut index, "--keep-latest")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("toolchain.keep_latest.invalid".into()))
            }
            "--allow-capability" => allowed_capabilities.push(
                take_value(args, &mut index, "--allow-capability")
                    .unwrap_or_else(|error| fail(error)),
            ),
            "--audit-log" => {
                audit_log = Some(PathBuf::from(
                    take_value(args, &mut index, "--audit-log").unwrap_or_else(|error| fail(error)),
                ))
            }
            "--output" => {
                let selected =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                output = match selected.as_str() {
                    "human" => "human",
                    "json" => "json",
                    _ => fail("toolchain.output.unsupported".into()),
                }
            }
            "--help" | "-h" => {
                println!(
                    "usage: reml toolchain {action} [PROFILE] [--home PATH] [--output human|json]"
                );
                std::process::exit(0);
            }
            option if option.starts_with('-') => {
                fail(format!("toolchain.option.unknown: {option}"))
            }
            item if value.is_none() => value = Some(item.to_string()),
            item => fail(format!("toolchain.argument.unexpected: {item}")),
        }
        index += 1;
    }
    Arguments {
        action,
        value,
        home,
        output,
        install: InstallOptions {
            manifest_source,
            public_key,
            allowed_capabilities,
        },
        cache: CacheOptions {
            cache_root,
            keep_latest,
            audit_log,
        },
    }
}
