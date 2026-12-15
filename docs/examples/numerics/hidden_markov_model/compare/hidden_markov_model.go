package main

import "fmt"

const states = 2

var initial = [states]float64{0.6, 0.4}
var transition = [states][states]float64{{0.8, 0.2}, {0.2, 0.8}}
var emission = [states][2]float64{{0.8, 0.2}, {0.2, 0.8}}

func viterbi(observations []int) ([]int, float64) {
	if len(observations) == 0 {
		return []int{}, 1.0
	}
	scores := make([]float64, states)
	nextScores := make([]float64, states)
	previous := make([][states]int, len(observations))
	for state := range scores {
		scores[state] = initial[state] * emission[state][observations[0]]
	}

	for day := 1; day < len(observations); day++ {
		observed := observations[day]
		for state := range nextScores {
			bestFrom, bestScore := 0, scores[0]*transition[0][state]
			for origin := 1; origin < states; origin++ {
				candidate := scores[origin] * transition[origin][state]
				if candidate > bestScore {
					bestFrom, bestScore = origin, candidate
				}
			}
			nextScores[state] = bestScore * emission[state][observed]
			previous[day][state] = bestFrom
		}
		scores, nextScores = nextScores, scores
	}

	state := 0
	for candidate, score := range scores {
		if score > scores[state] {
			state = candidate
		}
	}
	probability := scores[state]
	path := make([]int, len(observations))
	for day := len(path) - 1; day > 0; day-- {
		path[day] = state
		state = previous[day][state]
	}
	path[0] = state
	return path, probability
}

func main() {
	observations := []int{1, 1, 0, 1, 1, 0, 0}
	weather := [2]string{"晴れ", "雨"}
	umbrella := [2]string{"なし", "あり"}
	path, probability := viterbi(observations)
	for day, observed := range observations {
		fmt.Printf("%d日目 傘=%s 推定=%s\n", day+1, umbrella[observed], weather[path[day]])
	}
	fmt.Printf("経路と観測の同時確率 %.10f\n", probability)
}
