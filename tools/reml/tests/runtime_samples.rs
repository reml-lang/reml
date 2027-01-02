//! Runs every sample under `tests/examples/runtime_smoke` on both public engines.
//!
//! A sample succeeds with exit code 0. `fixtures/runtime-samples.tsv` lists the samples
//! that end differently, so a changed exit code, a newly supported operation, and a
//! sample that stops being runnable all fail here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn repository() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
}

fn samples() -> BTreeMap<String, PathBuf> {
    std::fs::read_dir(repository().join("tests/examples/runtime_smoke"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "reml")
        })
        .map(|path| {
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            (name, path)
        })
        .collect()
}

/// Returns the expected MIR and AOT results by sample name.
fn exceptions() -> BTreeMap<&'static str, [&'static str; 2]> {
    include_str!("fixtures/runtime-samples.tsv")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut fields = line.split('\t');
            let name = fields.next().unwrap();
            let results = [(); 2].map(|()| fields.next().expect("MIR and AOT results"));
            (name, results)
        })
        .collect()
}

/// Creates the files that samples read from below their working directory.
fn prepare(source: &str, directory: &Path) {
    for (name, contents) in [
        ("input.txt", "fixture"),
        ("lines.txt", "alpha\n\nomega"),
        ("style-guard.txt", "native\n"),
    ] {
        std::fs::write(directory.join(name), contents).unwrap();
    }
    for token in source.split('"') {
        let Some(end) = token.find("/runtime-fixture") else {
            continue;
        };
        let fixture = directory.join(&token[..end]).join("runtime-fixture");
        if fixture.exists() {
            continue;
        }
        std::fs::create_dir_all(&fixture).unwrap();
        for (name, contents) in [
            ("input.txt", "Reml IO input\n"),
            ("source.txt", "source\n"),
            ("replacement.txt", "replacement\n"),
            ("plain.txt", "path fixture\n"),
            ("config.invalid.yaml", "name: [\n"),
            ("input.csv", "alpha,1\nbeta,2\n"),
        ] {
            std::fs::write(fixture.join(name), contents).unwrap();
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("plain.txt", fixture.join("safe-link")).unwrap();
            std::os::unix::fs::symlink("../outside.txt", fixture.join("unsafe-link")).unwrap();
        }
    }
    #[cfg(unix)]
    for name in ["spec", "tests"] {
        std::os::unix::fs::symlink(repository().join(name), directory.join(name)).unwrap();
    }
}

/// Reports an exit code, or the last stable diagnostic code when the engine refused to run.
fn run(engine: &str, sample: &Path) -> (String, String) {
    let directory = tempfile::tempdir().unwrap();
    prepare(&std::fs::read_to_string(sample).unwrap(), directory.path());
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
    command
        .current_dir(directory.path())
        .args(["run", "--engine", engine, "--timeout-ms", "60000"])
        .args(["--env", "REML_P30_024_ENV=owned-value"]);
    for capability in [
        "filesystem",
        "time",
        "environment",
        "io.fs.read",
        "io.fs.write",
        "net",
        "net.tcp.connect",
    ] {
        command.args(["--capability", capability]);
    }
    if engine == "aot" {
        command.args(["--capability", "c-ffi", "--capability", "ffi"]);
    }
    let output = command.arg(sample).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let refusal = stderr
        .lines()
        .rev()
        .filter_map(|line| line.split_once(": "))
        .map(|(code, _)| code)
        .find(|code| code.starts_with("execution."));
    let result = match (output.status.code(), refusal) {
        (Some(1), Some(code)) => code.to_owned(),
        (Some(code), _) => code.to_string(),
        (None, _) => "signal".to_owned(),
    };
    let detail = format!("{}{}", String::from_utf8_lossy(&output.stdout), stderr);
    (result, detail)
}

fn check(engine: &str, column: usize) {
    let samples = samples().into_iter().collect::<Vec<_>>();
    let exceptions = exceptions();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(BTreeMap::new());
    // MIR runs finish early, so the AOT test is the one that needs every core.
    let cores = std::thread::available_parallelism().map_or(1, |count| count.get());
    let workers = if engine == "aot" {
        cores
    } else {
        cores.div_ceil(3)
    };
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some((name, path)) = samples.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let expected = exceptions.get(name.as_str()).map_or("0", |row| row[column]);
                    let (actual, detail) = run(engine, path);
                    if actual != expected {
                        let tail = detail.chars().rev().take(600).collect::<Vec<_>>();
                        let tail = tail.into_iter().rev().collect::<String>();
                        failures.lock().unwrap().insert(
                            name.clone(),
                            format!(
                                "{name}\t{engine}\texpected {expected}\tactual {actual}\n{tail}"
                            ),
                        );
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(
        failures.is_empty(),
        "{} samples changed:\n{}",
        failures.len(),
        failures.into_values().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn samples_end_with_their_listed_result_on_mir() {
    check("mir", 0);
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn samples_end_with_their_listed_result_on_aot() {
    check("aot", 1);
}

#[test]
fn the_exception_table_names_existing_samples_that_deviate() {
    let samples = samples();
    let mut previous = "";
    for (name, results) in exceptions() {
        assert!(samples.contains_key(name), "{name}: no such sample");
        assert_ne!(results, ["0", "0"], "{name}: remove the redundant row");
        assert!(previous < name);
        previous = name;
    }
    let rows = include_str!("fixtures/runtime-samples.tsv")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split('\t').next())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), rows.iter().collect::<BTreeSet<_>>().len());
}

/// Wasm rejects a program whose standard library calls have no component provider.
#[test]
fn wasm_rejects_native_only_samples_before_running_them() {
    let samples = samples();
    for name in [
        "authoring-parse-portable-second-smoke",
        "authoring-interop-platform-arena-aot-smoke",
        "authoring-platform-portable-test-first-smoke",
        "authoring-path-portable-test-second-smoke",
        "authoring-encode-hex-json-smoke",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "aot", "--target", "wasm32-wasip2"])
            .args(["--entry", "reactor"])
            .arg(&samples[name])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{name}");
        assert!(output.stdout.is_empty(), "{name}");
        assert!(
            stderr.contains("target.wasm.native_ffi_unsupported")
                || stderr.contains("target.wasm.runtime_symbol_unavailable"),
            "{name}: {stderr}"
        );
    }
}
