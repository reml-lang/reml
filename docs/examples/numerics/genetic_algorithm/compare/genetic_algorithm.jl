const GENE_BITS = 16
const INDEX_BITS = 5
const POPULATION_SIZE = 1 << INDEX_BITS
const MAX_GENERATIONS = 100
const TARGET = UInt16(0b1011001010101101)
const GENE_MASK = UInt64(0xffff)

mutable struct SplitMix64
    state::UInt64
end

function next_word!(rng::SplitMix64)
    rng.state += 0x9e3779b97f4a7c15
    word = rng.state
    word = (word ⊻ (word >> 30)) * 0xbf58476d1ce4e5b9
    word = (word ⊻ (word >> 27)) * 0x94d049bb133111eb
    word ⊻ (word >> 31)
end

fitness(gene) = GENE_BITS - count_ones(gene ⊻ TARGET)
fitter(a, b) = fitness(a) >= fitness(b) ? a : b

function select_parent(population, draw)
    mask = UInt64(POPULATION_SIZE - 1)
    i = 1 + Int(draw & mask)
    j = 1 + Int((draw >> INDEX_BITS) & mask)
    fitter(population[i], population[j])
end

function offspring(a, b, from_a, mutation)
    child = (a & from_a) | (b & ~from_a)
    if (mutation & UInt64(3)) == 0
        bit = Int((mutation >> 2) & UInt64(GENE_BITS - 1))
        child ⊻= UInt16(1) << bit
    end
    child
end

function main()
    rng = SplitMix64(UInt64(42))
    population = [UInt16(next_word!(rng) & GENE_MASK) for _ in 1:POPULATION_SIZE]
    next_population = similar(population)
    best = foldl(fitter, population)
    initial_score = fitness(best)
    generation = 0

    while generation < MAX_GENERATIONS && best != TARGET
        next_population[1] = best
        for i in 2:length(next_population)
            a = select_parent(population, next_word!(rng))
            b = select_parent(population, next_word!(rng))
            from_a = UInt16(next_word!(rng) & GENE_MASK)
            mutation = next_word!(rng)
            next_population[i] = offspring(a, b, from_a, mutation)
        end
        population, next_population = next_population, population
        best = foldl(fitter, population)
        generation += 1
    end

    println("目標 $(bitstring(TARGET))")
    println("世代 0 の最良適応度 $(initial_score)/$(GENE_BITS)")
    println("世代 $(generation) の最良個体 $(bitstring(best))（適応度 $(fitness(best))/$(GENE_BITS)）")
    best == TARGET ? 0 : 1
end

exit(main())
