use std::f64::consts::TAU;

fn dft(samples: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let size = samples.len();
    (0..size)
        .map(|k| {
            let step = -TAU * k as f64 / size as f64;
            let (mut real, mut imag) = (0.0, 0.0);
            for (n, &(re, im)) in samples.iter().enumerate() {
                let (sin, cos) = (step * n as f64).sin_cos();
                real += re * cos - im * sin;
                imag += re * sin + im * cos;
            }
            (real, imag)
        })
        .collect()
}

fn main() {
    let samples = [(1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (4.0, 0.0)];
    for (k, (re, im)) in dft(&samples).into_iter().enumerate() {
        println!("X[{k}] = ({re:.6}, {im:.6})");
    }
}
