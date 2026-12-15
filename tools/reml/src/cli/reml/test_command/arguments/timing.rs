//! Updates timing arguments only.
use super::super::super::{fail, take_value};
use super::TimingArguments;
pub(super) fn parse(parsed: &mut TimingArguments, args: &[String], index: &mut usize) {
    let TimingArguments {
        retry,
        suite_timeout_ms,
        infrastructure_timeout_ms,
        cleanup_timeout_ms,
        ..
    } = parsed;
    match args[*index].as_str() {
        "--retry" => {
            *retry = take_value(args, index, "--retry")
                .unwrap_or_else(|error| fail(error))
                .parse::<u32>()
                .ok()
                .filter(|value| *value <= reml_contracts::testing::MAX_TEST_RETRIES)
                .unwrap_or_else(|| fail("test.retry.invalid".into()));
        }
        "--suite-timeout-ms" => {
            *suite_timeout_ms = Some(
                take_value(args, index, "--suite-timeout-ms")
                    .unwrap_or_else(|error| fail(error))
                    .parse::<u64>()
                    .ok()
                    .filter(|value| *value > 0)
                    .unwrap_or_else(|| fail("test.execution.invalid_suite_timeout".into())),
            );
        }
        "--infrastructure-timeout-ms" => {
            *infrastructure_timeout_ms = take_value(args, index, "--infrastructure-timeout-ms")
                .unwrap_or_else(|error| fail(error))
                .parse::<u64>()
                .ok()
                .filter(|value| *value > 0)
                .unwrap_or_else(|| fail("test.execution.invalid_infrastructure_timeout".into()));
        }
        "--cleanup-timeout-ms" => {
            *cleanup_timeout_ms = take_value(args, index, "--cleanup-timeout-ms")
                .unwrap_or_else(|error| fail(error))
                .parse::<u64>()
                .ok()
                .filter(|value| *value > 0)
                .unwrap_or_else(|| fail("test.execution.invalid_cleanup_timeout".into()));
        }
        _ => unreachable!("coordinator selects the argument owner"),
    }
}
