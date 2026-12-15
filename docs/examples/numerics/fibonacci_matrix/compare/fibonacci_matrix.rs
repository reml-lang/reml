type Row = [i64; 2];
type Matrix = [Row; 2];

fn dot([a0, a1]: Row, [b0, b1]: Row) -> i64 {
    a0 * b0 + a1 * b1
}

fn multiply(a: Matrix, [[b00, b01], [b10, b11]]: Matrix) -> Matrix {
    let col0 = [b00, b10];
    let col1 = [b01, b11];
    a.map(|row| [dot(row, col0), dot(row, col1)])
}

fn matrix_power(mut factor: Matrix, mut exponent: i32) -> Matrix {
    let mut product = [[1, 0], [0, 1]];
    while exponent > 0 {
        if exponent & 1 != 0 {
            product = multiply(product, factor);
        }
        exponent >>= 1;
        if exponent > 0 {
            factor = multiply(factor, factor);
        }
    }
    product
}

fn fibonacci(n: i32) -> Option<i64> {
    match n {
        0 => Some(0),
        1..=92 => Some(matrix_power([[1, 1], [1, 0]], n - 1)[0][0]),
        _ => None,
    }
}

fn main() {
    for n in [0, 1, 2, 10, 20, 50, 92, 93] {
        match fibonacci(n) {
            Some(value) => println!("F({n}) = {value}"),
            None => println!("F({n}) は int の計算範囲外です"),
        }
    }
}
