//! CSV record decoding shared by the codec and table import.

use std::io::{self, BufRead};

const DEFAULT_MAX_RECORD_BYTES: usize = 1024 * 1024;
const DEFAULT_MAX_FIELD_BYTES: usize = 256 * 1024;
const DEFAULT_MAX_FIELDS: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct CsvError {
    pub code: &'static str,
    pub message: String,
    pub io_kind: Option<io::ErrorKind>,
    pub record_number: Option<usize>,
    pub byte_offset: Option<usize>,
    pub can_continue: bool,
}

impl CsvError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            io_kind: None,
            record_number: None,
            byte_offset: None,
            can_continue: false,
        }
    }

    fn at_byte(mut self, byte_offset: usize) -> Self {
        self.byte_offset = Some(byte_offset);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvPosition {
    pub line: usize,
    pub byte_offset: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CsvReadMode {
    #[default]
    FailFast,
    RecoverRecord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvOptions {
    pub delimiter: u8,
    pub quote: u8,
    pub allow_crlf: bool,
    pub max_record_bytes: usize,
    pub max_field_bytes: usize,
    pub max_fields: usize,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self {
            delimiter: b',',
            quote: b'"',
            allow_crlf: true,
            max_record_bytes: DEFAULT_MAX_RECORD_BYTES,
            max_field_bytes: DEFAULT_MAX_FIELD_BYTES,
            max_fields: DEFAULT_MAX_FIELDS,
        }
    }
}

impl CsvOptions {
    pub fn validate(self) -> Result<Self, CsvError> {
        if self.delimiter == self.quote
            || !self.delimiter.is_ascii()
            || !self.quote.is_ascii()
            || self.delimiter.is_ascii_control()
            || self.quote.is_ascii_control()
            || self.max_record_bytes == 0
            || self.max_field_bytes == 0
            || self.max_fields == 0
        {
            return Err(CsvError::new(
                "std.encode.csv.invalid_options",
                "CSV options are invalid",
            ));
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsvReader<R> {
    input: R,
    position: CsvPosition,
    record_number: usize,
    state: CsvState,
    options: CsvOptions,
    mode: CsvReadMode,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CsvState {
    Reading,
    EndOfInput,
    Failed {
        record_number: usize,
        byte_offset: usize,
    },
}

impl<R: BufRead> CsvReader<R> {
    pub fn new(input: R, options: CsvOptions) -> Result<Self, CsvError> {
        Self::with_mode(input, options, CsvReadMode::FailFast)
    }

    pub fn with_mode(input: R, options: CsvOptions, mode: CsvReadMode) -> Result<Self, CsvError> {
        Ok(Self {
            input,
            position: CsvPosition {
                line: 1,
                byte_offset: 0,
            },
            record_number: 1,
            state: CsvState::Reading,
            options: options.validate()?,
            mode,
        })
    }

    pub fn read_record(&mut self) -> Result<Option<Vec<String>>, CsvError> {
        match self.state {
            CsvState::Reading => {}
            CsvState::EndOfInput => return Ok(None),
            CsvState::Failed {
                record_number,
                byte_offset,
            } => {
                let mut error = CsvError::new(
                    "std.encode.csv.reader_terminal",
                    "CSV reader stopped after an earlier error",
                )
                .at_byte(byte_offset);
                error.record_number = Some(record_number);
                return Err(error);
            }
        }
        let record = match self.peek() {
            Ok(Some(_)) => self.parse_record(),
            Ok(None) => {
                self.state = CsvState::EndOfInput;
                return Ok(None);
            }
            Err(error) => Err(error),
        };
        let record_number = self.record_number;
        match record {
            Ok(record) => {
                self.record_number += 1;
                if let Some(mut error) = record.invalid_utf8 {
                    error.record_number = Some(record_number);
                    error.can_continue = true;
                    Err(error)
                } else {
                    Ok(Some(record.fields))
                }
            }
            Err(mut error) => {
                let byte_offset = *error.byte_offset.get_or_insert(self.position.byte_offset);
                error.record_number = Some(record_number);
                self.state = CsvState::Failed {
                    record_number,
                    byte_offset,
                };
                Err(error)
            }
        }
    }

    /// Current physical line (one-based) and byte offset (zero-based).
    pub fn position(&self) -> CsvPosition {
        self.position
    }

    fn peek(&mut self) -> Result<Option<u8>, CsvError> {
        loop {
            match self.input.fill_buf() {
                Ok(buffer) => return Ok(buffer.first().copied()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    let mut failure =
                        CsvError::new("std.encode.csv.read_failed", error.to_string());
                    failure.io_kind = Some(error.kind());
                    return Err(failure);
                }
            }
        }
    }

    fn consume(&mut self, byte: u8, start: usize) -> Result<(), CsvError> {
        if self.position.byte_offset - start >= self.options.max_record_bytes {
            return Err(CsvError::new(
                "std.encode.csv.record_limit_exceeded",
                "CSV record byte limit exceeded",
            ));
        }
        self.input.consume(1);
        self.position.byte_offset += 1;
        self.position.line += usize::from(byte == b'\n');
        Ok(())
    }

    fn parse_record(&mut self) -> Result<Record, CsvError> {
        let start = self.position.byte_offset;
        let mut record = Record::new(start);
        let mut quoted = false;
        let mut after_quote = false;
        let mut at_field_start = true;
        loop {
            let Some(byte) = self.peek()? else {
                if quoted {
                    return Err(CsvError::new(
                        "std.encode.csv.unclosed_quote",
                        "CSV quoted field was not closed",
                    ));
                }
                record.finish_field(&self.options, self.mode)?;
                self.state = CsvState::EndOfInput;
                return Ok(record);
            };
            let offset = self.position.byte_offset;
            self.consume(byte, start)?;
            if quoted {
                if byte == self.options.quote {
                    if self.peek()? == Some(self.options.quote) {
                        self.consume(byte, start)?;
                        record.field.extend([byte, byte]);
                        record.escaped_quotes += 1;
                    } else {
                        quoted = false;
                        after_quote = true;
                    }
                } else {
                    record.field.push(byte);
                }
            } else if at_field_start && byte == self.options.quote {
                quoted = true;
                at_field_start = false;
                record.field_start = self.position.byte_offset;
            } else if byte == self.options.delimiter {
                record.finish_field(&self.options, self.mode)?;
                record.field_start = self.position.byte_offset;
                at_field_start = true;
                after_quote = false;
            } else if byte == b'\n' {
                record.finish_field(&self.options, self.mode)?;
                return Ok(record);
            } else if byte == b'\r' {
                if !self.options.allow_crlf || self.peek()? != Some(b'\n') {
                    return Err(CsvError::new(
                        "std.encode.csv.invalid_line_ending",
                        "CSV contains an invalid CR line ending",
                    )
                    .at_byte(offset));
                }
                self.consume(b'\n', start)?;
                record.finish_field(&self.options, self.mode)?;
                return Ok(record);
            } else if after_quote {
                return Err(CsvError::new(
                    "std.encode.csv.trailing_after_quote",
                    "data follows a closed CSV quote",
                )
                .at_byte(offset));
            } else if byte == self.options.quote {
                return Err(CsvError::new(
                    "std.encode.csv.unexpected_quote",
                    "CSV quote occurs inside an unquoted field",
                )
                .at_byte(offset));
            } else {
                record.field.push(byte);
                at_field_start = false;
            }
            if record.field.len() - record.escaped_quotes > self.options.max_field_bytes {
                return Err(CsvError::new(
                    "std.encode.csv.field_limit_exceeded",
                    "CSV field byte limit exceeded",
                )
                .at_byte(offset));
            }
        }
    }
}

struct Record {
    fields: Vec<String>,
    field: Vec<u8>,
    field_start: usize,
    escaped_quotes: usize,
    invalid_utf8: Option<CsvError>,
}

impl Record {
    fn new(start: usize) -> Self {
        Self {
            fields: Vec::new(),
            field: Vec::new(),
            field_start: start,
            escaped_quotes: 0,
            invalid_utf8: None,
        }
    }

    fn finish_field(&mut self, options: &CsvOptions, mode: CsvReadMode) -> Result<(), CsvError> {
        if self.fields.len() >= options.max_fields {
            return Err(CsvError::new(
                "std.encode.csv.field_count_exceeded",
                "CSV field count limit exceeded",
            )
            .at_byte(self.field_start));
        }

        // 二重化された引用符も残した入力表現で検査し、元のバイト位置を返す。
        let value = match std::str::from_utf8(&self.field) {
            Ok(value) if self.escaped_quotes == 0 => value.to_owned(),
            Ok(value) => {
                let quote = [options.quote];
                let doubled = [options.quote; 2];
                value.replace(
                    std::str::from_utf8(&doubled).unwrap(),
                    std::str::from_utf8(&quote).unwrap(),
                )
            }
            Err(invalid) => {
                let error = CsvError::new(
                    "std.encode.csv.invalid_utf8",
                    "CSV field is not valid UTF-8",
                )
                .at_byte(self.field_start + invalid.valid_up_to());
                if mode == CsvReadMode::FailFast {
                    return Err(error);
                }
                self.invalid_utf8.get_or_insert(error);
                String::new()
            }
        };
        self.fields.push(value);
        self.field.clear();
        self.escaped_quotes = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn recovers_at_a_complete_boundary_with_original_byte_offset() {
        let input = b"\"has\"\"quote\xff\nsecond\",discard\r\nafter,ok";
        let mut reader = CsvReader::with_mode(
            BufReader::with_capacity(1, &input[..]),
            CsvOptions::default(),
            CsvReadMode::RecoverRecord,
        )
        .unwrap();

        let error = reader.read_record().unwrap_err();
        assert_eq!(error.code, "std.encode.csv.invalid_utf8");
        assert_eq!(error.record_number, Some(1));
        assert_eq!(error.byte_offset, Some(11));
        assert!(error.can_continue);
        assert_eq!(
            reader.read_record().unwrap(),
            Some(vec!["after".into(), "ok".into()])
        );
        assert_eq!(reader.read_record().unwrap(), None);
        assert_eq!(reader.read_record().unwrap(), None);
    }

    #[test]
    fn malformed_suffix_prevents_recovery_after_invalid_utf8() {
        let input = b"\xff,\"unclosed\nnext,line";
        let mut reader = CsvReader::with_mode(
            &input[..],
            CsvOptions::default(),
            CsvReadMode::RecoverRecord,
        )
        .unwrap();
        let error = reader.read_record().unwrap_err();
        assert_eq!(error.code, "std.encode.csv.unclosed_quote");
        assert_eq!(error.record_number, Some(1));
        assert_eq!(error.byte_offset, Some(input.len()));
        assert!(!error.can_continue);
        let terminal = reader.read_record().unwrap_err();
        assert_eq!(terminal.code, "std.encode.csv.reader_terminal");
        assert_eq!(terminal.record_number, error.record_number);
        assert_eq!(terminal.byte_offset, error.byte_offset);
        assert!(!terminal.can_continue);
    }

    #[test]
    fn default_stops_at_the_first_invalid_field() {
        let input = b"ok,row\n\xff,\"unclosed";
        let mut reader = CsvReader::new(&input[..], CsvOptions::default()).unwrap();
        assert_eq!(
            reader.read_record().unwrap(),
            Some(vec!["ok".into(), "row".into()])
        );
        let error = reader.read_record().unwrap_err();
        assert_eq!(error.code, "std.encode.csv.invalid_utf8");
        assert_eq!(error.record_number, Some(2));
        assert_eq!(error.byte_offset, Some(7));
        assert!(!error.can_continue);
        assert_eq!(
            reader.read_record().unwrap_err().code,
            "std.encode.csv.reader_terminal"
        );
    }
}
