package main

import "fmt"

type Row [2]int64
type Matrix [2]Row

func dot(a, b Row) int64 {
	return a[0]*b[0] + a[1]*b[1]
}

func multiply(a, b Matrix) Matrix {
	col0 := Row{b[0][0], b[1][0]}
	col1 := Row{b[0][1], b[1][1]}
	return Matrix{
		{dot(a[0], col0), dot(a[0], col1)},
		{dot(a[1], col0), dot(a[1], col1)},
	}
}

func matrixPower(factor Matrix, exponent int) Matrix {
	product := Matrix{{1, 0}, {0, 1}}
	for exponent > 0 {
		if exponent&1 != 0 {
			product = multiply(product, factor)
		}
		exponent >>= 1
		if exponent > 0 {
			factor = multiply(factor, factor)
		}
	}
	return product
}

func fibonacci(n int) (int64, bool) {
	if n < 0 || n > 92 {
		return 0, false
	}
	if n == 0 {
		return 0, true
	}
	return matrixPower(Matrix{{1, 1}, {1, 0}}, n-1)[0][0], true
}

func main() {
	for _, n := range []int{0, 1, 2, 10, 20, 50, 92, 93} {
		if value, ok := fibonacci(n); ok {
			fmt.Printf("F(%d) = %d\n", n, value)
		} else {
			fmt.Printf("F(%d) は int の計算範囲外です\n", n)
		}
	}
}
