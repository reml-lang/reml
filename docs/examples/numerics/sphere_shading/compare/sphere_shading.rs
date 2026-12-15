type Vec3 = [f64; 3];

fn dot([ax, ay, az]: Vec3, [bx, by, bz]: Vec3) -> f64 {
    ax * bx + ay * by + az * bz
}

fn main() {
    let light = [-2.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0];
    let tones = b".:-=+*#%@";
    for row in -10..=10 {
        let y = -(row as f64) / 10.0;
        let line: String = (-20..=20)
            .map(|col| {
                let x = col as f64 / 20.0;
                let r2 = x * x + y * y;
                if r2 > 1.0 {
                    return ' ';
                }
                let normal = [x, y, (1.0 - r2).sqrt()];
                let brightness = dot(normal, light).clamp(0.0, 1.0);
                let index = (brightness * (tones.len() - 1) as f64 + 0.5) as usize;
                char::from(tones[index])
            })
            .collect();
        println!("{line}");
    }
}
