package main

import (
	"fmt"
	"math"
	"math/cmplx"
)

func show(label string, value complex128) {
	sign := "+"
	if imag(value) < 0 {
		sign = "-"
	}
	fmt.Printf("%s = %g %s %gi\n", label, real(value), sign, math.Abs(imag(value)))
}

func divide(z, w complex128) (complex128, bool) {
	if w == 0 {
		return 0, false
	}
	return z / w, true
}

func showQuotient(label string, z, w complex128) {
	if value, ok := divide(z, w); ok {
		show(label, value)
	} else {
		fmt.Printf("%s は未定義です\n", label)
	}
}

func main() {
	z, w := 3+4i, 1-2i
	show("z", z)
	show("w", w)
	show("z + w", z+w)
	show("z - w", z-w)
	show("z * w", z*w)
	showQuotient("z / w", z, w)
	show("conj(z)", cmplx.Conj(z))
	fmt.Printf("|z|^2 = %g\n", real(z)*real(z)+imag(z)*imag(z))
	showQuotient("z / 0", z, 0)
}
