use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn stdin_lines_and_calculator_match_on_mir_and_aot() {
    let repository = repository_root();
    let fixture = repository.join("tools/reml/tests/fixtures/reliability/io/io_stdin_lines.reml");
    let calculator = repository.join("docs/examples/parsing/calculator/main.reml");
    for engine in ["mir", "aot"] {
        let lines = run_with_stdin(&fixture, engine, "最初\r\n\r\n最後".as_bytes());
        assert_eq!(lines.status.code(), Some(0), "{engine}: {lines:?}");
        assert!(
            lines.stdout.is_empty() && lines.stderr.is_empty(),
            "{engine}: {lines:?}"
        );

        let result = run_with_stdin(
            &calculator,
            engine,
            b"2+3*4\r\n-(2 + 3)*4\n10-2-3\n1/(2-2)\n2+\n.5+1.\nquit\n99\n",
        );
        assert_eq!(result.status.code(), Some(0), "{engine}: {result:?}");
        assert_eq!(result.stdout, b"14.0\n-20.0\n5.0\n1.5\n", "{engine}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        let errors: Vec<_> = stderr.lines().collect();
        assert_eq!(errors.len(), 2, "{engine}: {stderr}");
        assert_eq!(errors[0], "エラー: ゼロで割れません", "{engine}");
        assert!(errors[1].starts_with("エラー: "), "{engine}: {stderr}");

        let invalid = run_with_stdin(&calculator, engine, b"\xff\n");
        assert_eq!(invalid.status.code(), Some(1), "{engine}: {invalid:?}");
        assert!(invalid.stdout.is_empty());
        let message = String::from_utf8_lossy(&invalid.stderr);
        assert!(
            message.contains("read_line: ") && message.contains("UTF-8"),
            "{engine}: {message}"
        );
    }
}

fn run_with_stdin(source: &Path, engine: &str, input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "--timeout-ms",
            "10000",
        ])
        .arg(source)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("標準入力を使う検証プログラムを起動する");
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().expect("検証プログラムを待機する")
}

#[test]
fn stdin_lines_rejects_an_iterator_escaping_the_callback() {
    let directory = tempfile::tempdir().expect("標準入力の借用検査の試験領域");
    let source = directory.path().join("escape.reml");
    std::fs::write(
        &source,
        "use std.io as IO\nfn escaped() -> Result<Iter<Result<string, IoError>>, IoError> = IO.with_stdin_lines() with |lines| { Ok(lines) }\nfn main() -> int = 0\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["check", "--output", "json"])
        .arg(source)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostics = json["diagnostics"].as_array().unwrap();
    assert!(
        diagnostics
            .iter()
            .any(|item| item["code"] == "ownership.scoped_io.borrow_escape"),
        "{diagnostics:?}"
    );
}

fn run_fixture(
    repository: &Path,
    working_directory: &Path,
    fixture: &str,
    engine: &str,
    grant_filesystem: bool,
) -> Output {
    let source = repository
        .join("tools/reml/tests/fixtures/reliability/io")
        .join(fixture);
    run_source(&source, working_directory, engine, grant_filesystem)
}

fn run_source(
    source: &Path,
    working_directory: &Path,
    engine: &str,
    grant_filesystem: bool,
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
    command
        .current_dir(working_directory)
        .args(["run", "--engine", engine, "--profile", "debug"]);
    if grant_filesystem {
        command.args(["--capability", "filesystem"]);
    }
    command
        .arg(source)
        .output()
        .expect("run reliability I/O fixture")
}

#[test]
fn grouped_with_joins_files_and_stops_opening_on_failure() {
    let example = repository_root().join("docs/examples/file_io/join_files/main.reml");
    let temporary = tempfile::tempdir().expect("ファイル連結の検証領域を作成");
    let multiline_example = temporary.path().join("multiline.reml");
    let multiline_program = std::fs::read_to_string(&example)
        .unwrap()
        .replace("second.txt", r"second\n\rline.txt");
    std::fs::write(&multiline_example, multiline_program).unwrap();
    let engines: &[&str] = if cfg!(target_os = "macos") {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    for &engine in engines {
        let working = temporary.path().join(engine);
        std::fs::create_dir(&working).expect("エンジンごとの検証領域を作成");
        std::fs::write(working.join("first.txt"), b"alpha\n").unwrap();
        let destination = working.join("joined.txt");
        std::fs::write(&destination, b"previous").unwrap();

        let failed = run_source(&example, &working, engine, true);
        assert_eq!(
            failed.status.code(),
            Some(1),
            "{engine}: {}",
            String::from_utf8_lossy(&failed.stderr)
        );
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_file_error(&failed, "OpenRead", "second.txt");
        let failed = run_source(&multiline_example, &working, engine, true);
        assert_file_error(&failed, "OpenRead", r"second\n\rline.txt");
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");

        std::fs::write(working.join("second.txt"), "ベータ").unwrap();
        let joined = run_source(&example, &working, engine, true);
        assert_eq!(
            joined.status.code(),
            Some(0),
            "{engine}: {}",
            String::from_utf8_lossy(&joined.stderr)
        );
        assert_eq!(
            std::fs::read(&destination).unwrap(),
            "alpha\nベータ".as_bytes()
        );
        assert!(joined.stdout.is_empty());
        assert!(joined.stderr.is_empty());

        std::fs::remove_file(&destination).unwrap();
        std::fs::create_dir(&destination).unwrap();
        let failed = run_source(&example, &working, engine, true);
        assert_file_error(&failed, "OpenWrite", "joined.txt");
        std::fs::remove_dir(&destination).unwrap();

        #[cfg(unix)]
        {
            std::fs::remove_file(working.join("second.txt")).unwrap();
            std::fs::create_dir(working.join("second.txt")).unwrap();
            let failed = run_source(&example, &working, engine, true);
            assert_file_error(&failed, "Read", "second.txt");
            assert_eq!(std::fs::read(&destination).unwrap(), b"alpha\n");
        }
    }
}

fn assert_file_error(output: &Output, operation: &str, path: &str) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_file_error_line(output, operation, path);
}

fn assert_file_error_line(output: &Output, operation: &str, path: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.stdout.is_empty());
    let prefix = format!("{operation} {path}: ");
    let message = stderr
        .strip_suffix('\n')
        .and_then(|line| line.strip_prefix(&prefix));
    assert!(
        message.is_some_and(|message| !message.is_empty() && !message.contains(['\r', '\n'])),
        "{stderr:?}"
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn atomic_writer_replaces_only_on_success() {
    let source = repository_root().join("docs/examples/file_io/join_files_atomically/main.reml");
    let temporary = tempfile::tempdir().unwrap();
    let engines: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    for &engine in engines {
        let working = temporary.path().join(engine);
        std::fs::create_dir(&working).unwrap();
        let first = working.join("first.txt");
        let second = working.join("second.txt");
        let destination = working.join("joined.txt");
        std::fs::write(first, b"alpha\n").unwrap();
        std::fs::write(&destination, b"previous").unwrap();

        let denied = run_source(&source, &working, engine, false);
        assert_eq!(denied.status.code(), Some(1), "{denied:?}");
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_no_atomic_writer_stage(&working);

        let failed_open = run_source(&source, &working, engine, true);
        assert_file_error(&failed_open, "OpenRead", "second.txt");
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_no_atomic_writer_stage(&working);

        // 二つ目のファイルの open は成功し、一つ目を転送した後の read が失敗する。
        std::fs::create_dir(&second).unwrap();
        let failed_read = run_source(&source, &working, engine, true);
        assert_file_error(&failed_read, "Read", "second.txt");
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_no_atomic_writer_stage(&working);

        std::fs::remove_dir(&second).unwrap();
        std::fs::write(&second, "ベータ").unwrap();
        let joined = run_source(&source, &working, engine, true);
        assert_eq!(joined.status.code(), Some(0), "{engine}: {joined:?}");
        assert_eq!(
            std::fs::read(&destination).unwrap(),
            "alpha\nベータ".as_bytes()
        );
        assert!(joined.stdout.is_empty());
        assert!(joined.stderr.is_empty());
        assert_no_atomic_writer_stage(&working);

        std::fs::remove_file(&destination).unwrap();
        std::fs::create_dir(&destination).unwrap();
        let failed_replace = run_source(&source, &working, engine, true);
        assert_file_error(&failed_replace, "atomic_replace", "joined.txt");
        assert!(destination.is_dir());
        assert_no_atomic_writer_stage(&working);
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn assert_no_atomic_writer_stage(working: &Path) {
    for entry in std::fs::read_dir(working).unwrap() {
        let entry = entry.unwrap();
        assert!(
            !entry
                .file_name()
                .to_string_lossy()
                .starts_with(".reml-write-"),
            "一時ファイルが残っている: {:?}",
            entry.path()
        );
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn atomic_writer_discards_the_stage_when_a_named_callback_panics() {
    let temporary = tempfile::tempdir().unwrap();
    let working = temporary.path();
    let source = working.join("interrupted.reml");
    std::fs::write(
        &source,
        r#"
use std.io as IO
use std.path as Paths

fn edit(out: Writer) -> Result<int, IoError> {
  let _ = out
  panic("atomic writer callback interrupted")
}

fn main() -> int {
  match IO.fs.with_atomic_writer(Paths.from_string("joined.txt"), edit) with
  | Ok(value) -> value
  | Err(_) -> 2
}
"#,
    )
    .unwrap();
    let destination = working.join("joined.txt");
    std::fs::write(&destination, b"previous").unwrap();
    for engine in ["mir", "aot"] {
        let interrupted = run_source(&source, working, engine, true);
        let stderr = String::from_utf8_lossy(&interrupted.stderr);
        assert_eq!(interrupted.status.code(), Some(1), "{engine}: {stderr}");
        assert!(
            stderr.contains("atomic writer callback interrupted"),
            "{stderr}"
        );
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_no_atomic_writer_stage(working);
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn atomic_writer_waits_for_inner_reader_to_close() {
    let source = r#"
use std.io as IO
use std.path as Paths

fn write_output(src: Path, dst: Path) -> Result<int, IoError> {
  match perform Io.open(Paths.from_string("missing.txt"), IoOpenMode.Read) with
  | Ok(_) -> Ok(2)
  | Err(close_error) -> {
    let file = try (perform Io.open(src, IoOpenMode.Read))
    handle (with IO.fs.with_atomic_writer(dst) as out, IO.with_reader(src) as reader {
      let _ = out
      let _ = reader
      Ok(0)
    }) with handler Io {
      operation open(_, _, resume) { resume(Ok(file)) }
      operation read(_, _, _) { Ok(3) }
      operation write(_, _, _) { Ok(4) }
      operation flush(_, _) { Ok(5) }
      operation close(_, resume) { resume(Err(close_error)) }
      operation log(_, _) { Ok(6) }
      return value { value }
    }
  }
}

fn main() -> int {
  match write_output(Paths.from_string("input.txt"), Paths.from_string("joined.txt")) with
  | Ok(status) -> status
  | Err(error) -> {
    let _ = IO.eprintln_error(error)
    1
  }
}
"#;
    let temporary = tempfile::tempdir().unwrap();
    let working = temporary.path();
    let destination = working.join("joined.txt");
    std::fs::write(working.join("input.txt"), b"new data").unwrap();
    for engine in ["mir", "aot"] {
        std::fs::write(&destination, b"previous").unwrap();
        let failed = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(working)
            .args([
                "run",
                "--engine",
                engine,
                "--profile",
                "debug",
                "--experimental-effects",
                "--effect-stage",
                "beta",
                "--capability",
                "runtime.io",
                "--capability",
                "io.fs.read",
                "--capability",
                "filesystem",
                "-c",
                source,
            ])
            .output()
            .unwrap();
        assert_file_error(&failed, "OpenRead", "missing.txt");
        assert_eq!(std::fs::read(&destination).unwrap(), b"previous");
        assert_no_atomic_writer_stage(working);
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn eprintln_error_returns_the_stderr_write_result() {
    use std::process::Stdio;

    let temporary = tempfile::tempdir().unwrap();
    let working = temporary.path();
    let source = working.join("report.reml");
    std::fs::write(
        &source,
        r#"
use std.io as IO
use std.path as Paths

fn main() -> int {
  match IO.read_text(Paths.from_string("missing.txt"), 16, IO.decode_options_default()) with
  | Ok(_) -> 2
  | Err(original) -> {
    let reported = IO.eprintln_error(original)
    if original.kind != IoErrorKind.NotFound then return 4
    match reported with
    | Ok(_) -> 0
    | Err(write_error) -> if write_error.kind == IoErrorKind.BrokenPipe then 42 else 3
  }
}
"#,
    )
    .unwrap();

    let mir = run_source(&source, working, "mir", true);
    assert_eq!(mir.status.code(), Some(0), "{mir:?}");
    assert_file_error_line(&mir, "OpenRead", "missing.txt");

    let artifacts = working.join("artifacts");
    let build = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(working)
        .args([
            "build",
            "--engine",
            "aot",
            "--capability",
            "filesystem",
            "--keep-artifacts",
        ])
        .arg(&artifacts)
        .arg(&source)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    let program = artifacts.join("program");
    let aot = Command::new(&program)
        .current_dir(working)
        .output()
        .unwrap();
    assert_eq!(aot.status.code(), Some(0), "{aot:?}");
    assert_file_error_line(&aot, "OpenRead", "missing.txt");

    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let closed_stderr = Command::new(&program)
        .current_dir(working)
        .stderr(Stdio::from(writer))
        .output()
        .unwrap();
    assert_eq!(closed_stderr.status.code(), Some(42), "{closed_stderr:?}");
    assert!(closed_stderr.stdout.is_empty());
}

#[test]
fn grouped_with_copy_retains_the_path_of_the_failed_step() {
    let example = repository_root().join("docs/examples/file_io/join_files/main.reml");
    let program = std::fs::read_to_string(example).unwrap();
    let temporary = tempfile::tempdir().expect("コピー失敗の検証領域を作成");
    let source = temporary.path().join("join_files.reml");
    let fixture = temporary.path().join("files.json");
    let engines: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["mir", "aot"]
    } else {
        &["mir"]
    };

    for (injected, operation, path) in [
        (&["read"][..], "Read", "first.txt"),
        (&["write"][..], "Write", "joined.txt"),
        (&["flush"][..], "Flush", "joined.txt"),
        (&["close"][..], "Close", "joined.txt"),
        (&["read", "close"][..], "Read", "first.txt"),
    ] {
        let test = format!(
            r#"
test exact_error_location {{
  let result = join_files(Paths.from_string("first.txt"),
    Paths.from_string("second.txt"), Paths.from_string("joined.txt"))
  expect match result with
    | Err(error) -> match (error.operation, error.path) with
      | (Some(operation), Some(path)) -> {{
        let expected = "{operation} {path}: " + error.message
        let located = operation == "{operation}" && Paths.to_string(path) == "{path}" && error.message != ""
        located && IO.format_error(error) == expected
      }}
      | _ -> false
    | Ok(_) -> false
}}
"#
        );
        std::fs::write(&source, format!("{program}\n{test}")).unwrap();
        let failures: serde_json::Map<_, _> = injected
            .iter()
            .map(|operation| ((*operation).to_owned(), serde_json::json!("fail")))
            .collect();
        let fixture_data = serde_json::json!({
            "files": { "first.txt": [97], "second.txt": [98] },
            "operations": failures
        });
        std::fs::write(&fixture, fixture_data.to_string()).unwrap();
        for engine in engines {
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .current_dir(temporary.path())
                .args([
                    "test",
                    "--engine",
                    engine,
                    "--report",
                    "json",
                    "--io-fixture",
                ])
                .arg(&fixture)
                .arg(&source)
                .output()
                .expect("フィクスチャでファイル連結を実行");
            assert!(
                output.status.success(),
                "{engine} {injected:?}: {}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }
}

#[test]
fn text_file_io_matches_on_mir_and_supported_aot() {
    let repository = repository_root();
    let temporary = tempfile::tempdir().expect("I/O reliability workspace");
    let engines: &[&str] = if cfg!(target_os = "macos") {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    for &engine in engines {
        let working = temporary.path().join(engine);
        std::fs::create_dir(&working).expect("engine workspace");
        std::fs::write(working.join("rrcr-invalid-utf8.bin"), [b'a', 0xff, b'b'])
            .expect("invalid UTF-8 fixture");
        std::fs::write(working.join("convenience-invalid.txt"), b"good\n\xff\n")
            .expect("不正な UTF-8 を含む入力ファイルを作成");
        for fixture in [
            "io_text_convenience.reml",
            "io_roundtrip.reml",
            "io_append_limit.reml",
            "io_invalid_utf8.reml",
            "io_missing.reml",
            "io_write_failure.reml",
        ] {
            let output = run_fixture(&repository, &working, fixture, engine, true);
            assert_eq!(
                output.status.code(),
                Some(0),
                "fixture={fixture} engine={engine} stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn text_file_read_reports_native_provider_availability() {
    let repository = repository_root();
    let working = tempfile::tempdir().expect("I/O provider workspace");
    let path = working.path().join("rrcr-existing-text.txt");
    std::fs::write(&path, "Reml").expect("write existing input");

    for engine in ["mir", "aot"] {
        let expected = if engine == "aot" && !cfg!(target_os = "macos") {
            80
        } else {
            42
        };
        let output = run_fixture(
            &repository,
            working.path(),
            "io_read_existing.reml",
            engine,
            true,
        );
        assert_eq!(
            output.status.code(),
            Some(expected),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        assert_eq!(std::fs::read(&path).expect("read existing input"), b"Reml");
    }
}

#[test]
fn path_relative_to_returns_relative_values_and_typed_failures() {
    let repository = repository_root();
    let working = tempfile::tempdir().expect("相対パス判定の作業領域");
    let engines: &[&str] = if cfg!(target_os = "macos") {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    for &engine in engines {
        let result = run_fixture(
            &repository,
            working.path(),
            "path_relative_to.reml",
            engine,
            false,
        );
        assert_eq!(
            result.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn text_file_io_requires_filesystem_capability_on_every_engine() {
    let repository = repository_root();
    let temporary = tempfile::tempdir().expect("I/O denial workspace");
    for engine in ["mir", "aot"] {
        let working = temporary.path().join(engine);
        std::fs::create_dir(&working).expect("engine denial workspace");
        let output = run_fixture(&repository, &working, "io_roundtrip.reml", engine, false);
        assert_eq!(
            output.status.code(),
            Some(1),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("execution.capability.denied"),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!working.join("rrcr-io-roundtrip.txt").exists());
    }
}

#[cfg(unix)]
#[test]
fn path_value_equality_and_file_identity_are_distinct() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let repository = repository_root();
    let working = tempfile::tempdir().expect("同一ファイル判定の作業領域");
    let original = working.path().join("identity-original.txt");
    std::fs::write(&original, b"same contents").unwrap();
    std::fs::write(working.path().join("identity-other.txt"), b"same contents").unwrap();
    std::fs::hard_link(&original, working.path().join("identity-hardlink.txt")).unwrap();
    symlink(
        "identity-original.txt",
        working.path().join("identity-link.txt"),
    )
    .unwrap();
    symlink(
        "identity-missing.txt",
        working.path().join("identity-dangling.txt"),
    )
    .unwrap();

    let engines: &[&str] = if cfg!(target_os = "macos") {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    let assert_fixture = |fixture: &str, engine: &str| {
        let output = run_fixture(&repository, working.path(), fixture, engine, true);
        assert_eq!(
            output.status.code(),
            Some(42),
            "fixture={fixture} engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    for &engine in engines {
        assert_fixture("path_value_equality.reml", engine);
        assert_fixture("io_same_file.reml", engine);
        let denied = run_fixture(
            &repository,
            working.path(),
            "io_same_file.reml",
            engine,
            false,
        );
        assert_eq!(denied.status.code(), Some(1), "engine={engine}");
        assert!(String::from_utf8_lossy(&denied.stderr).contains("execution.capability.denied"));
    }

    let protected = working.path().join("identity-noaccess");
    std::fs::create_dir(&protected).unwrap();
    let hidden = protected.join("hidden.txt");
    std::fs::write(&hidden, b"unreachable").unwrap();
    let permissions = std::fs::metadata(&protected).unwrap().permissions();
    std::fs::set_permissions(&protected, std::fs::Permissions::from_mode(0)).unwrap();
    let denied = std::fs::metadata(&hidden)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied);
    let outcomes = if denied {
        engines
            .iter()
            .map(|engine| {
                (
                    engine,
                    run_fixture(
                        &repository,
                        working.path(),
                        "io_same_file_denied.reml",
                        engine,
                        true,
                    ),
                )
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    std::fs::set_permissions(&protected, permissions).unwrap();
    for (engine, output) in outcomes {
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn rooted_open_restricts_the_path_and_returns_a_readable_file() {
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};

    let repository = repository_root();
    let working = tempfile::tempdir().expect("ルート制約の作業領域");
    let root = working.path().join("fixture-root");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/data.txt"), b"Reml").unwrap();
    fs::write(working.path().join("outside.txt"), b"else").unwrap();
    symlink("sub", root.join("dir-link")).unwrap();
    symlink("sub/data.txt", root.join("file-link")).unwrap();
    symlink("missing", root.join("dangling")).unwrap();
    symlink("../outside.txt", root.join("escape")).unwrap();
    let protected = root.join("noaccess");
    fs::create_dir(&protected).unwrap();
    let hidden = protected.join("data.txt");
    fs::write(&hidden, b"Reml").unwrap();
    let permissions = fs::metadata(&protected).unwrap().permissions();
    fs::set_permissions(&protected, fs::Permissions::from_mode(0)).unwrap();
    let denied = fs::File::open(&hidden)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied);
    let expect_exit = |engine: &str, fixture: &str, output: Output, code: i32| {
        assert_eq!(
            output.status.code(),
            Some(code),
            "engine={engine} fixture={fixture} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let engines = ["mir", "aot"];
    let results = engines.map(|engine| {
        let strict = run_fixture(&repository, working.path(), "io_rooted.reml", engine, true);
        let protected = denied.then(|| {
            run_fixture(
                &repository,
                working.path(),
                "io_rooted_denied.reml",
                engine,
                true,
            )
        });
        (strict, protected)
    });
    fs::set_permissions(&protected, permissions).unwrap();
    for (engine, (strict, protected)) in engines.into_iter().zip(results) {
        let expected = if cfg!(target_os = "macos") { 43 } else { 42 };
        expect_exit(engine, "io_rooted.reml", strict, expected);
        if let Some(protected) = protected {
            expect_exit(engine, "io_rooted_denied.reml", protected, 42);
        }
        let source =
            repository.join("tools/reml/tests/fixtures/reliability/io/io_rooted_unavailable.reml");
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(working.path())
            .args([
                "run",
                "--engine",
                engine,
                "--profile",
                "deterministic",
                "--capability",
                "filesystem",
            ])
            .arg(source)
            .output()
            .unwrap();
        expect_exit(engine, "io_rooted_unavailable.reml", output, 42);
    }
}

#[cfg(unix)]
#[test]
fn path_exists_distinguishes_absence_from_lookup_failure() {
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};

    let repository = repository_root();
    let working = tempfile::tempdir().expect("存在確認の作業領域");
    fs::write(working.path().join("exists-file.txt"), "Reml").unwrap();
    fs::create_dir(working.path().join("exists-dir")).unwrap();
    symlink("exists-file.txt", working.path().join("exists-link")).unwrap();
    symlink("exists-absent.txt", working.path().join("exists-dangling")).unwrap();

    let directory = working.path().join("exists-noaccess");
    fs::create_dir(&directory).unwrap();
    let hidden = directory.join("hidden.txt");
    fs::write(&hidden, "Reml").unwrap();
    let permissions = fs::metadata(&directory).unwrap().permissions();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0)).unwrap();
    let denied = fs::metadata(&hidden)
        .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied);
    let engines: &[&str] = if cfg!(target_os = "macos") {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    let outcomes = engines
        .iter()
        .map(|&engine| {
            let normal = run_fixture(
                &repository,
                working.path(),
                "path_exists.reml",
                engine,
                true,
            );
            let protected = denied.then(|| {
                run_fixture(
                    &repository,
                    working.path(),
                    "path_exists_denied.reml",
                    engine,
                    true,
                )
            });
            (engine, normal, protected)
        })
        .collect::<Vec<_>>();
    fs::set_permissions(&directory, permissions).unwrap();
    for (engine, normal, protected) in outcomes {
        for output in std::iter::once(normal).chain(protected) {
            assert_eq!(
                output.status.code(),
                Some(42),
                "engine={engine} stderr={}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn file_changes_perform_direct_and_atomic_updates() {
    use std::fs;

    let repository = repository_root();
    let temporary = tempfile::tempdir().expect("ファイル置換の作業領域");
    for engine in ["mir", "aot"] {
        let working = temporary.path().join(engine);
        fs::create_dir(&working).unwrap();
        for (name, content) in [
            ("source", "Reml"),
            ("copy", "old copy"),
            ("move-source", "from"),
            ("move-destination", "to"),
            ("replace-one", "one"),
            ("replace-two", "two"),
            ("replace-destination", "old"),
            ("written", "old"),
        ] {
            fs::write(working.join(name), content).unwrap();
        }
        let output = run_fixture(&repository, &working, "io_file_changes.reml", engine, true);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr),
        );
        assert!(!working.join("move-source").exists());
        assert!(!working.join("replace-one").exists());
        assert!(!working.join("replace-two").exists());
        assert_eq!(fs::read(working.join("copy")).unwrap(), b"Reml");
        assert_eq!(fs::read(working.join("move-destination")).unwrap(), b"to");
        assert_eq!(
            fs::read(working.join("replace-destination")).unwrap(),
            b"two"
        );
        assert_eq!(fs::read(working.join("written")).unwrap(), b"durable");
        assert!(fs::read_dir(&working).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".reml-write-")
        }));
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn watcher_delivers_changes_and_rescans_then_allows_callback_stop() {
    use std::fs;
    use std::process::{Child, Stdio};
    use std::thread;
    use std::time::{Duration, Instant, SystemTime};

    fn wait_for_file(child: &mut Child, path: &Path) {
        let start = Instant::now();
        while !path.exists() {
            let exit = child.try_wait().unwrap();
            assert!(exit.is_none(), "{path:?} を書き込む前に終了: {exit:?}");
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "{path:?} の待機期限"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    let source = repository_root().join("tools/reml/tests/fixtures/reliability/io/io_watcher.reml");
    let temporary = tempfile::tempdir().unwrap();
    for burst in [false, true] {
        let working = temporary
            .path()
            .join(if burst { "burst" } else { "normal" });
        let root = working.join("watched");
        fs::create_dir_all(&root).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
        command.current_dir(&working).args([
            "run",
            "--engine",
            "aot",
            "--profile",
            "normal",
            "--timeout-ms",
            "15000",
            "--capability",
            "filesystem",
            "--capability",
            "io.watch",
        ]);
        if burst {
            fs::write(working.join("burst"), "").unwrap();
            fs::write(working.join("recover"), "").unwrap();
            // PollWatcher は秒単位で更新時刻を比較する。監視先ディレクトリの
            // 更新時刻を変えずに、回復後のファイル変更を一件だけ発生させる。
            fs::File::create(root.join("recovered.txt"))
                .unwrap()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000))
                .unwrap();
            command.args(["--env", "REML_WATCHER_BACKEND=poll"]);
        }
        let mut child = command
            .arg(&source)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        wait_for_file(&mut child, &working.join("ready"));
        let ordinary = if burst {
            fs::write(root.join("initial.txt"), "initial").unwrap();
            wait_for_file(&mut child, &working.join("blocked"));
            for index in 0..80 {
                fs::write(root.join(index.to_string()), "burst").unwrap();
            }
            thread::sleep(Duration::from_millis(500));
            fs::write(working.join("go"), "").unwrap();
            let rescan = working.join("rescan");
            wait_for_file(&mut child, &rescan);
            assert_eq!(
                fs::read_to_string(rescan).unwrap(),
                root.canonicalize().unwrap().to_str().unwrap()
            );
            // 再走査と、その後に残った通常通知の頻度制限が解けるのを待つ。
            thread::sleep(Duration::from_millis(1500));
            root.join("recovered.txt")
        } else {
            root.join("normal.txt")
        };
        fs::write(&ordinary, "change").unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            fs::read_to_string(working.join("observed")).unwrap(),
            ordinary.canonicalize().unwrap().to_str().unwrap()
        );
    }
}
