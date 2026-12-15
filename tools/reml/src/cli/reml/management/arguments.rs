//! One option mutates only its typed field; retain missing-value and locale semantics.
use super::super::take_value;
use reml_contracts::cli::{CliColorMode, CliGlobalOptions, CliOutputFormat, CliSummaryMode};

pub(super) fn parse_common_option(
    args: &[String],
    index: &mut usize,
    options: &mut CliGlobalOptions,
) -> bool {
    let option = args[*index].as_str();
    let parse_value = |index: &mut usize| {
        take_value(args, index, option).unwrap_or_else(|error| {
            eprintln!("cli.option.value_missing: {error}");
            std::process::exit(2);
        })
    };
    match option {
        "--output" => {
            let value = parse_value(index);
            options.output = CliOutputFormat::parse(&value).unwrap_or_else(|code| {
                eprintln!("{code}: expected human|json|ndjson|lsp");
                std::process::exit(2);
            });
        }
        "--color" => {
            let value = parse_value(index);
            options.color = CliColorMode::parse(&value).unwrap_or_else(|code| {
                eprintln!("{code}: expected auto|always|never");
                std::process::exit(2);
            });
        }
        "--summary" => {
            let value = parse_value(index);
            options.summary = CliSummaryMode::parse(&value).unwrap_or_else(|code| {
                eprintln!("{code}: expected auto|always|never");
                std::process::exit(2);
            });
        }
        "--locale" => {
            let value = parse_value(index);
            if !valid_locale_tag(&value) {
                eprintln!("cli.option.locale_invalid: {value}");
                std::process::exit(2);
            }
            options.locale = Some(value);
        }
        "--log-path" => options.log_path = Some(parse_value(index)),
        "--audit-log" => options.audit_log = Some(parse_value(index)),
        "--fail-on-warning" => options.fail_on_warning = true,
        _ => return false,
    }
    true
}

fn valid_locale_tag(value: &str) -> bool {
    !value.is_empty()
        && value
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}
