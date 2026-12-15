package main

import (
	"fmt"
	"math"
	"math/cmplx"
)

func evaluate(coefficients []float64, z complex128) complex128 {
	var value complex128
	for _, a := range coefficients {
		value = value*z + complex(a, 0)
	}
	return value
}

func derivativeBound(coefficients []float64, radius float64) float64 {
	valueBound, slopeBound := 0.0, 0.0
	for _, a := range coefficients {
		slopeBound = slopeBound*radius + valueBound
		valueBound = valueBound*radius + math.Abs(a)
	}
	return slopeBound
}

func rayCrossing(a, b complex128) int {
	cross := real(a)*imag(b) - imag(a)*real(b)
	if imag(a) <= 0 && imag(b) > 0 && cross > 0 {
		return 1
	}
	if imag(a) > 0 && imag(b) <= 0 && cross < 0 {
		return -1
	}
	return 0
}

func countZeros(coefficients []float64, radius float64, samples int) (int, bool) {
	if !(radius > 0) || samples < 3 {
		return 0, false
	}

	step := 2 * math.Pi / float64(samples)
	margin := 1.25 * step * radius * derivativeBound(coefficients, radius)
	first := evaluate(coefficients, complex(radius, 0))
	current := first
	turns := 0
	for k := 0; k < samples; k++ {
		if !(cmplx.Abs(current) > margin) {
			return 0, false
		}
		next := first
		if k+1 < samples {
			next = evaluate(coefficients, cmplx.Rect(radius, step*float64(k+1)))
		}
		turns += rayCrossing(current, next)
		current = next
	}
	return turns, true
}

func main() {
	coefficients := []float64{1, 0, -3, 2}
	cases := [...]struct {
		radius  float64
		samples int
	}{{0.5, 32}, {1.0, 32}, {1.7, 96}, {2.0, 64}, {3.5, 48}}
	for _, test := range cases {
		if count, ok := countZeros(coefficients, test.radius, test.samples); ok {
			fmt.Printf("半径 %.1f の零点数 = %d\n", test.radius, count)
		} else {
			fmt.Printf("半径 %.1f の零点数は判定できません\n", test.radius)
		}
	}
}
