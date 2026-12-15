use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

enum ReadySignal {
    File(String),
    Stdout,
}

fn usage() -> ! {
    eprintln!(
        "usage: std_net_loopback_harness <accept-once|connect-once|connect-and-hold-once|http-respond-once|tcp-roundtrip|udp-recv-once|udp-send-once|udp-roundtrip> <addr> [--retry-ms <ms>] [--hold-ms <ms>] [--expect-bytes <n>] [--payload <ascii>] [--ready-file <path>] [--ready-stdout]"
    );
    std::process::exit(2);
}

fn print_help_and_exit() -> ! {
    println!(
        "usage: std_net_loopback_harness <accept-once|connect-once|connect-and-hold-once|http-respond-once|tcp-roundtrip|udp-recv-once|udp-send-once|udp-roundtrip> <addr> [--retry-ms <ms>] [--hold-ms <ms>] [--expect-bytes <n>] [--payload <ascii>] [--ready-file <path>] [--ready-stdout]"
    );
    std::process::exit(0);
}

fn accept_once(addr: &str) -> io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    let (_stream, _peer) = listener.accept()?;
    Ok(())
}

fn connect_once(addr: &str, retry_ms: u64) -> io::Result<()> {
    let started = Instant::now();
    let deadline = started + Duration::from_millis(retry_ms);
    loop {
        match TcpStream::connect(addr) {
            Ok(_stream) => return Ok(()),
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(error);
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

fn connect_and_hold_once(addr: &str, retry_ms: u64, hold_ms: u64) -> io::Result<()> {
    let stream = {
        let started = Instant::now();
        let deadline = started + Duration::from_millis(retry_ms);
        loop {
            match TcpStream::connect(addr) {
                Ok(stream) => break stream,
                Err(error) => {
                    if Instant::now() >= deadline {
                        return Err(error);
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }
    };
    thread::sleep(Duration::from_millis(hold_ms));
    drop(stream);
    Ok(())
}

fn http_respond_once(
    addr: &str,
    payload: &[u8],
    ready_signal: Option<&ReadySignal>,
) -> io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    emit_ready_signal(ready_signal)?;
    let (mut stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut request = [0_u8; 4096];
    let size = stream.read(&mut request)?;
    if size == 0 || !request[..size].starts_with(b"GET ") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a non-empty HTTP GET request",
        ));
    }
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        payload.len()
    )?;
    stream.write_all(payload)?;
    stream.flush()
}

fn tcp_roundtrip(addr: &str, payload: &[u8], ready_signal: Option<&ReadySignal>) -> io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    emit_ready_signal(ready_signal)?;
    let (mut stream, _) = listener.accept()?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(payload)?;
    stream.flush()?;
    let mut request = vec![0_u8; payload.len()];
    stream.read_exact(&mut request)?;
    if request != payload {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "TCP roundtrip payload mismatch",
        ));
    }
    Ok(())
}

fn emit_ready_signal(signal: Option<&ReadySignal>) -> io::Result<()> {
    match signal {
        Some(ReadySignal::File(path)) => fs::write(Path::new(path), b"ready\n"),
        Some(ReadySignal::Stdout) => {
            println!("ready");
            Ok(())
        }
        None => Ok(()),
    }
}

fn udp_recv_once(
    addr: &str,
    expect_bytes: Option<usize>,
    ready_signal: Option<&ReadySignal>,
) -> io::Result<()> {
    let socket = UdpSocket::bind(addr)?;
    emit_ready_signal(ready_signal)?;
    let mut buffer = [0_u8; 2048];
    let (size, _peer) = socket.recv_from(&mut buffer)?;
    if let Some(expected) = expect_bytes {
        if size != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("expected {expected} bytes but received {size}"),
            ));
        }
    }
    Ok(())
}

fn udp_send_once(addr: &str, retry_ms: u64, payload: &[u8]) -> io::Result<()> {
    let socket = UdpSocket::bind("127.0.0.1:0")?;
    let started = Instant::now();
    let deadline = started + Duration::from_millis(retry_ms);
    loop {
        match socket.send_to(payload, addr) {
            Ok(_sent) => return Ok(()),
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(error);
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

fn udp_roundtrip(addr: &str, retry_ms: u64, payload: &[u8]) -> io::Result<()> {
    let socket = UdpSocket::bind("127.0.0.1:0")?;
    socket.set_read_timeout(Some(Duration::from_millis(retry_ms)))?;
    socket.send_to(payload, addr)?;
    let mut response = vec![0_u8; payload.len().max(1)];
    let (size, _) = socket.recv_from(&mut response)?;
    if response[..size] != payload[..] {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "UDP roundtrip payload mismatch",
        ));
    }
    Ok(())
}

pub(crate) fn entrypoint() -> io::Result<()> {
    let mut args = env::args().skip(1);
    let Some(mode) = args.next() else {
        usage();
    };
    if mode == "--help" || mode == "-h" {
        print_help_and_exit();
    }
    let Some(addr) = args.next() else {
        usage();
    };

    let mut retry_ms = 3_000_u64;
    let mut hold_ms = 1_000_u64;
    let mut expect_bytes: Option<usize> = None;
    let mut payload: Option<String> = None;
    let mut ready_signal: Option<ReadySignal> = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--retry-ms" => {
                let Some(value) = args.next() else {
                    usage();
                };
                retry_ms = value.parse().unwrap_or_else(|_| usage());
            }
            "--hold-ms" => {
                let Some(value) = args.next() else {
                    usage();
                };
                hold_ms = value.parse().unwrap_or_else(|_| usage());
            }
            "--expect-bytes" => {
                let Some(value) = args.next() else {
                    usage();
                };
                expect_bytes = Some(value.parse().unwrap_or_else(|_| usage()));
            }
            "--payload" => {
                let Some(value) = args.next() else {
                    usage();
                };
                payload = Some(value);
            }
            "--ready-file" => {
                let Some(value) = args.next() else {
                    usage();
                };
                if ready_signal.is_some() {
                    usage();
                }
                ready_signal = Some(ReadySignal::File(value));
            }
            "--ready-stdout" => {
                if ready_signal.is_some() {
                    usage();
                }
                ready_signal = Some(ReadySignal::Stdout);
            }
            _ => usage(),
        }
    }

    match mode.as_str() {
        "accept-once" => accept_once(&addr),
        "connect-once" => connect_once(&addr, retry_ms),
        "connect-and-hold-once" => connect_and_hold_once(&addr, retry_ms, hold_ms),
        "http-respond-once" => {
            let payload = payload.unwrap_or_else(|| usage());
            http_respond_once(&addr, payload.as_bytes(), ready_signal.as_ref())
        }
        "tcp-roundtrip" => {
            let payload = payload.unwrap_or_else(|| usage());
            tcp_roundtrip(&addr, payload.as_bytes(), ready_signal.as_ref())
        }
        "udp-recv-once" => udp_recv_once(&addr, expect_bytes, ready_signal.as_ref()),
        "udp-send-once" => {
            let payload = payload.unwrap_or_else(|| usage());
            udp_send_once(&addr, retry_ms, payload.as_bytes())
        }
        "udp-roundtrip" => {
            let payload = payload.unwrap_or_else(|| usage());
            udp_roundtrip(&addr, retry_ms, payload.as_bytes())
        }
        _ => usage(),
    }
}

fn main() -> io::Result<()> {
    entrypoint()
}

#[cfg(test)]
mod tests {
    use super::{udp_recv_once, ReadySignal};
    use std::net::UdpSocket;
    use std::path::PathBuf;
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    fn unique_temp_path(prefix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("{prefix}-{nanos}.ready"))
    }

    #[test]
    fn udp_recv_once_writes_ready_file_after_bind() {
        let listener = UdpSocket::bind("127.0.0.1:0").expect("reserve udp port");
        let addr = listener.local_addr().expect("local addr");
        drop(listener);

        let ready_path = unique_temp_path("reml-udp-ready");
        let signal = ReadySignal::File(ready_path.display().to_string());
        let sender_addr = addr;
        let join = thread::spawn(move || {
            udp_recv_once(&sender_addr.to_string(), Some(4), Some(&signal))
                .expect("udp recv once succeeds");
        });

        for _ in 0..50 {
            if ready_path.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ready_path.exists(), "ready file should exist after bind");

        let sender = UdpSocket::bind("127.0.0.1:0").expect("bind sender");
        sender
            .send_to(b"ping", addr)
            .expect("send datagram to helper");

        join.join().expect("recv thread joined");
        let ready_contents = std::fs::read_to_string(&ready_path).expect("read ready file");
        assert_eq!(ready_contents, "ready\n");
        let _ = std::fs::remove_file(ready_path);
    }

    #[test]
    fn udp_recv_once_reports_size_mismatch() {
        let listener = UdpSocket::bind("127.0.0.1:0").expect("reserve udp port");
        let addr = listener.local_addr().expect("local addr");
        drop(listener);

        let join = thread::spawn(move || {
            udp_recv_once(&addr.to_string(), Some(5), None).expect_err("size mismatch should fail")
        });

        thread::sleep(Duration::from_millis(50));
        let sender = UdpSocket::bind("127.0.0.1:0").expect("bind sender");
        sender
            .send_to(b"ping", addr)
            .expect("send datagram to helper");

        let error = join.join().expect("recv thread joined");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains("expected 5 bytes but received 4"),
            "unexpected error: {error}"
        );
    }
}
