//! CSV、JSON、数値を、実際の `Reader` と `Writer` で読み書きできることを確かめる。
#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const OUTPUT: &str = "\
true true ok ok
ok
std.encode.csv.record_limit_exceeded: CSV record byte limit exceeded
std.encode.json.output_limit_exceeded: JSON output byte limit exceeded
{\"k\":[1,2.5],\"日\":null}
std.encode.json.invalid_input
std.encode.json.invalid_input
std.encode.json.input_limit_exceeded
255 65534 4000000000 18446744073709551615
-128 -2 -2147483648 -9223372036854775807
42 std.encode.binary.unexpected_eof
255 65534 4000000000 18446744073709551615
-128 -2 -2147483648 -9223372036854775807
42 std.encode.binary.unexpected_eof
<3><3> ok
<3><2> ok
<3><3><2> ok
std.encode.csv.write_failed: Writer.write made no progress
std.encode.json.write_failed: Writer.write made no progress
std.encode.binary.write_failed: Writer.write made no progress
tagged.negative: negative
1633837924 std.encode.json.invalid_input
300
";

fn fixture(name: &str) -> String {
    format!(
        "{}/tests/fixtures/reliability/io/{name}.reml",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn workspace() -> tempfile::TempDir {
    let directory = tempfile::tempdir().expect("作業用ディレクトリ");
    for (name, contents) in [
        ("value.json", "{\"k\":[1,2.5],\"日\":null}"),
        ("broken.json", "{\"k\":"),
        ("empty.json", ""),
        ("letters.txt", "abcdefgh"),
    ] {
        fs::write(directory.path().join(name), contents).unwrap();
    }
    directory
}

fn run(directory: &Path, name: &str, optimization: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory)
        .args(["run", "--timeout-ms", "60000", "--engine", "aot"])
        .args(["--optimization", optimization, "--capability", "filesystem"])
        .arg(fixture(name))
        .output()
        .expect("Reml のプログラムを実行する")
}

fn check(optimization: &str) {
    let directory = workspace();
    let output = run(directory.path(), "io_codecs", optimization);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), OUTPUT);
    assert_eq!(
        fs::read_to_string(directory.path().join("codecs.txt")).unwrap(),
        "line\nline\ng,h\ntruea,\"b,b\",\"c\"\"d\",\"1\n2\"\n"
    );
    // 最後に書いたリトルエンディアンの並び。
    let mut numbers = vec![255, 0xfe, 0xff, 0x00, 0x28, 0x6b, 0xee];
    numbers.extend([0xff; 8]);
    numbers.extend([0x80, 0xfe, 0xff, 0, 0, 0, 0x80]);
    numbers.extend([1, 0, 0, 0, 0, 0, 0, 0x80]);
    numbers.extend(b"T42T4");
    assert_eq!(
        fs::read(directory.path().join("numbers.bin")).unwrap(),
        numbers
    );
}

#[test]
fn unoptimized_codecs_use_real_readers_and_writers() {
    check("0");
}

#[test]
fn optimized_codecs_use_real_readers_and_writers() {
    check("2");
}

#[test]
fn moved_files_stay_open_until_the_last_owner_releases_them() {
    for optimization in ["0", "2"] {
        let directory = workspace();
        let output = run(directory.path(), "io_file_moves", optimization);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "100\n99\n101\n97\n97\ndefer\ndefer\n97\n99\nok\nokok\nokok\n99\n"
        );
        assert_eq!(
            fs::read_to_string(directory.path().join("copied.txt")).unwrap(),
            "abcdefghabcdefgh"
        );
    }
}

#[test]
fn borrowed_files_stay_open_for_the_caller() {
    for optimization in ["0", "2"] {
        let directory = workspace();
        let output = run(directory.path(), "io_file_borrows", optimization);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "abcdefg\nab99,1:100\nabcdefg\nab\ncd\nef\ngh\nabcdefg\nabcd\nabcde\nabc\n"
        );
        assert_eq!(
            fs::read(directory.path().join("borrowed.txt")).unwrap(),
            b"abcdefgh!?"
        );
    }
}

#[test]
fn program_readers_can_be_borrowed_in_both_engines() {
    for arguments in [
        ["--engine", "mir", "--optimization", "0"],
        ["--engine", "aot", "--optimization", "0"],
        ["--engine", "aot", "--optimization", "2"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--timeout-ms", "60000"])
            .args(arguments)
            .arg(fixture("io_custom_borrows"))
            .output()
            .expect("Reml のプログラムを実行する");
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "77777888\nxxxx--\n",
            "{arguments:?}"
        );
    }
}

#[test]
fn another_module_can_borrow_a_file() {
    let directory = workspace();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .args(["run", "--timeout-ms", "60000", "--engine", "aot"])
        .args(["--capability", "filesystem"])
        .arg(format!(
            "{}/tests/fixtures/borrowed_files",
            env!("CARGO_MANIFEST_DIR")
        ))
        .output()
        .expect("Reml のプログラムを実行する");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "abcd\nab\n");
}

#[test]
fn a_panicking_writer_stops_the_program() {
    let directory = workspace();
    let output = run(directory.path(), "io_codecs_panic", "0");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("division by zero"),
        "{output:?}"
    );
}

#[test]
fn programs_cannot_implement_standard_traits_for_standard_types() {
    let directory = workspace();
    let output = run(directory.path(), "io_codecs_orphan", "0");
    assert!(!output.status.success(), "{output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("typeclass.impl.orphan"),
        "{output:?}"
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn codecs_release_files_and_intermediate_values() {
    for name in ["io_codecs", "io_file_moves", "io_file_borrows"] {
        check_leaks(name);
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn check_leaks(name: &str) {
    let directory = workspace();
    let artifacts = directory.path().join("artifacts");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["build", "--keep-artifacts"])
        .arg(&artifacts)
        .arg(fixture(name))
        .output()
        .expect("Reml のプログラムをビルドする");
    assert!(output.status.success(), "{output:?}");
    let output = Command::new("leaks")
        .current_dir(directory.path())
        .args(["--atExit", "--"])
        .arg(artifacts.join("program"))
        .output()
        .expect("leaks を実行する");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        report.contains(" 0 leaks for 0 total leaked bytes"),
        "{name}: {report}"
    );
}
