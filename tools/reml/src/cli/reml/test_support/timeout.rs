//! Pure checked unit conversion retains the original suffix/overflow precedence.
pub(in super::super) fn test_timeout_millis(value: &str) -> Option<u64> {
    if let Some(value) = value.strip_suffix("ms") {
        return value.parse().ok();
    }
    if let Some(value) = value.strip_suffix('s') {
        return value.parse::<u64>().ok()?.checked_mul(1_000);
    }
    value
        .strip_suffix('m')?
        .parse::<u64>()
        .ok()?
        .checked_mul(60_000)
}
