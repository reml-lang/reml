package main

import (
	"fmt"
	"math/bits"
	"os"
)

const (
	geneBits              = 16
	indexBits             = 5
	populationSize        = 1 << indexBits
	maxGenerations        = 100
	target         uint16 = 0b1011001010101101
)

type splitMix64 struct {
	state uint64
}

func (rng *splitMix64) nextWord() uint64 {
	rng.state += 0x9e3779b97f4a7c15
	word := rng.state
	word = (word ^ (word >> 30)) * 0xbf58476d1ce4e5b9
	word = (word ^ (word >> 27)) * 0x94d049bb133111eb
	return word ^ (word >> 31)
}

func fitness(gene uint16) int {
	return geneBits - bits.OnesCount16(gene^target)
}

func fitter(a, b uint16) uint16 {
	if fitness(a) >= fitness(b) {
		return a
	}
	return b
}

func selectParent(population []uint16, draw uint64) uint16 {
	i, j := draw&(populationSize-1), (draw>>indexBits)&(populationSize-1)
	return fitter(population[i], population[j])
}

func offspring(a, b, fromA uint16, mutation uint64) uint16 {
	child := (a & fromA) | (b &^ fromA)
	if mutation&3 == 0 {
		bit := (mutation >> 2) & (geneBits - 1)
		child ^= uint16(1) << bit
	}
	return child
}

func bestIn(population []uint16) uint16 {
	best := population[0]
	for _, gene := range population[1:] {
		best = fitter(best, gene)
	}
	return best
}

func main() {
	rng := splitMix64{state: 42}
	population := make([]uint16, populationSize)
	next := make([]uint16, populationSize)
	for i := range population {
		population[i] = uint16(rng.nextWord())
	}
	best := bestIn(population)
	initialScore := fitness(best)
	generation := 0

	for generation < maxGenerations && best != target {
		next[0] = best
		for i := 1; i < len(next); i++ {
			a := selectParent(population, rng.nextWord())
			b := selectParent(population, rng.nextWord())
			fromA := uint16(rng.nextWord())
			mutation := rng.nextWord()
			next[i] = offspring(a, b, fromA, mutation)
		}
		population, next = next, population
		best = bestIn(population)
		generation++
	}

	fmt.Printf("目標 %016b\n", target)
	fmt.Printf("世代 0 の最良適応度 %d/%d\n", initialScore, geneBits)
	fmt.Printf("世代 %d の最良個体 %016b（適応度 %d/%d）\n",
		generation, best, fitness(best), geneBits)
	if best != target {
		os.Exit(1)
	}
}
