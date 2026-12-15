use std::f64::consts::TAU;

#[derive(Clone, Copy, Default)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    fn polar(radius: f64, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self {
            re: radius * cos,
            im: radius * sin,
        }
    }

    fn norm(self) -> f64 {
        self.re.hypot(self.im)
    }
}

fn evaluate(coefficients: &[f64], z: Complex) -> Complex {
    coefficients
        .iter()
        .fold(Complex::default(), |p, &a| Complex {
            re: p.re * z.re - p.im * z.im + a,
            im: p.re * z.im + p.im * z.re,
        })
}

fn derivative_bound(coefficients: &[f64], radius: f64) -> f64 {
    let mut value_bound = 0.0;
    let mut slope_bound = 0.0;
    for &a in coefficients {
        slope_bound = slope_bound * radius + value_bound;
        value_bound = value_bound * radius + a.abs();
    }
    slope_bound
}

fn ray_crossing(a: Complex, b: Complex) -> i32 {
    let cross = a.re * b.im - a.im * b.re;
    if a.im <= 0.0 && b.im > 0.0 && cross > 0.0 {
        1
    } else if a.im > 0.0 && b.im <= 0.0 && cross < 0.0 {
        -1
    } else {
        0
    }
}

fn count_zeros(coefficients: &[f64], radius: f64, samples: usize) -> Option<i32> {
    if !radius.is_finite() || radius <= 0.0 || samples < 3 {
        return None;
    }

    let step = TAU / samples as f64;
    let margin = 1.25 * step * radius * derivative_bound(coefficients, radius);
    let first = evaluate(
        coefficients,
        Complex {
            re: radius,
            im: 0.0,
        },
    );
    let mut current = first;
    let mut turns = 0;
    for k in 1..=samples {
        if !(current.norm() > margin) {
            return None;
        }
        let next = if k == samples {
            first
        } else {
            evaluate(coefficients, Complex::polar(radius, step * k as f64))
        };
        turns += ray_crossing(current, next);
        current = next;
    }
    Some(turns)
}

fn main() {
    let coefficients = [1.0, 0.0, -3.0, 2.0];
    for (radius, samples) in [(0.5, 32), (1.0, 32), (1.7, 96), (2.0, 64), (3.5, 48)] {
        match count_zeros(&coefficients, radius, samples) {
            Some(count) => println!("半径 {radius:.1} の零点数 = {count}"),
            None => println!("半径 {radius:.1} の零点数は判定できません"),
        }
    }
}
