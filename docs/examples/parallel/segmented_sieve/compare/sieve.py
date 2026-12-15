from concurrent.futures import ProcessPoolExecutor
from itertools import repeat

LIMIT = 10_000
SPAN = 128
WORKERS = 4


def base_primes():
    composite = [False] * 100
    primes = []
    for p in range(3, len(composite), 2):
        if composite[p]:
            continue
        primes.append(p)
        for n in range(p * p, len(composite), 2 * p):
            composite[n] = True
    return tuple(primes)


def count_segment(first, primes):
    end = min(first + SPAN, LIMIT)
    composite = 0
    for p in primes:
        if p * p >= end:
            break
        n = max(p * p, ((first + p - 1) // p) * p)
        if n % 2 == 0:
            n += p
        for multiple in range(n, end, 2 * p):
            composite |= 1 << ((multiple - first) // 2)
    return (end - first + 1) // 2 - bin(composite).count("1")


def main():
    primes = base_primes()
    with ProcessPoolExecutor(max_workers=WORKERS) as pool:
        counts = pool.map(
            count_segment, range(3, LIMIT, SPAN), repeat(primes), chunksize=4
        )
        total = 1 + sum(counts)
    print(f"10000 未満の素数は {total} 個")


if __name__ == "__main__":
    main()
