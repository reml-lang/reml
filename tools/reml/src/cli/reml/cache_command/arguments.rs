//! Borrows the cache action and parses its directory and two policy values in the existing default and rejection order.
use super::super::{fail, take_value};
use std::path::PathBuf;

pub(super) struct Arguments<'a> {
    pub action: &'a str,
    pub cache_directory: Option<PathBuf>,
    pub max_age_hours: u64,
    pub max_bytes: u64,
}

pub(super) fn parse(args: &[String]) -> Arguments<'_> {
    let action = args
        .first()
        .map(String::as_str)
        .unwrap_or_else(|| fail("cache action is required".into()));
    let mut cache_directory = None;
    let mut max_age_hours: u64 = 24 * 30;
    let mut max_bytes = 5 * 1024 * 1024 * 1024_u64;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--cache-dir" => {
                cache_directory = Some(PathBuf::from(
                    take_value(args, &mut index, "--cache-dir").unwrap_or_else(|error| fail(error)),
                ));
            }
            "--max-age-hours" => {
                max_age_hours = take_value(args, &mut index, "--max-age-hours")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --max-age-hours".into()));
            }
            "--max-bytes" => {
                max_bytes = take_value(args, &mut index, "--max-bytes")
                    .unwrap_or_else(|error| fail(error))
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --max-bytes".into()));
            }
            value => fail(format!("unknown cache option: {value}")),
        }
        index += 1;
    }
    Arguments {
        action,
        cache_directory,
        max_age_hours,
        max_bytes,
    }
}
