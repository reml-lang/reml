//! Tests time route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn time_operations_use_generated_routes_without_compatibility_fallback() {
    for path in [
        "std.time.format",
        "std.time.parse",
        "std.time.convert_timezone",
    ] {
        assert_eq!(
            unsupported_time_api(StdApiId::from_canonical_path(path)),
            None
        );
    }
    for path in [
        "std.time.now",
        "std.time.duration.from_seconds",
        "std.time.timezone",
        "user.time.format",
    ] {
        assert_eq!(
            unsupported_time_api(StdApiId::from_canonical_path(path)),
            None
        );
    }
}
