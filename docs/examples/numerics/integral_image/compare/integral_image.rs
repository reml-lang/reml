type Point = (usize, usize);

struct IntegralImage {
    width: usize,
    height: usize,
    sums: Vec<i64>,
}

impl IntegralImage {
    fn new<const H: usize, const W: usize>(pixels: &[[i64; W]; H]) -> Self {
        let stride = W + 1;
        let mut sums = vec![0; stride * (H + 1)];
        for (y, row) in pixels.iter().enumerate() {
            let mut row_sum = 0;
            for (x, &pixel) in row.iter().enumerate() {
                row_sum += pixel;
                let above = y * stride + x + 1;
                sums[above + stride] = sums[above] + row_sum;
            }
        }
        Self {
            width: W,
            height: H,
            sums,
        }
    }

    fn rectangle_sum(&self, (x0, y0): Point, (x1, y1): Point) -> Option<i64> {
        if x1 < x0 || y1 < y0 || x1 > self.width || y1 > self.height {
            return None;
        }
        let at = |x, y| self.sums[y * (self.width + 1) + x];
        Some(at(x1, y1) - at(x1, y0) - at(x0, y1) + at(x0, y0))
    }
}

fn main() {
    let pixels = [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]];
    let image = IntegralImage::new(&pixels);
    for (label, top_left, bottom_right) in [
        ("画像全体", (0, 0), (4, 3)),
        ("中央下の 2×2", (1, 1), (3, 3)),
        ("左上の 2×2", (0, 0), (2, 2)),
        ("空の範囲", (2, 1), (2, 3)),
        ("画像外の範囲", (3, 0), (5, 2)),
    ] {
        match image.rectangle_sum(top_left, bottom_right) {
            Some(value) => println!("{label} = {value}"),
            None => println!("{label} = 無効"),
        }
    }
}
