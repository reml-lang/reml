package main

import "fmt"

type Point struct{ X, Y int }

type IntegralImage struct {
	width, height int
	sums          []int64
}

func buildIntegralImage(pixels []int64, width, height int) IntegralImage {
	if width <= 0 || height <= 0 || len(pixels) != width*height {
		panic("画像の幅・高さと画素数が一致しません")
	}
	stride := width + 1
	sums := make([]int64, stride*(height+1))
	for y := 0; y < height; y++ {
		var rowSum int64
		for x := 0; x < width; x++ {
			rowSum += pixels[y*width+x]
			above := y*stride + x + 1
			sums[above+stride] = sums[above] + rowSum
		}
	}
	return IntegralImage{width, height, sums}
}

func (image IntegralImage) rectangleSum(topLeft, bottomRight Point) (int64, bool) {
	x0, y0 := topLeft.X, topLeft.Y
	x1, y1 := bottomRight.X, bottomRight.Y
	if x0 < 0 || y0 < 0 || x1 < x0 || y1 < y0 || x1 > image.width || y1 > image.height {
		return 0, false
	}
	stride := image.width + 1
	s := image.sums
	return s[y1*stride+x1] - s[y0*stride+x1] - s[y1*stride+x0] + s[y0*stride+x0], true
}

func main() {
	image := buildIntegralImage([]int64{1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12}, 4, 3)
	queries := []struct {
		label                string
		topLeft, bottomRight Point
	}{
		{"画像全体", Point{0, 0}, Point{4, 3}},
		{"中央下の 2×2", Point{1, 1}, Point{3, 3}},
		{"左上の 2×2", Point{0, 0}, Point{2, 2}},
		{"空の範囲", Point{2, 1}, Point{2, 3}},
		{"画像外の範囲", Point{3, 0}, Point{5, 2}},
	}
	for _, q := range queries {
		if value, ok := image.rectangleSum(q.topLeft, q.bottomRight); ok {
			fmt.Printf("%s = %d\n", q.label, value)
		} else {
			fmt.Printf("%s = 無効\n", q.label)
		}
	}
}
