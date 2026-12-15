//! Reads language server frames over standard I/O.
//!
//! Reassembles one JSON-RPC frame at a time using its `Content-Length` header.

use std::io::{self, BufRead, Write};

use thiserror::Error;

/// Errors that can occur when reading an LSP frame.
#[derive(Debug, Error)]
pub enum LspFrameReadError {
    /// An I/O error.
    #[error("LSP フレームの読み取り中に I/O エラーが発生しました: {0}")]
    Io(#[from] io::Error),
    /// The `Content-Length` header is missing.
    #[error("LSP ヘッダーに Content-Length がありません")]
    MissingContentLength,
    /// The `Content-Length` header appeared more than once.
    #[error("LSP ヘッダーに Content-Length が複数回含まれています")]
    DuplicateContentLength,
    /// The `Content-Length` value is invalid.
    #[error("Content-Length の値 `{value}` を整数として解釈できません")]
    InvalidContentLength { value: String },
    /// A header line is invalid UTF-8.
    #[error("LSP ヘッダー行が UTF-8 ではありません")]
    InvalidHeaderEncoding,
}

/// Reads one LSP frame with a `Content-Length` header.
///
/// An empty line marks the end of the HTTP-style headers. The function
/// then reads and returns the number of bytes specified by `Content-Length`.
/// Returns `Ok(None)` when the reader is already at EOF.
///
/// # Examples
///
/// ```
/// use std::io::Cursor;
///
/// use reml_lsp::frame::read_lsp_frame;
///
/// let bytes = b"Content-Length: 2\r\n\r\n{}";
/// let mut reader = Cursor::new(bytes.as_slice());
/// let payload = read_lsp_frame(&mut reader).expect("read").expect("frame");
/// assert_eq!(payload, br"{}");
/// ```
///
/// # Errors
///
/// - The frame has no `Content-Length` header.
/// - The `Content-Length` value is not a valid integer.
/// - An I/O error occurs while reading the headers or body.
///
/// # Notes
///
/// - The caller owns the reader. The function consumes each frame through a mutable borrow.
/// - The returned `Vec<u8>` owns the body bytes and can be passed to a JSON decoder.
/// - A `Send` reader can move across threads. Reads through the mutable reference are sequential.
pub fn read_lsp_frame<R: BufRead>(reader: &mut R) -> Result<Option<Vec<u8>>, LspFrameReadError> {
    let mut content_length = None;
    let mut saw_header = false;

    loop {
        let mut line = Vec::new();
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 {
            if saw_header {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
            return Ok(None);
        }
        saw_header = true;

        if line == b"\r\n" || line == b"\n" {
            break;
        }

        let line =
            std::str::from_utf8(&line).map_err(|_| LspFrameReadError::InvalidHeaderEncoding)?;
        let line = line.trim_end_matches(['\r', '\n']);

        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if !name.eq_ignore_ascii_case("Content-Length") {
            continue;
        }
        if content_length.is_some() {
            return Err(LspFrameReadError::DuplicateContentLength);
        }
        let value = value.trim();
        let parsed =
            value
                .parse::<usize>()
                .map_err(|_| LspFrameReadError::InvalidContentLength {
                    value: value.to_string(),
                })?;
        content_length = Some(parsed);
    }

    let content_length = content_length.ok_or(LspFrameReadError::MissingContentLength)?;
    let mut payload = vec![0_u8; content_length];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

/// Writes a JSON-RPC payload as an LSP frame with a `Content-Length` header.
///
/// # Errors
///
/// - An I/O error occurs while writing the header or body.
pub fn write_lsp_frame<W: Write>(writer: &mut W, payload: &[u8]) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n", payload.len())?;
    writer.write_all(payload)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::{read_lsp_frame, write_lsp_frame, LspFrameReadError};

    #[test]
    fn read_lsp_frame_reads_payload() {
        let raw = b"Content-Length: 17\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{\"jsonrpc\":\"2.0\"}";
        let mut reader = Cursor::new(raw.as_slice());
        let actual = read_lsp_frame(&mut reader)
            .expect("frame read should succeed")
            .expect("frame should be present");
        assert_eq!(actual, b"{\"jsonrpc\":\"2.0\"}");
    }

    #[test]
    fn read_lsp_frame_returns_none_on_initial_eof() {
        let mut reader = Cursor::new(Vec::<u8>::new());
        let actual = read_lsp_frame(&mut reader).expect("EOF should not be an error");
        assert!(actual.is_none());
    }

    #[test]
    fn read_lsp_frame_rejects_missing_content_length() {
        let raw = b"Content-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{}";
        let mut reader = Cursor::new(raw.as_slice());
        let err = read_lsp_frame(&mut reader).expect_err("should reject missing Content-Length");
        assert!(matches!(err, LspFrameReadError::MissingContentLength));
    }

    #[test]
    fn write_lsp_frame_roundtrip_is_readable() {
        let mut encoded = Vec::new();
        write_lsp_frame(&mut encoded, b"{\"jsonrpc\":\"2.0\"}")
            .expect("frame write should succeed");
        let mut reader = Cursor::new(encoded);
        let actual = read_lsp_frame(&mut reader)
            .expect("roundtrip read should succeed")
            .expect("frame should exist");
        assert_eq!(actual, b"{\"jsonrpc\":\"2.0\"}");
    }
}
