//! `float` だけを受け取る標準の数学関数。契約、型検査、MIR、ネイティブランタイムで同じ一覧と計算を使う。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Floor,
    Ceil,
    Round,
    Fract,
    Asin,
    Acos,
    Atan,
    Atan2,
    SinCos,
    Radians,
    Degrees,
    Lerp,
}

/// 結果の形。`Pair` は二要素のタプルになる。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output {
    Single(f64),
    Pair(f64, f64),
}

impl Operation {
    pub const ALL: [Self; 12] = [
        Self::Floor,
        Self::Ceil,
        Self::Round,
        Self::Fract,
        Self::Asin,
        Self::Acos,
        Self::Atan,
        Self::Atan2,
        Self::SinCos,
        Self::Radians,
        Self::Degrees,
        Self::Lerp,
    ];

    pub fn path(self) -> &'static str {
        match self {
            Self::Floor => "std.math.floor",
            Self::Ceil => "std.math.ceil",
            Self::Round => "std.math.round",
            Self::Fract => "std.math.fract",
            Self::Asin => "std.math.asin",
            Self::Acos => "std.math.acos",
            Self::Atan => "std.math.atan",
            Self::Atan2 => "std.math.atan2",
            Self::SinCos => "std.math.sin_cos",
            Self::Radians => "std.math.radians",
            Self::Degrees => "std.math.degrees",
            Self::Lerp => "std.math.lerp",
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|operation| operation.path() == path)
    }

    pub fn labels(self) -> &'static [Option<&'static str>] {
        match self {
            Self::Atan2 => &[Some("y"), Some("x")],
            Self::SinCos => &[Some("angle")],
            Self::Lerp => &[Some("start"), Some("end"), Some("t")],
            _ => &[Some("value")],
        }
    }

    /// 引数の数が合わなければ `None` を返す。
    pub fn evaluate(self, args: &[f64]) -> Option<Output> {
        Some(Output::Single(match (self, args) {
            (Self::Floor, &[value]) => value.floor(),
            (Self::Ceil, &[value]) => value.ceil(),
            (Self::Round, &[value]) => value.round(),
            (Self::Fract, &[value]) => fract(value),
            (Self::Asin, &[value]) => value.asin(),
            (Self::Acos, &[value]) => value.acos(),
            (Self::Atan, &[value]) => value.atan(),
            (Self::Atan2, &[y, x]) => y.atan2(x),
            (Self::SinCos, &[angle]) => {
                return Some(Output::Pair(super::sin(angle), super::cos(angle)))
            }
            (Self::Radians, &[value]) => value.to_radians(),
            (Self::Degrees, &[value]) => value.to_degrees(),
            (Self::Lerp, &[start, end, t]) => lerp(start, end, t),
            _ => return None,
        }))
    }
}

/// `value - floor(value)`。0に近い負の値で引き算が1に丸まるときは、1より小さい最大の値にする。
fn fract(value: f64) -> f64 {
    let fraction = value - value.floor();
    if fraction == 1.0 {
        1.0 - f64::EPSILON / 2.0
    } else {
        fraction
    }
}

/// `t` が0と1のとき、有限の `start` と `end` をそのまま返す式を使う。
fn lerp(start: f64, end: f64, t: f64) -> f64 {
    start * (1.0 - t) + end * t
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn single(operation: Operation, args: &[f64]) -> f64 {
        match operation.evaluate(args) {
            Some(Output::Single(value)) => value,
            other => panic!("{operation:?}: {other:?}"),
        }
    }

    #[test]
    fn every_operation_accepts_exactly_its_labelled_arguments() {
        for operation in Operation::ALL {
            let count = operation.labels().len();
            assert_eq!(Operation::from_path(operation.path()), Some(operation));
            for given in 0..=4 {
                let result = operation.evaluate(&vec![0.5; given]);
                assert_eq!(result.is_some(), given == count, "{operation:?} {given}");
            }
        }
    }

    #[test]
    fn rounding_keeps_the_sign_of_zero_and_moves_halves_away_from_zero() {
        use Operation::*;
        for (value, floor, ceil, round) in [
            (2.5, 2.0, 3.0, 3.0),
            (-2.5, -3.0, -2.0, -3.0),
            (0.49999999999999994, 0.0, 1.0, 0.0),
            (-0.25, -1.0, -0.0, -0.0),
            (-0.0, -0.0, -0.0, -0.0),
            (
                4503599627370497.0,
                4503599627370497.0,
                4503599627370497.0,
                4503599627370497.0,
            ),
            (f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::INFINITY),
        ] {
            for (operation, expected) in [(Floor, floor), (Ceil, ceil), (Round, round)] {
                let actual = single(operation, &[value]);
                assert_eq!(
                    actual.to_bits(),
                    f64::to_bits(expected),
                    "{operation:?} {value}"
                );
            }
        }
    }

    #[test]
    fn a_fraction_stays_at_or_above_zero_and_below_one() {
        for (value, expected) in [(2.75, 0.75), (-2.75, 0.25), (-0.0, 0.0), (3.0, 0.0)] {
            let actual = single(Operation::Fract, &[value]);
            assert_eq!(actual.to_bits(), f64::to_bits(expected), "{value}");
        }
        assert!(single(Operation::Fract, &[-1e-300]) < 1.0);
        assert!(single(Operation::Fract, &[f64::INFINITY]).is_nan());
    }

    #[test]
    fn inverse_functions_report_quadrants_and_leave_their_domain_as_nan() {
        use Operation::*;
        assert!(single(Asin, &[2.0]).is_nan());
        assert!(single(Acos, &[-1.5]).is_nan());
        assert_eq!(single(Asin, &[1.0]), FRAC_PI_2);
        assert_eq!(single(Acos, &[-1.0]), PI);
        assert_eq!(single(Atan, &[f64::NEG_INFINITY]), -FRAC_PI_2);
        for (y, x, expected) in [
            (0.0, 1.0, 0.0),
            (0.0, -1.0, PI),
            (-0.0, -1.0, -PI),
            (1.0, 0.0, FRAC_PI_2),
            (-1.0, 0.0, -FRAC_PI_2),
            (0.0, 0.0, 0.0),
        ] {
            assert_eq!(single(Atan2, &[y, x]), expected, "{y} {x}");
        }
    }

    #[test]
    fn interpolation_returns_both_ends_exactly_and_extrapolates() {
        for (start, end) in [(0.1, 0.7), (1e16, 1.0), (-3.0, 1e-9), (-1e308, 1e308)] {
            assert_eq!(single(Operation::Lerp, &[start, end, 0.0]), start);
            assert_eq!(single(Operation::Lerp, &[start, end, 1.0]), end);
        }
        assert_eq!(single(Operation::Lerp, &[1.0, 3.0, 2.0]), 5.0);
        assert_eq!(single(Operation::Lerp, &[1.0, 3.0, -1.0]), -1.0);
    }

    #[test]
    fn angle_helpers_agree_with_the_existing_functions() {
        assert_eq!(single(Operation::Radians, &[180.0]), PI);
        assert_eq!(single(Operation::Degrees, &[PI]), 180.0);
        assert_eq!(
            Operation::SinCos.evaluate(&[0.7]),
            Some(Output::Pair(0.7_f64.sin(), 0.7_f64.cos()))
        );
    }
}
