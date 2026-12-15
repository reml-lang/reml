const BASES = [2n, 3n, 5n, 7n, 11n, 13n, 17n, 19n, 23n, 29n, 31n, 37n];
const UINT64_MAX = (1n << 64n) - 1n;

function powMod(base, exponent, n) {
    let power = 1n;
    for (let factor = base % n; exponent !== 0n; exponent >>= 1n) {
        if ((exponent & 1n) !== 0n) {
            power = power * factor % n;
        }
        factor = factor * factor % n;
    }
    return power;
}

function passesBase(n, base, d, s) {
    let x = powMod(base, d, n);
    if (x === 1n || x === n - 1n) {
        return true;
    }
    for (let i = 1; i < s; i++) {
        x = x * x % n;
        if (x === n - 1n) {
            return true;
        }
        if (x === 1n) {
            return false;
        }
    }
    return false;
}

function isPrime(n) {
    if (n > UINT64_MAX) {
        throw new RangeError("入力は u64 の範囲に収めてください");
    }
    if (n < 2n) {
        return false;
    }
    for (const p of BASES) {
        if (n === p) {
            return true;
        }
        if (n % p === 0n) {
            return false;
        }
    }

    let d = n - 1n;
    let s = 0;
    while ((d & 1n) === 0n) {
        d >>= 1n;
        s++;
    }
    return BASES.every((base) => passesBase(n, base, d, s));
}

const samples = [0n, 1n, 2n, 37n, 561n, 341550071728321n, UINT64_MAX - 58n, UINT64_MAX];
for (const n of samples) {
    console.log(`${n}: ${isPrime(n)}`);
}
