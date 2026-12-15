GENE_BITS = 16
INDEX_BITS = 5
POPULATION_SIZE = 1 << INDEX_BITS
MAX_GENERATIONS = 100
TARGET = 0b1011_0010_1010_1101
GENE_MASK = (1 << GENE_BITS) - 1
WORD_MASK = (1 << 64) - 1


class SplitMix64:
    def __init__(self, seed):
        self.state = seed

    def next_word(self):
        self.state = (self.state + 0x9E37_79B9_7F4A_7C15) & WORD_MASK
        word = self.state
        word = ((word ^ (word >> 30)) * 0xBF58_476D_1CE4_E5B9) & WORD_MASK
        word = ((word ^ (word >> 27)) * 0x94D0_49BB_1331_11EB) & WORD_MASK
        return word ^ (word >> 31)


def fitness(gene):
    return GENE_BITS - bin(gene ^ TARGET).count("1")


def select_parent(population, draw):
    mask = POPULATION_SIZE - 1
    i, j = draw & mask, (draw >> INDEX_BITS) & mask
    return max((population[i], population[j]), key=fitness)


def offspring(a, b, from_a, mutation):
    child = (a & from_a) | (b & ~from_a)
    if mutation & 3 == 0:
        bit = (mutation >> 2) & (GENE_BITS - 1)
        child ^= 1 << bit
    return child


def main():
    rng = SplitMix64(42)
    population = [rng.next_word() & GENE_MASK for _ in range(POPULATION_SIZE)]
    best = max(population, key=fitness)
    initial_score = fitness(best)
    generation = 0

    while generation < MAX_GENERATIONS and best != TARGET:
        next_population = [best]
        for _ in range(1, POPULATION_SIZE):
            a = select_parent(population, rng.next_word())
            b = select_parent(population, rng.next_word())
            from_a = rng.next_word()
            mutation = rng.next_word()
            next_population.append(offspring(a, b, from_a, mutation))
        population = next_population
        best = max(population, key=fitness)
        generation += 1

    print(f"目標 {TARGET:016b}")
    print(f"世代 0 の最良適応度 {initial_score}/{GENE_BITS}")
    print(f"世代 {generation} の最良個体 {best:016b}（適応度 {fitness(best)}/{GENE_BITS}）")
    return int(best != TARGET)


if __name__ == "__main__":
    raise SystemExit(main())
