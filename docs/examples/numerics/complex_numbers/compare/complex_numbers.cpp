#include <cmath>
#include <complex>
#include <iostream>
#include <optional>
#include <string_view>

using Complex = std::complex<double>;

void show(std::string_view label, Complex value) {
    const char* sign = value.imag() < 0 ? " - " : " + ";
    std::cout << label << " = " << value.real() << sign
              << std::abs(value.imag()) << "i\n";
}

std::optional<Complex> divide(Complex z, Complex w) {
    if (w == Complex{}) {
        return std::nullopt;
    }
    return z / w;
}

void show_quotient(std::string_view label, Complex z, Complex w) {
    if (auto value = divide(z, w)) {
        show(label, *value);
    } else {
        std::cout << label << " は未定義です\n";
    }
}

int main() {
    const Complex z{3.0, 4.0}, w{1.0, -2.0};
    show("z", z);
    show("w", w);
    show("z + w", z + w);
    show("z - w", z - w);
    show("z * w", z * w);
    show_quotient("z / w", z, w);
    show("conj(z)", std::conj(z));
    std::cout << "|z|^2 = " << std::norm(z) << '\n';
    show_quotient("z / 0", z, Complex{});
}
