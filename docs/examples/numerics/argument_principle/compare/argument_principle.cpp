#include <array>
#include <cmath>
#include <complex>
#include <iomanip>
#include <iostream>
#include <numbers>
#include <optional>
#include <span>
#include <utility>

using Complex = std::complex<double>;

Complex evaluate(std::span<const double> coefficients, Complex z) {
    Complex value{};
    for (double a : coefficients) {
        value = value * z + a;
    }
    return value;
}

double derivative_bound(std::span<const double> coefficients, double radius) {
    double value_bound = 0;
    double slope_bound = 0;
    for (double a : coefficients) {
        slope_bound = slope_bound * radius + value_bound;
        value_bound = value_bound * radius + std::abs(a);
    }
    return slope_bound;
}

int ray_crossing(Complex a, Complex b) {
    const double cross = a.real() * b.imag() - a.imag() * b.real();
    if (a.imag() <= 0 && b.imag() > 0 && cross > 0) {
        return 1;
    }
    if (a.imag() > 0 && b.imag() <= 0 && cross < 0) {
        return -1;
    }
    return 0;
}

std::optional<int> count_zeros(std::span<const double> coefficients, double radius, int samples) {
    if (!(radius > 0) || samples < 3) {
        return std::nullopt;
    }

    const double step = 2 * std::numbers::pi / samples;
    const double margin = 1.25 * step * radius * derivative_bound(coefficients, radius);
    const Complex first = evaluate(coefficients, {radius, 0});
    Complex current = first;
    int turns = 0;
    for (int k = 0; k < samples; ++k) {
        if (!(std::abs(current) > margin)) {
            return std::nullopt;
        }
        const Complex next = k + 1 == samples
            ? first
            : evaluate(coefficients, std::polar(radius, step * (k + 1)));
        turns += ray_crossing(current, next);
        current = next;
    }
    return turns;
}

int main() {
    constexpr std::array coefficients{1.0, 0.0, -3.0, 2.0};
    constexpr std::array cases{
        std::pair{0.5, 32}, std::pair{1.0, 32}, std::pair{1.7, 96},
        std::pair{2.0, 64}, std::pair{3.5, 48},
    };
    std::cout << std::fixed << std::setprecision(1);
    for (const auto& [radius, samples] : cases) {
        if (auto count = count_zeros(coefficients, radius, samples)) {
            std::cout << "半径 " << radius << " の零点数 = " << *count << '\n';
        } else {
            std::cout << "半径 " << radius << " の零点数は判定できません\n";
        }
    }
}
