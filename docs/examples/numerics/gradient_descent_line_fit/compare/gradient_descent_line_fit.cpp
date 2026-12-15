#include <array>
#include <cstdio>
#include <optional>
#include <span>

struct Point { double x, y; };
struct Line { double slope, intercept; };

double mean_squared_error(std::span<const Point> points, Line line) {
    double sum = 0.0;
    for (const auto& [x, y] : points) {
        const double error = line.slope * x + line.intercept - y;
        sum += error * error;
    }
    return sum / static_cast<double>(points.size());
}

std::optional<Line> fit_line(std::span<const Point> points, Line line,
                             double rate, int steps) {
    if (points.empty()) return std::nullopt;

    const double scale = 2.0 / static_cast<double>(points.size());
    for (int i = 0; i < steps; ++i) {
        double slope_sum = 0.0, intercept_sum = 0.0;
        for (const auto& [x, y] : points) {
            const double error = line.slope * x + line.intercept - y;
            slope_sum += error * x;
            intercept_sum += error;
        }
        line.slope -= rate * scale * slope_sum;
        line.intercept -= rate * scale * intercept_sum;
    }
    return line;
}

int main() {
    const std::array points{Point{0, 1.2}, Point{1, 2.8}, Point{2, 5},
                            Point{3, 7.3}, Point{4, 8.7}};
    const Line initial{0.0, 0.0};
    const auto line = fit_line(points, initial, 0.05, 500);
    if (!line) {
        std::puts("データ点がありません");
        return 1;
    }
    std::printf("初期 MSE = %.4f\n", mean_squared_error(points, initial));
    std::printf("y = %.4fx + %.4f\n", line->slope, line->intercept);
    std::printf("最終 MSE = %.4f\n", mean_squared_error(points, *line));
}
