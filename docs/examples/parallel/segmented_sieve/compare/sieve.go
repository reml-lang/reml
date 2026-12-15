package main

import (
	"fmt"
	"math/bits"
)

const limit, span, workers = 10000, 128, 4

func basePrimes() []int {
	var composite [100]bool
	var primes []int
	for p := 3; p < len(composite); p += 2 {
		if composite[p] {
			continue
		}
		primes = append(primes, p)
		for n := p * p; n < len(composite); n += 2 * p {
			composite[n] = true
		}
	}
	return primes
}

func countSegment(first int, primes []int) int {
	end := min(first+span, limit)
	var composite uint64
	for _, p := range primes {
		if p*p >= end {
			break
		}
		n := max(p*p, ((first+p-1)/p)*p)
		if n%2 == 0 {
			n += p
		}
		for ; n < end; n += 2 * p {
			composite |= uint64(1) << ((n - first) / 2)
		}
	}
	return (end-first+1)/2 - bits.OnesCount64(composite)
}

func main() {
	primes := basePrimes()
	jobs := make(chan int)
	subtotals := make(chan int, workers)
	for i := 0; i < workers; i++ {
		go func() {
			subtotal := 0
			for first := range jobs {
				subtotal += countSegment(first, primes)
			}
			subtotals <- subtotal
		}()
	}
	for first := 3; first < limit; first += span {
		jobs <- first
	}
	close(jobs)

	total := 1
	for i := 0; i < workers; i++ {
		total += <-subtotals
	}
	fmt.Printf("10000 未満の素数は %d 個\n", total)
}
