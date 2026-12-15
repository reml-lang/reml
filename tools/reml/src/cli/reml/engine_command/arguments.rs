//! Preserves the order of inspect action, options and help, and contract version validation.
use super::super::{fail, take_value};

pub(super) fn parse(args: &[String]) -> Option<u8> {
    if args.first().map(String::as_str) != Some("inspect") {
        fail("engine command requires `inspect`".into());
    }
    let mut index = 1;
    let mut contract_version = 2_u8;
    while index < args.len() {
        match args[index].as_str() {
            "--output" => {
                let value =
                    take_value(args, &mut index, "--output").unwrap_or_else(|error| fail(error));
                if value != "json" {
                    fail(format!("unsupported engine inspect output: {value}"));
                }
            }
            "--contract-version" => {
                let value = take_value(args, &mut index, "--contract-version")
                    .unwrap_or_else(|error| fail(error));
                contract_version = match value.as_str() {
                    "1" => 1,
                    "2" => 2,
                    _ => fail(format!(
                        "unsupported engine inspect contract version: {value}"
                    )),
                };
            }
            "--help" | "-h" => {
                println!("usage: reml engine inspect --output json [--contract-version 1|2]");
                return None;
            }
            value => fail(format!("unknown engine inspect option: {value}")),
        }
        index += 1;
    }
    Some(contract_version)
}
