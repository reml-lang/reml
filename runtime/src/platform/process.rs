//! 子プロセスの所有と、呼び出し側が手放したプロセスの回収。

use std::io;
use std::process::{Child, Command, ExitStatus};

#[cfg(any(unix, windows))]
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[cfg(any(unix, windows))]
mod capture;
#[cfg(any(unix, windows))]
mod pipe;

const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub(crate) struct PlatformChild {
    child: Option<Child>,
    status: Option<ExitStatus>,
    legacy_waited: bool,
    pid: u32,
    program: std::ffi::OsString,
    #[cfg(any(unix, windows))]
    capture: Option<capture::OutputCapture>,
    #[cfg(any(unix, windows))]
    reaper: mpsc::Sender<ReapTask>,
}

#[derive(Debug)]
pub(crate) struct CapturedOutput<'a> {
    pub(crate) status: ExitStatus,
    pub(crate) stdout: &'a [u8],
    pub(crate) stderr: &'a [u8],
}

pub(crate) fn wait_for_exit(
    timeout: Option<Duration>,
    poll: impl FnMut() -> io::Result<Option<ExitStatus>>,
) -> io::Result<ExitStatus> {
    wait_for_exit_with_interval(timeout, WAIT_POLL_INTERVAL, poll)
}

pub(crate) fn wait_for_exit_with_interval(
    timeout: Option<Duration>,
    interval: Duration,
    poll: impl FnMut() -> io::Result<Option<ExitStatus>>,
) -> io::Result<ExitStatus> {
    let start = Instant::now();
    poll_exit(
        || timeout.map(|timeout| timeout.saturating_sub(start.elapsed())),
        interval,
        poll,
    )
}

pub(crate) fn wait_until_exit(
    deadline: Option<Instant>,
    poll: impl FnMut() -> io::Result<Option<ExitStatus>>,
) -> io::Result<ExitStatus> {
    poll_exit(
        || deadline.map(|deadline| deadline.saturating_duration_since(Instant::now())),
        WAIT_POLL_INTERVAL,
        poll,
    )
}

fn poll_exit(
    remaining: impl Fn() -> Option<Duration>,
    interval: Duration,
    mut poll: impl FnMut() -> io::Result<Option<ExitStatus>>,
) -> io::Result<ExitStatus> {
    loop {
        match poll() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
        let delay = remaining().map_or(interval, |remaining| remaining.min(interval));
        if delay.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "子プロセスの終了待ちが期限を超えました",
            ));
        }
        std::thread::sleep(delay);
    }
}

pub(crate) fn exit_status_value(status: ExitStatus) -> i64 {
    if let Some(code) = status.code() {
        return i64::from(code as u32);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return -i64::from(signal);
        }
    }
    i64::MIN
}

pub(crate) fn posix_legacy_exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_default()
}

impl PlatformChild {
    pub(crate) fn spawn(command: &mut Command) -> io::Result<Self> {
        #[cfg(any(unix, windows))]
        let reaper = reaper_sender()?;
        let child = command.spawn()?;
        Ok(Self {
            pid: child.id(),
            program: command.get_program().to_owned(),
            child: Some(child),
            status: None,
            legacy_waited: false,
            #[cfg(any(unix, windows))]
            capture: None,
            #[cfg(any(unix, windows))]
            reaper,
        })
    }

    #[cfg(unix)]
    pub(crate) fn spawn_piped(command: &mut Command) -> io::Result<Self> {
        let mut process = Self::spawn(command)?;
        let child = process.child.as_mut().expect("起動直後の子プロセス");
        match capture::OutputCapture::from_child(child) {
            Ok(capture) => {
                process.capture = Some(capture);
                Ok(process)
            }
            Err(error) => {
                let _ = child.kill();
                // 自分で待機できない場合もDropが回収を引き継ぐ。
                let _ = process.try_wait();
                Err(error)
            }
        }
    }

    #[cfg(windows)]
    pub(crate) fn spawn_piped(command: &mut Command) -> io::Result<Self> {
        use std::process::Stdio;

        let (stdout, stdout_writer) = pipe::pair()?;
        let (stderr, stderr_writer) = pipe::pair()?;
        let capture = capture::OutputCapture::new(stdout, stderr)?;
        command.stdout(stdout_writer).stderr(stderr_writer);
        let process = Self::spawn(command);
        // Commandに残る書き込み端を閉じ、子の終了をパイプのEOFとして受け取る。
        command.stdout(Stdio::null()).stderr(Stdio::null());
        let mut process = process?;
        process.capture = Some(capture);
        Ok(process)
    }

    pub(crate) fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    pub(crate) fn audit_identity(&self) -> (u32, &std::ffi::OsStr) {
        (self.pid, &self.program)
    }

    pub(crate) fn cached_exit_status(&self) -> Option<ExitStatus> {
        self.status
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        #[cfg(any(unix, windows))]
        if let Some(capture) = &mut self.capture {
            capture.poll(false);
        }
        if let Some(child) = self.child.as_mut() {
            if let Some(status) = child.try_wait()? {
                self.child = None;
                self.status = Some(status);
            }
        }
        Ok(self.status)
    }

    pub(crate) fn try_wait_for_output(&mut self) -> io::Result<Option<ExitStatus>> {
        self.require_output_capture()?;
        self.try_wait()?;
        Ok(self.collected_output()?.map(|output| output.status))
    }

    pub(crate) fn collected_output(&self) -> io::Result<Option<CapturedOutput<'_>>> {
        self.require_output_capture()?;
        #[cfg(any(unix, windows))]
        {
            let output = self
                .capture
                .as_ref()
                .expect("検査済みの出力パイプ")
                .output()?;
            Ok(self
                .status
                .zip(output)
                .map(|(status, (stdout, stderr))| CapturedOutput {
                    status,
                    stdout,
                    stderr,
                }))
        }
        #[cfg(not(any(unix, windows)))]
        unreachable!("出力パイプの検査で未対応を返す");
    }

    fn require_output_capture(&self) -> io::Result<()> {
        #[cfg(any(unix, windows))]
        if self.capture.is_some() {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "この子プロセスの出力は回収できません",
        ))
    }

    pub(crate) fn try_wait_posix_legacy(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.legacy_waited {
            return Err(io::Error::new(io::ErrorKind::NotFound, "wait済みの子です"));
        }
        let status = self.try_wait()?;
        self.legacy_waited = status.is_some();
        Ok(status)
    }

    pub(crate) fn wait(&mut self) -> io::Result<ExitStatus> {
        #[cfg(any(unix, windows))]
        if self.capture.is_some() {
            return wait_for_exit(None, || self.try_wait());
        }
        if let Some(child) = self.child.as_mut() {
            let status = child.wait()?;
            self.child = None;
            self.status = Some(status);
        }
        Ok(self.status.expect("終了した子プロセスには終了状態がある"))
    }

    pub(crate) fn kill(&mut self) -> io::Result<()> {
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "子プロセスは終了済みです"))?;
        child.kill()
    }
}

#[cfg(any(unix, windows))]
impl Drop for PlatformChild {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            // 起動時に確保した回収スレッドに所有権を渡す。
            let mut capture = self.capture.take();
            if let Some(capture) = &mut capture {
                capture.discard();
            }
            let _ = self.reaper.send(ReapTask { child, capture });
        }
    }
}

#[cfg(any(unix, windows))]
const REAPER_POLL_INTERVAL: Duration = Duration::from_millis(10);

#[cfg(any(unix, windows))]
#[derive(Debug)]
struct ReapTask {
    child: Child,
    capture: Option<capture::OutputCapture>,
}

#[cfg(any(unix, windows))]
fn reaper_sender() -> io::Result<mpsc::Sender<ReapTask>> {
    static REAPER: OnceLock<Mutex<Option<mpsc::Sender<ReapTask>>>> = OnceLock::new();
    let mut slot = REAPER.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if let Some(sender) = slot.as_ref() {
        return Ok(sender.clone());
    }
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("reml-child-reaper".into())
        .spawn(move || reap_children(receiver))?;
    *slot = Some(sender.clone());
    Ok(sender)
}

#[cfg(any(unix, windows))]
fn reap_children(receiver: mpsc::Receiver<ReapTask>) {
    let mut pending = Vec::<ReapTask>::new();
    loop {
        if pending.is_empty() {
            let Ok(child) = receiver.recv() else { return };
            pending.push(child);
        }

        let sweep_at = Instant::now() + REAPER_POLL_INTERVAL;
        pending.retain_mut(|task| {
            if let Some(capture) = &mut task.capture {
                capture.poll(true);
            }
            match task.child.try_wait() {
                Ok(status) => status.is_none(),
                #[cfg(unix)]
                Err(error) => error.raw_os_error() != Some(libc::ECHILD),
                #[cfg(windows)]
                Err(_) => false,
            }
        });
        // 解放要求が続く場合も、既存の子の回収を先延ばししない。
        while let Some(remaining) = sweep_at.checked_duration_since(Instant::now()) {
            match receiver.recv_timeout(remaining) {
                Ok(child) => pending.push(child),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}
