//! Updates selection arguments only.
use super::super::super::{fail, take_value};
use super::SelectionArguments;
pub(super) fn parse(parsed: &mut SelectionArguments, args: &[String], index: &mut usize) {
    let SelectionArguments {
        filter,
        exact_id,
        failed_only,
        tags,
        allow_empty,
        include_ignored,
        shuffle,
        seed,
        shard,
        ..
    } = parsed;
    match args[*index].as_str() {
        "--id" => {
            let value = take_value(args, index, "--id").unwrap_or_else(|error| fail(error));
            if exact_id.replace(value).is_some() {
                fail("test.selection.ambiguous: --id may only be specified once".into());
            }
        }
        "--failed" => *failed_only = true,
        "--tag" => tags.push(take_value(args, index, "--tag").unwrap_or_else(|error| fail(error))),
        "--allow-empty" => *allow_empty = true,
        "--ignored" => *include_ignored = true,
        "--shuffle" => *shuffle = true,
        "--seed" => {
            *seed = take_value(args, index, "--seed")
                .unwrap_or_else(|error| fail(error))
                .parse()
                .unwrap_or_else(|_| fail("test.schedule.invalid_seed".into()));
        }
        "--shard" => {
            let value = take_value(args, index, "--shard").unwrap_or_else(|error| fail(error));
            let (index_value, total_value) = value
                .split_once('/')
                .unwrap_or_else(|| fail("test.selection.invalid_shard".into()));
            let index_value = index_value
                .parse::<u32>()
                .unwrap_or_else(|_| fail("test.selection.invalid_shard".into()));
            let total_value = total_value
                .parse::<u32>()
                .unwrap_or_else(|_| fail("test.selection.invalid_shard".into()));
            if total_value == 0 || index_value >= total_value {
                fail("test.selection.invalid_shard".into());
            }
            *shard = Some((index_value, total_value));
        }
        "--filter" => {
            *filter = Some(take_value(args, index, "--filter").unwrap_or_else(|error| fail(error)))
        }
        _ => unreachable!("coordinator selects the argument owner"),
    }
}
