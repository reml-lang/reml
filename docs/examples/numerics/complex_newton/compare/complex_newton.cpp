#include <array>
#include <cmath>
#include <complex>
#include <iomanip>
#include <iostream>
#include <string_view>
#include <utility>
#include <variant>

using Complex = std::complex<double>;
using Solution = std::pair<Complex, int>;
using Result = std::variant<Solution, std::string_view>;

Result solve(Complex z, int max_steps) {
    for (int steps = 0; steps <= max_steps; ++steps) {
        const Complex z2 = z * z;
        const Complex value = z2 * z - 1.0;
        if (std::abs(value) <= 1e-12) return Solution{z, steps};
        if (steps == max_steps) break;

        const Complex derivative = 3.0 * z2;
        if (derivative == Complex{}) return std::string_view{"導関数がゼロです"};
        const Complex correction = value / derivative;
        if (!std::isfinite(correction.real()) || !std::isfinite(correction.imag())) {
            return std::string_view{"補正量が有限値になりませんでした"};
        }
        z -= correction;
    }
    return std::string_view{"反復上限に達しました"};
}

int main() {
    const std::array<std::pair<Complex, int>, 5> cases{{
        {{2.0, 0.0}, 30}, {{-0.5, 1.0}, 30}, {{-0.5, -1.0}, 30},
        {{0.0, 0.0}, 30}, {{2.0, 0.0}, 1},
    }};
    for (const auto& [start, limit] : cases) {
        std::cout << std::defaultfloat << '(' << start.real() << ", " << start.imag()
                  << ") 上限 " << limit << " 回 → ";
        const Result result = solve(start, limit);
        if (const auto* solution = std::get_if<Solution>(&result)) {
            const auto& [root, steps] = *solution;
            std::cout << std::fixed << std::setprecision(10)
                      << '(' << root.real() << ", " << root.imag() << ")（" << steps << " 回）\n";
        } else {
            std::cout << std::get<std::string_view>(result) << '\n';
        }
    }
}
