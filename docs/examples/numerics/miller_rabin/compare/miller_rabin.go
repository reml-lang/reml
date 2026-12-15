package main

import (
	"fmt"
	"math/bits"
)

var bases = [...]uint64{2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37}

func mulMod(a, b, n uint64) uint64 {
	hi, lo := bits.Mul64(a, b)
	return bits.Rem64(hi, lo, n)
}

func powMod(base, exponent, n uint64) uint64 {
	power := uint64(1)
	for factor := base % n; exponent != 0; exponent >>= 1 {
		if exponent&1 != 0 {
			power = mulMod(power, factor, n)
		}
		factor = mulMod(factor, factor, n)
	}
	return power
}

func passesBase(n, base, d uint64, s int) bool {
	x := powMod(base, d, n)
	if x == 1 || x == n-1 {
		return true
	}
	for i := 1; i < s; i++ {
		x = mulMod(x, x, n)
		if x == n-1 {
			return true
		}
		if x == 1 {
			return false
		}
	}
	return false
}

func isPrime(n uint64) bool {
	if n < 2 {
		return false
	}
	for _, p := range bases {
		if n == p {
			return true
		}
		if n%p == 0 {
			return false
		}
	}

	s := bits.TrailingZeros64(n - 1)
	d := (n - 1) >> s
	for _, base := range bases {
		if !passesBase(n, base, d, s) {
			return false
		}
	}
	return true
}

func main() {
	const maxUint64 = ^uint64(0)
	samples := [...]uint64{0, 1, 2, 37, 561, 341550071728321, maxUint64 - 58, maxUint64}
	for _, n := range samples {
		fmt.Printf("%d: %t\n", n, isPrime(n))
	}
}
