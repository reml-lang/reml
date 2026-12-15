from bisect import bisect_right
from itertools import accumulate


WEATHER = ("晴れ", "曇り", "雨")
WEIGHTS = (
    (6, 2, 0),
    (2, 4, 2),
    (1, 3, 4),
)
MASK = (1 << 64) - 1


def splitmix64(seed):
    state = seed
    while True:
        state = (state + 0x9E3779B97F4A7C15) & MASK
        word = ((state ^ (state >> 30)) * 0xBF58476D1CE4E5B9) & MASK
        word = ((word ^ (word >> 27)) * 0x94D049BB133111EB) & MASK
        yield word ^ (word >> 31)


def main():
    thresholds = tuple(tuple(accumulate(row)) for row in WEIGHTS)
    rng = splitmix64(1)
    state = 0
    print(f"0日目 {WEATHER[state]}")

    for day in range(1, 13):
        draw = next(rng) >> 61
        state = bisect_right(thresholds[state], draw)
        print(f"{day}日目 {WEATHER[state]}")


if __name__ == "__main__":
    main()
