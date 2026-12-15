//! 複素数の標準演算。MIR とネイティブランタイムで同じ計算を使う。

use reml_analysis_model::fixed_integer_semantics::ArithmeticError;

pub const TYPE_NAME: &str = "std.math.complex.Complex";

#[derive(Clone, Copy)]
pub enum Operation {
    New,
    FromPolar,
    Add,
    Sub,
    Mul,
    Conj,
    Abs,
    AbsSquared,
    IsFinite,
    CheckedDiv,
    ToString,
}

impl Operation {
    pub const ALL: [Self; 11] = [
        Self::New,
        Self::FromPolar,
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Conj,
        Self::Abs,
        Self::AbsSquared,
        Self::IsFinite,
        Self::CheckedDiv,
        Self::ToString,
    ];

    pub fn path(self) -> &'static str {
        match self {
            Self::New => "std.math.complex.new",
            Self::FromPolar => "std.math.complex.from_polar",
            Self::Add => "std.math.complex.add",
            Self::Sub => "std.math.complex.sub",
            Self::Mul => "std.math.complex.mul",
            Self::Conj => "std.math.complex.conj",
            Self::Abs => "std.math.complex.abs",
            Self::AbsSquared => "std.math.complex.abs_squared",
            Self::IsFinite => "std.math.complex.is_finite",
            Self::CheckedDiv => "std.math.complex.checked_div",
            Self::ToString => "std.math.complex.to_string",
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|operation| operation.path() == path)
    }

    pub fn labels(self) -> &'static [Option<&'static str>] {
        match self {
            Self::New => &[Some("re"), Some("im")],
            Self::FromPolar => &[Some("radius"), Some("angle")],
            Self::Add | Self::Sub | Self::Mul | Self::CheckedDiv => &[Some("left"), Some("right")],
            _ => &[Some("value")],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    pub fn from_polar(radius: f64, angle: f64) -> Self {
        Self::new(radius * super::cos(angle), radius * super::sin(angle))
    }

    pub fn plus(self, rhs: Self) -> Self {
        Self::new(self.re + rhs.re, self.im + rhs.im)
    }

    pub fn minus(self, rhs: Self) -> Self {
        Self::new(self.re - rhs.re, self.im - rhs.im)
    }

    pub fn times(self, rhs: Self) -> Self {
        Self::new(
            self.re * rhs.re - self.im * rhs.im,
            self.re * rhs.im + self.im * rhs.re,
        )
    }

    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    pub fn abs_squared(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, ArithmeticError> {
        if rhs.re == 0.0 && rhs.im == 0.0 {
            return Err(ArithmeticError::DivisionByZero);
        }
        if !self.is_finite() || !rhs.is_finite() {
            return Ok(Self::new(f64::NAN, f64::NAN));
        }

        let denominator = product_sum(rhs.re, rhs.re, rhs.im, rhs.im);
        let re = product_sum(self.re, rhs.re, self.im, rhs.im).divide_by(denominator);
        let im = product_sum(self.im, rhs.re, -self.re, rhs.im).divide_by(denominator);
        if re.is_finite() && im.is_finite() {
            Ok(Self::new(re, im))
        } else {
            Err(ArithmeticError::Overflow)
        }
    }
}

impl std::fmt::Display for Complex {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sign = if self.im.is_sign_negative() && !self.im.is_nan() {
            '-'
        } else {
            '+'
        };
        write!(output, "{} {sign} {}i", self.re, self.im.abs())
    }
}

/// 積を仮数と指数に分け、和の後に割り算を行う。
/// 成分全体を一律に縮めると、商に影響する小さい成分まで消えることがある。
#[derive(Clone, Copy)]
struct Scaled {
    value: f64,
    exponent: i32,
}

impl Scaled {
    fn product(left: f64, right: f64) -> Self {
        if left == 0.0 || right == 0.0 {
            return Self {
                value: left * right,
                exponent: 0,
            };
        }
        let (left, left_exponent) = split(left);
        let (right, right_exponent) = split(right);
        Self {
            value: left * right,
            exponent: left_exponent + right_exponent,
        }
    }

    fn divide_by(self, rhs: Self) -> f64 {
        scale(self.value / rhs.value, self.exponent - rhs.exponent)
    }
}

fn product_sum(a: f64, b: f64, c: f64, d: f64) -> Scaled {
    let (left, right) = (Scaled::product(a, b), Scaled::product(c, d));
    if left.value == 0.0 || right.value == 0.0 {
        return Scaled {
            value: left.value + right.value,
            exponent: if right.value == 0.0 {
                left.exponent
            } else {
                right.exponent
            },
        };
    }
    let (large, small) = if left.exponent >= right.exponent {
        (left, right)
    } else {
        (right, left)
    };
    Scaled {
        value: large.value + scale(small.value, small.exponent - large.exponent),
        exponent: large.exponent,
    }
}

fn split(value: f64) -> (f64, i32) {
    const EXPONENT_MASK: u64 = 0x7ff0_0000_0000_0000;
    let (normal, adjustment) = if value.abs() < f64::MIN_POSITIVE {
        (value * power_of_two(52), -52)
    } else {
        (value, 0)
    };
    let bits = normal.to_bits();
    let exponent = ((bits & EXPONENT_MASK) >> 52) as i32 - 1023 + adjustment;
    let mantissa = f64::from_bits((bits & !EXPONENT_MASK) | 1.0_f64.to_bits());
    (mantissa, exponent)
}

fn power_of_two(exponent: i32) -> f64 {
    f64::from_bits(((exponent + 1023) as u64) << 52)
}

fn scale(mut value: f64, mut exponent: i32) -> f64 {
    while exponent > 1023 {
        value *= power_of_two(1023);
        exponent -= 1023;
    }
    // 最後の乗算まで正規数を保ち、非正規数の領域で二重に丸めない。
    while exponent < -1022 {
        value *= power_of_two(-969);
        exponent += 969;
    }
    value * power_of_two(exponent)
}
