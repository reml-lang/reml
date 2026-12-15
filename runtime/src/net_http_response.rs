//! HTTP/1.x応答を読み取り、失敗時も受信済みの応答情報を保持する。

use super::{
    decode_http_response_headers, decode_http_response_status, HttpResponseDecodeError,
    HttpResponseParts,
};
use crate::net_error_abi::{HttpErrorKindTag, HttpRequestProgressTag};
use crate::net_http_stream::{is_cancelled, CANCELLED_KEY};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Read};

#[derive(Debug)]
pub(super) struct HttpResponseFailure {
    pub(super) error: HttpResponseDecodeError,
    pub(super) progress: HttpRequestProgressTag,
    pub(super) status: Option<i64>,
    pub(super) headers: Option<BTreeMap<String, String>>,
    pub(super) body_bytes: usize,
}

#[derive(Default)]
struct ResponseHead {
    started: bool,
    status: Option<i64>,
    headers: Option<BTreeMap<String, String>>,
}

pub(super) fn read_response(
    mut reader: impl BufRead,
    method: &str,
) -> Result<HttpResponseParts, HttpResponseFailure> {
    let mut head = ResponseHead::default();
    let mut body = Vec::new();
    match read_response_parts(&mut reader, method, &mut head, &mut body) {
        Ok(()) => Ok((
            head.status.expect("completed HTTP response has a status"),
            head.headers.expect("completed HTTP response has headers"),
            body,
        )),
        Err(error) => Err(HttpResponseFailure {
            error,
            progress: if head.started {
                HttpRequestProgressTag::ResponseStarted
            } else {
                HttpRequestProgressTag::PossiblySent
            },
            status: head.status,
            headers: head.headers,
            body_bytes: body.len(),
        }),
    }
}

fn read_response_parts(
    reader: &mut impl BufRead,
    method: &str,
    head: &mut ResponseHead,
    body: &mut Vec<u8>,
) -> Result<(), HttpResponseDecodeError> {
    let mut line = Vec::new();
    loop {
        let status_read = reader.read_until(b'\n', &mut line);
        head.started |= !line.is_empty();
        status_read.map_err(read_failure)?;
        if !line.ends_with(b"\n") {
            return Err(invalid_response(
                "http response header terminator not found",
            ));
        }

        let mut raw_head = line.clone();
        let status = decode_http_response_status(&String::from_utf8_lossy(&line));
        if let Ok(status) = status.as_ref() {
            if !is_interim(*status) {
                head.status = Some(*status);
            }
        }
        loop {
            line.clear();
            reader.read_until(b'\n', &mut line).map_err(read_failure)?;
            if is_empty_line(&line) {
                break;
            }
            if !line.ends_with(b"\n") {
                return Err(invalid_response(
                    "http response header terminator not found",
                ));
            }
            raw_head.extend_from_slice(&line);
        }

        let status = status?;
        let mut headers = BTreeMap::new();
        decode_http_response_headers(&String::from_utf8_lossy(&raw_head), &mut headers)?;
        if is_interim(status) {
            line.clear();
            continue;
        }
        head.headers = Some(headers);
        let headers = head.headers.as_ref().unwrap();

        if status == 101 {
            return Err(invalid_response("HTTP protocol switching is unsupported"));
        }
        if method == "HEAD" || matches!(status, 204 | 304) {
            return Ok(());
        }
        return read_body(reader, headers, body);
    }
}

fn is_interim(status: i64) -> bool {
    (100..200).contains(&status) && status != 101
}

fn is_empty_line(line: &[u8]) -> bool {
    matches!(line, b"\n" | b"\r\n")
}

fn read_body(
    reader: &mut impl BufRead,
    headers: &BTreeMap<String, String>,
    body: &mut Vec<u8>,
) -> Result<(), HttpResponseDecodeError> {
    let values = |name: &'static str| {
        headers.iter().filter_map(move |(key, value)| {
            key.eq_ignore_ascii_case(name).then_some(value.as_str())
        })
    };
    let mut transfer_encoding = values("transfer-encoding");
    if let Some(encoding) = transfer_encoding.next() {
        if values("content-length").next().is_some() {
            return Err(invalid_response(
                "HTTP response specifies competing body lengths",
            ));
        }
        if transfer_encoding.next().is_some() || !encoding.eq_ignore_ascii_case("chunked") {
            return Err(invalid_response(
                "HTTP response transfer coding is unsupported",
            ));
        }
        return read_chunks(reader, body);
    }

    let mut length = None;
    for value in values("content-length").flat_map(|value| value.split(',')) {
        let amount = value.trim_matches([' ', '\t']);
        let amount = amount
            .parse::<usize>()
            .ok()
            .filter(|_| amount.bytes().all(|byte| byte.is_ascii_digit()));
        let Some(amount) = amount else {
            return Err(invalid_response("HTTP response Content-Length is invalid"));
        };
        if length.is_some_and(|previous| previous != amount) {
            return Err(invalid_response("HTTP response Content-Length is invalid"));
        }
        length = Some(amount);
    }

    if let Some(length) = length {
        read_body_bytes(reader, body, length)?;
    } else {
        reader.read_to_end(body).map_err(read_failure)?;
    }
    Ok(())
}

fn read_chunks(
    reader: &mut impl BufRead,
    body: &mut Vec<u8>,
) -> Result<(), HttpResponseDecodeError> {
    let mut line = Vec::new();
    loop {
        line.clear();
        reader.read_until(b'\n', &mut line).map_err(read_failure)?;
        let Some(line_bytes) = line.strip_suffix(b"\r\n") else {
            return if line.ends_with(b"\n") {
                Err(invalid_response("HTTP chunk size line is invalid"))
            } else {
                Err(incomplete_response())
            };
        };
        let size = line_bytes
            .split(|byte| *byte == b';')
            .next()
            .unwrap_or_default();
        let size = std::str::from_utf8(size)
            .ok()
            .filter(|size| size.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|size| usize::from_str_radix(size, 16).ok())
            .ok_or_else(|| invalid_response("HTTP chunk size is invalid"))?;
        if size == 0 {
            loop {
                line.clear();
                reader.read_until(b'\n', &mut line).map_err(read_failure)?;
                if line == b"\r\n" {
                    return Ok(());
                }
                if !line.ends_with(b"\n") {
                    return Err(incomplete_response());
                }
                if !line.ends_with(b"\r\n") || !line.contains(&b':') {
                    return Err(invalid_response("HTTP chunk trailer is invalid"));
                }
            }
        }
        body.len()
            .checked_add(size)
            .ok_or_else(|| invalid_response("HTTP response length is out of range"))?;
        read_body_bytes(reader, body, size)?;
        let mut separator = [0; 2];
        reader.read_exact(&mut separator).map_err(read_failure)?;
        if separator != *b"\r\n" {
            return Err(invalid_response("HTTP chunk terminator is invalid"));
        }
    }
}

fn read_body_bytes(
    reader: &mut impl Read,
    body: &mut Vec<u8>,
    amount: usize,
) -> Result<(), HttpResponseDecodeError> {
    let received = reader
        .take(amount as u64)
        .read_to_end(body)
        .map_err(read_failure)?;
    if received != amount {
        return Err(incomplete_response());
    }
    Ok(())
}

fn invalid_response(message: &str) -> HttpResponseDecodeError {
    (
        HttpErrorKindTag::InvalidResponse,
        message.into(),
        "net.http.invalid_response",
    )
}

fn incomplete_response() -> HttpResponseDecodeError {
    (
        HttpErrorKindTag::InvalidResponse,
        "HTTP response body ended before its declared length".into(),
        "net.http.incomplete_response",
    )
}

fn read_failure(error: io::Error) -> HttpResponseDecodeError {
    if is_cancelled(&error) {
        return (HttpErrorKindTag::Timeout, error.to_string(), CANCELLED_KEY);
    }
    let kind = match error.kind() {
        io::ErrorKind::UnexpectedEof => return incomplete_response(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => HttpErrorKindTag::Timeout,
        _ => HttpErrorKindTag::InvalidResponse,
    };
    (kind, error.to_string(), "net.http.read_failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_response_distinguishes_receipt_and_retains_available_fields() {
        let failure = read_response(b"".as_slice(), "POST").unwrap_err();
        assert_eq!(failure.progress, HttpRequestProgressTag::PossiblySent);
        assert!(failure.status.is_none());
        let failure = read_response(
            b"HTTP/1.1 201 Created\r\nLocation: /order/1\r\n".as_slice(),
            "POST",
        )
        .unwrap_err();
        assert_eq!(failure.progress, HttpRequestProgressTag::ResponseStarted);
        assert_eq!(failure.status, Some(201));
        assert!(failure.headers.is_none());
        let failure = read_response(
            b"HTTP/1.1 201 Created\r\nLocation: /order/1\r\nContent-Length: 6\r\n\r\nxyz"
                .as_slice(),
            "POST",
        )
        .unwrap_err();
        assert_eq!(failure.error.2, "net.http.incomplete_response");
        assert_eq!(failure.status, Some(201));
        assert_eq!(failure.headers.unwrap()["Location"], "/order/1");
    }

    #[test]
    fn framing_handles_interim_responses_head_and_chunk_termination() {
        let fixed = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Created\r\nContent-Length: 3\r\n\r\nxyztrailing";
        let (status, _, body) = read_response(fixed.as_slice(), "POST").unwrap();
        assert_eq!(status, 201);
        assert_eq!(body, b"xyz");
        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\n";
        assert!(read_response(head.as_slice(), "HEAD").unwrap().2.is_empty());
        let complete_chunks = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nxyz\r\n0\r\nX-Trailer: done\r\n\r\n";
        assert_eq!(
            read_response(complete_chunks.as_slice(), "GET").unwrap().2,
            b"xyz"
        );
        let incomplete_chunks =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nxyz\r\n";
        let failure = read_response(incomplete_chunks.as_slice(), "GET").unwrap_err();
        assert_eq!(failure.progress, HttpRequestProgressTag::ResponseStarted);
        assert_eq!(failure.error.2, "net.http.incomplete_response");
    }
}
