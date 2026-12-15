//! Tests when left recursion is accepted or rejected, and verifies depth is restored between calls.
use super::*;
use reml_runtime::parse::combinator::LEFT_RECURSION_MESSAGE;
use reml_runtime::run_config::LeftRecursionStrategy;
#[test]
fn left_recursion_depth_is_restored_after_each_parse() {
    for strategy in [LeftRecursionStrategy::Off, LeftRecursionStrategy::On] {
        let parser = build_left_recursion_guard_parser();
        let config = reml_runtime::run_config::RunConfig {
            left_recursion: strategy,
            ..Default::default()
        };
        for _ in 0..2 {
            let result = runtime_parse::run(&parser, "1+2", &config);
            if strategy == LeftRecursionStrategy::Off {
                assert!(result.value.is_none());
                assert_eq!(result.diagnostics[0].message, LEFT_RECURSION_MESSAGE);
            } else {
                assert_eq!(result.value, Some(1));
                assert!(result.diagnostics.is_empty());
            }
        }
    }
}
