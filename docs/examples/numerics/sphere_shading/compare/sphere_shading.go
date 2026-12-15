package main

import (
	"fmt"
	"math"
	"strings"
)

type Vec3 struct {
	x, y, z float64
}

func (a Vec3) dot(b Vec3) float64 {
	return a.x*b.x + a.y*b.y + a.z*b.z
}

func main() {
	light := Vec3{-2.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0}
	const tones = ".:-=+*#%@"
	for row := -10; row <= 10; row++ {
		y := -float64(row) / 10
		var line strings.Builder
		for col := -20; col <= 20; col++ {
			x := float64(col) / 20
			r2 := x*x + y*y
			if r2 > 1 {
				line.WriteByte(' ')
				continue
			}
			normal := Vec3{x, y, math.Sqrt(1 - r2)}
			brightness := math.Min(1, math.Max(0, normal.dot(light)))
			index := int(brightness*float64(len(tones)-1) + 0.5)
			line.WriteByte(tones[index])
		}
		fmt.Println(line.String())
	}
}
