type Point = (f64, f64);

#[derive(Clone, Copy)]
struct Line {
    slope: f64,
    intercept: f64,
}

fn mean_squared_error(points: &[Point], line: Line) -> f64 {
    let mut sum = 0.0;
    for &(x, y) in points {
        let error = line.slope * x + line.intercept - y;
        sum += error * error;
    }
    sum / points.len() as f64
}

fn fit_line(points: &[Point], mut line: Line, rate: f64, steps: usize) -> Option<Line> {
    if points.is_empty() {
        return None;
    }
    let scale = 2.0 / points.len() as f64;
    for _ in 0..steps {
        let (mut slope_sum, mut intercept_sum) = (0.0, 0.0);
        for &(x, y) in points {
            let error = line.slope * x + line.intercept - y;
            slope_sum += error * x;
            intercept_sum += error;
        }
        line.slope -= rate * scale * slope_sum;
        line.intercept -= rate * scale * intercept_sum;
    }
    Some(line)
}

fn main() {
    let points = [(0.0, 1.2), (1.0, 2.8), (2.0, 5.0), (3.0, 7.3), (4.0, 8.7)];
    let initial = Line {
        slope: 0.0,
        intercept: 0.0,
    };
    let Some(line) = fit_line(&points, initial, 0.05, 500) else {
        println!("データ点がありません");
        std::process::exit(1);
    };
    println!("初期 MSE = {:.4}", mean_squared_error(&points, initial));
    println!("y = {:.4}x + {:.4}", line.slope, line.intercept);
    println!("最終 MSE = {:.4}", mean_squared_error(&points, line));
}
