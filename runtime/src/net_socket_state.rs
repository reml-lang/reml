//! 共有ソケットの終了と非ブロッキング操作を直列化する。

use std::ffi::c_void;
use std::io;
use std::net::TcpStream;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const READINESS_INTERVAL: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub(super) enum SocketError {
    Closed,
    Cancelled,
    DeadlineExpired,
    Io(io::Error),
}

pub(super) struct SocketState<S> {
    socket: Mutex<SocketSlot<S>>,
    changed: Condvar,
}

enum SocketSlot<S> {
    Open(S),
    Transferred,
    Closed,
}

impl<S> SocketSlot<S> {
    fn open(&self) -> Result<&S, SocketError> {
        match self {
            Self::Open(socket) => Ok(socket),
            Self::Transferred | Self::Closed => Err(SocketError::Closed),
        }
    }
}

impl<S> SocketState<S> {
    pub(super) fn new(socket: S) -> Self {
        Self {
            socket: Mutex::new(SocketSlot::Open(socket)),
            changed: Condvar::new(),
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.socket.lock().unwrap().open().is_ok()
    }

    pub(super) fn take(&self) -> Result<S, SocketError> {
        self.detach(SocketSlot::Closed, |_| Ok(()))
    }

    pub(super) fn transfer(
        &self,
        prepare: impl FnOnce(&S) -> io::Result<()>,
    ) -> Result<S, SocketError> {
        self.detach(SocketSlot::Transferred, prepare)
    }

    pub(super) fn finish_legacy_transfer(&self) -> bool {
        let mut state = self.socket.lock().unwrap();
        if matches!(*state, SocketSlot::Transferred) {
            *state = SocketSlot::Closed;
            return true;
        }
        false
    }

    fn detach(
        &self,
        next: SocketSlot<S>,
        prepare: impl FnOnce(&S) -> io::Result<()>,
    ) -> Result<S, SocketError> {
        let mut state = self.socket.lock().unwrap();
        prepare(state.open()?).map_err(SocketError::Io)?;
        let SocketSlot::Open(socket) = std::mem::replace(&mut *state, next) else {
            unreachable!("ロック内で確認したソケット")
        };
        self.changed.notify_all();
        Ok(socket)
    }

    pub(super) fn run<T>(
        &self,
        deadline: Option<Instant>,
        cancelled: impl Fn() -> bool,
        mut operation: impl FnMut(&S) -> io::Result<T>,
    ) -> Result<T, SocketError> {
        let mut state = self.socket.lock().unwrap();
        let waiting = crate::runtime::async_scheduler::PolledWait::default();
        loop {
            let socket = state.open()?;
            if cancelled() {
                return Err(SocketError::Cancelled);
            }
            let interval = if let Some(deadline) = deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(SocketError::DeadlineExpired);
                }
                remaining.min(READINESS_INTERVAL)
            } else {
                READINESS_INTERVAL
            };
            // ソケットをロックしたまま一度だけOSへ渡す。成功後は取消しで結果を上書きしない。
            match operation(socket) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    waiting.check();
                    // 待機中はソケットを借りない。終了側が取り出し、待機中の操作を起こせる。
                    (state, _) = self.changed.wait_timeout(state, interval).unwrap();
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                outcome => return outcome.map_err(SocketError::Io),
            }
        }
    }

    pub(super) fn once<T>(
        &self,
        operation: impl FnOnce(&S) -> io::Result<T>,
    ) -> Result<T, SocketError> {
        let state = self.socket.lock().unwrap();
        operation(state.open()?).map_err(SocketError::Io)
    }
}

/// 名前解決を含む接続を待つ。取消しを受け取れる呼び出しでは、完了を待たずに戻れる。
///
/// OS の接続と名前解決は途中で止められないため、別のスレッドで行う。取り消した後に
/// 接続が成立した場合は、そのスレッドがソケットを閉じる。
pub(super) fn connect_until_cancelled(
    cancellation: *mut c_void,
    connect: impl FnOnce() -> io::Result<TcpStream> + Send + 'static,
) -> Result<TcpStream, SocketError> {
    if cancellation.is_null() && !crate::runs_task() {
        return connect().map_err(SocketError::Io);
    }
    if crate::p50_wait_cancelled(cancellation) {
        return Err(SocketError::Cancelled);
    }
    let (sender, connected) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("reml-connect".into())
        .spawn(move || {
            let _ = sender.send(connect());
        })
        .map_err(SocketError::Io)?;
    let waiting = crate::runtime::async_scheduler::PolledWait::default();
    loop {
        match connected.recv_timeout(READINESS_INTERVAL) {
            Ok(outcome) => return outcome.map_err(SocketError::Io),
            Err(RecvTimeoutError::Timeout) => {
                waiting.check();
                if crate::p50_wait_cancelled(cancellation) {
                    return Err(SocketError::Cancelled);
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(SocketError::Io(io::Error::other(
                    "接続用のスレッドが異常終了しました",
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::thread;

    #[test]
    fn close_interrupts_pending_accept_without_closing_an_accepted_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut accepted, _) = listener.accept().unwrap();
        listener.set_nonblocking(true).unwrap();
        let listener = Arc::new(SocketState::new(listener));
        let (started, entered) = mpsc::channel();
        let waiting = Arc::clone(&listener);
        let accept = thread::spawn(move || {
            let mut started = Some(started);
            waiting.run(
                None,
                || false,
                |listener| {
                    let result = listener.accept();
                    if let Some(started) = started.take() {
                        assert_eq!(
                            result.as_ref().unwrap_err().kind(),
                            io::ErrorKind::WouldBlock
                        );
                        started.send(()).unwrap();
                    }
                    result
                },
            )
        });
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        drop(listener.take().unwrap());
        assert!(matches!(accept.join().unwrap(), Err(SocketError::Closed)));
        assert!(matches!(listener.take(), Err(SocketError::Closed)));
        peer.write_all(b"ok").unwrap();
        let mut bytes = [0; 2];
        accepted
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        accepted.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"ok");
    }

    #[test]
    fn udp_cancellation_and_deadline_leave_the_queued_datagram_available() {
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = receiver.local_addr().unwrap();
        receiver.set_nonblocking(true).unwrap();
        let receiver = SocketState::new(receiver);
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        sender.send_to(b"queued", address).unwrap();
        let mut bytes = [0; 8];
        assert!(matches!(
            receiver.run(None, || true, |socket| socket.recv_from(&mut bytes)),
            Err(SocketError::Cancelled)
        ));
        assert!(matches!(
            receiver.run(
                Some(Instant::now()),
                || false,
                |socket| socket.recv_from(&mut bytes)
            ),
            Err(SocketError::DeadlineExpired)
        ));
        let (length, _) = receiver
            .run(
                Some(Instant::now() + Duration::from_secs(2)),
                || false,
                |socket| socket.recv_from(&mut bytes),
            )
            .unwrap();
        assert_eq!(&bytes[..length], b"queued");
    }

    #[test]
    fn cancellation_during_wait_stops_only_that_operation_and_close_releases_the_udp_port() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        socket.set_nonblocking(true).unwrap();
        let state = Arc::new(SocketState::new(socket));
        let waiting = Arc::clone(&state);
        let cancelled = Arc::new(AtomicBool::new(false));
        let control = Arc::clone(&cancelled);
        let (started, entered) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut started = Some(started);
            waiting.run(
                None,
                || control.load(Ordering::Acquire),
                |_| {
                    if let Some(started) = started.take() {
                        started.send(()).unwrap();
                    }
                    // OSがまだ送信を受理していない場合を模擬する。
                    Err::<usize, _>(io::ErrorKind::WouldBlock.into())
                },
            )
        });
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        cancelled.store(true, Ordering::Release);
        assert!(matches!(
            worker.join().unwrap(),
            Err(SocketError::Cancelled)
        ));
        assert!(UdpSocket::bind(address).is_err());
        let sink = UdpSocket::bind("127.0.0.1:0").unwrap();
        let peer = sink.local_addr().unwrap();
        cancelled.store(false, Ordering::Release);
        let sent = state.run(
            None,
            || cancelled.load(Ordering::Acquire),
            |socket| {
                let sent = socket.send_to(b"ok", peer);
                // 送信が先に確定した後の取消しは送信結果を上書きしない。
                cancelled.store(true, Ordering::Release);
                sent
            },
        );
        assert_eq!(sent.unwrap(), 2);
        let waiting = Arc::clone(&state);
        let (started, entered) = mpsc::channel();
        let receive = thread::spawn(move || {
            let mut started = Some(started);
            let mut bytes = [0; 8];
            waiting.run(
                None,
                || false,
                |socket| {
                    let result = socket.recv_from(&mut bytes);
                    if let Some(started) = started.take() {
                        assert_eq!(
                            result.as_ref().unwrap_err().kind(),
                            io::ErrorKind::WouldBlock
                        );
                        started.send(()).unwrap();
                    }
                    result
                },
            )
        });
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        drop(state.take().unwrap());
        assert!(matches!(receive.join().unwrap(), Err(SocketError::Closed)));
        let replacement = UdpSocket::bind(address).unwrap();
        drop(state);
        assert_eq!(replacement.local_addr().unwrap(), address);
        assert!(UdpSocket::bind(address).is_err());
        drop(replacement);
        assert!(UdpSocket::bind(address).is_ok());
    }

    #[test]
    fn cancelled_connection_returns_before_the_operating_system_answers() {
        let requested = Arc::new(AtomicBool::new(false));
        let cancellation = crate::p50_cancellation_owner(Arc::clone(&requested));
        let (release, held) = mpsc::channel::<()>();
        let started = Instant::now();
        let request = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            requested.store(true, Ordering::Release);
        });
        let outcome = connect_until_cancelled(cancellation, move || {
            let _ = held.recv_timeout(Duration::from_secs(20));
            Err(io::ErrorKind::TimedOut.into())
        });
        request.join().unwrap();
        assert!(matches!(outcome, Err(SocketError::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
        drop(release);
        unsafe { crate::dec_ref(cancellation) };
    }
}
