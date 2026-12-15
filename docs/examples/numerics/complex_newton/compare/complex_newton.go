package main

import (
	"errors"
	"fmt"
	"math"
	"math/cmplx"
)

func finite(x float64) bool {
	return !math.IsNaN(x) && !math.IsInf(x, 0)
}

func solve(z complex128, maxSteps int) (complex128, int, error) {
	for steps := 0; steps <= maxSteps; steps++ {
		z2 := z * z
		value := z2*z - 1
		if cmplx.Abs(value) <= 1e-12 {
			return z, steps, nil
		}
		if steps == maxSteps {
			break
		}

		derivative := 3 * z2
		if derivative == 0 {
			return 0, steps, errors.New("導関数がゼロです")
		}
		correction := value / derivative
		if !finite(real(correction)) || !finite(imag(correction)) {
			return 0, steps, errors.New("補正量が有限値になりませんでした")
		}
		z -= correction
	}
	return 0, maxSteps, errors.New("反復上限に達しました")
}

func main() {
	cases := []struct {
		start complex128
		limit int
	}{
		{2, 30}, {-0.5 + 1i, 30}, {-0.5 - 1i, 30}, {0, 30}, {2, 1},
	}
	for _, test := range cases {
		fmt.Printf("(%g, %g) 上限 %d 回 → ", real(test.start), imag(test.start), test.limit)
		root, steps, err := solve(test.start, test.limit)
		if err != nil {
			fmt.Println(err)
			continue
		}
		fmt.Printf("(%.10f, %.10f)（%d 回）\n", real(root), imag(root), steps)
	}
}
