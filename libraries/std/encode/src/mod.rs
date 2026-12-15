//! 符号化、バイナリ、CSV、JSON の値変換と上限検査。

use std::fmt;
use std::marker::PhantomData;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine as _;
use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};

use reml_runtime_core::csv::CsvReader as SharedCsvReader;
pub use reml_runtime_core::csv::{CsvError, CsvOptions, CsvReadMode};

const DEFAULT_MAX_DECODED_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_MAX_BINARY_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_MAX_JSON_DEPTH: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LetterCase {
    #[default]
    Lower,
    Upper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonDecodeOptions {
    pub max_input_bytes: usize,
    pub max_depth: usize,
    pub reject_duplicate_keys: bool,
}

impl Default for JsonDecodeOptions {
    fn default() -> Self {
        Self {
            max_input_bytes: DEFAULT_MAX_JSON_BYTES,
            max_depth: DEFAULT_MAX_JSON_DEPTH,
            reject_duplicate_keys: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonWriteOptions {
    pub pretty: bool,
    pub sort_keys: bool,
    pub max_output_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JsonLimits {
    pub max_depth: usize,
    pub max_input_bytes: usize,
}

impl Default for JsonLimits {
    fn default() -> Self {
        Self {
            max_depth: DEFAULT_MAX_JSON_DEPTH,
            max_input_bytes: DEFAULT_MAX_JSON_BYTES,
        }
    }
}

impl Default for JsonWriteOptions {
    fn default() -> Self {
        Self {
            pretty: false,
            sort_keys: true,
            max_output_bytes: DEFAULT_MAX_JSON_BYTES,
        }
    }
}

pub trait JsonDecode: Sized {
    fn decode_json(value: crate::data::json::Json) -> Result<Self, CodecError>;
}

pub trait JsonEncode {
    fn encode_json(&self) -> Result<crate::data::json::Json, CodecError>;
}

impl JsonDecode for crate::data::json::Json {
    fn decode_json(value: crate::data::json::Json) -> Result<Self, CodecError> {
        Ok(value)
    }
}

impl JsonEncode for crate::data::json::Json {
    fn encode_json(&self) -> Result<crate::data::json::Json, CodecError> {
        Ok(self.clone())
    }
}

#[derive(Clone, Debug)]
pub struct JsonDecoder<T> {
    options: JsonDecodeOptions,
    terminal: bool,
    marker: PhantomData<fn() -> T>,
}

impl<T: JsonDecode> JsonDecoder<T> {
    pub fn new(options: JsonDecodeOptions) -> Result<Self, CodecError> {
        validate_json_decode_options(options)?;
        Ok(Self {
            options,
            terminal: false,
            marker: PhantomData,
        })
    }

    pub fn decode(&mut self, text: &str) -> Result<T, CodecError> {
        if self.terminal {
            return Err(CodecError::new(
                "std.encode.json.decoder_terminal",
                "JSON decoder is terminal",
            ));
        }
        let result = json_decode(text, self.options);
        if result.is_err() {
            self.terminal = true;
        }
        result
    }
}

#[derive(Debug)]
pub struct JsonEncoder<T> {
    options: JsonWriteOptions,
    output: Vec<u8>,
    terminal: bool,
    marker: PhantomData<fn() -> T>,
}

impl<T: JsonEncode> JsonEncoder<T> {
    pub fn new(options: JsonWriteOptions) -> Result<Self, CodecError> {
        validate_json_write_options(options)?;
        Ok(Self {
            options,
            output: Vec::new(),
            terminal: false,
            marker: PhantomData,
        })
    }

    pub fn encode(&mut self, value: &T) -> Result<&[u8], CodecError> {
        if self.terminal {
            return Err(CodecError::new(
                "std.encode.json.encoder_terminal",
                "JSON encoder is terminal",
            ));
        }
        match json_encode(value, self.options) {
            Ok(text) => {
                self.output.clear();
                self.output.extend_from_slice(text.as_bytes());
                Ok(&self.output)
            }
            Err(error) => {
                self.terminal = true;
                Err(error)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    Big,
    Little,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base64Alphabet {
    Standard,
    UrlSafe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Base64Options {
    pub alphabet: Base64Alphabet,
    pub padding: bool,
    pub ignore_whitespace: bool,
    pub max_decoded_bytes: usize,
}

impl Default for Base64Options {
    fn default() -> Self {
        Self {
            alphabet: Base64Alphabet::Standard,
            padding: true,
            ignore_whitespace: false,
            max_decoded_bytes: DEFAULT_MAX_DECODED_BYTES,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodecError {
    pub code: &'static str,
    pub message: String,
}

impl CodecError {
    pub(super) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<CsvError> for CodecError {
    fn from(error: CsvError) -> Self {
        Self::new(error.code, error.message)
    }
}

fn base64_engine(options: Base64Options) -> &'static base64::engine::GeneralPurpose {
    match (options.alphabet, options.padding) {
        (Base64Alphabet::Standard, true) => &STANDARD,
        (Base64Alphabet::Standard, false) => &STANDARD_NO_PAD,
        (Base64Alphabet::UrlSafe, true) => &URL_SAFE,
        (Base64Alphabet::UrlSafe, false) => &URL_SAFE_NO_PAD,
    }
}

pub fn base64_encode(bytes: &[u8], options: Base64Options) -> String {
    base64_engine(options).encode(bytes)
}

pub fn base64_decode(text: &str, options: Base64Options) -> Result<Vec<u8>, CodecError> {
    if options.max_decoded_bytes == 0 {
        return Err(CodecError::new(
            "std.encode.base64.invalid_limit",
            "decoded byte limit must be positive",
        ));
    }
    let compact;
    let input = if options.ignore_whitespace {
        compact = text
            .bytes()
            .filter(|byte| !byte.is_ascii_whitespace())
            .collect::<Vec<_>>();
        compact.as_slice()
    } else {
        text.as_bytes()
    };
    let upper_bound = input.len().saturating_add(3) / 4 * 3;
    if upper_bound > options.max_decoded_bytes.saturating_add(2) {
        return Err(CodecError::new(
            "std.encode.base64.limit_exceeded",
            "decoded byte limit exceeded",
        ));
    }
    let decoded = base64_engine(options)
        .decode(input)
        .map_err(|_| CodecError::new("std.encode.base64.invalid_input", "invalid base64 input"))?;
    if decoded.len() > options.max_decoded_bytes {
        return Err(CodecError::new(
            "std.encode.base64.limit_exceeded",
            "decoded byte limit exceeded",
        ));
    }
    Ok(decoded)
}

pub fn hex_encode(bytes: &[u8], case: LetterCase) -> String {
    const LOWER: &[u8; 16] = b"0123456789abcdef";
    const UPPER: &[u8; 16] = b"0123456789ABCDEF";
    let alphabet = match case {
        LetterCase::Lower => LOWER,
        LetterCase::Upper => UPPER,
    };
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        output.push(alphabet[(byte >> 4) as usize] as char);
        output.push(alphabet[(byte & 0x0f) as usize] as char);
    }
    output
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>, CodecError> {
    if !text.len().is_multiple_of(2) {
        return Err(CodecError::new(
            "std.encode.hex.odd_length",
            "hex input must contain an even number of digits",
        ));
    }
    if text.len() / 2 > DEFAULT_MAX_DECODED_BYTES {
        return Err(CodecError::new(
            "std.encode.hex.limit_exceeded",
            "decoded byte limit exceeded",
        ));
    }
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(CodecError::new(
            "std.encode.hex.invalid_digit",
            "hex input contains a non-hex digit",
        )),
    };
    text.as_bytes()
        .chunks_exact(2)
        .map(|pair| Ok((digit(pair[0])? << 4) | digit(pair[1])?))
        .collect()
}

pub(super) fn validate_json_decode_options(options: JsonDecodeOptions) -> Result<(), CodecError> {
    if options.max_input_bytes == 0 || options.max_depth == 0 {
        return Err(CodecError::new(
            "std.encode.json.invalid_options",
            "JSON byte and depth limits must be positive",
        ));
    }
    Ok(())
}

fn validate_json_write_options(options: JsonWriteOptions) -> Result<(), CodecError> {
    if options.max_output_bytes == 0 {
        return Err(CodecError::new(
            "std.encode.json.invalid_options",
            "JSON output byte limit must be positive",
        ));
    }
    Ok(())
}

pub(super) fn json_options_from_limits(
    limits: JsonLimits,
) -> Result<JsonDecodeOptions, CodecError> {
    if limits.max_depth == 0 || limits.max_input_bytes == 0 {
        return Err(CodecError::new(
            "std.encode.json.invalid_limits",
            "JSON byte and depth limits must be positive",
        ));
    }
    Ok(JsonDecodeOptions {
        max_input_bytes: limits.max_input_bytes,
        max_depth: limits.max_depth,
        reject_duplicate_keys: true,
    })
}

struct JsonSeed {
    depth: usize,
    options: JsonDecodeOptions,
}

impl<'de> DeserializeSeed<'de> for JsonSeed {
    type Value = serde_json::Value;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        if self.depth > self.options.max_depth {
            return Err(serde::de::Error::custom("JSON_DEPTH_LIMIT"));
        }
        deserializer.deserialize_any(JsonVisitor {
            depth: self.depth,
            options: self.options,
        })
    }
}

struct JsonVisitor {
    depth: usize,
    options: JsonDecodeOptions,
}

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = serde_json::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a bounded JSON value")
    }

    fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Number(value.into()))
    }

    fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
        serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| E::custom("JSON_NON_FINITE_NUMBER"))
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
        Ok(serde_json::Value::String(value))
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(serde_json::Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(JsonSeed {
            depth: self.depth + 1,
            options: self.options,
        })? {
            values.push(value);
        }
        Ok(serde_json::Value::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut values = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if self.options.reject_duplicate_keys && values.contains_key(&key) {
                return Err(serde::de::Error::custom("JSON_DUPLICATE_KEY"));
            }
            let value = map.next_value_seed(JsonSeed {
                depth: self.depth + 1,
                options: self.options,
            })?;
            values.insert(key, value);
        }
        Ok(serde_json::Value::Object(values))
    }
}

pub fn json_decode<T: JsonDecode>(text: &str, options: JsonDecodeOptions) -> Result<T, CodecError> {
    validate_json_decode_options(options)?;
    if text.len() > options.max_input_bytes {
        return Err(CodecError::new(
            "std.encode.json.input_limit_exceeded",
            "JSON input byte limit exceeded",
        ));
    }
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let parsed = JsonSeed { depth: 1, options }
        .deserialize(&mut deserializer)
        .and_then(|value| {
            deserializer.end()?;
            Ok(value)
        })
        .map_err(|error| {
            let message = error.to_string();
            let code = if message.contains("JSON_DUPLICATE_KEY") {
                "std.encode.json.duplicate_key"
            } else if message.contains("JSON_DEPTH_LIMIT") {
                "std.encode.json.depth_limit_exceeded"
            } else {
                "std.encode.json.invalid_input"
            };
            CodecError::new(code, message)
        })?;
    T::decode_json(crate::data::json::Json::from_serde(parsed))
}

pub fn json_encode<T: JsonEncode>(
    value: &T,
    options: JsonWriteOptions,
) -> Result<String, CodecError> {
    validate_json_write_options(options)?;
    // serde_json's default map is lexicographically ordered. Accept sort_keys=false to preserve its semantics.
    let json = value.encode_json()?;
    let output = if options.pretty {
        serde_json::to_string_pretty(json.as_serde())
    } else {
        serde_json::to_string(json.as_serde())
    }
    .map_err(|error| CodecError::new("std.encode.json.encode_failed", error.to_string()))?;
    if output.len() > options.max_output_bytes {
        return Err(CodecError::new(
            "std.encode.json.output_limit_exceeded",
            "JSON output byte limit exceeded",
        ));
    }
    Ok(output)
}

pub fn json_parse(text: &str, limits: JsonLimits) -> Result<crate::data::json::Json, CodecError> {
    json_decode(text, json_options_from_limits(limits)?)
}

pub fn json_read<T: JsonDecode>(bytes: &[u8], options: JsonDecodeOptions) -> Result<T, CodecError> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        CodecError::new("std.encode.json.invalid_input", "input must be UTF-8 Text")
    })?;
    json_decode(text, options)
}

pub fn json_write<T: JsonEncode>(
    writer: &mut BinaryWriter,
    value: &T,
    options: JsonWriteOptions,
) -> Result<(), CodecError> {
    let text = json_encode(value, options)?;
    writer.append(text.as_bytes())
}

pub trait BinaryDecode: Sized {
    fn decode(bytes: &[u8], endian: Endian) -> Result<(Self, usize), CodecError>;
}

pub trait BinaryEncode {
    fn encode(&self, endian: Endian) -> Result<Vec<u8>, CodecError>;
}

macro_rules! binary_integer {
    ($ty:ty, $size:expr) => {
        impl BinaryDecode for $ty {
            fn decode(bytes: &[u8], endian: Endian) -> Result<(Self, usize), CodecError> {
                let prefix = bytes.get(..$size).ok_or_else(|| {
                    CodecError::new(
                        "std.encode.binary.unexpected_eof",
                        "binary input ended before the value",
                    )
                })?;
                let mut fixed = [0_u8; $size];
                fixed.copy_from_slice(prefix);
                Ok((
                    match endian {
                        Endian::Big => <$ty>::from_be_bytes(fixed),
                        Endian::Little => <$ty>::from_le_bytes(fixed),
                    },
                    $size,
                ))
            }
        }
        impl BinaryEncode for $ty {
            fn encode(&self, endian: Endian) -> Result<Vec<u8>, CodecError> {
                Ok(match endian {
                    Endian::Big => self.to_be_bytes(),
                    Endian::Little => self.to_le_bytes(),
                }
                .to_vec())
            }
        }
    };
}

binary_integer!(u16, 2);
binary_integer!(u32, 4);
binary_integer!(u64, 8);
binary_integer!(i16, 2);
binary_integer!(i32, 4);
binary_integer!(i64, 8);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BinaryReader {
    bytes: Vec<u8>,
    cursor: usize,
}

impl BinaryReader {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            cursor: 0,
        }
    }

    pub fn read<T: BinaryDecode>(&mut self, endian: Endian) -> Result<T, CodecError> {
        let (value, consumed) = T::decode(&self.bytes[self.cursor..], endian)?;
        self.cursor = self.cursor.checked_add(consumed).ok_or_else(|| {
            CodecError::new(
                "std.encode.binary.offset_overflow",
                "binary reader offset overflow",
            )
        })?;
        Ok(value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BinaryWriter {
    bytes: Vec<u8>,
    max_bytes: usize,
}

impl Default for BinaryWriter {
    fn default() -> Self {
        Self {
            bytes: Vec::new(),
            max_bytes: DEFAULT_MAX_BINARY_BYTES,
        }
    }
}

impl BinaryWriter {
    pub fn write<T: BinaryEncode>(&mut self, value: &T, endian: Endian) -> Result<(), CodecError> {
        let encoded = value.encode(endian)?;
        self.append(&encoded)
    }

    pub(super) fn append(&mut self, encoded: &[u8]) -> Result<(), CodecError> {
        let total = self.bytes.len().checked_add(encoded.len()).ok_or_else(|| {
            CodecError::new(
                "std.encode.binary.limit_exceeded",
                "binary output byte limit exceeded",
            )
        })?;
        if total > self.max_bytes {
            return Err(CodecError::new(
                "std.encode.binary.limit_exceeded",
                "binary output byte limit exceeded",
            ));
        }
        self.bytes.try_reserve(encoded.len()).map_err(|_| {
            CodecError::new(
                "std.encode.binary.allocation_failed",
                "binary output allocation failed",
            )
        })?;
        self.bytes.extend_from_slice(encoded);
        Ok(())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub fn csv_write_record(
    writer: &mut BinaryWriter,
    fields: impl IntoIterator<Item = String>,
    options: CsvOptions,
) -> Result<(), CodecError> {
    let options = options.validate()?;
    let fields = fields.into_iter().collect::<Vec<_>>();
    if fields.len() > options.max_fields {
        return Err(CodecError::new(
            "std.encode.csv.field_count_exceeded",
            "CSV field count limit exceeded",
        ));
    }
    let mut record = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        if field.len() > options.max_field_bytes {
            return Err(CodecError::new(
                "std.encode.csv.field_limit_exceeded",
                "CSV field byte limit exceeded",
            ));
        }
        if index != 0 {
            record.push(options.delimiter);
        }
        let quoted = field.as_bytes().iter().any(|byte| {
            *byte == options.delimiter || *byte == options.quote || matches!(*byte, b'\r' | b'\n')
        });
        if quoted {
            record.push(options.quote);
            for byte in field.as_bytes() {
                if *byte == options.quote {
                    record.push(options.quote);
                }
                record.push(*byte);
            }
            record.push(options.quote);
        } else {
            record.extend_from_slice(field.as_bytes());
        }
        if record.len() > options.max_record_bytes {
            return Err(CodecError::new(
                "std.encode.csv.record_limit_exceeded",
                "CSV record byte limit exceeded",
            ));
        }
    }
    record.push(b'\n');
    if record.len() > options.max_record_bytes {
        return Err(CodecError::new(
            "std.encode.csv.record_limit_exceeded",
            "CSV record byte limit exceeded",
        ));
    }
    writer.append(&record)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsvReader(SharedCsvReader<std::io::Cursor<Vec<u8>>>);

impl CsvReader {
    pub fn new(input: impl Into<Vec<u8>>, options: CsvOptions) -> Result<Self, CodecError> {
        Self::with_mode(input, options, CsvReadMode::FailFast).map_err(Into::into)
    }

    pub fn with_mode(
        input: impl Into<Vec<u8>>,
        options: CsvOptions,
        mode: CsvReadMode,
    ) -> Result<Self, CsvError> {
        SharedCsvReader::with_mode(std::io::Cursor::new(input.into()), options, mode).map(Self)
    }

    pub fn read_record(&mut self) -> Result<Option<Vec<String>>, CsvError> {
        self.0.read_record()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_canonical_bounded_and_strict() {
        assert_eq!(base64_encode(b"Reml", Base64Options::default()), "UmVtbA==");
        assert_eq!(
            base64_decode("UmVtbA==", Base64Options::default()).unwrap(),
            b"Reml"
        );
        assert_eq!(
            base64_decode("UmVt bA==", Base64Options::default())
                .unwrap_err()
                .code,
            "std.encode.base64.invalid_input"
        );
        let limited = Base64Options {
            max_decoded_bytes: 3,
            ..Base64Options::default()
        };
        assert_eq!(
            base64_decode("UmVtbA==", limited).unwrap_err().code,
            "std.encode.base64.limit_exceeded"
        );
    }

    #[test]
    fn binary_pilot_preserves_endian_and_short_read_state() {
        let mut reader = BinaryReader::new([0x12, 0x34, 0x56]);
        assert_eq!(reader.read::<u16>(Endian::Big).unwrap(), 0x1234);
        assert_eq!(
            reader.read::<u16>(Endian::Big).unwrap_err().code,
            "std.encode.binary.unexpected_eof"
        );
        assert_eq!(reader.cursor, 2);
        let mut writer = BinaryWriter::default();
        writer.write(&0x1234_u16, Endian::Little).unwrap();
        assert_eq!(writer.as_bytes(), &[0x34, 0x12]);
        writer.max_bytes = writer.bytes.len();
        assert_eq!(
            writer.write(&0x5678_u16, Endian::Big).unwrap_err().code,
            "std.encode.binary.limit_exceeded"
        );
        assert_eq!(writer.as_bytes(), &[0x34, 0x12]);
    }

    #[test]
    fn csv_handles_quotes_crlf_empty_record_and_terminal_error() {
        let mut reader = CsvReader::new(
            b"a,\"b,b\",\"c\"\"d\"\r\n\r\n".to_vec(),
            CsvOptions::default(),
        )
        .unwrap();
        assert_eq!(
            reader.read_record().unwrap(),
            Some(vec!["a".into(), "b,b".into(), "c\"d".into()])
        );
        assert_eq!(reader.read_record().unwrap(), Some(vec!["".into()]));
        assert_eq!(reader.read_record().unwrap(), None);

        let mut malformed = CsvReader::new(b"\"open".to_vec(), CsvOptions::default()).unwrap();
        assert_eq!(
            malformed.read_record().unwrap_err().code,
            "std.encode.csv.unclosed_quote"
        );
        assert_eq!(
            malformed.read_record().unwrap_err().code,
            "std.encode.csv.reader_terminal"
        );

        let mut trailing =
            CsvReader::new(b"\"closed\"x\n".to_vec(), CsvOptions::default()).unwrap();
        assert_eq!(
            trailing.read_record().unwrap_err().code,
            "std.encode.csv.trailing_after_quote"
        );
    }

    #[test]
    fn csv_limits_fail_closed() {
        let options = CsvOptions {
            max_record_bytes: 4,
            max_field_bytes: 3,
            max_fields: 2,
            ..CsvOptions::default()
        };
        let mut field = CsvReader::new(b"abcd\n".to_vec(), options).unwrap();
        assert_eq!(
            field.read_record().unwrap_err().code,
            "std.encode.csv.field_limit_exceeded"
        );
        let mut count = CsvReader::new(
            b"a,b,c\n".to_vec(),
            CsvOptions {
                max_record_bytes: 32,
                ..options
            },
        )
        .unwrap();
        assert_eq!(
            count.read_record().unwrap_err().code,
            "std.encode.csv.field_count_exceeded"
        );

        let mut exact = CsvReader::new(
            b"a\r\n".to_vec(),
            CsvOptions {
                max_record_bytes: 3,
                ..options
            },
        )
        .unwrap();
        assert_eq!(exact.read_record().unwrap(), Some(vec!["a".into()]));
        let mut oversized = CsvReader::new(
            b"ab\r\n".to_vec(),
            CsvOptions {
                max_record_bytes: 3,
                ..options
            },
        )
        .unwrap();
        assert_eq!(
            oversized.read_record().unwrap_err().code,
            "std.encode.csv.record_limit_exceeded"
        );
    }

    #[test]
    fn csv_writer_quotes_atomically_and_hex_is_canonical() {
        let mut writer = BinaryWriter::default();
        csv_write_record(
            &mut writer,
            ["a".into(), "b,b".into(), "c\"d".into()],
            CsvOptions::default(),
        )
        .unwrap();
        assert_eq!(writer.as_bytes(), b"a,\"b,b\",\"c\"\"d\"\n");

        let before = writer.as_bytes().to_vec();
        let limited = CsvOptions {
            max_record_bytes: 3,
            ..CsvOptions::default()
        };
        assert_eq!(
            csv_write_record(&mut writer, ["abcd".into()], limited)
                .unwrap_err()
                .code,
            "std.encode.csv.record_limit_exceeded"
        );
        assert_eq!(writer.as_bytes(), before);

        assert_eq!(hex_encode(&[0x00, 0xab, 0xff], LetterCase::Lower), "00abff");
        assert_eq!(hex_encode(&[0x00, 0xab, 0xff], LetterCase::Upper), "00ABFF");
        assert_eq!(hex_decode("00aBfF").unwrap(), [0x00, 0xab, 0xff]);
        assert_eq!(
            hex_decode("0").unwrap_err().code,
            "std.encode.hex.odd_length"
        );
        assert_eq!(
            hex_decode("xz").unwrap_err().code,
            "std.encode.hex.invalid_digit"
        );
    }

    #[test]
    fn json_typed_pilot_is_bounded_strict_and_terminal_after_error() {
        let options = JsonDecodeOptions::default();
        let value = json_decode::<crate::data::json::Json>(r#"{"b":2,"a":1}"#, options).unwrap();
        assert_eq!(
            json_encode(&value, JsonWriteOptions::default()).unwrap(),
            r#"{"a":1,"b":2}"#
        );
        assert_eq!(
            json_decode::<crate::data::json::Json>(r#"{"a":1,"a":2}"#, options)
                .unwrap_err()
                .code,
            "std.encode.json.duplicate_key"
        );
        assert_eq!(
            json_decode::<crate::data::json::Json>(
                "[[0]]",
                JsonDecodeOptions {
                    max_depth: 2,
                    ..options
                }
            )
            .unwrap_err()
            .code,
            "std.encode.json.depth_limit_exceeded"
        );
        let mut decoder = JsonDecoder::<crate::data::json::Json>::new(options).unwrap();
        assert!(decoder.decode("{").is_err());
        assert_eq!(
            decoder.decode("null").unwrap_err().code,
            "std.encode.json.decoder_terminal"
        );
        assert_eq!(
            json_encode(
                &crate::data::json::Json::string("long"),
                JsonWriteOptions {
                    max_output_bytes: 3,
                    ..JsonWriteOptions::default()
                }
            )
            .unwrap_err()
            .code,
            "std.encode.json.output_limit_exceeded"
        );
    }

    #[test]
    fn json_parse_stream_write_and_encoder_are_bounded_and_atomic() {
        let limits = JsonLimits {
            max_depth: 4,
            max_input_bytes: 64,
        };
        let value = json_parse(r#"{"b":2,"a":1}"#, limits).unwrap();
        assert_eq!(
            json_parse(
                r#"{"a":1,"a":2}"#,
                JsonLimits {
                    max_input_bytes: 64,
                    ..limits
                }
            )
            .unwrap_err()
            .code,
            "std.encode.json.duplicate_key"
        );
        assert_eq!(
            json_parse(
                "null",
                JsonLimits {
                    max_depth: 0,
                    ..limits
                }
            )
            .unwrap_err()
            .code,
            "std.encode.json.invalid_limits"
        );
        let read = json_read::<crate::data::json::Json>(br#"[2,1]"#, JsonDecodeOptions::default())
            .unwrap();
        assert_eq!(
            json_encode(&read, JsonWriteOptions::default()).unwrap(),
            "[2,1]"
        );

        let mut writer = BinaryWriter::default();
        json_write(&mut writer, &value, JsonWriteOptions::default()).unwrap();
        assert_eq!(writer.as_bytes(), br#"{"a":1,"b":2}"#);
        let before = writer.as_bytes().to_vec();
        assert_eq!(
            json_write(
                &mut writer,
                &value,
                JsonWriteOptions {
                    max_output_bytes: 3,
                    ..JsonWriteOptions::default()
                }
            )
            .unwrap_err()
            .code,
            "std.encode.json.output_limit_exceeded"
        );
        assert_eq!(writer.as_bytes(), before);

        let mut encoder =
            JsonEncoder::<crate::data::json::Json>::new(JsonWriteOptions::default()).unwrap();
        assert_eq!(encoder.encode(&value).unwrap(), br#"{"a":1,"b":2}"#);
    }
}
