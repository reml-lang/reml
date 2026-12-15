def build_integral_image(pixels):
    if not pixels or not pixels[0] or any(len(row) != len(pixels[0]) for row in pixels):
        raise ValueError("画像は空でない長方形である必要があります")

    height, width = len(pixels), len(pixels[0])
    sums = [[0] * (width + 1) for _ in range(height + 1)]
    for y, row in enumerate(pixels):
        row_sum = 0
        for x, pixel in enumerate(row):
            row_sum += pixel
            sums[y + 1][x + 1] = sums[y][x + 1] + row_sum
    return sums


def rectangle_sum(sums, top_left, bottom_right):
    x0, y0 = top_left
    x1, y1 = bottom_right
    if not (0 <= x0 <= x1 < len(sums[0]) and 0 <= y0 <= y1 < len(sums)):
        return None
    return sums[y1][x1] - sums[y0][x1] - sums[y1][x0] + sums[y0][x0]


if __name__ == "__main__":
    sums = build_integral_image([[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]])
    for label, top_left, bottom_right in [
        ("画像全体", (0, 0), (4, 3)),
        ("中央下の 2×2", (1, 1), (3, 3)),
        ("左上の 2×2", (0, 0), (2, 2)),
        ("空の範囲", (2, 1), (2, 3)),
        ("画像外の範囲", (3, 0), (5, 2)),
    ]:
        value = rectangle_sum(sums, top_left, bottom_right)
        print(f"{label} = {value if value is not None else '無効'}")
