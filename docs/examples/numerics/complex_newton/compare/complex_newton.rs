#[derive(Clone, Copy)]
struct Complex(f64, f64);

impl Complex {
    fn mul(self, other: Self) -> Self {
        let Self(a, b) = self;
        let Self(c, d) = other;
        Self(a * c - b * d, a * d + b * c)
    }

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0, self.1 - other.1)
    }

    fn divided_by(self, other: Self) -> Result<Self, &'static str> {
        let Self(a, b) = self;
        let Self(c, d) = other;
        if c == 0.0 && d == 0.0 {
            return Err("導関数がゼロです");
        }
        let denominator = c * c + d * d;
        let re = (a * c + b * d) / denominator;
        let im = (b * c - a * d) / denominator;
        if re.is_finite() && im.is_finite() {
            Ok(Self(re, im))
        } else {
            Err("補正量が有限値になりませんでした")
        }
    }
}

fn solve(mut z: Complex, max_steps: usize) -> Result<(Complex, usize), &'static str> {
    for steps in 0..=max_steps {
        let z2 = z.mul(z);
        let value = z2.mul(z).sub(Complex(1.0, 0.0));
        if value.0.hypot(value.1) <= 1e-12 {
            return Ok((z, steps));
        }
        if steps == max_steps {
            break;
        }

        let derivative = Complex(3.0 * z2.0, 3.0 * z2.1);
        z = z.sub(value.divided_by(derivative)?);
    }
    Err("反復上限に達しました")
}

fn main() {
    let cases = [
        (Complex(2.0, 0.0), 30),
        (Complex(-0.5, 1.0), 30),
        (Complex(-0.5, -1.0), 30),
        (Complex(0.0, 0.0), 30),
        (Complex(2.0, 0.0), 1),
    ];
    for (start, limit) in cases {
        let label = format!("({}, {}) 上限 {limit} 回", start.0, start.1);
        match solve(start, limit) {
            Ok((Complex(re, im), steps)) => {
                println!("{label} → ({re:.10}, {im:.10})（{steps} 回）")
            }
            Err(error) => println!("{label} → {error}"),
        }
    }
}
