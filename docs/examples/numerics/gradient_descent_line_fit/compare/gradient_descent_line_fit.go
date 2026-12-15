package main

import (
	"fmt"
	"os"
)

type Point struct{ X, Y float64 }
type Line struct{ Slope, Intercept float64 }

func meanSquaredError(points []Point, line Line) float64 {
	var sum float64
	for _, p := range points {
		err := line.Slope*p.X + line.Intercept - p.Y
		sum += err * err
	}
	return sum / float64(len(points))
}

func fitLine(points []Point, line Line, rate float64, steps int) (Line, bool) {
	if len(points) == 0 {
		return Line{}, false
	}
	scale := 2.0 / float64(len(points))
	for i := 0; i < steps; i++ {
		var slopeSum, interceptSum float64
		for _, p := range points {
			err := line.Slope*p.X + line.Intercept - p.Y
			slopeSum += err * p.X
			interceptSum += err
		}
		line.Slope -= rate * scale * slopeSum
		line.Intercept -= rate * scale * interceptSum
	}
	return line, true
}

func main() {
	points := []Point{{0, 1.2}, {1, 2.8}, {2, 5}, {3, 7.3}, {4, 8.7}}
	initial := Line{}
	line, ok := fitLine(points, initial, 0.05, 500)
	if !ok {
		fmt.Println("データ点がありません")
		os.Exit(1)
	}
	fmt.Printf("初期 MSE = %.4f\n", meanSquaredError(points, initial))
	fmt.Printf("y = %.4fx + %.4f\n", line.Slope, line.Intercept)
	fmt.Printf("最終 MSE = %.4f\n", meanSquaredError(points, line))
}
