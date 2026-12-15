use std::thread;

const LIMIT: usize = 10_000;
const SPAN: usize = 128;
const WORKERS: usize = 4;

fn base_primes() -> Vec<usize> {
    let mut composite = [false; 100];
    let mut primes = Vec::new();
    for p in (3..100).step_by(2) {
        if composite[p] {
            continue;
        }
        primes.push(p);
        for n in (p * p..100).step_by(2 * p) {
            composite[n] = true;
        }
    }
    primes
}

fn count_segment(first: usize, primes: &[usize]) -> usize {
    let end = (first + SPAN).min(LIMIT);
    let mut composite = 0_u64;
    for &p in primes.iter().take_while(|&&p| p * p < end) {
        let mut n = (p * p).max(first.div_ceil(p) * p);
        if n % 2 == 0 {
            n += p;
        }
        for n in (n..end).step_by(2 * p) {
            composite |= 1_u64 << ((n - first) / 2);
        }
    }
    (end - first).div_ceil(2) - composite.count_ones() as usize
}

fn main() {
    let primes = base_primes();
    let odd_primes: usize = thread::scope(|scope| {
        let primes = &primes;
        let workers: Vec<_> = (0..WORKERS)
            .map(|worker| {
                scope.spawn(move || {
                    (3 + worker * SPAN..LIMIT)
                        .step_by(WORKERS * SPAN)
                        .map(|first| count_segment(first, primes))
                        .sum::<usize>()
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .sum()
    });
    println!("10000 未満の素数は {} 個", 1 + odd_primes);
}
