#include <bit>
#include <bitset>
#include <cstddef>
#include <cstdint>
#include <iostream>
#include <vector>

using Gene = std::uint16_t;
constexpr int gene_bits = 16;
constexpr int index_bits = 5;
constexpr std::size_t population_size = 1 << index_bits;
constexpr int max_generations = 100;
constexpr Gene target = 0b1011001010101101;

struct SplitMix64 {
    std::uint64_t state;

    std::uint64_t next_word() {
        state += 0x9e3779b97f4a7c15ULL;
        auto word = state;
        word = (word ^ (word >> 30)) * 0xbf58476d1ce4e5b9ULL;
        word = (word ^ (word >> 27)) * 0x94d049bb133111ebULL;
        return word ^ (word >> 31);
    }
};

int fitness(Gene gene) {
    return gene_bits - std::popcount(static_cast<Gene>(gene ^ target));
}

Gene fitter(Gene a, Gene b) {
    return fitness(a) >= fitness(b) ? a : b;
}

Gene select_parent(const std::vector<Gene>& population, std::uint64_t draw) {
    auto i = draw & (population_size - 1);
    auto j = (draw >> index_bits) & (population_size - 1);
    return fitter(population[i], population[j]);
}

Gene offspring(Gene a, Gene b, Gene from_a, std::uint64_t mutation) {
    auto child = static_cast<Gene>((a & from_a) | (b & ~from_a));
    if ((mutation & 3) == 0) {
        auto bit = (mutation >> 2) & (gene_bits - 1);
        child ^= static_cast<Gene>(1u << bit);
    }
    return child;
}

Gene best_in(const std::vector<Gene>& population) {
    Gene best = population.front();
    for (Gene gene : population) {
        best = fitter(best, gene);
    }
    return best;
}

int main() {
    SplitMix64 rng{42};
    std::vector<Gene> population(population_size), next(population_size);
    for (auto& gene : population) {
        gene = static_cast<Gene>(rng.next_word());
    }
    Gene best = best_in(population);
    const int initial_score = fitness(best);
    int generation = 0;

    while (generation < max_generations && best != target) {
        next[0] = best;
        for (std::size_t i = 1; i < next.size(); ++i) {
            const Gene a = select_parent(population, rng.next_word());
            const Gene b = select_parent(population, rng.next_word());
            const auto from_a = static_cast<Gene>(rng.next_word());
            const auto mutation = rng.next_word();
            next[i] = offspring(a, b, from_a, mutation);
        }
        population.swap(next);
        best = best_in(population);
        ++generation;
    }

    std::cout << "目標 " << std::bitset<gene_bits>(target) << '\n'
              << "世代 0 の最良適応度 " << initial_score << '/' << gene_bits << '\n'
              << "世代 " << generation << " の最良個体 " << std::bitset<gene_bits>(best)
              << "（適応度 " << fitness(best) << '/' << gene_bits << "）\n";
    return best == target ? 0 : 1;
}
