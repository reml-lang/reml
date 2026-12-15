package main

import "fmt"

type weather int

const (
	sunny weather = iota
	cloudy
	rainy
)

var names = [3]string{sunny: "晴れ", cloudy: "曇り", rainy: "雨"}
var weights = [3][3]uint64{
	sunny:  {6, 2, 0},
	cloudy: {2, 4, 2},
	rainy:  {1, 3, 4},
}

type splitMix64 struct{ state uint64 }

func (rng *splitMix64) nextWord() uint64 {
	rng.state += 0x9e3779b97f4a7c15
	word := rng.state
	word = (word ^ (word >> 30)) * 0xbf58476d1ce4e5b9
	word = (word ^ (word >> 27)) * 0x94d049bb133111eb
	return word ^ (word >> 31)
}

func nextState(current weather, draw uint64) weather {
	var cumulative uint64
	for candidate, weight := range weights[current] {
		cumulative += weight
		if draw < cumulative {
			return weather(candidate)
		}
	}
	panic("遷移の重みの合計が足りません")
}

func main() {
	rng := splitMix64{state: 1}
	state := sunny
	fmt.Printf("0日目 %s\n", names[state])

	for day := 1; day <= 12; day++ {
		state = nextState(state, rng.nextWord()>>61)
		fmt.Printf("%d日目 %s\n", day, names[state])
	}
}
