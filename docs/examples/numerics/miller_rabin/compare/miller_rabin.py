BASES = (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37)
UINT64_MAX = (1 << 64) - 1


def is_prime(n: int) -> bool:
    if n > UINT64_MAX:
        raise ValueError("入力は u64 の範囲に収めてください")
    if n < 2:
        return False
    for p in BASES:
        if n == p:
            return True
        if n % p == 0:
            return False

    n_minus_one = n - 1
    d, s = n_minus_one, 0
    while (d & 1) == 0:
        d >>= 1
        s += 1

    for base in BASES:
        x = pow(base, d, n)
        if x in (1, n_minus_one):
            continue
        for _ in range(1, s):
            x = x * x % n
            if x == n_minus_one:
                break
            if x == 1:
                return False
        else:
            return False
    return True


if __name__ == "__main__":
    samples = (0, 1, 2, 37, 561, 341550071728321, UINT64_MAX - 58, UINT64_MAX)
    for n in samples:
        print(f"{n}: {str(is_prime(n)).lower()}")
