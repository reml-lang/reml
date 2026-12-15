package main

import (
	"fmt"
	"math"
	"math/cmplx"
)

func dft(samples []complex128) []complex128 {
	size := len(samples)
	spectrum := make([]complex128, size)
	for k := range spectrum {
		step := -2 * math.Pi * float64(k) / float64(size)
		var sum complex128
		for n, sample := range samples {
			phase := cmplx.Rect(1, step*float64(n))
			sum += sample * phase
		}
		spectrum[k] = sum
	}
	return spectrum
}

func main() {
	samples := []complex128{1, 2, 3, 4}
	for k, value := range dft(samples) {
		fmt.Printf("X[%d] = (%.6f, %.6f)\n", k, real(value), imag(value))
	}
}
