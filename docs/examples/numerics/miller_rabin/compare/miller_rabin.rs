const BASES: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];

fn mul_mod(a: u64, b: u64, n: u64) -> u64 {
    (u128::from(a) * u128::from(b) % u128::from(n)) as u64
}

fn pow_mod(base: u64, mut exponent: u64, n: u64) -> u64 {
    let mut power = 1;
    let mut factor = base % n;
    while exponent != 0 {
        if exponent & 1 != 0 {
            power = mul_mod(power, factor, n);
        }
        factor = mul_mod(factor, factor, n);
        exponent >>= 1;
    }
    power
}

fn passes_base(n: u64, base: u64, d: u64, s: u32) -> bool {
    let mut x = pow_mod(base, d, n);
    if x == 1 || x == n - 1 {
        return true;
    }
    for _ in 1..s {
        x = mul_mod(x, x, n);
        if x == n - 1 {
            return true;
        }
        if x == 1 {
            return false;
        }
    }
    false
}

fn is_prime(n: u64) -> bool {
    if n < 2 {
        return false;
    }
    for p in BASES {
        if n == p {
            return true;
        }
        if n % p == 0 {
            return false;
        }
    }

    let s = (n - 1).trailing_zeros();
    let d = (n - 1) >> s;
    BASES.into_iter().all(|base| passes_base(n, base, d, s))
}

fn main() {
    for n in [0, 1, 2, 37, 561, 341550071728321, u64::MAX - 58, u64::MAX] {
        println!("{n}: {}", is_prime(n));
    }
}
