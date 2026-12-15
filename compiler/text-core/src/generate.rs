//! 添字から得た Unicode スカラ値を順に UTF-8 へ格納する。

use crate::MAX_TEXT_BYTES;

pub enum CapacityError {
    Overflow,
    Allocation,
}

impl CapacityError {
    pub fn collect_failure(self) -> (&'static str, &'static str) {
        match self {
            Self::Overflow => ("CapacityOverflow", "生成する文字列が容量の範囲外です"),
            Self::Allocation => ("OutOfMemory", "文字列の領域を確保できません"),
        }
    }
}

pub enum GenerateError<E> {
    Capacity(CapacityError),
    Callback(E),
}

pub fn generate<E>(
    count: i128,
    mut init: impl FnMut(i64) -> Result<char, E>,
) -> Result<String, GenerateError<E>> {
    let length = usize::try_from(count)
        .ok()
        .filter(|length| *length <= MAX_TEXT_BYTES)
        .ok_or(GenerateError::Capacity(CapacityError::Overflow))?;
    let mut text = String::new();
    text.try_reserve_exact(length)
        .map_err(|_| GenerateError::Capacity(CapacityError::Allocation))?;
    for index in 0..length {
        let scalar = init(index as i64).map_err(GenerateError::Callback)?;
        let next_len = text.len() + scalar.len_utf8();
        if next_len > MAX_TEXT_BYTES {
            return Err(GenerateError::Capacity(CapacityError::Overflow));
        }
        if next_len > text.capacity() {
            let capacity = next_len.max(text.capacity() * 2).min(MAX_TEXT_BYTES);
            text.try_reserve_exact(capacity - text.len())
                .map_err(|_| GenerateError::Capacity(CapacityError::Allocation))?;
        }
        text.push(scalar);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_limit_uses_encoded_bytes_and_stops_generation() {
        let mut calls = 0;
        let at_limit = MAX_TEXT_BYTES / '🙂'.len_utf8();
        let result = generate((at_limit + 2) as i128, |index| {
            assert_eq!(index, calls as i64);
            calls += 1;
            Ok::<_, ()>('🙂')
        });
        assert!(matches!(
            result,
            Err(GenerateError::Capacity(CapacityError::Overflow))
        ));
        assert_eq!(calls, at_limit + 1);
    }
}
