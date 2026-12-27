//! Float operations shared by the portable native and MIR providers.

pub mod complex;
pub mod scalar;
pub mod series;

pub fn sin(value: f64) -> f64 {
    value.sin()
}

pub fn cos(value: f64) -> f64 {
    value.cos()
}

pub fn tan(value: f64) -> f64 {
    value.tan()
}

pub fn exp(value: f64) -> f64 {
    value.exp()
}

pub fn pow(base: f64, exponent: f64) -> f64 {
    base.powf(exponent)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DomainError {
    NonPositiveValue,
    InvalidBase,
    NonFinite,
}

impl DomainError {
    pub fn constructor(self) -> &'static str {
        match self {
            Self::NonPositiveValue => "DomainError::NonPositiveValue",
            Self::InvalidBase => "DomainError::InvalidBase",
            Self::NonFinite => "DomainError::NonFinite",
        }
    }
}

pub fn checked_sqrt(value: f64) -> Result<f64, DomainError> {
    if value.is_nan() {
        Err(DomainError::NonFinite)
    } else if value < 0.0 {
        Err(DomainError::NonPositiveValue)
    } else {
        Ok(value.sqrt())
    }
}

pub fn checked_log(value: f64, base: f64) -> Result<f64, DomainError> {
    if value.is_nan() || !base.is_finite() {
        Err(DomainError::NonFinite)
    } else if value <= 0.0 {
        Err(DomainError::NonPositiveValue)
    } else if base <= 0.0 || base == 1.0 {
        Err(DomainError::InvalidBase)
    } else {
        Ok(value.log(base))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ClampError {
    ReversedBounds = 0,
    NaNBound = 1,
}

impl ClampError {
    pub fn message(self) -> &'static str {
        match self {
            Self::ReversedBounds => "std.math.clamp: lower bound exceeds upper bound",
            Self::NaNBound => "std.math.clamp: a bound is NaN",
        }
    }
}

pub fn checked_clamp(value: f64, lower: f64, upper: f64) -> Result<f64, ClampError> {
    if lower.is_nan() || upper.is_nan() {
        return Err(ClampError::NaNBound);
    }
    if lower > upper {
        return Err(ClampError::ReversedBounds);
    }
    Ok(value.clamp(lower, upper))
}

pub fn round_to(value: f64, places: i128) -> f64 {
    let factor = 10_f64.powi(places.clamp(0, 18) as i32);
    (value * factor).round() / factor
}

pub fn truncate_to(value: f64, places: i128) -> f64 {
    let factor = 10_f64.powi(places.clamp(0, 255) as i32);
    (value * factor).trunc() / factor
}

/// Rounding modes of the public `RoundingMode` type, in constructor order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundingMode {
    NearestEven,
    HalfAwayFromZero,
    TowardZero,
    Floor,
    Ceiling,
}

impl RoundingMode {
    pub const ALL: [Self; 5] = [
        Self::NearestEven,
        Self::HalfAwayFromZero,
        Self::TowardZero,
        Self::Floor,
        Self::Ceiling,
    ];

    pub fn constructor(self) -> &'static str {
        match self {
            Self::NearestEven => "NearestEven",
            Self::HalfAwayFromZero => "HalfAwayFromZero",
            Self::TowardZero => "TowardZero",
            Self::Floor => "Floor",
            Self::Ceiling => "Ceiling",
        }
    }

    pub fn round(self, value: f64) -> f64 {
        match self {
            Self::NearestEven => value.round_ties_even(),
            Self::HalfAwayFromZero => value.round(),
            Self::TowardZero => value.trunc(),
            Self::Floor => value.floor(),
            Self::Ceiling => value.ceil(),
        }
    }
}

pub fn z_score(value: f64, mean: f64, stddev: f64) -> Option<f64> {
    if stddev <= 0.0 || !stddev.is_finite() {
        return None;
    }
    let difference = value - mean;
    let score = difference / stddev;
    score.is_finite().then_some(score)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MomentsError {
    InsufficientData,
    InvalidParameter,
    NonFiniteInput,
    NumericalInstability,
}

impl MomentsError {
    pub fn message(self) -> &'static str {
        match self {
            Self::InsufficientData => "statistics requires at least one sample",
            Self::InvalidParameter => "statistics requires a readable iterator of Float values",
            Self::NonFiniteInput => "statistics input must be finite",
            Self::NumericalInstability => "statistics computation exceeded the Float range",
        }
    }
}

/// Accumulates a mean and population variance without retaining the samples.
#[derive(Default)]
pub struct Moments {
    count: usize,
    mean: f64,
    standard_deviation: f64,
}

impl Moments {
    pub fn push(&mut self, value: f64) -> Result<(), MomentsError> {
        if !value.is_finite() {
            return Err(MomentsError::NonFiniteInput);
        }
        self.count = self
            .count
            .checked_add(1)
            .ok_or(MomentsError::NumericalInstability)?;
        if self.count == 1 {
            self.mean = value;
        } else {
            let weight = 1.0 / self.count as f64;
            let remaining = 1.0 - weight;
            // Combine the square roots of the weighted variance terms so
            // a temporarily large variance can shrink as more samples arrive.
            let factor = (weight * remaining).sqrt();
            let delta = value - self.mean;
            let scaled_delta = if delta.is_finite() {
                delta * factor
            } else {
                value * factor - self.mean * factor
            };
            self.standard_deviation =
                (remaining.sqrt() * self.standard_deviation).hypot(scaled_delta);
            self.mean = interpolate_finite(self.mean, value, weight);
        }
        Ok(())
    }

    pub fn mean(&self) -> Result<f64, MomentsError> {
        self.finish(self.mean)
    }

    pub fn variance(&self) -> Result<f64, MomentsError> {
        self.finish(self.standard_deviation * self.standard_deviation)
    }

    fn finish(&self, value: f64) -> Result<f64, MomentsError> {
        if self.count == 0 {
            Err(MomentsError::InsufficientData)
        } else if value.is_finite() {
            Ok(value)
        } else {
            Err(MomentsError::NumericalInstability)
        }
    }
}

/// Interpolates finite endpoints without overflowing their difference.
pub fn interpolate_finite(lower: f64, upper: f64, weight: f64) -> f64 {
    if weight == 0.0 || lower == upper {
        lower
    } else if weight == 1.0 {
        upper
    } else if lower.is_sign_negative() == upper.is_sign_negative() {
        lower + (upper - lower) * weight
    } else {
        lower * (1.0 - weight) + upper * weight
    }
}

pub fn is_quantile_probability(value: f64) -> bool {
    (0.0..=1.0).contains(&value)
}

pub fn sorted_linear_quantile(samples: &[f64], probability: f64) -> f64 {
    let position = probability * (samples.len() - 1) as f64;
    let lower = position.floor();
    interpolate_finite(
        samples[lower as usize],
        samples[position.ceil() as usize],
        position - lower,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PearsonError {
    InsufficientData,
    ZeroVariance,
    NumericalInstability,
}

/// Computes Pearson correlation after the caller has validated the paired samples.
pub fn pearson(pairs: &[(f64, f64)]) -> Result<f64, PearsonError> {
    if pairs.len() < 2 {
        return Err(PearsonError::InsufficientData);
    }
    let (first_x, first_y) = pairs[0];
    if pairs.iter().all(|&(x, _)| x == first_x) || pairs.iter().all(|&(_, y)| y == first_y) {
        return Err(PearsonError::ZeroVariance);
    }
    let count = pairs.len() as f64;
    let mean_x = pairs.iter().map(|&(x, _)| x / count).sum::<f64>();
    let mean_y = pairs.iter().map(|&(_, y)| y / count).sum::<f64>();
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for &(x, y) in pairs {
        let dx = x - mean_x;
        let dy = y - mean_y;
        xx += dx * dx;
        yy += dy * dy;
        xy += dx * dy;
    }
    if !xx.is_finite() || !yy.is_finite() || !xy.is_finite() || xx == 0.0 || yy == 0.0 {
        return Err(PearsonError::NumericalInstability);
    }
    let coefficient = (xy / xx.sqrt()) / yy.sqrt();
    if coefficient.is_finite() {
        Ok(coefficient.clamp(-1.0, 1.0))
    } else {
        Err(PearsonError::NumericalInstability)
    }
}
