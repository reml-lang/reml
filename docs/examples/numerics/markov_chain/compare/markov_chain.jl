const WEATHER = ("晴れ", "曇り", "雨")
const WEIGHTS = [
    6 2 0
    2 4 2
    1 3 4
]

mutable struct SplitMix64
    state::UInt64
end

function next_word!(rng::SplitMix64)
    rng.state += 0x9e3779b97f4a7c15
    word = rng.state
    word = (word ⊻ (word >> 30)) * 0xbf58476d1ce4e5b9
    word = (word ⊻ (word >> 27)) * 0x94d049bb133111eb
    return word ⊻ (word >> 31)
end

function main()
    thresholds = cumsum(WEIGHTS; dims=2)
    rng = SplitMix64(UInt64(1))
    state = 1
    println("0日目 $(WEATHER[state])")

    for day in 1:12
        draw = Int(next_word!(rng) >> 61)
        row = @view thresholds[state, :]
        candidate = findfirst(bound -> draw < bound, row)
        candidate === nothing && error("遷移の重みの合計が足りません")
        state = candidate
        println("$(day)日目 $(WEATHER[state])")
    end
end

main()
