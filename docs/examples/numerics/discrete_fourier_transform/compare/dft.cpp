#include <complex>
#include <cstddef>
#include <iomanip>
#include <iostream>
#include <numbers>
#include <vector>

using Complex = std::complex<double>;

std::vector<Complex> dft(const std::vector<Complex>& samples) {
    const auto size = samples.size();
    std::vector<Complex> spectrum(size);
    for (std::size_t k = 0; k < size; ++k) {
        const double step = -2.0 * std::numbers::pi * k / size;
        Complex sum{};
        for (std::size_t n = 0; n < size; ++n) {
            sum += samples[n] * std::polar(1.0, step * n);
        }
        spectrum[k] = sum;
    }
    return spectrum;
}

int main() {
    const std::vector<Complex> samples{1.0, 2.0, 3.0, 4.0};
    const auto spectrum = dft(samples);
    std::cout << std::fixed << std::setprecision(6);
    for (std::size_t k = 0; k < spectrum.size(); ++k) {
        const auto value = spectrum[k];
        std::cout << "X[" << k << "] = (" << value.real()
                  << ", " << value.imag() << ")\n";
    }
}
