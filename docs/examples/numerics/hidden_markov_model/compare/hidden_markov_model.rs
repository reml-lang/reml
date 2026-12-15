use std::mem;

const STATES: usize = 2;
const INITIAL: [f64; STATES] = [0.6, 0.4];
const TRANSITION: [[f64; STATES]; STATES] = [[0.8, 0.2], [0.2, 0.8]];
const EMISSION: [[f64; 2]; STATES] = [[0.8, 0.2], [0.2, 0.8]];

fn best_state(scores: [f64; STATES]) -> (usize, f64) {
    scores
        .into_iter()
        .enumerate()
        .reduce(|best, candidate| {
            if candidate.1 > best.1 {
                candidate
            } else {
                best
            }
        })
        .expect("状態は少なくとも一つある")
}

fn viterbi(observations: &[usize]) -> (Vec<usize>, f64) {
    let Some((&first, rest)) = observations.split_first() else {
        return (Vec::new(), 1.0);
    };

    let mut scores = std::array::from_fn(|state| INITIAL[state] * EMISSION[state][first]);
    let mut next_scores = [0.0; STATES];
    let mut previous = vec![[0; STATES]; rest.len()];

    for (&observed, parents) in rest.iter().zip(&mut previous) {
        for (state, slot) in next_scores.iter_mut().enumerate() {
            let candidates =
                std::array::from_fn(|origin| scores[origin] * TRANSITION[origin][state]);
            let (origin, score) = best_state(candidates);
            *slot = score * EMISSION[state][observed];
            parents[state] = origin;
        }
        mem::swap(&mut scores, &mut next_scores);
    }

    let (mut state, probability) = best_state(scores);
    let mut path = vec![state; observations.len()];
    for (slot, parents) in path.iter_mut().zip(&previous).rev() {
        state = parents[state];
        *slot = state;
    }
    (path, probability)
}

fn main() {
    let observations = [1, 1, 0, 1, 1, 0, 0];
    let weather = ["晴れ", "雨"];
    let umbrella = ["なし", "あり"];
    let (path, probability) = viterbi(&observations);
    for (day, (&observed, state)) in observations.iter().zip(path).enumerate() {
        println!(
            "{}日目 傘={} 推定={}",
            day + 1,
            umbrella[observed],
            weather[state]
        );
    }
    println!("経路と観測の同時確率 {probability:.10}");
}
