#include <cstdint>
#include <iostream>
#include <optional>
#include <span>
#include <stdexcept>
#include <vector>

struct Point { int x, y; };

class IntegralImage {
    int width, height, stride;
    std::vector<std::int64_t> sums;

public:
    IntegralImage(std::span<const std::int64_t> pixels, int w, int h)
        : width(w), height(h), stride(0) {
        if (w <= 0 || h <= 0 || pixels.size() != static_cast<std::size_t>(w) * h) {
            throw std::invalid_argument("画像の幅・高さと画素数が一致しません");
        }
        stride = width + 1;
        sums.resize(static_cast<std::size_t>(stride) * (height + 1));
        for (int y = 0; y < height; ++y) {
            std::int64_t row_sum = 0;
            for (int x = 0; x < width; ++x) {
                row_sum += pixels[y * width + x];
                const auto above = static_cast<std::size_t>(y) * stride + x + 1;
                sums[above + stride] = sums[above] + row_sum;
            }
        }
    }

    std::optional<std::int64_t> rectangle_sum(Point top_left, Point bottom_right) const {
        const auto [x0, y0] = top_left;
        const auto [x1, y1] = bottom_right;
        if (x0 < 0 || y0 < 0 || x1 < x0 || y1 < y0 || x1 > width || y1 > height) {
            return std::nullopt;
        }
        const auto at = [this](int x, int y) { return sums[static_cast<std::size_t>(y) * stride + x]; };
        return at(x1, y1) - at(x1, y0) - at(x0, y1) + at(x0, y0);
    }
};

int main() {
    const std::int64_t pixels[] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12};
    const IntegralImage image(pixels, 4, 3);
    struct Query { const char* label; Point top_left, bottom_right; };
    const Query queries[] = {
        {"画像全体", {0, 0}, {4, 3}},
        {"中央下の 2×2", {1, 1}, {3, 3}},
        {"左上の 2×2", {0, 0}, {2, 2}},
        {"空の範囲", {2, 1}, {2, 3}},
        {"画像外の範囲", {3, 0}, {5, 2}},
    };
    for (const auto& [label, top_left, bottom_right] : queries) {
        const auto value = image.rectangle_sum(top_left, bottom_right);
        if (value) std::cout << label << " = " << *value << '\n';
        else std::cout << label << " = 無効\n";
    }
}
