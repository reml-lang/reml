//! Parse-driver options and state, independent of input files, I/O, and type-checking settings.
use super::configuration_values::{parse_left_recursion_strategy, parse_on_off};
use reml_runtime::run_config::LeftRecursionStrategy;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct ParseDriverOptions {
    pub(super) enabled: bool,
    pub(super) label: Option<String>,
    pub(super) profile_output: Option<PathBuf>,
    pub(super) left_recursion: Option<LeftRecursionStrategy>,
    pub(super) packrat: Option<bool>,
    pub(super) left_recursion_parser: bool,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    options: &mut ParseDriverOptions,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--parse-driver" => options.enabled = true,
        "--parse-driver-label" => {
            options.label = Some(
                args.next()
                    .ok_or("--parse-driver-label は値を伴う必要があります")?,
            )
        }
        "--parse-driver-profile-output" => {
            let path = args
                .next()
                .ok_or("--parse-driver-profile-output は出力パスを伴う必要があります")?;
            options.profile_output = Some(PathBuf::from(path));
        }
        "--parse-driver-left-recursion" => {
            let value = args
                .next()
                .ok_or("--parse-driver-left-recursion は値を伴う必要があります")?;
            options.left_recursion = Some(parse_left_recursion_strategy(&value)?);
        }
        "--parse-driver-packrat" => {
            let value = args
                .next()
                .ok_or("--parse-driver-packrat は on/off の値を伴う必要があります")?;
            options.packrat = Some(parse_on_off(&value)?);
        }
        "--parse-driver-left-recursion-parser" => {
            options.left_recursion_parser = true;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
