from operator import itemgetter


INITIAL = (0.6, 0.4)
TRANSITION = ((0.8, 0.2), (0.2, 0.8))
EMISSION = ((0.8, 0.2), (0.2, 0.8))


def viterbi(observations):
    if not observations:
        return [], 1.0

    states = range(len(INITIAL))
    scores = [INITIAL[state] * EMISSION[state][observations[0]] for state in states]
    previous = []

    for observed in observations[1:]:
        next_scores = []
        parents = []
        for state in states:
            parent, score = max(
                ((origin, scores[origin] * TRANSITION[origin][state]) for origin in states),
                key=itemgetter(1),
            )
            parents.append(parent)
            next_scores.append(score * EMISSION[state][observed])
        previous.append(parents)
        scores = next_scores

    state = max(states, key=scores.__getitem__)
    probability = scores[state]
    path = [state]
    for parents in reversed(previous):
        state = parents[state]
        path.append(state)
    path.reverse()
    return path, probability


def main():
    observations = [1, 1, 0, 1, 1, 0, 0]
    weather = ("晴れ", "雨")
    umbrella = ("なし", "あり")
    path, probability = viterbi(observations)
    for day, (observed, state) in enumerate(zip(observations, path), start=1):
        print(f"{day}日目 傘={umbrella[observed]} 推定={weather[state]}")
    print(f"経路と観測の同時確率 {probability:.10f}")


if __name__ == "__main__":
    main()
