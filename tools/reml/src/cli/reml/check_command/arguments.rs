//! Remove report options in original order; the last owned report value wins.
use super::super::{fail, take_value};

pub(super) fn parse(args: &[String]) -> (Vec<String>, Option<String>) {
    let mut forwarded = Vec::new();
    let mut report = None;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--report" {
            report =
                Some(take_value(args, &mut index, "--report").unwrap_or_else(|error| fail(error)));
        } else {
            forwarded.push(args[index].clone());
        }
        index += 1;
    }
    (forwarded, report)
}
