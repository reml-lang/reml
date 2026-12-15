#![cfg(feature = "numeric")]

use reml_runtime::numeric::{truncate_to, z_score};

#[test]
fn truncate_to_preserves_digit_boundaries_and_nonfinite_values() {
    assert_eq!(truncate_to(12.349_f64, 2), 12.34);
    assert_eq!(truncate_to(-12.349_f64, 2), -12.34);
    assert_eq!(truncate_to(12.349_f64, 0), 12.0);
    assert!(truncate_to(f64::NAN, u8::MAX).is_nan());
    assert_eq!(truncate_to(f64::INFINITY, u8::MAX), f64::INFINITY);
    assert!(truncate_to(-0.0_f64, 3).is_sign_negative());
}

#[test]
fn truncate_to_public_abi_clamps_digits_to_zero_through_255() {
    assert_eq!(
        reml_runtime::std_u002Emath_u002Etruncate_to(12.349, -1),
        12.0
    );
    assert_eq!(
        reml_runtime::std_u002Emath_u002Etruncate_to(12.349, 256),
        truncate_to(12.349_f64, u8::MAX)
    );
}

#[test]
fn z_score_requires_finite_positive_standard_deviation() {
    assert_eq!(z_score(50.0, 40.0, 5.0), Some(2.0));
    for result in [
        z_score(1.0, 0.0, 0.0),
        z_score(1.0, 0.0, -0.0),
        z_score(1.0, 0.0, -1.0),
        z_score(1.0, 0.0, f64::INFINITY),
        z_score(f64::INFINITY, 0.0, 1.0),
        z_score(1.0, f64::NAN, 1.0),
        z_score(f64::MAX, -f64::MAX, 1.0),
    ] {
        assert_eq!(result, None);
    }
}
