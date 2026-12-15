//! 明示したシードから再現可能な乱数列を作る。

/// `RandomAlgorithm.Stable` が使う SplitMix64 の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StableRng {
    state: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IntRangeError {
    Empty = 0,
    Reversed = 1,
    Overflow = 2,
}

pub struct IntRange {
    start: i64,
    width: u64,
}

impl IntRange {
    pub fn new(start: i64, end: i64) -> Result<Self, IntRangeError> {
        use std::cmp::Ordering;
        match start.cmp(&end) {
            Ordering::Equal => Err(IntRangeError::Empty),
            Ordering::Greater => Err(IntRangeError::Reversed),
            Ordering::Less => Ok(Self {
                start,
                width: (i128::from(end) - i128::from(start)) as u64,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum WeightError {
    Empty = 0,
    NegativeWeight = 1,
    ZeroTotal = 2,
    Overflow = 3,
    RngUnavailable = 4,
}

impl StableRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    pub fn next_float(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / ((1_u64 << 53) as f64))
    }

    pub fn int_in(&mut self, range: IntRange) -> i64 {
        let zone = u64::MAX - (u64::MAX % range.width);
        loop {
            let word = self.next_u64();
            if word < zone {
                return (i128::from(range.start) + i128::from(word % range.width)) as i64;
            }
        }
    }

    /// 重みを検証してから、合計未満の抽選値に対応する列を選ぶ。
    pub fn weighted_index(
        &mut self,
        weights: impl Iterator<Item = Option<i64>> + Clone,
    ) -> Result<usize, WeightError> {
        let mut total = 0i64;
        let mut nonempty = false;
        for weight in weights.clone() {
            nonempty = true;
            let weight = weight.ok_or(WeightError::Overflow)?;
            if weight < 0 {
                return Err(WeightError::NegativeWeight);
            }
            total = total.checked_add(weight).ok_or(WeightError::Overflow)?;
        }
        if !nonempty {
            return Err(WeightError::Empty);
        }
        if total == 0 {
            return Err(WeightError::ZeroTotal);
        }
        let shift = (total - 1).leading_zeros();
        let mut draw = loop {
            let word = self.next_u64();
            let draw = word.checked_shr(shift).unwrap_or(0) as i64;
            if draw < total {
                break draw;
            }
        };
        for (index, weight) in weights.enumerate() {
            let weight = weight.expect("検証済みの重み");
            if draw < weight {
                return Ok(index);
            }
            draw -= weight;
        }
        unreachable!("検証済みの重みの合計は抽選値より大きい")
    }

    /// 1以上の上限に対して、剰余による偏りのない添字を返す。
    pub fn index_below(&mut self, width: usize) -> usize {
        debug_assert!(width > 0);
        let width = width as u64;
        let threshold = width.wrapping_neg() % width;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return (value % width) as usize;
            }
        }
    }

    /// Fisher–Yates で要素の位置を入れ替える。
    pub fn shuffle<T>(&mut self, values: &mut [T]) {
        for end in (1..values.len()).rev() {
            let chosen = self.index_below(end + 1);
            values.swap(end, chosen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_index_respects_every_boundary_in_each_weather_row() {
        for (weights, expected) in [
            ([6, 2, 0], [0, 0, 0, 0, 0, 0, 1, 1]),
            ([2, 4, 2], [0, 0, 1, 1, 1, 1, 2, 2]),
            ([1, 3, 4], [0, 1, 1, 1, 2, 2, 2, 2]),
        ] {
            let mut seen = [false; 8];
            for seed in 0..128 {
                let mut rng = StableRng::new(seed);
                let mut control = rng;
                let draw = (control.next_u64() >> 61) as usize;
                seen[draw] = true;
                assert_eq!(
                    rng.weighted_index(weights.into_iter().map(Some)),
                    Ok(expected[draw])
                );
                assert_eq!(rng, control);
            }
            assert_eq!(seen, [true; 8]);
        }
    }

    #[test]
    fn rejects_tickets_outside_the_weight_total() {
        let mut rng = StableRng::new(0);
        let mut control = rng;
        assert_eq!(control.next_u64() >> 61, 7);
        assert_eq!(control.next_u64() >> 61, 3);
        assert_eq!(rng.weighted_index([1, 2, 4].into_iter().map(Some)), Ok(2));
        assert_eq!(rng, control);
    }
}
