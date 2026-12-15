//! パイプの読み取り位置と出力を子プロセスの所有期間中に保持する。

use std::io;
#[cfg(unix)]
use std::process::Child;

use super::pipe::{self, OwnedPipe};

const STREAM_LIMIT: usize = 1024 * 1024;

#[derive(Debug)]
pub(super) struct OutputCapture {
    stdout: Pipe,
    stderr: Pipe,
}

impl OutputCapture {
    #[cfg(unix)]
    pub(super) fn from_child(child: &mut Child) -> io::Result<Self> {
        let stdout = child.stdout.take().ok_or_else(missing_pipe)?;
        let stderr = child.stderr.take().ok_or_else(missing_pipe)?;
        Self::new(stdout.into(), stderr.into())
    }

    pub(super) fn new(stdout: OwnedPipe, stderr: OwnedPipe) -> io::Result<Self> {
        pipe::configure(&stdout)?;
        pipe::configure(&stderr)?;
        Ok(Self {
            stdout: Pipe::new("stdout", stdout),
            stderr: Pipe::new("stderr", stderr),
        })
    }

    pub(super) fn poll(&mut self, reaping: bool) {
        self.stdout.poll(reaping);
        self.stderr.poll(reaping);
    }

    pub(super) fn output(&self) -> io::Result<Option<(&[u8], &[u8])>> {
        let stdout = self.stdout.output()?;
        let stderr = self.stderr.output()?;
        Ok(stdout.zip(stderr))
    }

    pub(super) fn discard(&mut self) {
        self.stdout.discard();
        self.stderr.discard();
    }
}

#[derive(Debug)]
struct Pipe {
    stream: &'static str,
    reader: Option<OwnedPipe>,
    bytes: Vec<u8>,
    failure: Option<io::Error>,
    discard: bool,
}

impl Pipe {
    fn new(stream: &'static str, reader: OwnedPipe) -> Self {
        Self {
            stream,
            reader: Some(reader),
            bytes: Vec::new(),
            failure: None,
            discard: false,
        }
    }

    fn poll(&mut self, reaping: bool) {
        let mut chunk = [0; 8192];
        // 一つのパイプが連続して書き込まれても、他方と期限の確認へ進む。
        for _ in 0..8 {
            let Some(reader) = &mut self.reader else {
                return;
            };
            match pipe::read_chunk(reader, &mut chunk, reaping) {
                Ok(0) => {
                    self.reader = None;
                    break;
                }
                Ok(n) if !self.discard => {
                    if let Err(error) = self.append(&chunk[..n]) {
                        self.discard();
                        self.failure = Some(error);
                    }
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => {
                    self.failure.get_or_insert_with(|| {
                        io::Error::new(
                            error.kind(),
                            format!("{}の読み取りに失敗しました: {error}", self.stream),
                        )
                    });
                    self.reader = None;
                    break;
                }
            }
        }
    }

    fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        let required = self.bytes.len() + bytes.len();
        if required > STREAM_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}が出力上限{STREAM_LIMIT}バイトを超えました", self.stream),
            ));
        }
        let capacity = self.bytes.capacity();
        if required > capacity {
            let target = required.max(capacity * 2).min(STREAM_LIMIT);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::OutOfMemory,
                        format!("{}: {error}", self.stream),
                    )
                })?;
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    fn output(&self) -> io::Result<Option<&[u8]>> {
        if let Some(error) = &self.failure {
            return Err(io::Error::new(error.kind(), error.to_string()));
        }
        Ok(self.reader.is_none().then_some(self.bytes.as_slice()))
    }

    fn discard(&mut self) {
        self.bytes = Vec::new();
        self.discard = true;
    }
}

#[cfg(unix)]
fn missing_pipe() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "子プロセスの出力パイプがありません",
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::{wait_for_exit_with_interval, PlatformChild};
    use super::STREAM_LIMIT;
    use std::io;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const INTERVAL: Duration = Duration::from_millis(2);
    const LIMIT: Duration = Duration::from_secs(5);

    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    #[test]
    fn process_timeout_preserves_both_partially_collected_streams() {
        let directory = tempfile::tempdir().unwrap();
        let release = directory.path().join("release");
        let mut command = shell(
            "printf 'out-first'; printf 'err-first' >&2; attempts=0; \
             while [ ! -e \"$1\" ]; do attempts=$((attempts + 1)); \
             [ \"$attempts\" -lt 1000 ] || exit 91; /bin/sleep 0.01; done; \
             printf 'out-last'; printf 'err-last' >&2; exit 7",
        );
        command.arg("capture-test").arg(&release);
        let mut child = PlatformChild::spawn_piped(&mut command).unwrap();
        let deadline = Instant::now() + LIMIT;
        loop {
            assert!(child.try_wait_for_output().unwrap().is_none());
            let capture = child.capture.as_ref().unwrap();
            if capture.stdout.bytes == b"out-first" && capture.stderr.bytes == b"err-first" {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(INTERVAL);
        }
        for _ in 0..2 {
            let timed_out = wait_for_exit_with_interval(Some(Duration::ZERO), INTERVAL, || {
                child.try_wait_for_output()
            })
            .unwrap_err();
            assert_eq!(timed_out.kind(), io::ErrorKind::TimedOut);
            assert!(child.collected_output().unwrap().is_none());
        }

        std::fs::write(&release, b"").unwrap();
        let status =
            wait_for_exit_with_interval(Some(LIMIT), INTERVAL, || child.try_wait_for_output())
                .unwrap();
        assert_eq!(status.code(), Some(7));
        for _ in 0..2 {
            let output = child.collected_output().unwrap().unwrap();
            assert_eq!(status, output.status);
            assert_eq!(output.stdout, b"out-firstout-last");
            assert_eq!(output.stderr, b"err-firsterr-last");
        }
    }

    #[test]
    fn excessive_process_output_does_not_abort_the_child_or_expand_the_other_buffer() {
        let mut command = shell(
            "/bin/dd if=/dev/zero bs=1024 count=1025 2>/dev/null; printf 'stderr' >&2; exit 7",
        );
        let mut child = PlatformChild::spawn_piped(&mut command).unwrap();
        let error =
            wait_for_exit_with_interval(Some(LIMIT), INTERVAL, || child.try_wait_for_output())
                .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("stdout"));
        let status =
            wait_for_exit_with_interval(Some(LIMIT), INTERVAL, || child.try_wait()).unwrap();
        assert_eq!(status.code(), Some(7));
        let capture = child.capture.as_ref().unwrap();
        assert!(capture.stdout.bytes.capacity() <= STREAM_LIMIT);
        assert_eq!(capture.stderr.bytes, b"stderr");
        assert_eq!(
            child.collected_output().unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn dropping_a_piped_process_allows_writes_until_natural_exit() {
        let directory = tempfile::tempdir().unwrap();
        let finished = directory.path().join("finished");
        let mut command =
            shell("/bin/dd if=/dev/zero bs=1024 count=512 2>/dev/null && printf 'done' > \"$1\"");
        command.arg("capture-drop-test").arg(&finished);
        let child = PlatformChild::spawn_piped(&mut command).unwrap();
        let pid = child.pid().unwrap() as libc::pid_t;
        drop(child);

        let deadline = Instant::now() + LIMIT;
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(INTERVAL);
        }
        assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
        assert_eq!(std::fs::read(finished).unwrap(), b"done");
    }
}
