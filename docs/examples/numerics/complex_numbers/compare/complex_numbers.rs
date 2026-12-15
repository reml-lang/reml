use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    fn conjugate(self) -> Self {
        Self::new(self.re, -self.im)
    }

    fn abs_squared(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.re == 0.0 && rhs.im == 0.0 {
            return None;
        }
        let denominator = rhs.abs_squared();
        let numerator = self * rhs.conjugate();
        Some(Self::new(
            numerator.re / denominator,
            numerator.im / denominator,
        ))
    }
}

impl Add for Complex {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.re + rhs.re, self.im + rhs.im)
    }
}

impl Sub for Complex {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.re - rhs.re, self.im - rhs.im)
    }
}

impl Mul for Complex {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        Self::new(
            self.re * rhs.re - self.im * rhs.im,
            self.re * rhs.im + self.im * rhs.re,
        )
    }
}

fn show(label: &str, value: Complex) {
    let sign = if value.im < 0.0 { '-' } else { '+' };
    println!("{label} = {} {sign} {}i", value.re, value.im.abs());
}

fn show_quotient(label: &str, z: Complex, w: Complex) {
    match z.checked_div(w) {
        Some(value) => show(label, value),
        None => println!("{label} は未定義です"),
    }
}

fn main() {
    let z = Complex::new(3.0, 4.0);
    let w = Complex::new(1.0, -2.0);
    show("z", z);
    show("w", w);
    show("z + w", z + w);
    show("z - w", z - w);
    show("z * w", z * w);
    show_quotient("z / w", z, w);
    show("conj(z)", z.conjugate());
    println!("|z|^2 = {}", z.abs_squared());
    show_quotient("z / 0", z, Complex::new(0.0, 0.0));
}
