def mean_squared_error(points, line):
    slope, intercept = line
    return sum((slope * x + intercept - y) ** 2 for x, y in points) / len(points)


def fit_line(points, initial, rate, steps):
    if not points:
        return None

    slope, intercept = initial
    scale = 2.0 / len(points)
    for _ in range(steps):
        slope_sum = intercept_sum = 0.0
        for x, y in points:
            error = slope * x + intercept - y
            slope_sum += error * x
            intercept_sum += error
        slope -= rate * scale * slope_sum
        intercept -= rate * scale * intercept_sum
    return slope, intercept


if __name__ == "__main__":
    points = [(0.0, 1.2), (1.0, 2.8), (2.0, 5.0), (3.0, 7.3), (4.0, 8.7)]
    initial = (0.0, 0.0)
    line = fit_line(points, initial, rate=0.05, steps=500)
    if line is None:
        print("データ点がありません")
        raise SystemExit(1)

    slope, intercept = line
    print(f"初期 MSE = {mean_squared_error(points, initial):.4f}")
    print(f"y = {slope:.4f}x + {intercept:.4f}")
    print(f"最終 MSE = {mean_squared_error(points, line):.4f}")
