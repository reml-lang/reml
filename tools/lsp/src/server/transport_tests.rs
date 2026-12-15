//! Compares state, dispatch, and I/O failures with the original standard I/O loop.
use super::*;
use serde_json::json;
use std::io::Cursor;
mod original {
    use super::*;
    const JSONRPC_PARSE_ERROR: i64 = -32700;
    pub(super) fn run_stdio_server<R: BufRead, W: Write>(
        reader: &mut R,
        writer: &mut W,
    ) -> Result<LspServerState, LspServerError> {
        let mut state = LspServerState::new();
        while let Some(payload) = read_lsp_frame(reader)? {
            let message: JsonRpcMessage = match serde_json::from_slice(&payload) {
                Ok(message) => message,
                Err(error) => {
                    let response = json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": {
                            "code": JSONRPC_PARSE_ERROR,
                            "message": "Parse error",
                            "data": { "detail": error.to_string() }
                        }
                    });
                    let response_payload =
                        serde_json::to_vec(&response).map_err(LspServerError::Encode)?;
                    write_lsp_frame(writer, &response_payload)?;
                    continue;
                }
            };
            match dispatch_message(message, &mut state) {
                DispatchOutcome::Outbound(messages) => {
                    for message in messages {
                        let response_payload =
                            serde_json::to_vec(&message).map_err(LspServerError::Encode)?;
                        write_lsp_frame(writer, &response_payload)?;
                    }
                }
                DispatchOutcome::Continue => {}
                DispatchOutcome::Exit => break,
            }
        }
        Ok(state)
    }
}
fn framed(payloads: &[&[u8]]) -> Vec<u8> {
    let mut input = Vec::new();
    for payload in payloads {
        write_lsp_frame(&mut input, payload).unwrap();
    }
    input
}
fn outcome(result: Result<LspServerState, LspServerError>) -> Value {
    match result {
        Ok(state) => {
            json!({"session":format!("{:?}",state.session()),"documents":state.documents().iter().count()})
        }
        Err(error) => json!({"error":format!("{error:?}"),"message":error.to_string()}),
    }
}
#[test]
fn actual_loop_normal_recovery_lifecycle_and_read_positions_match_original() {
    let shutdown = br#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#;
    let exit = br#"{"jsonrpc":"2.0","method":"exit"}"#;
    let initialized = br#"{"jsonrpc":"2.0","method":"initialized"}"#;
    let unknown = r#"{"jsonrpc":"2.0","id":"日本😀","method":"unknown"}"#.as_bytes();
    for input in [
        Vec::new(),
        framed(&[shutdown]),
        framed(&[b"{", shutdown]),
        framed(&[initialized, shutdown, exit, unknown]),
        framed(&[unknown, exit]),
        framed(&[b"null", b"[]", shutdown]),
        b"Content-Length: x\r\n\r\n".to_vec(),
        b"Other: 0\r\n\r\n".to_vec(),
        b"Content-Length: 9\r\n\r\n{}".to_vec(),
        b"Content-Length: 1\r\n".to_vec(),
    ] {
        let mut a = Cursor::new(input.clone());
        let mut b = Cursor::new(input);
        let mut x = Vec::new();
        let mut y = Vec::new();
        let old = outcome(original::run_stdio_server(&mut a, &mut x));
        let current = outcome(run_stdio_server(&mut b, &mut y));
        assert_eq!(old, current);
        assert_eq!(x, y);
        assert_eq!(a.position(), b.position());
    }
}
#[derive(Default)]
struct FailingWriter {
    limit: usize,
    bytes: Vec<u8>,
    flush_fail: bool,
    flushes: usize,
}
impl Write for FailingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.bytes.len() >= self.limit {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        }
        let n = bytes.len().min(self.limit - self.bytes.len());
        self.bytes.extend_from_slice(&bytes[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.flush_fail {
            Err(io::Error::from(io::ErrorKind::TimedOut))
        } else {
            Ok(())
        }
    }
}
#[test]
fn actual_loop_writer_header_body_flush_failures_match_original() {
    for payload in [
        b"{".as_slice(),
        br#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#,
    ] {
        let input = framed(&[payload, payload]);
        for limit in 0..160 {
            for flush_fail in [false, true] {
                let mut a = Cursor::new(input.clone());
                let mut b = Cursor::new(input.clone());
                let mut x = FailingWriter {
                    limit,
                    flush_fail,
                    ..Default::default()
                };
                let mut y = FailingWriter {
                    limit,
                    flush_fail,
                    ..Default::default()
                };
                assert_eq!(
                    outcome(original::run_stdio_server(&mut a, &mut x)),
                    outcome(run_stdio_server(&mut b, &mut y))
                );
                assert_eq!(x.bytes, y.bytes);
                assert_eq!(x.flushes, y.flushes);
                assert_eq!(a.position(), b.position());
            }
        }
    }
}
