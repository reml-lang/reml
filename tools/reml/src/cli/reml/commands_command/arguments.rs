//! Require inspect before option parsing; preserve first help and unknown-option order.
use super::super::{parse_common_option, CliGlobalOptions};

pub(super) fn parse(args: &[String]) -> Option<CliGlobalOptions> {
    if args.first().map(String::as_str) != Some("inspect") {
        eprintln!("cli.command.usage_invalid: commands requires `inspect`");
        std::process::exit(2);
    }
    let mut common = CliGlobalOptions::default();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => {
                println!(
                    "usage: reml commands inspect [--output human|json|ndjson] [COMMON OPTIONS]"
                );
                return None;
            }
            value if !parse_common_option(args, &mut index, &mut common) => {
                eprintln!("cli.option.unknown: {value}");
                std::process::exit(2);
            }
            _ => {}
        }
        index += 1;
    }
    Some(common)
}
