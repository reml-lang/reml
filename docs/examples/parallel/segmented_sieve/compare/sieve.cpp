#include <algorithm>
#include <array>
#include <atomic>
#include <bit>
#include <cstdint>
#include <future>
#include <iostream>
#include <vector>

constexpr int limit = 10000;
constexpr int span = 128;
constexpr int workers = 4;

std::vector<int> base_primes() {
    std::array<bool, 100> composite{};
    std::vector<int> primes;
    for (int p = 3; p < 100; p += 2) {
        if (composite[p]) continue;
        primes.push_back(p);
        for (int n = p * p; n < 100; n += 2 * p) {
            composite[n] = true;
        }
    }
    return primes;
}

int count_segment(int first, const std::vector<int>& primes) {
    const int end = std::min(first + span, limit);
    std::uint64_t composite = 0;
    for (int p : primes) {
        if (p * p >= end) break;
        int n = std::max(p * p, ((first + p - 1) / p) * p);
        if (n % 2 == 0) n += p;
        for (; n < end; n += 2 * p) {
            composite |= std::uint64_t{1} << ((n - first) / 2);
        }
    }
    return (end - first + 1) / 2 - std::popcount(composite);
}

int main() {
    const auto primes = base_primes();
    std::atomic<int> next{3};
    std::vector<std::future<int>> tasks;
    for (int i = 0; i < workers; ++i) {
        tasks.push_back(std::async(std::launch::async, [&] {
            int subtotal = 0;
            while (true) {
                const int first = next.fetch_add(span, std::memory_order_relaxed);
                if (first >= limit) break;
                subtotal += count_segment(first, primes);
            }
            return subtotal;
        }));
    }

    int total = 1;
    for (auto& task : tasks) total += task.get();
    std::cout << "10000 未満の素数は " << total << " 個\n";
}
