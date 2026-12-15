use std::borrow::Cow;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidSequence {
    Error,
    Replace,
}

/// 入力に相対的な最初の不正列の開始位置。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidUtf8 {
    pub offset: usize,
    pub incomplete: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreamError {
    InvalidUtf8(InvalidUtf8),
    ChunkLimit,
    OutputLimit(usize),
    Terminal,
}

impl StreamError {
    pub fn message(self) -> &'static str {
        match self {
            Self::InvalidUtf8(error) if error.incomplete => "incomplete UTF-8 sequence",
            Self::InvalidUtf8(_) => "byte sequence is not valid UTF-8",
            Self::ChunkLimit => "UTF-8 chunk exceeds max_chunk_bytes",
            Self::OutputLimit(_) => "decoded text exceeds max_output_bytes",
            Self::Terminal => "UTF-8 decoder is terminal",
        }
    }

    pub fn offset(self) -> Option<usize> {
        match self {
            Self::InvalidUtf8(error) => Some(error.offset),
            Self::OutputLimit(limit) => Some(limit),
            _ => None,
        }
    }
}

/// チャンク間で未完列と入出力のバイト数を保持する。
#[derive(Debug, PartialEq)]
pub struct IncrementalDecoder {
    pending: Vec<u8>,
    committed_input: usize,
    output_bytes: usize,
    max_output_bytes: usize,
    max_chunk_bytes: usize,
    invalid: InvalidSequence,
    terminal: bool,
}

impl IncrementalDecoder {
    pub fn new(max_output_bytes: usize, max_chunk_bytes: usize, invalid: InvalidSequence) -> Self {
        Self {
            pending: Vec::new(),
            committed_input: 0,
            output_bytes: 0,
            max_output_bytes,
            max_chunk_bytes,
            invalid,
            terminal: false,
        }
    }

    pub fn is_terminal(&self) -> bool {
        self.terminal
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Result<String, StreamError> {
        if self.terminal {
            return Err(StreamError::Terminal);
        }
        if chunk.len() > self.max_chunk_bytes {
            self.terminal = true;
            return Err(StreamError::ChunkLimit);
        }
        let input = if self.pending.is_empty() {
            Cow::Borrowed(chunk)
        } else {
            let mut pending = std::mem::take(&mut self.pending);
            pending.extend_from_slice(chunk);
            Cow::Owned(pending)
        };
        let result = self.decode(&input, false).map(|(decoded, consumed)| {
            self.pending.extend_from_slice(&input[consumed..]);
            decoded
        });
        self.terminal = result.is_err();
        result
    }

    pub fn finish(&mut self) -> Result<String, StreamError> {
        if self.terminal {
            return Err(StreamError::Terminal);
        }
        self.terminal = true;
        let pending = std::mem::take(&mut self.pending);
        self.decode(&pending, true).map(|(decoded, _)| decoded)
    }

    fn decode(&mut self, input: &[u8], eof: bool) -> Result<(String, usize), StreamError> {
        let (text, consumed) = decode_prefix(input, self.invalid, eof).map_err(|mut error| {
            error.offset = self.committed_input.saturating_add(error.offset);
            StreamError::InvalidUtf8(error)
        })?;
        if text.len() > self.max_output_bytes - self.output_bytes {
            return Err(StreamError::OutputLimit(self.max_output_bytes));
        }
        self.output_bytes += text.len();
        self.committed_input = self.committed_input.saturating_add(consumed);
        Ok((text.into_owned(), consumed))
    }
}

/// 確定済みの文字列とその入力バイト数を返す。終端より前では未完列を残す。
pub fn decode_prefix(
    input: &[u8],
    invalid: InvalidSequence,
    eof: bool,
) -> Result<(Cow<'_, str>, usize), InvalidUtf8> {
    let first_error = match std::str::from_utf8(input) {
        Ok(valid) => return Ok((Cow::Borrowed(valid), input.len())),
        Err(error) => error,
    };
    if first_error.error_len().is_none() && !eof {
        let consumed = first_error.valid_up_to();
        return Ok((Cow::Borrowed(valid_prefix(input, consumed)), consumed));
    }
    if invalid == InvalidSequence::Error {
        return Err(InvalidUtf8 {
            offset: first_error.valid_up_to(),
            incomplete: first_error.error_len().is_none(),
        });
    }

    let mut text = String::with_capacity(input.len());
    let mut consumed = 0;
    let mut error = first_error;
    loop {
        text.push_str(valid_prefix(&input[consumed..], error.valid_up_to()));
        consumed += error.valid_up_to();
        match error.error_len() {
            Some(width) => consumed += width,
            None if eof => consumed = input.len(),
            None => break,
        }
        text.push('\u{FFFD}');
        match std::str::from_utf8(&input[consumed..]) {
            Ok(valid) => {
                text.push_str(valid);
                consumed = input.len();
                break;
            }
            Err(next) => error = next,
        }
    }
    Ok((Cow::Owned(text), consumed))
}

fn valid_prefix(input: &[u8], length: usize) -> &str {
    std::str::from_utf8(&input[..length]).expect("Utf8Error::valid_up_to が確認した範囲")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_utf8_matches_whole_input() {
        let fixtures: &[&[u8]] = &[
            b"",
            "é🙂日".as_bytes(),
            b"A\xe3\x81",
            b"A\xe3\x81B",
            b"\xf0\x9f\xff\xe3\x81",
            b"\xed\xa0\x80\xf4\x90\x80\x80\xc0\xaf",
            b"\xef\xbb\xbfX\xe3\x81Y",
        ];
        for &bytes in fixtures {
            for mode in [InvalidSequence::Replace, InvalidSequence::Error] {
                let expected = decode_prefix(bytes, mode, true).map(|(text, _)| text.into_owned());
                for split in 0..=bytes.len() {
                    let actual = decode_prefix(&bytes[..split], mode, false).and_then(
                        |(prefix, consumed)| match decode_prefix(&bytes[consumed..], mode, true) {
                            Ok((suffix, _)) => Ok(prefix.into_owned() + &suffix),
                            Err(mut error) => {
                                error.offset += consumed;
                                Err(error)
                            }
                        },
                    );
                    assert_eq!(actual, expected, "{bytes:02x?}, {mode:?}, {split}");

                    let mut decoder = IncrementalDecoder::new(usize::MAX, usize::MAX, mode);
                    let streamed = decoder.feed(&bytes[..split]).and_then(|mut text| {
                        text.push_str(&decoder.feed(&bytes[split..])?);
                        text.push_str(&decoder.finish()?);
                        Ok(text)
                    });
                    assert_eq!(
                        streamed,
                        expected.clone().map_err(StreamError::InvalidUtf8),
                        "{bytes:02x?}, {mode:?}, {split}",
                    );
                }
                match mode {
                    InvalidSequence::Replace => assert_eq!(
                        expected.unwrap(),
                        String::from_utf8_lossy(bytes),
                        "{bytes:02x?}"
                    ),
                    InvalidSequence::Error => assert_eq!(
                        expected.map_err(|error| error.offset),
                        std::str::from_utf8(bytes)
                            .map(str::to_owned)
                            .map_err(|error| error.valid_up_to()),
                        "{bytes:02x?}"
                    ),
                }
            }
        }
    }

    #[test]
    fn incremental_decoder_terminal_errors_do_not_discard_earlier_output() {
        let mut decoder = IncrementalDecoder::new(3, 2, InvalidSequence::Replace);
        let first = decoder.feed(b"A").unwrap();
        assert_eq!(decoder.feed(b"\xe3\x81").unwrap(), "");
        assert_eq!(decoder.feed(b"B"), Err(StreamError::OutputLimit(3)));
        assert_eq!(decoder.finish(), Err(StreamError::Terminal));
        assert_eq!(first, "A");

        let mut decoder = IncrementalDecoder::new(3, 2, InvalidSequence::Error);
        assert_eq!(decoder.feed(b"abc"), Err(StreamError::ChunkLimit));
        assert_eq!(decoder.finish(), Err(StreamError::Terminal));
    }
}
