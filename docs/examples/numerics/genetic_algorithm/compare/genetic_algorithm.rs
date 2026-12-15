use std::mem;
use std::process::ExitCode;

const GENE_BITS: u32 = 16;
const INDEX_BITS: u32 = 5;
const POPULATION_SIZE: usize = 1 << INDEX_BITS;
const MAX_GENERATIONS: usize = 100;
const TARGET: u16 = 0b1011_0010_1010_1101;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_word(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        word ^ (word >> 31)
    }
}

fn fitness(gene: u16) -> u32 {
    GENE_BITS - (gene ^ TARGET).count_ones()
}

fn fitter(a: u16, b: u16) -> u16 {
    if fitness(a) >= fitness(b) {
        a
    } else {
        b
    }
}

fn select_parent(population: &[u16], draw: u64) -> u16 {
    let mask = (POPULATION_SIZE - 1) as u64;
    let i = (draw & mask) as usize;
    let j = ((draw >> INDEX_BITS) & mask) as usize;
    fitter(population[i], population[j])
}

fn offspring(a: u16, b: u16, from_a: u16, mutation: u64) -> u16 {
    let child = (a & from_a) | (b & !from_a);
    if mutation & 3 == 0 {
        let bit = (mutation >> 2) & u64::from(GENE_BITS - 1);
        child ^ (1_u16 << bit)
    } else {
        child
    }
}

fn best_in(population: &[u16]) -> u16 {
    population.iter().copied().reduce(fitter).unwrap()
}

fn main() -> ExitCode {
    let mut rng = SplitMix64(42);
    let mut population: Vec<u16> = (0..POPULATION_SIZE)
        .map(|_| rng.next_word() as u16)
        .collect();
    let mut next = vec![0; POPULATION_SIZE];
    let mut best = best_in(&population);
    let initial_score = fitness(best);
    let mut generation = 0;

    while generation < MAX_GENERATIONS && best != TARGET {
        next[0] = best;
        for slot in next.iter_mut().skip(1) {
            let a = select_parent(&population, rng.next_word());
            let b = select_parent(&population, rng.next_word());
            let from_a = rng.next_word() as u16;
            let mutation = rng.next_word();
            *slot = offspring(a, b, from_a, mutation);
        }
        mem::swap(&mut population, &mut next);
        best = best_in(&population);
        generation += 1;
    }

    println!("目標 {TARGET:016b}");
    println!("世代 0 の最良適応度 {initial_score}/{GENE_BITS}");
    println!(
        "世代 {generation} の最良個体 {best:016b}（適応度 {}/{GENE_BITS}）",
        fitness(best)
    );
    ExitCode::from(u8::from(best != TARGET))
}
