//! HTTPの送受信中に、明示された取消しと実行中のタスクへの取消しを確認できるよう、ソケット待機を区切る。

use std::{
    ffi::c_void,
    io::{self, Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

const CANCELLATION_POLL: Duration = Duration::from_millis(5);
pub(super) const CANCELLED_KEY: &str = "official.net.http.cancelled";

#[derive(Debug, thiserror::Error)]
#[error("HTTP request was cancelled")]
struct Cancelled;

pub(super) fn is_cancelled(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|cause| cause.is::<Cancelled>())
}

pub(super) fn is_timeout(kind: io::ErrorKind) -> bool {
    matches!(kind, io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock)
}

pub(super) struct HttpStream {
    socket: TcpStream,
    timeout: Option<Duration>,
    cancellation: *mut c_void,
    cancellable: bool,
}

impl HttpStream {
    pub(super) fn new(
        socket: TcpStream,
        timeout: Option<Duration>,
        cancellation: *mut c_void,
    ) -> Self {
        let cancellable = !cancellation.is_null() || crate::runs_task();
        if !cancellable && timeout.is_some() {
            let _ = socket.set_read_timeout(timeout);
            let _ = socket.set_write_timeout(timeout);
        }
        Self {
            socket,
            timeout,
            cancellation,
            cancellable,
        }
    }

    fn until_ready(
        &mut self,
        set_timeout: fn(&TcpStream, Option<Duration>) -> io::Result<()>,
        mut operate: impl FnMut(&mut TcpStream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        if !self.cancellable {
            return operate(&mut self.socket);
        }
        let started = Instant::now();
        let waiting = crate::runtime::async_scheduler::PolledWait::default();
        loop {
            if crate::p50_wait_cancelled(self.cancellation) {
                return Err(io::Error::other(Cancelled));
            }
            let wait = self.timeout.map_or(CANCELLATION_POLL, |timeout| {
                timeout
                    .saturating_sub(started.elapsed())
                    .min(CANCELLATION_POLL)
            });
            if wait.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            set_timeout(&self.socket, Some(wait))?;
            match operate(&mut self.socket) {
                Err(error) if is_timeout(error.kind()) => waiting.check(),
                result => return result,
            }
        }
    }
}

impl Read for HttpStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.until_ready(TcpStream::set_read_timeout, |socket| socket.read(buffer))
    }
}

impl Write for HttpStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.until_ready(TcpStream::set_write_timeout, |socket| socket.write(buffer))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}
