//! `Task.retry` が次の試行まで待つ時間。
use std::time::Duration;

/// 失敗のたびに `step` ずつ長くする。
pub fn linear(step: Duration, failures: u32) -> Duration {
    step.saturating_mul(failures)
}

/// `base` から始め、失敗のたびに2倍にする。`max` を超えない。
pub fn exponential(base: Duration, max: Duration, failures: u32) -> Duration {
    let factor = 1_u32.checked_shl(failures.saturating_sub(1));
    factor
        .and_then(|factor| base.checked_mul(factor))
        .unwrap_or(if base.is_zero() { base } else { max })
        .min(max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_grow_with_failures_and_stay_in_range() {
        let millis = Duration::from_millis;
        let steps = |delay: &dyn Fn(u32) -> Duration| [1, 2, 3, 4, 33, u32::MAX].map(delay);
        assert_eq!(
            steps(&|n| linear(millis(5), n))[..4],
            [5, 10, 15, 20].map(millis)
        );
        assert_eq!(linear(Duration::MAX, 2), Duration::MAX);
        assert_eq!(
            steps(&|n| exponential(millis(5), millis(18), n)),
            [5, 10, 18, 18, 18, 18].map(millis)
        );
        assert_eq!(
            steps(&|n| exponential(Duration::ZERO, millis(9), n)),
            [Duration::ZERO; 6]
        );
        assert_eq!(exponential(Duration::MAX, Duration::MAX, 5), Duration::MAX);
    }
}
