//! 一件のHTTP要求を、接続受理時からの共通期限とサイズ上限で読み取る。

use super::{
    method_from_token, valid_service_header, ServerOptions, ServiceError, ServiceErrorKind,
};
use crate::net_url_abi::{http_request_url, RuntimeUrlHandle};
use std::{
    collections::btree_map::{BTreeMap, Entry},
    io::{self, Read},
    net::TcpStream,
    time::{Duration, Instant},
};

pub(super) struct Request {
    pub(super) method: i32,
    pub(super) url: RuntimeUrlHandle,
    pub(super) headers: BTreeMap<String, String>,
    pub(super) body: Vec<u8>,
}

pub(super) fn configure(stream: &TcpStream, options: ServerOptions) -> Result<(), ServiceError> {
    stream
        .set_nonblocking(false)
        .and_then(|_| {
            stream.set_write_timeout(Some(Duration::from_millis(options.read_timeout_ms as u64)))
        })
        .map_err(read_error)
}

pub(super) fn receive(
    stream: &mut TcpStream,
    options: ServerOptions,
    admitted_at: Instant,
) -> Result<Request, ServiceError> {
    let deadline = admitted_at + Duration::from_millis(options.read_timeout_ms as u64);
    let mut headers = Vec::with_capacity(options.max_header_bytes.min(4096));
    let mut chunk = [0; 4096];
    let header_end = loop {
        let previous = headers.len();
        let remaining = (options.max_header_bytes - previous).min(chunk.len());
        if remaining == 0 {
            return Err(ServiceError::new(
                ServiceErrorKind::LimitExceeded,
                "profile.service.headers_too_large",
                "request headers exceed configured limit",
            ));
        }
        let size = read_before(stream, deadline, &mut chunk[..remaining])?;
        headers.extend_from_slice(&chunk[..size]);
        let search_from = previous.saturating_sub(3);
        if let Some(offset) = headers[search_from..]
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
        {
            break search_from + offset + 4;
        }
    };

    let mut body = headers.split_off(header_end);
    let head = std::str::from_utf8(&headers[..header_end - 4])
        .map_err(|_| invalid("request headers are not UTF-8"))?;
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or_default().split_ascii_whitespace();
    let method = request_line
        .next()
        .and_then(method_from_token)
        .ok_or_else(|| invalid("request method is unsupported"))?;
    let target = request_line
        .next()
        .filter(|value| value.starts_with('/') && !value.contains('#'))
        .ok_or_else(|| invalid("request target is invalid"))?;
    let (path, query) = target
        .split_once('?')
        .map_or((target, None), |(path, query)| (path, Some(query)));
    if !matches!(request_line.next(), Some("HTTP/1.0" | "HTTP/1.1"))
        || request_line.next().is_some()
    {
        return Err(invalid("request HTTP version is invalid"));
    }

    let mut length = 0;
    let mut headers = BTreeMap::new();
    for line in lines {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| invalid("request header is invalid"))?;
        if !valid_service_header(name, value) {
            return Err(invalid("request header is invalid"));
        }
        let name = name.to_ascii_lowercase();
        let value = value.trim_matches([' ', '\t']);
        if name == "transfer-encoding" {
            return Err(invalid("request transfer encoding is unsupported"));
        }
        if name == "content-length" {
            if !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid("request Content-Length is invalid"));
            }
            length = value
                .parse::<usize>()
                .map_err(|_| invalid("request Content-Length is invalid"))?;
        }
        match headers.entry(name) {
            Entry::Vacant(entry) => {
                entry.insert(value.to_owned());
            }
            Entry::Occupied(mut entry) => {
                let separator = match entry.key().as_str() {
                    "host" | "content-type" | "content-length" => {
                        return Err(invalid("request has duplicate singleton headers"));
                    }
                    "cookie" => "; ",
                    _ => ", ",
                };
                entry.get_mut().push_str(separator);
                entry.get_mut().push_str(value);
            }
        }
    }
    let authority = headers.get("host").map_or("localhost", String::as_str);
    let url = http_request_url(authority, path, query).map_err(invalid)?;
    if length > options.max_body_bytes {
        return Err(ServiceError::new(
            ServiceErrorKind::BodyTooLarge,
            "profile.service.body_too_large",
            "request body exceeds configured limit",
        ));
    }
    body.truncate(length);
    while body.len() < length {
        let remaining = (length - body.len()).min(chunk.len());
        let size = read_before(stream, deadline, &mut chunk[..remaining])?;
        body.extend_from_slice(&chunk[..size]);
    }
    Ok(Request {
        method,
        url,
        headers,
        body,
    })
}

fn read_before(
    stream: &mut TcpStream,
    deadline: Instant,
    out: &mut [u8],
) -> Result<usize, ServiceError> {
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            return Err(timed_out());
        }
        stream.set_read_timeout(Some(wait)).map_err(read_error)?;
        match stream.read(out) {
            Ok(0) => return Err(invalid("request ended before all bytes were received")),
            Ok(_) if Instant::now() >= deadline => return Err(timed_out()),
            Ok(size) => return Ok(size),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if crate::net_http_stream::is_timeout(error.kind()) => continue,
            Err(error) => return Err(read_error(error)),
        }
    }
}

fn invalid(message: &'static str) -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::ProviderFailure,
        "profile.service.invalid_request",
        message,
    )
}

fn timed_out() -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::LimitExceeded,
        "profile.service.read_timeout",
        "request exceeded the total read timeout",
    )
}

fn read_error(error: io::Error) -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::ProviderFailure,
        "profile.service.read_failed",
        error.to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener};

    fn read(raw: &[u8]) -> Result<Request, ServiceError> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut accepted, _) = listener.accept().unwrap();
        client.write_all(raw).unwrap();
        receive(&mut accepted, ServerOptions::SAFE, Instant::now())
    }

    #[test]
    fn request_preserves_raw_target_and_normalizes_header_names() {
        let request = read(
            b"GET /books?probe=1?tag=%2B HTTP/1.1\r\nHost: Example.org:8081\r\nX-Tag: first\r\nx-tag:\tsecond \r\nCookie: a=1\r\ncookie: b=2\r\n\r\n",
        )
        .unwrap();
        assert_eq!(request.url.path(), "/books");
        assert_eq!(request.url.query(), Some("probe=1?tag=%2B"));
        assert_eq!(
            request.url.canonical_raw(),
            "http://example.org:8081/books?probe=1?tag=%2B"
        );
        assert_eq!(request.headers["x-tag"], "first, second");
        assert_eq!(request.headers["cookie"], "a=1; b=2");
    }

    #[test]
    fn request_distinguishes_empty_query_and_rejects_duplicate_media_type() {
        assert_eq!(
            read(b"GET /? HTTP/1.1\r\n\r\n").unwrap().url.query(),
            Some("")
        );
        assert_eq!(read(b"GET / HTTP/1.1\r\n\r\n").unwrap().url.query(), None);
        assert!(read(
            b"POST / HTTP/1.1\r\nContent-Type: application/json\r\ncontent-type: text/plain\r\n\r\n"
        )
        .is_err());
    }
}
