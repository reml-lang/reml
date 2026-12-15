#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iostream>
#include <string>
#include <string_view>

struct Vec3 {
    double x, y, z;
};

double dot(Vec3 a, Vec3 b) {
    return a.x * b.x + a.y * b.y + a.z * b.z;
}

int main() {
    const Vec3 light{-2.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0};
    constexpr std::string_view tones = ".:-=+*#%@";
    for (int row = -10; row <= 10; ++row) {
        const double y = -row / 10.0;
        std::string line;
        for (int col = -20; col <= 20; ++col) {
            const double x = col / 20.0;
            const double r2 = x * x + y * y;
            if (r2 > 1.0) {
                line += ' ';
                continue;
            }
            const Vec3 normal{x, y, std::sqrt(1.0 - r2)};
            const double brightness = std::clamp(dot(normal, light), 0.0, 1.0);
            const auto index = static_cast<std::size_t>(brightness * (tones.size() - 1) + 0.5);
            line += tones[index];
        }
        std::cout << line << '\n';
    }
}
