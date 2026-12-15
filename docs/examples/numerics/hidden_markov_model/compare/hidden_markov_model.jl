using Printf

const INITIAL = [0.6, 0.4]
const TRANSITION = [0.8 0.2; 0.2 0.8]
const EMISSION = [0.8 0.2; 0.2 0.8]

function viterbi(observations)
    days = length(observations)
    if days == 0
        return Int[], 1.0
    end

    scores = INITIAL .* view(EMISSION, :, observations[1] + 1)
    previous = Matrix{Int}(undef, length(INITIAL), days)

    for day in 2:days
        # 各列は同じ遷移先へ向かう候補。行番号が遷移元になる。
        candidates = scores .* TRANSITION
        best_scores, origins = findmax(candidates; dims=1)
        scores = vec(best_scores) .* view(EMISSION, :, observations[day] + 1)
        previous[:, day] .= getindex.(vec(origins), 1)
    end

    probability, state = findmax(scores)
    path = Vector{Int}(undef, days)
    for day in days:-1:2
        path[day] = state
        state = previous[state, day]
    end
    path[1] = state
    return path, probability
end

function main()
    observations = [1, 1, 0, 1, 1, 0, 0]
    weather = ("晴れ", "雨")
    umbrella = ("なし", "あり")
    path, probability = viterbi(observations)
    for (day, (observed, state)) in enumerate(zip(observations, path))
        @printf("%d日目 傘=%s 推定=%s\n", day, umbrella[observed + 1], weather[state])
    end
    @printf("経路と観測の同時確率 %.10f\n", probability)
end

main()
