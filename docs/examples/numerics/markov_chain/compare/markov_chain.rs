#[derive(Clone, Copy)]
enum Weather {
    Sunny = 0,
    Cloudy = 1,
    Rainy = 2,
}

impl Weather {
    fn name(self) -> &'static str {
        match self {
            Self::Sunny => "晴れ",
            Self::Cloudy => "曇り",
            Self::Rainy => "雨",
        }
    }
}

const STATES: [Weather; 3] = [Weather::Sunny, Weather::Cloudy, Weather::Rainy];
const WEIGHTS: [[u8; 3]; 3] = [[6, 2, 0], [2, 4, 2], [1, 3, 4]];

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

fn next_state(current: Weather, mut draw: u8) -> Weather {
    for (candidate, weight) in STATES.into_iter().zip(WEIGHTS[current as usize]) {
        if draw < weight {
            return candidate;
        }
        draw -= weight;
    }
    unreachable!("遷移の重みの合計が足りません")
}

fn main() {
    let mut rng = SplitMix64(1);
    let mut state = Weather::Sunny;
    println!("0日目 {}", state.name());

    for day in 1..=12 {
        state = next_state(state, (rng.next_word() >> 61) as u8);
        println!("{day}日目 {}", state.name());
    }
}
