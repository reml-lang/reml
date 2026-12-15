#include <array>
#include <cstdint>
#include <iostream>
#include <optional>

using Row = std::array<std::int64_t, 2>;
using Matrix = std::array<Row, 2>;

std::int64_t dot(const Row& a, const Row& b) {
    return a[0] * b[0] + a[1] * b[1];
}

Matrix multiply(const Matrix& a, const Matrix& b) {
    const Row col0{b[0][0], b[1][0]};
    const Row col1{b[0][1], b[1][1]};
    return {{{dot(a[0], col0), dot(a[0], col1)},
             {dot(a[1], col0), dot(a[1], col1)}}};
}

Matrix matrix_power(Matrix factor, int exponent) {
    Matrix product{{{1, 0}, {0, 1}}};
    while (exponent > 0) {
        if ((exponent & 1) != 0) {
            product = multiply(product, factor);
        }
        exponent >>= 1;
        if (exponent > 0) {
            factor = multiply(factor, factor);
        }
    }
    return product;
}

std::optional<std::int64_t> fibonacci(int n) {
    if (n < 0 || n > 92) return std::nullopt;
    if (n == 0) return 0;
    const Matrix step{{{1, 1}, {1, 0}}};
    return matrix_power(step, n - 1)[0][0];
}

int main() {
    for (int n : {0, 1, 2, 10, 20, 50, 92, 93}) {
        if (const auto value = fibonacci(n)) {
            std::cout << "F(" << n << ") = " << *value << '\n';
        } else {
            std::cout << "F(" << n << ") は int の計算範囲外です\n";
        }
    }
}
