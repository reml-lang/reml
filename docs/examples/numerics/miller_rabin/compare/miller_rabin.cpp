#include <array>
#include <bit>
#include <cstdint>
#include <iostream>
#include <limits>

using u64 = std::uint64_t;
using u128 = unsigned __int128;

constexpr std::array<u64, 12> bases{2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37};

u64 mul_mod(u64 a, u64 b, u64 n) {
    return static_cast<u64>(static_cast<u128>(a) * b % n);
}

u64 pow_mod(u64 base, u64 exponent, u64 n) {
    u64 power = 1;
    for (u64 factor = base % n; exponent != 0; exponent >>= 1) {
        if ((exponent & 1) != 0) {
            power = mul_mod(power, factor, n);
        }
        factor = mul_mod(factor, factor, n);
    }
    return power;
}

bool passes_base(u64 n, u64 base, u64 d, int s) {
    u64 x = pow_mod(base, d, n);
    if (x == 1 || x == n - 1) {
        return true;
    }
    for (int i = 1; i < s; ++i) {
        x = mul_mod(x, x, n);
        if (x == n - 1) {
            return true;
        }
        if (x == 1) {
            return false;
        }
    }
    return false;
}

bool is_prime(u64 n) {
    if (n < 2) {
        return false;
    }
    for (u64 p : bases) {
        if (n == p) {
            return true;
        }
        if (n % p == 0) {
            return false;
        }
    }

    const int s = std::countr_zero(n - 1);
    const u64 d = (n - 1) >> s;
    for (u64 base : bases) {
        if (!passes_base(n, base, d, s)) {
            return false;
        }
    }
    return true;
}

int main() {
    constexpr u64 max = std::numeric_limits<u64>::max();
    constexpr std::array<u64, 8> samples{0, 1, 2, 37, 561, 341550071728321, max - 58, max};
    for (u64 n : samples) {
        std::cout << n << ": " << std::boolalpha << is_prime(n) << '\n';
    }
}
