//! `bytes` と `Json` の中身を読む標準関数。契約、型検査、MIR、ネイティブランタイムで同じ名前と計算を使う。

pub const BYTES_LEN: &str = "std.text.bytes.len";
pub const BYTES_GET: &str = "std.text.bytes.get";
pub const BYTES_AT: &str = "std.text.bytes.at";

/// `bytes` を読む関数。`at` は `data[i]` と `for` の展開先でもある。
pub const BYTES: [&str; 3] = [BYTES_LEN, BYTES_GET, BYTES_AT];

/// `std.text.bytes.at` に範囲外の位置を渡したときの panic の文。
pub const BYTES_AT_PANIC: &str = "bytes index is out of range";

pub const JSON_GET: &str = "std.encode.json.get";
pub const JSON_ITEM: &str = "std.encode.json.item";
pub const JSON_ITEMS: &str = "std.encode.json.items";
pub const JSON_FIELDS: &str = "std.encode.json.fields";
pub const JSON_IS_NULL: &str = "std.encode.json.is_null";
pub const JSON_AS_BOOL: &str = "std.encode.json.as_bool";
pub const JSON_AS_INT: &str = "std.encode.json.as_int";
pub const JSON_AS_FLOAT: &str = "std.encode.json.as_float";
pub const JSON_AS_STRING: &str = "std.encode.json.as_string";

pub const JSON: [&str; 9] = [
    JSON_GET,
    JSON_ITEM,
    JSON_ITEMS,
    JSON_FIELDS,
    JSON_IS_NULL,
    JSON_AS_BOOL,
    JSON_AS_INT,
    JSON_AS_FLOAT,
    JSON_AS_STRING,
];

/// この一覧の宣言から型を作る関数か調べる。
pub fn contains(path: &str) -> bool {
    BYTES.contains(&path) || JSON.contains(&path) || BinaryNumber::from_path(path).is_some()
}

/// JSON の小数を、値を変えずに `int` にする。`3.0` は 3 になり、`2.5` や範囲外の値は `None` になる。
pub fn exact_integer(value: f64) -> Option<i64> {
    // `i64::MAX as f64` は 2^63 に丸まるため、上限は含めない。
    let limit = i64::MIN as f64;
    (value.fract() == 0.0 && value >= limit && value < -limit).then_some(value as i64)
}

/// `bytes` の途中から数値を読む `std.encode.binary.read_*`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryNumber {
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    F32,
    F64,
}

/// 読み取った数値。`uint` になるのは `read_u64` だけ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Number {
    Int(i64),
    UInt(u64),
    Float(f64),
}

impl BinaryNumber {
    pub const ALL: [Self; 9] = [
        Self::I8,
        Self::U16,
        Self::I16,
        Self::U32,
        Self::I32,
        Self::U64,
        Self::I64,
        Self::F32,
        Self::F64,
    ];

    pub fn path(self) -> &'static str {
        match self {
            Self::I8 => "std.encode.binary.read_i8",
            Self::U16 => "std.encode.binary.read_u16",
            Self::I16 => "std.encode.binary.read_i16",
            Self::U32 => "std.encode.binary.read_u32",
            Self::I32 => "std.encode.binary.read_i32",
            Self::U64 => "std.encode.binary.read_u64",
            Self::I64 => "std.encode.binary.read_i64",
            Self::F32 => "std.encode.binary.read_f32",
            Self::F64 => "std.encode.binary.read_f64",
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|number| number.path() == path)
    }

    pub fn width(self) -> usize {
        match self {
            Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::U64 | Self::I64 | Self::F64 => 8,
        }
    }

    /// `at` から読む。`byte` は位置のバイトを返し、範囲外では `None` を返す。
    pub fn read(
        self,
        at: i64,
        little_endian: bool,
        byte: impl Fn(usize) -> Option<u8>,
    ) -> Option<Number> {
        let start = usize::try_from(at).ok()?;
        let width = self.width();
        let mut bits = 0_u64;
        for offset in 0..width {
            let shift = if little_endian { offset } else { width - 1 - offset };
            bits |= u64::from(byte(start.checked_add(offset)?)?) << (8 * shift);
        }
        Some(match self {
            Self::I8 => Number::Int((bits as u8 as i8).into()),
            Self::U16 | Self::U32 => Number::Int(bits as i64),
            Self::I16 => Number::Int((bits as u16 as i16).into()),
            Self::I32 => Number::Int((bits as u32 as i32).into()),
            Self::I64 => Number::Int(bits as i64),
            Self::U64 => Number::UInt(bits),
            Self::F32 => Number::Float(f32::from_bits(bits as u32).into()),
            Self::F64 => Number::Float(f64::from_bits(bits)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_byte_order_and_reject_every_partial_read() {
        let data = [0x80, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0xff];
        let read = |number: BinaryNumber, at, little| {
            number.read(at, little, |index| data.get(index).copied())
        };
        assert_eq!(read(BinaryNumber::I8, 0, false), Some(Number::Int(-128)));
        assert_eq!(read(BinaryNumber::U16, 0, false), Some(Number::Int(0x8001)));
        assert_eq!(read(BinaryNumber::I16, 0, false), Some(Number::Int(-32767)));
        assert_eq!(read(BinaryNumber::I16, 0, true), Some(Number::Int(0x0180)));
        assert_eq!(read(BinaryNumber::U32, 1, true), Some(Number::Int(0x0403_0201)));
        assert_eq!(
            read(BinaryNumber::U64, 0, false),
            Some(Number::UInt(0x8001_0203_0405_0607))
        );
        for number in BinaryNumber::ALL {
            let last = (data.len() - number.width()) as i64;
            assert!(read(number, last, true).is_some());
            for at in [last + 1, -1, i64::MIN, i64::MAX] {
                assert_eq!(read(number, at, true), None, "{number:?} {at}");
            }
        }
        for value in [1.5_f32, -0.0, f32::INFINITY] {
            let bytes = value.to_le_bytes();
            let read = BinaryNumber::F32.read(0, true, |index| bytes.get(index).copied());
            assert_eq!(read, Some(Number::Float(value.into())));
        }
    }

    #[test]
    fn json_floats_become_integers_only_without_loss() {
        for (value, expected) in [
            (3.0, Some(3)),
            (-0.0, Some(0)),
            (2.5, None),
            (9_223_372_036_854_775_808.0, None),
            (-9_223_372_036_854_775_808.0, Some(i64::MIN)),
            (f64::NAN, None),
            (f64::INFINITY, None),
        ] {
            assert_eq!(exact_integer(value), expected, "{value}");
        }
    }
}
