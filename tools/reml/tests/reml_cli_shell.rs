use ed25519_dalek::{Signer, SigningKey};
use reml_contracts::build::{
    BuildArtifactKind, ProjectArtifactMetadata, RunArtifactMetadata, RUN_ARTIFACT_METADATA_SCHEMA,
};
use reml_contracts::cli::{BuildProfileId, CanonicalTarget};
use reml_contracts::cli_surface::{canonical_cli_surface, CliSurfaceManifest};
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitCodeArtifact, TraitEnvironmentArtifact,
    PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use reml_execution::toolchain::{signature_payload, ToolchainArtifact, ToolchainManifest};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader};
use std::process::{Command, Output, Stdio};

#[cfg(unix)]
fn fake_internal_tool(directory: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = directory.join("fake-internal-tool");
    let fixture_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let zero_fixture = fixture_root.join("test-main-zero.mir.json");
    let seven_fixture = fixture_root.join("test-main-seven.mir.json");
    let check_fixture = fixture_root.join("test-check-pass.mir.json");
    let engine_error_fixture = fixture_root.join("test-engine-error.mir.json");
    let capability_denied_fixture = fixture_root.join("test-capability-denied.mir.json");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nif [ \"$1\" = \"--output\" ]; then\n  if [ \"$3\" = \"--emit-mir\" ]; then\n    case \"${{5##*/}}\" in\n      pass.reml) cp '{}' \"$4\" ;;\n      exit-seven.reml) cp '{}' \"$4\" ;;\n      check-pass.reml) cp '{}' \"$4\" ;;\n      engine-error.reml) cp '{}' \"$4\" ;;\n      capability-denied.reml) cp '{}' \"$4\" ;;\n      *) printf '%s\\n' '{{\"diagnostics\":[{{\"code\":\"parser.test\",\"severity\":\"Error\",\"message\":\"broken\"}}]}}' ; exit 1 ;;\n    esac\n    printf '%s\\n' '{{\"diagnostics\":[]}}'\n    exit 0\n  fi\n  case \"${{3##*/}}\" in\n    pass.reml|exit-seven.reml|check-pass.reml|engine-error.reml|capability-denied.reml) printf '%s\\n' '{{\"diagnostics\":[]}}' ; exit 0 ;;\n    skip.reml) printf '%s\\n' '{{\"diagnostics\":[{{\"code\":\"test.skipped\"}}]}}' ; exit 0 ;;\n    target.reml) printf '%s\\n' '{{\"diagnostics\":[{{\"code\":\"target.abi.mismatch\"}}]}}' ; exit 1 ;;\n    infra.reml) printf '%s\\n' 'not-json' ; exit 2 ;;\n    *) printf '%s\\n' '{{\"diagnostics\":[{{\"code\":\"parser.test\",\"severity\":\"Error\",\"message\":\"broken\"}}]}}' ; exit 1 ;;\n  esac\nfi\nprintf 'protocol=%s\\n' \"$REML_CLI_SUBSYSTEM_PROTOCOL\"\nprintf '%s\\n' \"$@\"\n",
            zero_fixture.display(),
            seven_fixture.display(),
            check_fixture.display(),
            engine_error_fixture.display(),
            capability_denied_fixture.display()
        ),
    )
    .expect("write fake internal tool");
    let mut permissions = std::fs::metadata(&path)
        .expect("fake metadata")
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&path, permissions).expect("make fake executable");
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(args)
        .output()
        .expect("run reml")
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn llvm_aot_mutable_slice_carries_the_array_address_and_length() {
    let source = r#"
fn write_at(a: &write [int], i: int, value: int) -> Unit {
  a[i] = value;
}
fn set_first(a: &write [int]) -> Unit {
  if len(a) != 0 { write_at(a, 0, 42); }
}
fn apply(f: (&write [int]) -> Unit, a: &write [int]) -> Unit {
  f(a);
}
fn make(trace: &write int[*]) -> int[2] {
  trace.push(1);
  [4, 5]
}
fn main() -> int {
  var a = [0, 2, 3];
  set_first(a);
  if a[0] != 42 { return 1; }
  a[0] = 0;
  apply(set_first, a);
  if a[0] != 42 { return 2; }
  a[0] = 0;
  let action = set_first;
  action(a);
  let trace: int[*] = [*];
  let width = len(make(trace));
  if a[0] == 42 && width == 2 && len(trace) == 1 { 0 } else { 3 }
}
"#;
    let output = run(&["run", "--engine", "mir", "-c", source]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let temp = tempfile::tempdir().unwrap();
    let artifacts = temp.path().join("artifacts");
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--profile",
        "debug",
        "--optimization",
        "2",
        "--keep-artifacts",
        artifacts.to_str().unwrap(),
        "-c",
        source,
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).unwrap();
    let write = ir.split_once("define ptr @write_at(").unwrap().1;
    let write = write.split_once("\n}").unwrap().0;
    assert!(write.starts_with("{i64, ptr} %a"), "{write}");
    assert!(write.contains("icmp ult i64 %i, %slice_length"), "{write}");
    assert!(
        write.contains("getelementptr inbounds i64, ptr %slice_data"),
        "{write}"
    );
    assert!(
        write.contains("store i64 %value, ptr %slice_element_addr"),
        "{write}"
    );
    assert!(!write.contains("@reml_array"), "{write}");
    assert!(ir
        .lines()
        .any(|line| { line.contains("insertvalue {i64, ptr}") && line.contains("ptr %a_addr") }));
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn llvm_aot_keeps_small_structs_out_of_the_heap() {
    let source = r#"
struct Point { x: float, y: float }
struct Wide { values: [Point; 5] }
fn step(a: Point, b: Point) -> Point {
  let moved = a.{ x: a.x + b.x }
  Point { x: moved.x, y: moved.y * b.y }
}
fn first(wide: Wide) -> Wide { wide }
fn main() -> i64 {
  let unit = Point { x: 1.0, y: 2.0 }
  let point = step(unit, unit)
  let wide = first(Wide { values: [unit, unit, unit, unit, point] })
  if point.x == 2.0 && point.y == 4.0 && wide.values[4].y == 4.0 { 42 } else { 2 }
}
"#;
    let directory = tempfile::tempdir().unwrap();
    let artifacts = directory.path().join("artifacts");
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--profile",
        "debug",
        "--keep-artifacts",
        artifacts.to_str().unwrap(),
        "-c",
        source,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = std::fs::read_to_string(artifacts.join("module.ll")).unwrap();
    assert!(
        ir.contains("%reml.struct.Point = type { double, double }"),
        "{ir}"
    );
    let step = ir.split_once("define %reml.struct.Point @step(").unwrap().1;
    let step = step.split_once("\n}").unwrap().0;
    assert!(
        !step
            .lines()
            .any(|line| line.contains("call ") && !line.contains("@llvm.dbg.")),
        "{step}"
    );
    // 上限を超える `struct` は箱のまま渡す。
    assert!(ir.contains("define ptr @first(ptr"), "{ir}");
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn llvm_aot_checked_integer_arithmetic_preserves_signed_and_unsigned_results() {
    let source = r#"
fn signed_remainder(a: i64, b: i64) -> i64 { a % b }
fn narrow_remainder(a: i8, b: i8) -> i8 { a % b }
fn unsigned_divide(a: u64, b: u64) -> u64 { a / b }
fn unsigned_remainder(a: u64, b: u64) -> u64 { a % b }

fn main() -> i64 {
  if signed_remainder(-9223372036854775808, -1) == 0 &&
     narrow_remainder(-128, -1) == 0 &&
     signed_remainder(-9, 4) == -1 &&
     unsigned_divide(18446744073709551615, 3) == 6148914691236517205 &&
     unsigned_remainder(18446744073709551615, 4) == 3 {
    42
  } else { 2 }
}
"#;
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--optimization",
        "2",
        "-c",
        source,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn llvm_aot_checked_integer_arithmetic_unwinds_on_failure() {
    for (ty, left, op, right, reason) in [
        ("i64", "9223372036854775807", "+", "1", "integer overflow"),
        ("i8", "-128", "-", "1", "integer overflow"),
        ("u16", "65535", "*", "2", "integer overflow"),
        ("i64", "-9223372036854775808", "/", "-1", "integer overflow"),
        ("i64", "1", "/", "0", "division by zero"),
        ("u64", "1", "%", "0", "division by zero"),
    ] {
        let source = format!(
            r#"
fn calculate(a: {ty}, b: {ty}) -> {ty} {{
  defer {{ let _ = println("inner cleanup"); }};
  a {op} b
}}
fn main() -> i64 {{
  defer {{ let _ = println("outer cleanup"); }};
  let _ = calculate({left}, {right});
  let _ = println("unreachable");
  0
}}
"#,
        );
        let output = run(&[
            "run",
            "--engine",
            "aot",
            "--optimization",
            "2",
            "-c",
            &source,
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{left} {op} {right}: {stderr}"
        );
        assert_eq!(output.stdout, b"inner cleanup\nouter cleanup\n");
        assert!(
            stderr.contains("execution.program.panic") && stderr.contains(reason),
            "{stderr}"
        );
    }
}

#[cfg(unix)]
#[test]
fn run_preserves_the_program_diagnostic_when_stderr_fails() {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    let directory = tempfile::tempdir().unwrap();
    let outcome_path = directory.path().join("outcome.json");
    let (reader, writer) = UnixStream::pair().unwrap();
    drop(reader);
    let exit = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "mir", "--outcome"])
        .arg(&outcome_path)
        .args(["-c", r#"fn main() -> int { panic("元の診断") }"#])
        .stderr(Stdio::from(OwnedFd::from(writer)))
        .status()
        .unwrap();

    assert_eq!(exit.code(), Some(1));
    let outcome: serde_json::Value =
        serde_json::from_slice(&std::fs::read(outcome_path).unwrap()).unwrap();
    assert_eq!(outcome["diagnostics"][0]["code"], "execution.program.panic");
    assert_eq!(outcome["diagnostics"][0]["message"], "元の診断");
}

#[test]
fn mir_cli_answers_memory_layout_for_the_native_target() {
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        "fn main() -> MemorySize = type(MemoryLayout<i64>).stride",
    ]);
    assert_eq!(
        output.status.code(),
        Some(8),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_cli_evaluates_storage_assignment_operands_in_order() {
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        r#"
fn receiver(trace: &write Slot<int>) -> Buffer<int> {
  trace.value = trace.value * 10 + 1
  Buffer([0])
}

fn index(trace: &write Slot<int>) -> int {
  trace.value = trace.value * 10 + 2
  0
}

fn assigned(trace: &write Slot<int>) -> int {
  trace.value = trace.value * 10 + 3
  trace.value - 81
}

fn main() -> int {
  let trace = Slot(0)
  let buffer = Buffer([0])
  receiver(trace)[index(trace)] = assigned(trace)
  buffer[0] = trace.value - 81
  buffer[0]
}
"#,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_cli_runs_deferred_storage_assignment_and_checks_buffer_bounds() {
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        r#"
fn update(slot: &write Slot<int>) {
  defer slot.value = slot.value + 2
  slot.value = 40
}

fn main() -> int {
  let slot = Slot(0)
  update(slot)
  slot.value
}
"#,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    for index in [-1, 1] {
        let source = format!("fn main() -> int {{ let b = Buffer([1]); b[{index}] = 42; b[0] }}");
        let output = run(&["run", "--engine", "mir", "-c", &source]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("execution.program.panic"), "{stderr}");
    }
}

#[test]
fn mir_cli_moves_storage_and_borrows_projected_receivers() {
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        r#"
fn increment(buffer: &write Buffer<int>) { buffer[0] = buffer[0] + 1 }

fn main() -> int {
  let original = { buffer: Buffer([40]) }
  let moved = original
  increment(moved.buffer)
  increment(moved.buffer)
  moved.buffer[0]
}
"#,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        "fn main() -> int { let a = Slot(1); let b = a; a.value + b.value }",
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("ownership.unique.use_after_move"),
        "{stderr}"
    );
}

#[test]
fn mir_cli_shares_storage_explicitly() {
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        r#"
fn reborrow(slot: &write Slot<int>) { slot.value = slot.value + 1 }

fn main() -> int {
  let slot = Slot(0)
  let other = std.collections.slot.share(slot)
  reborrow(other)
  let buffer = Buffer([0])
  let shared = std.collections.buffer.share(buffer)
  shared[0] = 41
  slot.value + buffer[0]
}
"#,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_cli_releases_storage_borrows_when_shared_arguments_conflict() {
    check_storage_borrow_conflict("mir");
}

fn check_storage_borrow_conflict(engine: &str) {
    // 借用を通した読み書きを終えた後で、別のハンドルから触れる場合も含める。
    for (source, stdout) in [
        (
            r#"
fn update(left: &write Slot<int>, right: &Slot<int>) {
  let _ = println("呼び出し先")
  left.value = right.value + 1
}

fn main() -> int {
  let slot = Slot(7)
  let shared = std.collections.slot.share(slot)
  defer println(format("{}", slot.value))
  update(slot, shared)
  42
}
"#,
            "7\n",
        ),
        (
            r#"
use std.collections.buffer as Work

fn total(items: &int[*]) -> int {
  var sum = 0
  for index in 0..len(items) { sum += items[index] }
  sum
}

fn update(items: &write int[*], other: int[*]) -> int {
  items[0] = 40
  let _ = println(format("{}", total(items)))
  items[1] = 3
  let _ = println(format("{}", total(items)))
  other[0] = 1
  0
}

fn main() -> int {
  let items = Buffer([1, 2])
  let shared = Work.share(items)
  let view = Work.view(items)
  defer println(format("{}", view[0] + view[1]))
  update(items, shared)
}
"#,
            "42\n43\n43\n",
        ),
        (
            r#"
use std.collections.buffer as Work

fn update(items: &write int[*], view: ReadView<int>) -> int {
  for index in 0..len(items) { items[index] = items[index] + 1 }
  let _ = println(format("{} {}", items[0], items[1]))
  view[0]
}

fn main() -> int {
  let items = Buffer([1, 2])
  let view = Work.view(items)
  let after = Work.view(items)
  defer println(format("{}", after[0] + after[1]))
  update(items, view)
}
"#,
            "2 3\n5\n",
        ),
    ] {
        check_borrow_conflict_in(engine, source, stdout);
    }
}

fn check_borrow_conflict_in(engine: &str, source: &str, stdout: &str) {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    let outcome = directory.path().join("outcome.json");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", engine, "--profile", "debug", "--outcome"])
        .arg(&outcome)
        .args(["--code", source])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{stderr}");
    let outcome: serde_json::Value =
        serde_json::from_slice(&std::fs::read(outcome).unwrap()).unwrap();
    assert_eq!(outcome["diagnostics"][0]["code"], "execution.program.panic");
    assert_eq!(
        outcome["diagnostics"][0]["details"]["reason"],
        "ownership.storage.borrow_conflict"
    );
}

#[test]
fn buffer_growth_keeps_views_and_moves_owned_elements_out() {
    let source = include_str!("fixtures/reliability/collections/growable_buffer.reml");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    for engine in engines {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn buffer_construction_reserves_empty_storage_and_collects_in_order() {
    let source = include_str!("fixtures/reliability/collections/buffer_construction.reml");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    for engine in engines {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        r#"
use std.collections.buffer as Work
use std.collections.iter as Iter

fn main() -> int {
  let source = Iter.once(42)
  let _ = Work.from_iter(source)
  let _ = Work.from_iter(source)
  0
}
"#,
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("ownership.unique.use_after_move"),
        "{stderr}"
    );
}

#[test]
fn buffer_resize_preserves_elements_views_and_typed_failures() {
    let source = include_str!("fixtures/reliability/collections/buffer_resize.reml");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    for engine in engines {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn audited_buffer_collection_preserves_order_and_propagates_panic() {
    let source = include_str!(
        "../../../tests/examples/runtime_smoke/std-canonical-collections-collect-buffer-smoke.reml"
    );
    let panic_source = include_str!("fixtures/reliability/collections/buffer_collect_panic.reml");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    for engine in engines {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            source,
        ]);
        assert!(
            output.status.success(),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            panic_source,
        ]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{engine}\n{stderr}");
        assert!(stderr.contains("収集元の中断"), "{engine}\n{stderr}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "cleanup\n",
            "{engine}"
        );
    }
}

#[test]
fn storage_element_borrows_pin_the_container_until_call_exit() {
    let source = include_str!("fixtures/reliability/collections/storage_element_borrow.reml");
    let conflict =
        include_str!("fixtures/reliability/collections/storage_element_borrow_conflict.reml");
    let later_panic =
        include_str!("fixtures/reliability/collections/storage_element_borrow_argument_panic.reml");
    let controlled =
        include_str!("fixtures/reliability/collections/storage_element_borrow_effect.reml");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    let directory = tempfile::tempdir().unwrap();
    for engine in engines {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );

        for (name, source, failure) in [
            ("conflict", conflict, "ownership.storage.borrow_conflict"),
            ("argument_panic", later_panic, "後続引数の中断"),
        ] {
            let path = directory.path().join(format!("{engine}-{name}.json"));
            let output = Command::new(env!("CARGO_BIN_EXE_reml"))
                .args(["run", "--engine", engine, "--profile", "debug", "--outcome"])
                .arg(&path)
                .args(["-c", source])
                .output()
                .unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{engine} {name}\n{stderr}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "cleanup\n",
                "{engine} {name}\n{stderr}"
            );
            let outcome = std::fs::read_to_string(path).unwrap();
            assert!(outcome.contains(failure), "{engine} {name}");
        }
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "--experimental-effects",
            "--effect-stage",
            "beta",
            "-c",
            controlled,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn table_updates_shared_storage_and_releases_conflicting_loans() {
    let source = include_str!("fixtures/reliability/collections/table_storage.reml");
    let conflict = include_str!("fixtures/reliability/collections/table_borrow_conflict.reml");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    let directory = tempfile::tempdir().unwrap();
    for engine in engines {
        let outcome_path = directory.path().join(format!("table-{engine}.json"));
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, "--profile", "debug", "--outcome"])
            .arg(&outcome_path)
            .args(["-c", conflict])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(1),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"cleanup:42\n", "{engine}");
        let outcome = std::fs::read_to_string(outcome_path).unwrap();
        assert!(
            outcome.contains("ownership.storage.borrow_conflict"),
            "{engine}"
        );
    }
}

#[test]
fn buffer_shuffle_preserves_the_stable_sequence_and_element_ownership() {
    let source = include_str!("fixtures/reliability/collections/buffer_shuffle.reml");
    let directory = tempfile::tempdir().unwrap();
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let engines = ["mir", "aot"].as_slice();
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let engines = ["mir"].as_slice();
    for engine in engines {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
        command.args(["run", "--engine", engine, "--profile", "debug"]);
        let artifacts = directory.path().join("artifacts");
        if *engine == "aot" {
            command.arg("--keep-artifacts").arg(&artifacts);
        }
        let output = command.args(["-c", source]).output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if *engine == "aot" {
            let ir = std::fs::read_to_string(artifacts.join("module.ll")).unwrap();
            assert!(ir.contains("declare void @reml_std_random_shuffle_buffer_v2(ptr, ptr)"));
            assert!(ir.contains("call void @reml_std_random_shuffle_buffer_v2("));
        }
    }
}

#[test]
fn mir_cli_reader_read_overwrites_only_the_reported_buffer_prefix() {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    std::fs::write(directory.path().join("bytes.bin"), [65, 0, 255]).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .args([
            "run",
            "--engine",
            "mir",
            "--experimental-effects",
            "--effect-stage",
            "beta",
            "--capability",
            "runtime.io",
            "--capability",
            "filesystem",
            "--capability",
            "io.fs.read",
            "--code",
            r#"
fn read(reader: Reader) -> Result<bool, IoError> {
  let marker = 77 as u8
  let empty: Buffer<u8> = Buffer([])
  let buffer = Buffer([marker, marker, marker, marker])
  let initial = try reader.read(empty)
  let count = try reader.read(buffer)
  let end = try reader.read(buffer)
  Ok(initial == 0 && count == 3 && end == 0
    && buffer[0] == (65 as u8) && buffer[1] == (0 as u8)
    && buffer[2] == (255 as u8) && buffer[3] == marker)
}

fn main() -> int !{io, write, io_blocking, mem, panic, read} {
  match std.io.with_reader(std.path.from_string("bytes.bin"), read) with
  | Ok(true) -> 42
  | _ -> 1
}
"#,
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_cli_stream_read_returns_an_owned_prefix_and_checks_the_reader_count() {
    check_stream_read("mir");
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn llvm_aot_stream_read_returns_an_owned_prefix_and_checks_the_reader_count() {
    check_stream_read("aot");
}

fn check_stream_read(engine: &str) {
    let directory = tempfile::tempdir().expect("一時ディレクトリ");
    std::fs::write(directory.path().join("bytes.bin"), [65, 0, 255]).unwrap();
    let fixture = include_str!("fixtures/reliability/io/io_stream_read.reml");
    let arguments = [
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
        "filesystem",
        "--capability",
        "io.fs.read",
    ];
    let source = directory.path().join("stream-read.reml");
    std::fs::write(&source, fixture).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(directory.path())
        .args(arguments)
        .arg(&source)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let panic_source = fixture.replace("fn main()", "fn verify()");
    for body in [
        "let _ = forwarded(CustomReader(3), 1); 0",
        "match IO.buffered(CustomReader(3), 0) with | Err(_) -> 99 | Ok(buffered) -> { let _ = IO.read_line(buffered); 0 }",
    ] {
        std::fs::write(
            &source,
            format!(
                "{panic_source}\nfn main() -> int !{{io, io_blocking, read, write, panic}} {{ {body} }}\n"
            ),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(directory.path())
            .args(arguments)
            .arg(&source)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("execution.program.panic"), "{stderr}");
        assert!(stderr.contains("独自 Reader の読み取り"), "{stderr}");
    }
}

#[test]
fn mir_cli_observes_updates_in_read_views_and_preserves_frozen_snapshots() {
    check_storage_live_view_and_snapshot("mir");
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn llvm_aot_storage_preserves_frozen_snapshots_and_cleans_up_conflicting_loans() {
    check_storage_borrow_conflict("aot");
    check_storage_live_view_and_snapshot("aot");
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn storage_loan_drops_when_an_effect_continuation_is_discarded() {
    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--profile",
            "debug",
            "--experimental-effects",
            "--effect-stage",
            "beta",
            "-c",
            r#"
effect StopLoan : state {
  operation stop : int -> Unit
}

fn discarded(slot: &write Slot<int>) {
  let _ = perform StopLoan.stop(0)
  slot.value = 99
}

fn main() -> int {
  let slot = Slot(7)
  let shared = std.collections.slot.share(slot)
  let _ = handle discarded(slot) with handler StopLoan {
    operation stop(_, _) { () }
    return value { value }
  }
  let original = slot.value
  shared.value = 42
  if original == 7 then slot.value else 1
}
"#,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{engine}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn check_storage_live_view_and_snapshot(engine: &str) {
    let output = run(&[
        "run",
        "--engine",
        engine,
        "--profile",
        "debug",
        "-c",
        r#"
fn freeze<T>(buffer: &Buffer<T>) -> List<T> where T: Immutable, T: Shareable =
  std.collections.buffer.freeze(buffer)

fn main() -> int {
  var buffer = Buffer([{ label: "前", number: 1 }])
  let view = std.collections.buffer.view(buffer)
  let frozen = freeze(buffer)
  let shared = std.collections.buffer.share(buffer)
  shared[0] = { label: "後", number: 41 }
  buffer = Buffer([{ label: "別", number: 0 }])
  let current = view[0]
  match std.collections.list.get(frozen, -1) with | Option.None -> () | Some(_) -> panic("負の添字")
  match std.collections.list.get(frozen, 1) with | Option.None -> () | Some(_) -> panic("範囲外")
  match std.collections.list.get(frozen, 0) with
  | Some(before) -> {
    if before.label == "前" && current.label == "後" && std.collections.read_view.len(view) == 1
    then before.number + current.number
    else 0
  }
  | Option.None -> 0
}
"#,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_cli_string_comparison_preserves_the_original_sequence() {
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        r#"
use std.text.unicode as Unicode

fn main() -> int {
  let composed = "é"
  let decomposed = "e" + "\u{0301}"
  let different = composed != decomposed
  let ordered = decomposed < "f" && "f" < composed
  let equivalent = Unicode.eq_canonical(composed, decomposed)
  let distinctions = !Unicode.eq_canonical(composed, "É") && !Unicode.eq_canonical("Ａ", "A")
  if different && ordered && equivalent && distinctions then 0 else 1
}
"#,
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn export_same_trait_package(
    directory: &std::path::Path,
    frontend: &std::path::Path,
    name: &str,
    checksum: char,
    value: i64,
) -> (
    PackageIdentity,
    std::path::PathBuf,
    std::path::PathBuf,
    TraitEnvironmentArtifact,
) {
    let source_path = directory.join(format!("{name}.reml"));
    let identity_path = directory.join(format!("{name}.identity.json"));
    let environment_path = directory.join(format!("{name}.traits.json"));
    let code_path = directory.join(format!("{name}.trait-code.json"));
    std::fs::write(
        &source_path,
        format!(
            "module Packages.{name}\npub trait Same<T> {{ fn run(value: T) -> i64; }}\nfn answer() -> i64 {{ {value} }}\nimpl<T> Same<T> for T {{ fn run(value: T) -> i64 = answer() }}\n"
        ),
    )
    .expect("write aliased dependency source");
    let identity = PackageIdentity {
        name: name.into(),
        resolved_version: "1.0.0".into(),
        source_identity: format!("registry:https://packages.reml.dev/{name}"),
        checksum_sha256: checksum.to_string().repeat(64),
    };
    std::fs::write(
        &identity_path,
        serde_json::to_vec(&identity).expect("serialize dependency identity"),
    )
    .expect("write dependency identity");
    let output = Command::new(frontend)
        .args([
            "--emit-trait-artifact",
            environment_path.to_str().expect("UTF-8 environment path"),
            "--emit-trait-code-artifact",
            code_path.to_str().expect("UTF-8 code path"),
            "--package-identity",
            identity_path.to_str().expect("UTF-8 identity path"),
            source_path.to_str().expect("UTF-8 source path"),
        ])
        .output()
        .expect("export aliased dependency");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&environment_path).expect("read dependency environment"),
    )
    .expect("validate dependency environment");
    (identity, environment_path, code_path, artifact)
}

#[test]
fn root_help_and_version_are_offline_success_paths() {
    let help = run(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(help.stderr.is_empty());
    let text = String::from_utf8(help.stdout).expect("UTF-8 help");
    for stage in ["stable:", "experimental:", "planned:", "deferred:"] {
        assert!(text.contains(stage), "missing stage {stage}: {text}");
    }

    let version = run(&["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(version.stdout).expect("UTF-8 version"),
        format!("reml {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(version.stderr.is_empty());

    let json_version = run(&["--version", "--output", "json"]);
    assert_eq!(json_version.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&json_version.stdout).expect("version JSON");
    assert_eq!(value["name"], "reml");
    assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
    assert!(value.get("unicode").is_none());
}

#[test]
fn version_reports_unicode_versions_for_the_selected_execution_target() {
    let report = |options: &[&str]| {
        let mut args = vec!["version", "--unicode", "--output", "json"];
        args.extend_from_slice(options);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "{:?}", output.stderr);
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        json["unicode"].clone()
    };
    let mir = report(&[]);
    assert_eq!(mir["engine"], "mir");
    assert_eq!(mir["target"], "native");
    let components = mir["components"].as_array().unwrap();
    for (name, version) in [
        ("grapheme_segmentation", "16.0.0"),
        ("normalization", "17.0.0"),
        ("case_mapping", "17.0.0"),
        ("case_folding", "17.0.0"),
        ("terminal_display_width", "15.1.0"),
        ("regex_classes", "16.0.0"),
    ] {
        let entry = components
            .iter()
            .find(|entry| entry["name"] == name)
            .unwrap();
        assert_eq!(entry["data_version"], version);
        assert_eq!(entry["availability"], "bundled");
    }
    for engine in ["aot", "llvm_jit"] {
        let native = report(&["--engine", engine]);
        assert_eq!(native["engine"], engine);
        let pattern = native["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == "match_regex")
            .unwrap();
        assert_eq!(pattern["implementation"], "PCRE2");
        if engine == "llvm_jit" && cfg!(feature = "orc-jit") {
            assert_eq!(native["jit_driver"], "orc");
            assert!(pattern["inspection_error"].is_null(), "{pattern}");
            assert!(pattern["implementation_version"].is_string(), "{pattern}");
        }
        if !pattern["inspection_error"].is_null() {
            assert_eq!(pattern["availability"], "external");
            assert!(pattern["implementation_version"].is_null());
            assert!(pattern["data_version"].is_null());
        } else {
            assert!(pattern["implementation_version"].is_string(), "{pattern}");
            if pattern["availability"] == "external_no_unicode" {
                assert!(pattern["data_version"].is_null());
            } else {
                assert_eq!(pattern["availability"], "external");
                assert!(pattern["data_version"].is_string(), "{pattern}");
            }
        }
    }
    for target in ["wasm32-unknown-unknown", "wasm32-wasip2"] {
        let wasm = report(&["--target", target]);
        assert_eq!(wasm["engine"], "aot");
        assert_eq!(wasm["target"], target);
        assert!(wasm["components"].as_array().unwrap().iter().all(|entry| {
            entry["availability"] == "unsupported" && entry["data_version"].is_null()
        }));
    }
    let invalid = run(&[
        "version",
        "--unicode",
        "--engine",
        "mir",
        "--target",
        "wasm32-wasip2",
    ]);
    assert_eq!(invalid.status.code(), Some(2));

    let missing = tempfile::tempdir().unwrap().path().join("missing-runtime");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "version",
            "--unicode",
            "--engine",
            "aot",
            "--output",
            "json",
        ])
        .env("REML_RUNTIME_PATH", missing)
        .output()
        .unwrap();
    assert!(output.status.success());
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let pattern = result["unicode"]["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["name"] == "match_regex")
        .unwrap();
    assert!(pattern["data_version"].is_null());
    assert!(pattern["inspection_error"]
        .as_str()
        .unwrap()
        .contains("REML_RUNTIME_PATH"));
}

#[test]
fn command_inspection_matches_contract_manifest() {
    let output = run(&["commands", "inspect", "--output", "json"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let actual: CliSurfaceManifest = serde_json::from_slice(&output.stdout).expect("surface JSON");
    assert_eq!(actual.validate(), Ok(()));
    assert_eq!(actual, canonical_cli_surface());
    assert!(actual.commands.iter().all(|command| command.id != "verify"));
    for id in ["release.verify", "plugin.verify", "toolchain.verify"] {
        assert!(actual.commands.iter().any(|command| command.id == id));
    }

    let ndjson = run(&["commands", "inspect", "--output", "ndjson"]);
    assert_eq!(ndjson.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(ndjson.stdout)
            .expect("surface NDJSON")
            .lines()
            .count(),
        actual.commands.len()
    );
}

#[test]
fn profile_samples_the_mir_stack_and_times_dsl_segments() {
    let workspace = tempfile::tempdir().unwrap();
    let hot = workspace.path().join("hot.reml");
    std::fs::write(
        &hot,
        "fn hot() -> int = {\n  var count = 0\n  while count < 10000 { count = count + 1 }\n  count\n}\nfn main() -> int = if hot() == 10000 { 0 } else { 1 }\n",
    )
    .unwrap();
    let sampling = workspace.path().join("sampling.json");
    let output = run(&[
        "profile",
        hot.to_str().unwrap(),
        "--profile-output",
        sampling.to_str().unwrap(),
        "--sample-ms",
        "1",
    ]);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&sampling).unwrap()).unwrap();
    assert_eq!(report["mode"], "sampling");
    assert_eq!(report["interval_ms"], 1);
    assert!(report["samples"].as_array().unwrap().iter().any(|sample| {
        sample["frames"]
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "hot")
            && sample["observations"].as_u64().unwrap() > 0
    }));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    assert!(report["cpu_ns"].as_u64().is_some());
    assert!(report["io_wait_ns"].is_null());
    assert!(String::from_utf8_lossy(&output.stderr).contains("I/O待ち時間 未計測"));

    let graph = workspace.path().join("graph.reml");
    let example = include_str!("../../../tests/examples/runtime_smoke/typed-execution-graph.reml");
    let pipeline = example
        .replace("fn source()", "fn read_input()")
        .replace("fn add_two(", "fn parse_input(")
        .replace(
            "    std.concurrency.plan.flow(source),\n    add_two,",
            "    std.concurrency.plan.then_step(std.concurrency.plan.flow(read_input), parse_input),\n    write_output,",
        )
        .replace("fn graph()", "fn write_output(value: int) -> int = value - 42\n\nfn graph()");
    std::fs::write(&graph, pipeline).unwrap();
    let detailed = workspace.path().join("segments.json");
    let output = run(&[
        "profile",
        graph.to_str().unwrap(),
        "--instrument",
        "--profile-output",
        detailed.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&detailed).unwrap()).unwrap();
    assert_eq!(report["mode"], "instrumented");
    assert!(report["interval_ms"].is_null());
    let segments = report["dsl_segments"].as_array().unwrap();
    assert_eq!(segments.len(), 3);
    for symbol in ["read_input", "parse_input", "write_output"] {
        let segment = segments.iter().find(|row| row["symbol"] == symbol).unwrap();
        assert_eq!(segment["calls"], 1);
        assert!(segment["elapsed_ns"].as_u64().unwrap() > 0);
        assert!(segment["io_wait_ns"].is_null());
    }

    let measurements = workspace.path().join("total.json");
    let output = run(&[
        "measure",
        "--scenario",
        "whole",
        "--warmup",
        "0",
        "--samples",
        "2",
        "--report",
        measurements.to_str().unwrap(),
        "--",
        "--engine",
        "mir",
        graph.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{output:?}");
    let measured: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&measurements).unwrap()).unwrap();
    assert_eq!(measured["samples"].as_array().unwrap().len(), 2);
    assert_eq!(measured["status"], "pass");
}

#[test]
fn language_profile_and_migration_report_share_canonical_registry() {
    let profile_output = run(&["language", "profile", "--compact"]);
    assert_eq!(profile_output.status.code(), Some(0));
    let profile: serde_json::Value =
        serde_json::from_slice(&profile_output.stdout).expect("canonical profile JSON");
    assert_eq!(profile["schema"], "reml.canonical-language-profile/1");
    assert_eq!(profile["profileId"], "reml.canonical");
    assert_eq!(
        profile["version"],
        reml_contracts::canonical_language_profile::registry().version
    );
    let builtin_names = profile["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["role"] == "builtin_type_name")
        .filter_map(|entry| entry["canonicalSpelling"].as_str())
        .filter(|name| name.starts_with(|ch: char| ch.is_ascii_lowercase()))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        builtin_names,
        std::collections::BTreeSet::from([
            "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64", "int", "uint",
            "float", "bool", "char", "string", "bytes",
        ])
    );

    let temp = tempfile::tempdir().expect("migration workspace");
    let source = temp.path().join("compat.reml");
    std::fs::write(
        &source,
        "module Workspace.Compat\n\nfn identity(value: String) -> String {\n  value\n}\n",
    )
    .expect("write compatibility source");
    let migration_output = run(&[
        "language",
        "migrate",
        "--report",
        "json",
        source.to_str().expect("UTF-8 source path"),
    ]);
    assert_eq!(migration_output.status.code(), Some(0));
    let report: serde_json::Value =
        serde_json::from_slice(&migration_output.stdout).expect("migration report JSON");
    assert_eq!(report["schema"], "reml.canonical-migration-report/1");
    assert_eq!(report["profileId"], profile["profileId"]);
    assert_eq!(report["profileVersion"], profile["version"]);
    assert_eq!(report["parseComplete"], true);
    assert_eq!(report["status"], "canonical");
    assert_eq!(report["summary"]["occurrences"], 0);
    assert!(report["occurrences"]
        .as_array()
        .expect("occurrences")
        .is_empty());
}

#[test]
fn language_migration_reports_ordinary_separators_once() {
    let temp = tempfile::tempdir().expect("migration workspace");
    let source = temp.path().join("migration.reml");
    let input = concat!(
        "fn build() = Option /* keep */ ::Some(42)\n",
        "fn witness() = via(Show for int)::show(42)\n",
        "fn invoke_effect() = perform Count::next()\n",
    );
    std::fs::write(&source, input).expect("write separator migration source");
    let output = run(&[
        "language",
        "migrate",
        "--report",
        "json",
        source.to_str().expect("UTF-8 source path"),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("migration report JSON");
    let [occurrence] = report["occurrences"]
        .as_array()
        .expect("occurrences")
        .as_slice()
    else {
        panic!("unexpected occurrences: {}", report["occurrences"]);
    };
    let offset = input.find("::Some").expect("legacy separator");
    assert_eq!(
        occurrence["compatibilityEntryId"],
        "compat.path.selection-separator"
    );
    assert_eq!(occurrence["canonicalEntryId"], "path.static.slot");
    assert_eq!(
        occurrence["span"],
        serde_json::json!({"start": offset, "end": offset + 2})
    );
    assert_eq!(occurrence["canonicalReplacement"], ".");
    assert_eq!(occurrence["fixitSafe"], false);
}

#[test]
fn language_migration_reports_use_and_module_origins() {
    let temp = tempfile::tempdir().expect("migration workspace");
    let source = temp.path().join("origins.reml");
    std::fs::write(
        &source,
        concat!(
            "module :: /* keep */ Workspace.App\n",
            "use local.Helper as Helper\n",
            "use official.math as Math\n",
            "pub use profile.host.capability.{manifest as inspect}\n",
            "fn main() = 0\n",
        ),
    )
    .expect("write migration source");
    let output = run(&[
        "language",
        "migrate",
        "--report",
        "json",
        source.to_str().expect("UTF-8 source path"),
    ]);
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("migration report JSON");
    let [module, imports @ ..] = report["occurrences"]
        .as_array()
        .expect("occurrences")
        .as_slice()
    else {
        panic!("unexpected occurrences: {}", report["occurrences"]);
    };
    assert_eq!(
        module["compatibilityEntryId"],
        "compat.path.module-leading-colons"
    );
    assert_eq!(module["spelling"], "::");
    assert_eq!(module["canonicalReplacement"], "");
    assert_eq!(module["fixitSafe"], true);
    assert_eq!(imports.len(), 3, "{imports:?}");
    for (import, path) in
        imports
            .iter()
            .zip(["local.Helper", "official.math", "profile.host.capability"])
    {
        assert_eq!(
            import["compatibilityEntryId"],
            "compat.path.implicit-domain"
        );
        assert_eq!(import["spelling"], path);
        assert!(import["canonicalReplacement"].is_null());
        assert_eq!(import["fixitSafe"], false);
    }
}

#[test]
fn test_list_emits_static_discovery_without_running_bodies() {
    let temp = tempfile::tempdir().expect("test discovery workspace");
    let source = temp.path().join("価格.reml");
    std::fs::write(
        &source,
        "module Shop.Price\n@tag(\"unit\")\ntest first { expect true }\ntest second { require false; expect true }\ntest single_eval { var count = 0; expect ({ count =  count + 1; count }) == 1; expect count == 1 }\ntest cleanup_after_require { defer println(\"cleanup\"); require false; let _ = println(\"unreachable\"); () }\n@timeout(\"1ms\")\ntest times_out { while true { }; expect true }\n@requires_capability(id: \"net.connect\", stage: \"stable\")\ntest network_access { expect true }\n",
    )
    .expect("write discovery source");
    let mut engine_ids = Vec::new();
    let mut artifact = None;
    for engine in ["mir", "aot", "llvm_jit"] {
        let output = run(&[
            "test",
            "--list",
            "--engine",
            engine,
            "--report",
            "json",
            source.to_str().expect("UTF-8 source path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let current: reml_contracts::testing::TestDiscoveryArtifact =
            serde_json::from_slice(&output.stdout).expect("discovery JSON");
        engine_ids.push(
            current
                .tests
                .iter()
                .map(|test| test.id.clone())
                .collect::<Vec<_>>(),
        );
        artifact = Some(current);
    }
    assert!(engine_ids.windows(2).all(|pair| pair[0] == pair[1]));
    let artifact = artifact.expect("at least one discovery artifact");
    assert_eq!(artifact.validate(), Ok(()));
    assert_eq!(artifact.tests.len(), 6);
    assert!(artifact
        .tests
        .iter()
        .all(|test| test.id.starts_with("workspace::")));
    for test in &artifact.tests {
        let digest = reml_contracts::testing::stable_sha256(test.id.as_bytes());
        assert_eq!(
            test.harness_symbol,
            format!("__reml_test_{}", &digest[..32])
        );
        let expected_effects: &[&str] = match test.identifier.as_str() {
            "cleanup_after_require" => &["io", "test"],
            _ => &["test"],
        };
        assert_eq!(test.effects, expected_effects, "{}", test.identifier);
    }
    let exact_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "first")
        .expect("passing test descriptor")
        .id
        .clone();
    let selected = run(&[
        "test",
        "--list",
        "--id",
        &exact_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(selected.status.code(), Some(0));
    let selected_artifact: reml_contracts::testing::TestDiscoveryArtifact =
        serde_json::from_slice(&selected.stdout).expect("selected discovery JSON");
    assert_eq!(selected_artifact.tests.len(), 1);
    assert_eq!(selected_artifact.tests[0].id, exact_id);
    let executed = run(&[
        "test",
        "--id",
        &exact_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(
        executed.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&executed.stdout),
        String::from_utf8_lossy(&executed.stderr)
    );
    let executed_json: serde_json::Value =
        serde_json::from_slice(&executed.stdout).expect("test run JSON");
    let typed_report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&executed.stdout).expect("typed test report v2");
    assert_eq!(typed_report.schema, "reml.test-report/2");
    assert_eq!(typed_report.counts.selected, 1);
    assert_eq!(executed_json["tests"][0]["status"], "passed");
    let aot_executed = run(&[
        "test",
        "--id",
        &exact_id,
        "--engine",
        "aot",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(
        aot_executed.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot_executed.stdout),
        String::from_utf8_lossy(&aot_executed.stderr)
    );
    let aot_json: serde_json::Value =
        serde_json::from_slice(&aot_executed.stdout).expect("AOT test report");
    assert_eq!(aot_json["engine"], "aot");
    assert_eq!(aot_json["tests"][0]["test_id"], exact_id);
    assert_eq!(aot_json["tests"][0]["status"], "passed");
    let jit_unsupported = run(&[
        "test",
        "--id",
        &exact_id,
        "--engine",
        "llvm_jit",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(jit_unsupported.status.code(), Some(1));
    let jit_json: serde_json::Value =
        serde_json::from_slice(&jit_unsupported.stdout).expect("JIT support report");
    assert_eq!(jit_json["tests"][0]["status"], "unsupported");
    assert_eq!(jit_json["counts"]["unsupported"], 1);
    assert_eq!(
        jit_json["tests"][0]["diagnostic_code"],
        "test.engine.llvm_jit_unavailable"
    );
    let wasm_mir = run(&[
        "test",
        "--id",
        &exact_id,
        "--engine",
        "mir",
        "--target",
        "wasm32-unknown-unknown",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(wasm_mir.status.code(), Some(0));
    let wasm_mir_json: serde_json::Value =
        serde_json::from_slice(&wasm_mir.stdout).expect("Wasm-target MIR report");
    assert_eq!(wasm_mir_json["target"], "wasm32-unknown-unknown");
    let wasm_aot = run(&[
        "test",
        "--id",
        &exact_id,
        "--engine",
        "aot",
        "--target",
        "wasm32-unknown-unknown",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(wasm_aot.status.code(), Some(1));
    let wasm_aot_json: serde_json::Value =
        serde_json::from_slice(&wasm_aot.stdout).expect("Wasm AOT support report");
    assert_eq!(wasm_aot_json["tests"][0]["status"], "unsupported");
    assert_eq!(
        wasm_aot_json["tests"][0]["diagnostic_code"],
        "test.engine.target_unsupported"
    );
    let failing_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "second")
        .expect("failing test descriptor")
        .id
        .clone();
    let aot_failed = run(&[
        "test",
        "--id",
        &failing_id,
        "--engine",
        "aot",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(
        aot_failed.status.code(),
        Some(1),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&aot_failed.stdout),
        String::from_utf8_lossy(&aot_failed.stderr)
    );
    let aot_failed_json: serde_json::Value =
        serde_json::from_slice(&aot_failed.stdout).expect("AOT failure report");
    assert_eq!(aot_failed_json["tests"][0]["status"], "failed");
    assert_eq!(aot_failed_json["tests"][0]["failure_phase"], "assertion");
    assert_eq!(
        aot_failed_json["tests"][0]["assertions"][0]["passed"],
        false
    );
    let ndjson = run(&[
        "test",
        "--id",
        &exact_id,
        "--report",
        "ndjson",
        source.to_str().unwrap(),
    ]);
    assert_eq!(ndjson.status.code(), Some(0));
    let events = String::from_utf8(ndjson.stdout)
        .expect("NDJSON UTF-8")
        .lines()
        .map(|line| {
            serde_json::from_str::<reml_contracts::testing::TestEventV2>(line)
                .expect("test event v2")
        })
        .collect::<Vec<_>>();
    assert!(events.len() >= 6);
    assert!(events
        .iter()
        .enumerate()
        .all(|(index, event)| event.sequence == index as u64 + 1));
    assert!(matches!(
        events.first().unwrap().event,
        reml_contracts::testing::TestEventKind::RunDiscovered
    ));
    assert!(matches!(
        events.last().unwrap().event,
        reml_contracts::testing::TestEventKind::RunFinished
    ));

    let failing_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "second")
        .unwrap()
        .id
        .clone();
    let failed = run(&[
        "test",
        "--id",
        &failing_id,
        "--retry",
        "1",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(failed.status.code(), Some(1));
    let failed_json: serde_json::Value =
        serde_json::from_slice(&failed.stdout).expect("failed test run JSON");
    assert_eq!(failed_json["tests"][0]["status"], "failed");
    assert_eq!(
        failed_json["tests"][0]["attempts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        failed_json["tests"][0]["assertions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let failed_rerun = run(&[
        "test",
        "--failed",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(failed_rerun.status.code(), Some(1));
    let failed_rerun_json: serde_json::Value =
        serde_json::from_slice(&failed_rerun.stdout).expect("failed rerun JSON");
    assert_eq!(failed_rerun_json["counts"]["selected"], 1);
    assert_eq!(failed_rerun_json["tests"][0]["test_id"], failing_id);
    let single_eval_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "single_eval")
        .unwrap()
        .id
        .clone();
    let single_eval = run(&[
        "test",
        "--id",
        &single_eval_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(single_eval.status.code(), Some(0));
    let single_eval_json: serde_json::Value =
        serde_json::from_slice(&single_eval.stdout).expect("single evaluation JSON");
    assert_eq!(
        single_eval_json["tests"][0]["assertions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(single_eval_json["tests"][0]["assertions"][0]["actual"], "1");

    let cleanup_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "cleanup_after_require")
        .unwrap()
        .id
        .clone();
    let cleanup = run(&[
        "test",
        "--id",
        &cleanup_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(cleanup.status.code(), Some(1));
    let cleanup_json: serde_json::Value =
        serde_json::from_slice(&cleanup.stdout).expect("cleanup JSON");
    assert_eq!(cleanup_json["tests"][0]["stdout"], "cleanup\n");
    let timeout_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "times_out")
        .unwrap()
        .id
        .clone();
    let timeout = run(&[
        "test",
        "--id",
        &timeout_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(timeout.status.code(), Some(1));
    let timeout_json: serde_json::Value =
        serde_json::from_slice(&timeout.stdout).expect("timeout JSON");
    assert_eq!(
        timeout_json["tests"][0]["diagnostic_code"],
        "execution.mir.budget_exhausted"
    );
    let suite_timeout = run(&[
        "test",
        "--id",
        &timeout_id,
        "--suite-timeout-ms",
        "1",
        "--infrastructure-timeout-ms",
        "90000",
        "--cleanup-timeout-ms",
        "2500",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(suite_timeout.status.code(), Some(1));
    let suite_timeout_json: serde_json::Value =
        serde_json::from_slice(&suite_timeout.stdout).expect("suite timeout JSON");
    assert_eq!(
        suite_timeout_json["tests"][0]["diagnostic_code"],
        "test.execution.suite_timeout"
    );
    assert_eq!(suite_timeout_json["tests"][0]["status"], "not_run");
    assert_eq!(suite_timeout_json["tests"][0]["attempt"], 0);
    assert_eq!(suite_timeout_json["reproduction"]["suite_timeout_ms"], 1);
    assert_eq!(
        suite_timeout_json["reproduction"]["infrastructure_timeout_ms"],
        90000
    );
    assert_eq!(
        suite_timeout_json["reproduction"]["cleanup_timeout_ms"],
        2500
    );
    let capability_id = artifact
        .tests
        .iter()
        .find(|test| test.identifier == "network_access")
        .unwrap()
        .id
        .clone();
    let denied = run(&[
        "test",
        "--id",
        &capability_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(denied.status.code(), Some(1));
    let denied_json: serde_json::Value =
        serde_json::from_slice(&denied.stdout).expect("capability denial JSON");
    assert_eq!(
        denied_json["tests"][0]["diagnostic_code"],
        "test.execution.capability_denied"
    );
    let granted = run(&[
        "test",
        "--id",
        &capability_id,
        "--capability",
        "net.connect",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(granted.status.code(), Some(0));
    let no_match = run(&[
        "test",
        "--list",
        "--id",
        "workspace::missing.reml::missing",
        source.to_str().unwrap(),
    ]);
    assert_eq!(no_match.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&no_match.stderr).contains("test.selection.no_match"));

    let package_root = temp.path().join("package");
    let package_source = package_root.join("src/tests.reml");
    std::fs::create_dir_all(package_source.parent().unwrap()).expect("package source directory");
    std::fs::write(
        package_root.join("reml.toml"),
        "[project]\nname = \"shop\"\nversion = \"1.2.3\"\n",
    )
    .expect("write package manifest");
    std::fs::write(
        &package_source,
        "module Shop.Tests\ntest package_case { expect true }\n",
    )
    .expect("write package test");
    let package_output = run(&[
        "test",
        "--list",
        "--report",
        "json",
        package_source.to_str().unwrap(),
    ]);
    assert_eq!(package_output.status.code(), Some(0));
    let package_artifact: reml_contracts::testing::TestDiscoveryArtifact =
        serde_json::from_slice(&package_output.stdout).expect("package discovery JSON");
    assert_eq!(
        package_artifact.tests[0].id,
        "shop@1.2.3::Shop.Tests::package_case"
    );
}

#[test]
fn first_class_ndjson_flushes_started_event_before_runner_completion() {
    let temp = tempfile::tempdir().expect("streaming event workspace");
    let source = temp.path().join("streaming.reml");
    std::fs::write(
        &source,
        "module Streaming.Events\n@timeout(\"30s\")\ntest blocks { while true { }; expect true }\n",
    )
    .expect("write streaming source");
    let list = run(&[
        "test",
        "--list",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    let artifact: reml_contracts::testing::TestDiscoveryArtifact =
        serde_json::from_slice(&list.stdout).expect("streaming discovery");
    let id = &artifact.tests[0].id;
    let mut child = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "test",
            "--id",
            id,
            "--report",
            "ndjson",
            source.to_str().unwrap(),
        ])
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn streaming runner");
    let stdout = child.stdout.take().expect("streaming stdout");
    let mut reader = BufReader::new(stdout);
    let mut events = Vec::new();
    for _ in 0..3 {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).expect("read event") > 0);
        events.push(
            serde_json::from_str::<reml_contracts::testing::TestEventV2>(&line)
                .expect("valid streaming event"),
        );
    }
    assert!(matches!(
        events[0].event,
        reml_contracts::testing::TestEventKind::RunDiscovered
    ));
    assert!(matches!(
        events[1].event,
        reml_contracts::testing::TestEventKind::TestQueued
    ));
    assert!(matches!(
        events[2].event,
        reml_contracts::testing::TestEventKind::TestStarted
    ));
    child.kill().expect("interrupt streaming runner");
    child.wait().expect("reap streaming runner");
}

#[test]
fn first_class_table_case_id_selects_one_advanced_case() {
    let temp = tempfile::tempdir().expect("advanced test workspace");
    let source = temp.path().join("advanced.reml");
    std::fs::write(
        &source,
        "module Advanced.Cases\nuse std.tools.test as Test\nfn render(value: string) -> string { value }\ntest table_cases { let cases: List<{ input: string, expected: string }> = [{ input: \"a\", expected: \"a\" }, { input: \"b\", expected: \"b\" }]; let result = Test.table_test(cases, render); expect true }\n",
    )
    .expect("write advanced source");
    let list = run(&[
        "test",
        "--list",
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(
        list.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&list.stdout),
        String::from_utf8_lossy(&list.stderr)
    );
    let artifact: reml_contracts::testing::TestDiscoveryArtifact =
        serde_json::from_slice(&list.stdout).expect("advanced discovery");
    let case_id = format!("{}#row-1", artifact.tests[0].id);
    let output = run(&[
        "test",
        "--id",
        &case_id,
        "--report",
        "json",
        source.to_str().unwrap(),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("advanced report");
    assert_eq!(report["tests"][0]["test_id"], case_id);
    assert_eq!(report["tests"][0]["case_id"], case_id);
    assert_eq!(
        report["tests"][0]["attachments"].as_array().unwrap().len(),
        1
    );
    assert_eq!(report["tests"][0]["attachments"][0]["name"], "row-1");
    assert_eq!(report["tests"][0]["attachments"][0]["kind"], "property");
}

#[test]
fn first_class_reports_table_and_generated_child_attempts() {
    use reml_contracts::testing::summary::{read_test_run, TestRunData};
    use reml_contracts::testing::{TestReportV2, TestStatus};

    let temp = tempfile::tempdir().expect("子ケースの作業領域");
    let table = "first-class-table-cases.reml";
    let fuzz = "first-class-generated-cases.reml";
    std::fs::write(
        temp.path().join(table),
        include_str!("fixtures/first-class-table-cases.reml"),
    )
    .unwrap();
    std::fs::write(
        temp.path().join(fuzz),
        include_str!("fixtures/first-class-generated-cases.reml"),
    )
    .unwrap();
    let run_tests = |engine: &str, source: &str, options: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temp.path())
            .args(["test", "--engine", engine, "--profile", "normal"])
            .args(options)
            .arg(source)
            .output()
            .unwrap()
    };
    let table_id = "workspace::first-class-table-cases.reml::table_cases";
    let row_id = format!("{table_id}#row-1");
    let fuzz_pass_id = "workspace::first-class-generated-cases.reml::generated_cases#fuzz-case-1";
    let fuzz_id = "workspace::first-class-generated-cases.reml::generated_cases#fuzz-case-2";
    for engine in [
        "mir",
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        "aot",
    ] {
        let json = run_tests(engine, table, &["--retry", "1", "--report", "json"]);
        assert_eq!(
            json.status.code(),
            Some(1),
            "{engine}: {}",
            String::from_utf8_lossy(&json.stderr)
        );
        let report: TestReportV2 = serde_json::from_slice(&json.stdout).unwrap();
        let [parent, failed, unstarted, passed] = report.tests.as_slice() else {
            panic!("{engine}: 親テストと3つの子ケースが必要");
        };
        assert_eq!(parent.test_id, table_id);
        assert_eq!(failed.test_id, format!("{table_id}#row-0"));
        assert_eq!(failed.status, TestStatus::Failed);
        assert_eq!(failed.attempts.len(), 2);
        assert_eq!(
            failed.attempts[0].diagnostic_code.as_deref(),
            Some("testing.assertion_failed")
        );
        assert_eq!(failed.attempts[0].attachments[0].metadata["row_index"], 0);
        assert_eq!(unstarted.test_id, row_id);
        assert_eq!(unstarted.status, TestStatus::NotRun);
        assert_eq!(unstarted.reason.as_deref(), Some("earlier_case_failed"));
        assert!(unstarted.attempts.is_empty());
        assert_eq!(passed.test_id, format!("{table_id}#table-1-row-0"));
        assert_eq!(passed.status, TestStatus::Passed);

        let ndjson = run_tests(engine, table, &["--retry", "1", "--report", "ndjson"]);
        assert_eq!(ndjson.status.code(), Some(1));
        let summary = read_test_run(std::str::from_utf8(&ndjson.stdout).unwrap(), Some(1)).unwrap();
        let TestRunData::FirstClass(run) = summary.run else {
            panic!("第一級テストの集計が必要")
        };
        assert_eq!(run.tests, report.tests);

        let selected = run_tests(engine, table, &["--id", &row_id, "--report", "json"]);
        assert_eq!(
            selected.status.code(),
            Some(0),
            "{engine}: {}",
            String::from_utf8_lossy(&selected.stderr)
        );
        let selected: TestReportV2 = serde_json::from_slice(&selected.stdout).unwrap();
        assert_eq!((selected.counts.passed, selected.counts.excluded), (1, 2));
        assert_eq!(selected.tests[0].test_id, row_id);

        let generated_pass = run_tests(engine, fuzz, &["--id", fuzz_pass_id, "--report", "json"]);
        assert_eq!(generated_pass.status.code(), Some(0));
        let generated_pass: TestReportV2 = serde_json::from_slice(&generated_pass.stdout).unwrap();
        assert_eq!(generated_pass.tests[0].test_id, fuzz_pass_id);
        assert_eq!(generated_pass.tests[0].status, TestStatus::Passed);
        assert_eq!(generated_pass.counts.excluded, 2);

        let generated = run_tests(engine, fuzz, &["--id", fuzz_id, "--report", "json"]);
        assert_eq!(generated.status.code(), Some(1));
        let generated: TestReportV2 = serde_json::from_slice(&generated.stdout).unwrap();
        let failure = &generated.tests[0];
        assert_eq!(failure.test_id, fuzz_id);
        assert_eq!(failure.status, TestStatus::Failed);
        assert_eq!(generated.counts.excluded, 2);
        let attachment = &failure.attempts[0].attachments[0];
        assert_eq!(attachment.metadata["case_index"], 2);
        assert_eq!(attachment.metadata["seed_hex"], "41");
        assert_eq!(attachment.metadata["original_hex"], "5a");
        assert_eq!(attachment.metadata["shrunk_hex"], "5a");
        assert_eq!(
            attachment.metadata["callback_diagnostic_code"],
            "testing.assertion_failed"
        );
    }
}

#[test]
fn first_class_exact_ignored_test_reports_a_skip_without_starting() {
    let temp = tempfile::tempdir().expect("テストの作業領域");
    let source = temp.path().join("cases.reml");
    std::fs::write(
        &source,
        "@ignore(reason: \"保留中\")\ntest ignored { require false }\ntest selected { expect true }\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["test", "--report", "json", "cases.reml"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        (report.selection.discovered, report.selection.after_ignore),
        (2, 1)
    );
    assert_eq!(report.counts.skipped, 0);

    let id = "workspace::cases.reml::ignored";
    let run = |format, include_ignored| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
        command.current_dir(temp.path()).args([
            "test",
            "--id",
            id,
            "--report",
            format,
            "cases.reml",
        ]);
        if include_ignored {
            command.arg("--ignored");
        }
        command.output().unwrap()
    };
    let skipped = run("json", false);
    assert!(
        skipped.status.success(),
        "{}",
        String::from_utf8_lossy(&skipped.stderr)
    );
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&skipped.stdout).unwrap();
    assert_eq!(
        (
            report.counts.selected,
            report.counts.skipped,
            report.counts.failed
        ),
        (1, 1, 0)
    );
    assert_eq!(report.tests[0].test_id, id);
    assert!(report.tests[0].assertions.is_empty());
    assert_eq!(report.tests[0].attempt, 0);
    assert!(report.tests[0].attempts.is_empty());
    assert_eq!(report.tests[0].reason.as_deref(), Some("保留中"));
    assert_eq!(
        report.tests[0].attachments[0].content.as_deref(),
        Some("保留中")
    );

    let events = run("ndjson", false);
    assert!(events.status.success());
    let events: Vec<reml_contracts::testing::TestEventV2> = String::from_utf8(events.stdout)
        .unwrap()
        .lines()
        .map(|event| serde_json::from_str(event).unwrap())
        .collect();
    use reml_contracts::testing::TestEventKind::*;
    assert_eq!(
        events.iter().map(|event| event.event).collect::<Vec<_>>(),
        [
            RunDiscovered,
            TestQueued,
            TestFinished,
            TestFinished,
            RunFinished
        ]
    );
    assert_eq!(events[2].payload["status"], "skipped");
    assert_eq!(events[2].attempt, 0);
    assert_eq!(events[3].payload["status"], "excluded");
    assert_eq!(events[3].attempt, 0);
    assert_eq!(events[4].payload["skipped"], 1);

    let unignored = run("json", true);
    assert_eq!(unignored.status.code(), Some(1));
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&unignored.stdout).unwrap();
    assert_eq!((report.counts.skipped, report.counts.failed), (0, 1));
    assert_eq!(report.tests[0].assertions.len(), 1);
}

#[test]
fn first_class_reports_excluded_and_unstarted_cases_without_attempts() {
    use reml_contracts::testing::summary::{read_test_run, TestRunData};
    use reml_contracts::testing::{TestEventKind, TestEventV2, TestReportV2, TestStatus};

    let temp = tempfile::tempdir().expect("テストの作業領域");
    std::fs::write(
        temp.path().join("first-class-selection.reml"),
        include_str!("fixtures/first-class-selection.reml"),
    )
    .unwrap();
    let run_tests = |engine: &str, format: &str, selection: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temp.path())
            .args([
                "test",
                "--engine",
                engine,
                "--profile",
                "normal",
                "--report",
                format,
            ])
            .args(selection)
            .arg("first-class-selection.reml")
            .output()
            .unwrap()
    };
    let filtered = run_tests("mir", "json", &["--filter", "a_selected"]);
    assert_eq!(filtered.status.code(), Some(0));
    let filtered: TestReportV2 = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(
        (
            filtered.counts.selected,
            filtered.counts.passed,
            filtered.counts.excluded
        ),
        (1, 1, 2)
    );
    let [selected, excluded, ignored] = filtered.tests.as_slice() else {
        panic!("発見した3件の結果が必要: {:?}", filtered.tests)
    };
    assert_eq!(selected.status, TestStatus::Passed);
    assert_eq!(selected.attempts.len(), 1);
    for (case, name, reason) in [
        (excluded, "b_unselected", "id_filter"),
        (ignored, "c_ignored", "ignore"),
    ] {
        assert!(case.test_id.ends_with(&format!("::{name}")));
        assert_eq!(case.status, TestStatus::Excluded);
        assert_eq!(case.reason.as_deref(), Some(reason));
        assert_eq!(case.attempt, 0);
        assert!(case.attempts.is_empty());
    }
    for engine in [
        "mir",
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        "aot",
    ] {
        let selection = ["--suite-timeout-ms", "1", "--retry", "1"];
        let json = run_tests(engine, "json", &selection);
        let ndjson = run_tests(engine, "ndjson", &selection);
        assert_eq!(
            json.status.code(),
            Some(1),
            "{engine}: {}",
            String::from_utf8_lossy(&json.stderr)
        );
        assert_eq!(
            ndjson.status.code(),
            Some(1),
            "{engine}: {}",
            String::from_utf8_lossy(&ndjson.stderr)
        );
        let report: TestReportV2 = serde_json::from_slice(&json.stdout).unwrap();
        assert_eq!(
            (
                report.counts.selected,
                report.counts.not_run,
                report.counts.excluded
            ),
            (2, 2, 1),
            "{engine}"
        );
        for case in &report.tests[..2] {
            assert_eq!(case.status, TestStatus::NotRun);
            assert_eq!(case.reason.as_deref(), Some("suite_timeout"));
            assert_eq!(
                case.diagnostic_code.as_deref(),
                Some("test.execution.suite_timeout")
            );
            assert_eq!(case.attempt, 0);
            assert!(case.attempts.is_empty());
        }
        let ndjson = String::from_utf8(ndjson.stdout).unwrap();
        let events = ndjson
            .lines()
            .map(|line| serde_json::from_str::<TestEventV2>(line).unwrap())
            .collect::<Vec<_>>();
        assert!(events
            .iter()
            .all(|event| event.event != TestEventKind::TestStarted));
        let summary = read_test_run(&ndjson, Some(1)).unwrap();
        let TestRunData::FirstClass(run) = summary.run else {
            panic!("{engine}: 第一級テストの集計が必要")
        };
        assert_eq!(run.outcomes, report.counts);
        assert_eq!(run.tests, report.tests);
    }
}

#[test]
fn first_class_discovery_reports_module_block_migration_for_list_and_run() {
    let temp = tempfile::tempdir().expect("テストの作業領域");
    std::fs::write(
        temp.path().join("legacy.reml"),
        "module Legacy { test hidden { expect true } }\n",
    )
    .unwrap();
    for list in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
        command
            .current_dir(temp.path())
            .args(["test", "legacy.reml"]);
        if list {
            command.arg("--list");
        }
        let output = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{stderr}");
        assert!(stderr.contains("language.test.invalid_scope"), "{stderr}");
        assert!(stderr.contains("`module` ヘッダ"), "{stderr}");
    }
}

#[test]
fn first_class_mir_preserves_typed_assertion_failure_and_allows_recovery() {
    let temp = tempfile::tempdir().expect("テストの作業領域");
    let source = temp.path().join("typed.reml");
    std::fs::write(
        &source,
        r#"
use std.testing as Testing

fn checked(value: bool) -> Result<Unit, std.testing.TestFailure> {
    try Testing.assert(value, "typed helper failure")
    Ok(())
}

test passes { expect true; checked(true) }
test propagates { expect true; checked(false) }
test recovers {
    let understood = match checked(false) with
        | Ok(_) -> false
        | Err(failure) -> failure.code == "testing.assertion_failed" && failure.message == "typed helper failure"
    expect understood
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["test", "--engine", "mir", "--report", "json"])
        .arg(source)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!((report.counts.passed, report.counts.failed), (2, 1));
    let failed = report
        .tests
        .iter()
        .find(|test| test.test_id.ends_with("::propagates"))
        .unwrap();
    assert_eq!(
        failed.diagnostic_code.as_deref(),
        Some("testing.assertion_failed")
    );
    assert_eq!(
        failed.failure_phase,
        Some(reml_contracts::testing::TestFailurePhase::Assertion)
    );
}

#[test]
fn standard_value_runner_preserves_diagnostics_and_continues_after_panic() {
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/std-testing-value-runner.reml"
    );
    let expected = concat!(
        "workspace::std-testing-value-runner.reml::shared_failure\n",
        "testing.assertion_failed\n",
        "actual=given, expected=expected\n",
        "actual=given, expected=expected\n",
        "testing.callback_failure\n",
    );
    let mut reference = None;
    for engine in [
        "mir",
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        "aot",
    ] {
        let output = run(&["run", "--engine", engine, "--capability", "time", source]);
        assert!(
            output.status.success(),
            "{engine}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let (json, remaining) = stdout.split_once('\n').unwrap();
        let (duplicate, text) = remaining.split_once('\n').unwrap();
        let report: serde_json::Value = serde_json::from_str(json).unwrap();
        let rejected: serde_json::Value = serde_json::from_str(duplicate).unwrap();
        assert_eq!(
            rejected["error"]["code"], "testing.invalid_input",
            "{engine}"
        );
        assert_eq!(rejected["discovered"], 0, "{engine}");
        assert!(rejected["cases"].as_array().unwrap().is_empty());
        assert_eq!(report["discovered"], 5, "{engine}");
        assert_eq!(report["passed"], 1, "{engine}");
        assert_eq!(report["failed"], 2, "{engine}");
        assert_eq!(report["skipped"], 1, "{engine}");
        assert_eq!(report["not_run"], 1, "{engine}");
        assert_eq!(report["excluded"], 0, "{engine}");
        assert!(report["error"].is_null(), "{engine}");
        let cases = report["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 5);
        assert_eq!(cases[0]["name"], cases[2]["name"]);
        assert_eq!(
            cases[0]["id"],
            "workspace::std-testing-value-runner.reml::shared_failure"
        );
        assert_eq!(cases[2]["id"], "std.testing:case/2");
        assert_eq!(
            cases[0]["attempts"][0]["failure"]["code"],
            "testing.assertion_failed"
        );
        assert_eq!(
            cases[0]["attempts"][0]["failure"]["diagnostic"]["message"],
            "actual=given, expected=expected"
        );
        assert_eq!(cases[0]["attempts"][0]["seed"], 73);
        assert_eq!(
            cases[1]["attempts"][0]["failure"]["code"],
            "testing.callback_failure"
        );
        assert_eq!(cases[2]["attempts"][0]["seed"], 75);
        assert_eq!(cases[3]["id"], "project::explicit_skip");
        assert_eq!(cases[3]["status"], "skipped");
        assert_eq!(cases[3]["attempts"][0]["reason"], "fixture unavailable");
        assert_eq!(cases[4]["id"], "project::limited");
        assert_eq!(cases[4]["status"], "not_run");
        assert_eq!(cases[4]["reason"], "case_limit");
        assert!(cases[4]["attempts"].as_array().unwrap().is_empty());
        assert!(text
            .starts_with("tests: 5; passed: 1; failed: 2; skipped: 1; not run: 1; excluded: 0\n"));
        assert!(text.ends_with(expected), "{engine}: {text}");
        if let Some(previous) = &reference {
            assert_eq!(previous, &stdout, "{engine}");
        } else {
            reference = Some(stdout);
        }
    }
}

#[test]
fn standard_value_runner_retries_selected_cases_and_keeps_the_initial_failure() {
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/std-testing-value-retry.reml"
    );
    let mut reference = None;
    for engine in [
        "mir",
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        "aot",
    ] {
        let output = run(&["run", "--engine", engine, "--capability", "time", source]);
        assert!(
            output.status.success(),
            "{engine}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let reports: Vec<serde_json::Value> = stdout
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let [selected, empty, invalid] = reports.as_slice() else {
            panic!("{engine}: {stdout}")
        };
        assert_eq!(selected["discovered"], 3);
        assert_eq!(selected["passed"], 1);
        assert_eq!(selected["failed"], 0);
        assert_eq!(selected["excluded"], 1);
        assert_eq!(selected["not_run"], 1);
        let cases = selected["cases"].as_array().unwrap();
        assert_eq!(cases[0]["id"], "project::excluded");
        assert_eq!(cases[0]["status"], "excluded");
        assert_eq!(cases[0]["reason"], "selection");
        assert!(cases[0]["attempts"].as_array().unwrap().is_empty());
        assert_eq!(cases[1]["id"], "project::retry");
        assert_eq!(cases[1]["status"], "passed");
        let attempts = cases[1]["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 2);
        let first = &attempts[0];
        assert_eq!(first["attempt"], 1);
        assert_eq!(first["status"], "failed");
        assert_eq!(first["seed"], 74);
        assert_eq!(first["failure"]["code"], "testing.assertion_failed");
        assert_eq!(
            first["failure"]["diagnostic"]["extensions"]["actual"],
            "initial"
        );
        assert_eq!(
            first["failure"]["diagnostic"]["extensions"]["expected"],
            "ready"
        );
        assert_eq!(attempts[1]["attempt"], 2);
        assert_eq!(attempts[1]["status"], "passed");
        assert_eq!(attempts[1]["seed"], 74);
        assert!(attempts[1]["failure"].is_null());
        assert_eq!(cases[2]["status"], "not_run");
        assert_eq!(cases[2]["reason"], "case_limit");
        assert!(cases[2]["attempts"].as_array().unwrap().is_empty());
        assert_eq!(empty["excluded"], 1);
        assert!(empty["cases"][0]["attempts"].as_array().unwrap().is_empty());
        assert_eq!(invalid["error"]["code"], "testing.invalid_limit");
        assert!(invalid["cases"].as_array().unwrap().is_empty());
        if let Some(previous) = &reference {
            assert_eq!(previous, &stdout, "{engine}");
        } else {
            reference = Some(stdout);
        }
    }
}

#[test]
fn standard_value_runner_bounds_rendering_and_preserves_typed_attempts() {
    let source = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/std-testing-report-budget.reml"
    );
    let mut reference = None;
    for engine in [
        "mir",
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        "aot",
    ] {
        let output = run(&["run", "--engine", engine, "--capability", "time", source]);
        assert!(
            output.status.success(),
            "{engine}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let lines = stdout.lines().collect::<Vec<_>>();
        let [json, human_counts, human_error, fits, compact, "", ""] = lines.as_slice() else {
            panic!("{engine}: {stdout}")
        };
        assert!(json.len() <= 512);
        assert!(human_counts.len() + 1 + human_error.len() <= 512);
        assert!(human_error.contains("testing.output_limit"));
        let report: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(report["discovered"], 65);
        assert_eq!(report["passed"], 64);
        assert_eq!(report["failed"], 1);
        assert_eq!(report["error"]["code"], "testing.output_limit");
        assert_eq!(
            report["error"]["diagnostic"]["extensions"]["output_byte_limit"],
            512
        );
        assert!(report["cases"].as_array().unwrap().is_empty());
        let fits: serde_json::Value = serde_json::from_str(fits).unwrap();
        assert!(fits["error"].is_null());
        assert_eq!(fits["cases"][0]["name"], "同じ名前");
        assert_eq!(fits["cases"][0]["attempts"][0]["seed"], 73);
        assert!(compact.len() <= 48);
        let compact: serde_json::Value = serde_json::from_str(compact).unwrap();
        assert_eq!(compact["error"]["code"], "testing.output_limit");
        if let Some(previous) = &reference {
            assert_eq!(previous, &stdout, "{engine}");
        } else {
            reference = Some(stdout);
        }
    }
}

#[test]
fn first_class_mir_uses_the_same_eq_and_only_displays_a_mismatch() {
    let temp = tempfile::tempdir().expect("テストの作業領域");
    let source = temp.path().join("witness.reml");
    std::fs::write(
        &source,
        r#"
use std.testing as Testing
use std.testing.{assert_equal}
use std.collections.map as Map
use std.encode.json as Json

type Entry = { id: int, name: string }
trait Eq<T> { fn eq(left: T, right: T) -> bool !{io}; }
impl Eq<Entry> for Entry {
  fn eq(left: Entry, right: Entry) -> bool !{io} {
    let _ = println("Eq")
    left.id == right.id
  }
}
trait Debug<T> { fn debug(value: T) -> string !{io}; }
impl Debug<Entry> for Entry {
  fn debug(value: Entry) -> string !{io} {
    let _ = println("Debug")
    value.name
  }
}
fn checked<T>(left: T, right: T) -> Result<Unit, std.testing.TestFailure> where T: Eq, T: Debug {
  Testing.assert_equal(left, right)
}
type EntryCompare = (Entry, Entry) -> Result<Unit, std.testing.TestFailure>
type EntryHelpers = { compare: EntryCompare }
fn through_record(helpers: EntryHelpers, left: Entry, right: Entry) -> Result<Unit, std.testing.TestFailure> {
  helpers.compare(left, right)
}
fn relay<T>(value: T) -> T { value }

test equal_ids {
  let left: Entry = { id: 3, name: "left" }
  let right: Entry = { id: 3, name: "right" }
  expect left == right
  checked(left, right)
}
test same_display {
  let left: Entry = { id: 3, name: "same" }
  let right: Entry = { id: 4, name: "same" }
  expect left != right
  let kept = match Testing.assert_equal(left, right) with
    | Ok(_) -> false
    | Err(failure) -> match failure.diagnostic with
      | Option.None -> false
      | Some(diagnostic) -> {
          let fields = diagnostic.extensions
          (Json.stringify(Map.get(fields, "actual")) == "\"same\"" &&
            Json.stringify(Map.get(fields, "expected")) == "\"same\"")
        }
  expect kept
}
test stored_record {
  let left: Entry = { id: 5, name: "left" }
  let right: Entry = { id: 5, name: "right" }
  let helpers = { compare: assert_equal }
  let scalar = match helpers.compare(42, 42) with
    | Ok(_) -> true
    | Err(_) -> false
  expect scalar
  let concrete = match through_record(helpers, left, right) with
    | Ok(_) -> true
    | Err(_) -> false
  expect concrete
  let delayed = relay(helpers)
  through_record(delayed, left, right)
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["test", "--engine", "mir", "--report", "json"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout),
    );
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!((report.counts.passed, report.counts.failed), (3, 0));
    let output_for = |name: &str| {
        report
            .tests
            .iter()
            .find(|test| test.test_id.rsplit("::").next() == Some(name))
            .unwrap()
            .stdout
            .as_str()
    };
    assert_eq!(output_for("equal_ids"), "Eq\nEq\n");
    assert_eq!(output_for("same_display"), "Eq\nEq\nDebug\nDebug\n");
    assert_eq!(output_for("stored_record"), "Eq\nEq\n");
}

#[test]
fn first_class_mir_exposes_assertion_values_and_moves_error_payload() {
    let temp = tempfile::tempdir().expect("テストの作業領域");
    let source = temp.path().join("comparison.reml");
    std::fs::write(
        &source,
        r#"
use std.testing as Testing
use std.collections.map as Map
use std.encode.json as Json

fn checked() -> Result<Unit, std.testing.TestFailure> {
    try Testing.assert_equal(11, 22)
    Ok(())
}

test equality {
    expect 0.0 == -0.0
    Testing.assert_equal(0.0, -0.0)
}
test typed_values {
    let kept = match checked() with
        | Ok(_) -> false
        | Err(failure) -> match failure.diagnostic with
            | Option.None -> false
            | Some(diagnostic) -> {
                let fields = diagnostic.extensions
                (Json.stringify(Map.get(fields, "actual")) == "\"11\"" &&
                  Json.stringify(Map.get(fields, "expected")) == "\"22\"" &&
                  Json.stringify(Map.get(fields, "actual_truncated")) == "false")
            }
    expect kept
}
test error_payload {
    let original: Result<int, string> = Err("元の値")
    let kept = match Testing.assert_error(original) with
        | Err(_) -> false
        | Ok(payload) -> payload == "元の値"
    expect kept
}
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["test", "--engine", "mir", "--report", "json"])
        .arg(source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout),
    );
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!((report.counts.passed, report.counts.failed), (3, 0));
}

#[test]
fn first_class_io_fixture_closes_after_a_failed_flush_without_real_io() {
    let temp = tempfile::tempdir().expect("I/Oテストの作業領域");
    let source = temp.path().join("fixture.reml");
    std::fs::write(
        &source,
        r#"
use std.io as Io
use std.path as Path

test flush_failure {
  let input: Path = Path.from_string("input.txt")
  let output: Path = Path.from_string("output.txt")
  let result = Io.with_reader(input, reader => {
    Io.with_writer(output, writer => {
      match Io.stream.copy(reader, writer) with
      | Err(error) -> Err(error)
      | Ok(_) -> writer.flush()
    })
  })
  let failed_at_flush = match result with
    | Ok(_) -> false
    | Err(error) -> match error.operation with | Some(name) -> name == "Flush" | None -> false
  expect failed_at_flush
}"#,
    )
    .unwrap();
    let fixture = temp.path().join("fixture.json");
    std::fs::write(
        &fixture,
        r#"{"files":{"input.txt":[97,98,99]},"operations":{"flush":"fail"}}"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["test", "--report", "json", "--io-fixture"])
        .arg(fixture)
        .arg(source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!temp.path().join("output.txt").exists());
    let report: reml_contracts::testing::TestReportV2 =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report.counts.passed, 1);
    let attachment = &report.tests[0].attachments[0];
    assert_eq!(attachment.name, "test.io.operations");
    assert_eq!(&report.tests[0].attempts[0].attachments[0], attachment);
    let audit: serde_json::Value =
        serde_json::from_str(attachment.content.as_deref().unwrap()).unwrap();
    let output_events = audit["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["path"] == "output.txt")
        .map(|event| {
            (
                event["operation"].as_str().unwrap(),
                event["status"].as_str().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        output_events,
        [
            ("open", "allowed"),
            ("write", "allowed"),
            ("flush", "injected_failure"),
            ("close", "allowed"),
        ]
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn first_class_io_fixture_releases_direct_files_on_continuation_discard() {
    let temp = tempfile::tempdir().expect("I/Oテストの作業領域");
    let source = temp.path().join("direct-files.reml");
    std::fs::write(
        &source,
        r#"
use std.io as Fs
use std.io.stream as Stream
use std.path as Path
use std.text as Text

effect StopFile : state {
  operation stop : int -> Unit
}

fn read_files() -> Result<bool, IoError> {
  let first = try Fs.open(Path.from_string("first.txt"))
  defer { let _ = first.read_exact(1) }
  let second = try Stream.open_reader(Path.from_string("second.txt"))
  let _ = perform StopFile.stop(0)
  let _ = try second.read_exact(1)
  Ok(false)
}

fn append_file() -> Result<bool, IoError> {
  let options = { append : true, truncate : false, permissions : None }
  let file = try Stream.open_writer(Path.from_string("output.txt"), options)
  let count = try file.write(Text.utf8.encode("x"))
  let _ = try file.flush()
  Ok(count == 1)
}

test discarded_files {
  let result = handle read_files() with handler StopFile {
    operation stop(_, _) { Ok(true) }
    return value { value }
  }
  expect match result with | Ok(value) -> value | Err(_) -> false
}

test appended_file {
  expect match append_file() with | Ok(value) -> value | Err(_) -> false
}
"#,
    )
    .unwrap();
    let fixture = temp.path().join("fixture.json");
    std::fs::write(
        &fixture,
        r#"{"files":{"first.txt":[97],"second.txt":[98]}}"#,
    )
    .unwrap();
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temp.path())
            .args([
                "test",
                "--engine",
                engine,
                "--experimental-effects",
                "--effect-stage",
                "beta",
                "--capability",
                "runtime.io",
                "--report",
                "json",
                "--io-fixture",
            ])
            .arg(&fixture)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let report: reml_contracts::testing::TestReportV2 =
            serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report.counts.passed, 2);
        let mut operations =
            std::collections::BTreeMap::<String, Vec<(String, Option<String>)>>::new();
        for test in report.tests {
            let attachment = test
                .attachments
                .iter()
                .find(|entry| entry.name == "test.io.operations")
                .unwrap();
            let audit: serde_json::Value =
                serde_json::from_str(attachment.content.as_deref().unwrap()).unwrap();
            for event in audit["operations"].as_array().unwrap() {
                assert_eq!(event["status"], "allowed");
                operations
                    .entry(event["path"].as_str().unwrap().into())
                    .or_default()
                    .push((
                        event["operation"].as_str().unwrap().into(),
                        event["mode"].as_str().map(str::to_owned),
                    ));
            }
        }
        let event =
            |operation: &str, mode: Option<&str>| (operation.to_owned(), mode.map(str::to_owned));
        assert_eq!(operations.len(), 3);
        assert_eq!(
            operations["first.txt"],
            [
                event("open", Some("read")),
                event("read", None),
                event("close", None)
            ]
        );
        assert_eq!(
            operations["second.txt"],
            [event("open", Some("read")), event("close", None)]
        );
        assert_eq!(
            operations["output.txt"],
            [
                event("open", Some("append")),
                event("write", None),
                event("flush", None),
                event("close", None)
            ]
        );
        for path in operations.keys() {
            assert!(!temp.path().join(path).exists());
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn io_log_helper_reaches_the_handler_and_delivers_a_typed_diagnostic() {
    let source = r#"
use std.io as Fs
use std.time.duration as Duration

fn sink(diag: Diagnostic) -> Result<Unit, AuditError> {
  if diag.message == "io.log event=scope path= duration=0.001000000" then Ok(())
  else Err({ kind : AuditErrorKind.Transport, message : "invalid diagnostic" })
}

fn deliver() -> int {
  let emit = Fs.log_io
  match emit("scope", None, Duration.from_millis(1), sink) with
  | Ok(_) -> 40
  | Err(_) -> 1
}

fn main() -> int = handle deliver() with handler Io {
  operation open(_, _, _) { 2 }
  operation read(_, _, _) { 3 }
  operation write(_, _, _) { 4 }
  operation flush(_, _) { 5 }
  operation close(_, _) { 6 }
  operation log(event, resume) {
    if event.operation == "scope" then resume(Ok(())) + 2 else 7
  }
  return value { value }
}
"#;
    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--experimental-effects",
            "--effect-stage",
            "beta",
            "--capability",
            "runtime.io",
            "--capability",
            "audit.emit",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_opens_the_resolved_path_with_the_filesystem_grant() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("allowed");
    std::fs::create_dir(&root).unwrap();
    let input = root.join("input.txt");
    std::fs::write(&input, b"Reml").unwrap();
    let source = directory.path().join("resolve-io.reml");
    let fixture = r#"
use std.path as Path

fn read_file(path: Path) -> Result<Unit, IoError> {
  let file = try (perform Io.open(path, IoOpenMode.Read))
  let _ = try (perform Io.read(file, 4))
  perform Io.close(file)
}

fn main() -> int {
  match Path.resolve_under(Path.from_string($ROOT), Path.from_string($CHILD)) with
  | Err(error) -> if error.reason == $REASON then 19 else 2
  | Ok(path) -> match read_file(path) with
    | Ok(_) -> 42
    | Err(error) -> match error.kind with
      | IoErrorKind.PermissionDenied -> 23
      | _ -> 3
}
"#;
    let absolute_input = input.to_str().unwrap();
    for (child, reason, read_grant, expected_exit) in [
        ("./input.txt", "", true, 42),
        ("./input.txt", "", false, 23),
        ("sub/../input.txt", "traversal_detected", true, 19),
        (absolute_input, "relative_path_denied", true, 19),
    ] {
        let reml_source = fixture
            .replace(
                "$ROOT",
                &serde_json::to_string(root.to_str().unwrap()).unwrap(),
            )
            .replace("$CHILD", &serde_json::to_string(child).unwrap())
            .replace("$REASON", &serde_json::to_string(reason).unwrap());
        std::fs::write(&source, reml_source).unwrap();
        for engine in ["mir", "aot"] {
            let outcome_path = directory.path().join(format!("{engine}.json"));
            let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
            command.current_dir(directory.path()).args([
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
                "--outcome-contract-version",
                "2",
            ]);
            if read_grant {
                command.args(["--capability", "io.fs.read"]);
            }
            let output = command
                .arg("--outcome")
                .arg(&outcome_path)
                .arg(&source)
                .output()
                .unwrap();
            assert_eq!(
                output.status.code(),
                Some(expected_exit),
                "engine={engine} child={child}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let outcome: serde_json::Value =
                serde_json::from_slice(&std::fs::read(outcome_path).unwrap()).unwrap();
            let operations: Vec<_> = outcome["audit"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| entry["event"] == "io.effect.operation")
                .map(|entry| {
                    assert_eq!(entry["path"], absolute_input);
                    assert_eq!(entry["capability"], "io.fs.read");
                    (
                        entry["operation"].as_str().unwrap(),
                        entry["status"].as_str().unwrap(),
                        entry["blocking"].as_bool().unwrap(),
                    )
                })
                .collect();
            match expected_exit {
                42 => assert_eq!(
                    operations,
                    [
                        ("open", "allowed", true),
                        ("read", "allowed", true),
                        ("close", "allowed", true),
                    ]
                ),
                23 => assert_eq!(operations, [("open", "denied", false)]),
                _ => assert!(operations.is_empty()),
            }
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_log_has_the_same_structured_audit_in_mir_and_aot() {
    let temp = tempfile::tempdir().expect("監査検証の作業領域");
    let source = temp.path().join("io-log.reml");
    std::fs::write(
        &source,
        r#"
use std.path as Path

fn main() -> int {
  let count: u64 = 18446744073709551615
  let event: IoLogEvent = {
    operation : "roundtrip", path : Some(Path.from_string("監査.txt")),
    bytes : Some(count), capability : Some("io.fs.read"),
    severity : LogLevel.Warn, message : Some("記録\n二行目"),
  }
  match perform Io.log(event) with | Ok(_) -> 42 | Err(_) -> 1
}
"#,
    )
    .unwrap();
    let expected = serde_json::json!({
        "event": "io.effect.log", "capability": "audit.emit", "blocking": false,
        "metadata": {
            "operation": "roundtrip", "path": "監査.txt", "bytes": u64::MAX,
            "capability": "io.fs.read", "severity": "Warn", "message": "記録\n二行目"
        },
    });
    for engine in ["mir", "aot"] {
        let outcome_path = temp.path().join(format!("{engine}.json"));
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(temp.path())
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
                "audit.emit",
                "--outcome-contract-version",
                "2",
                "--outcome",
            ])
            .arg(&outcome_path)
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let outcome: serde_json::Value =
            serde_json::from_slice(&std::fs::read(outcome_path).unwrap()).unwrap();
        let logs: Vec<_> = outcome["audit"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["event"] == "io.effect.log")
            .collect();
        assert_eq!(logs, [&expected]);
        assert_eq!(outcome["stderr"], "");
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_close_failure_is_reported_as_a_secondary_diagnostic() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("input.txt"), b"data").unwrap();
    let source = r#"
use std.path as Path
use std.io as Fs

fn body(_reader: Reader) -> Result<int, IoError> = panic("reader callback primary")

fn scoped() -> Result<int, IoError> {
  match perform Io.open(Path.from_string("missing.txt"), IoOpenMode.Read) with
  | Ok(_) -> Ok(1)
  | Err(close_error) -> {
    let path = Path.from_string("input.txt")
    let file = try (perform Io.open(path, IoOpenMode.Read))
    handle Fs.with_reader(path, body) with handler Io {
      operation open(_, _, resume) { resume(Ok(file)) }
      operation read(_, _, _) { Ok(2) }
      operation write(_, _, _) { Ok(3) }
      operation flush(_, _) { Ok(4) }
      operation close(_, resume) {
        let _ = Fs.println("close")
        resume(Err(close_error))
      }
      operation log(_, _) { Ok(5) }
      return value { value }
    }
  }
}

fn main() -> int {
  match scoped() with | Ok(value) -> value | Err(_) -> 6
}
"#;
    for engine in ["mir", "aot"] {
        let outcome_path = directory.path().join(format!("{engine}.json"));
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(directory.path())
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
                "--outcome-contract-version",
                "2",
                "--outcome",
            ])
            .arg(&outcome_path)
            .args(["-c", source])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let outcome: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&outcome_path).unwrap()).unwrap();
        assert_eq!(outcome["stdout"], "close\n", "{outcome}");
        let diagnostics = outcome["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 1, "{outcome}");
        assert_eq!(diagnostics[0]["code"], "execution.program.panic");
        assert_eq!(diagnostics[0]["message"], "reader callback primary");
        assert_eq!(
            diagnostics[0]["details"]["cleanup_failures"],
            serde_json::json!([{"code": "io.close_failed", "message": "close failed (Io.close)"}])
        );
    }
}

#[test]
fn standard_io_effect_rows_follow_the_default_provider_and_handler_body() {
    let direct_open = r#"
use std.path as Path
fn main() -> int !{$EFFECTS} {
  let _ = perform Io.open(Path.from_string("synthetic.txt"), IoOpenMode.Read)
  42
}
"#;
    let handled_open = r#"
use std.path as Path
@pure
fn main() -> int !{} =
  handle (perform Io.open(Path.from_string("synthetic.txt"), IoOpenMode.Read)) with handler Io {
    operation open(path, mode, _) { $HANDLER }
    operation read(_, _, _) { 1 }
    operation write(_, _, _) { 1 }
    operation flush(_, _) { 1 }
    operation close(_, _) { 1 }
    operation log(_, _) { 1 }
    return value { 0 }
  }
"#;
    let direct_log = r#"
fn main() -> int !{audit} {
  let event: IoLogEvent = {
    operation: "test", path: None, bytes: None, capability: None,
    severity: LogLevel.Info, message: None,
  }
  let _ = perform Io.log(event)
  42
}
"#;
    let directory = tempfile::tempdir().unwrap();
    let outcome_path = directory.path().join("outcome.json");
    for (source, denied) in [
        (
            direct_open.replace("$EFFECTS", "io, io.blocking, security, audit"),
            false,
        ),
        (direct_open.replace("$EFFECTS", "io"), true),
        (handled_open.replace("$HANDLER", "42"), false),
        (
            handled_open.replace("$HANDLER", "let _ = perform Io.open(path, mode)\n42"),
            true,
        ),
        (direct_log.to_owned(), false),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(directory.path())
            .args([
                "run",
                "--engine",
                "mir",
                "--profile",
                "debug",
                "--experimental-effects",
                "--effect-stage",
                "beta",
                "--capability",
                "runtime.io",
                "--outcome-contract-version",
                "2",
                "--outcome",
            ])
            .arg(&outcome_path)
            .args(["-c", &source])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(if denied { 1 } else { 42 }),
            "{source}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if denied {
            let outcome: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&outcome_path).unwrap()).unwrap();
            assert!(
                outcome["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|diagnostic| {
                        diagnostic["code"] == "effects.contract.mismatch"
                            && diagnostic["message"].as_str().is_some_and(|message| {
                                ["io.blocking", "security", "audit"]
                                    .iter()
                                    .all(|effect| message.contains(effect))
                            })
                    }),
                "{outcome}"
            );
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_read_exact_keeps_typed_eof_details_after_close() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("bytes.txt"), b"abc").unwrap();
    let source = directory.path().join("exact.reml");
    std::fs::write(
        &source,
        include_str!("fixtures/reliability/io/io_read_exact_eof.reml"),
    )
    .unwrap();
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(directory.path())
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
                "filesystem",
                "--capability",
                "io.fs.read",
            ])
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine}\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_buffered_returns_reader_on_invalid_capacity() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("lines.txt"), b"prefix\nremaining\n").unwrap();
    let source = directory.path().join("recover.reml");
    std::fs::write(
        &source,
        include_str!("fixtures/reliability/io/io_buffered_recovery.reml"),
    )
    .unwrap();
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(directory.path())
            .args([
                "run",
                "--engine",
                engine,
                "--profile",
                "debug",
                "--capability",
                "filesystem",
            ])
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine}\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_print_returns_unit_and_writers_return_typed_results() {
    let directory = tempfile::tempdir().unwrap();
    let cases = [
        (
            include_str!("fixtures/reliability/io/io_print_results.reml"),
            "前=2a/{7}・行\n\n",
            "診断\n",
            0,
            1,
        ),
        (
            include_str!("fixtures/reliability/io/io_stdio_writer.reml"),
            "書込み",
            "診断",
            42,
            44,
        ),
    ];
    for (index, (program, stdout, stderr, status, closed_pipe_status)) in cases.into_iter().enumerate() {
        let source = directory.path().join(format!("output-{index}.reml"));
        std::fs::write(&source, program).unwrap();
        for engine in ["mir", "aot"] {
            let artifacts = directory.path().join(format!("artifacts-{index}"));
            let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
            command.args(["run", "--engine", engine, "--capability", "stdio"]);
            if engine == "aot" {
                command
                    .args(["--profile", "debug", "--keep-artifacts"])
                    .arg(&artifacts);
            }
            let output = command.arg(&source).output().unwrap();
            assert_eq!(
                output.status.code(),
                Some(status),
                "engine={engine} case={index}\n{}",
                String::from_utf8_lossy(&output.stderr),
            );
            assert_eq!(output.stdout, stdout.as_bytes());
            assert_eq!(output.stderr, stderr.as_bytes());
            if engine == "aot" {
                let (reader, writer) = std::io::pipe().unwrap();
                drop(reader);
                let output = Command::new(artifacts.join("program"))
                    .stdout(Stdio::from(writer))
                    .output()
                    .unwrap();
                assert_eq!(
                    output.status.code(),
                    Some(closed_pipe_status),
                    "case={index}"
                );
            }
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_read_text_prioritizes_input_limits_on_both_providers() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("limits.reml");
    std::fs::write(
        &source,
        include_str!("fixtures/reliability/io/io_read_text_limits.reml"),
    )
    .unwrap();
    let mut invalid = vec![b'a'; 257];
    invalid[0] = 0xff;
    let files = [
        ("bom.txt", b"\xef\xbb\xbfx".to_vec()),
        ("empty.txt", Vec::new()),
        ("invalid.txt", invalid),
        ("large.txt", vec![b'a'; 4097]),
        ("replacement.txt", b"\xffx".to_vec()),
        (
            "split.txt",
            [b"\xef\xbb\xbf".as_slice(), &[b'a'; 252], b"\xe3\x81"].concat(),
        ),
    ];
    let fixture = directory.path().join("fixture.json");
    let file_values = files
        .iter()
        .cloned()
        .collect::<std::collections::BTreeMap<_, _>>();
    std::fs::write(
        &fixture,
        serde_json::to_vec(&serde_json::json!({ "files": file_values })).unwrap(),
    )
    .unwrap();

    for in_memory in [true, false] {
        if !in_memory {
            for (path, bytes) in &files {
                std::fs::write(directory.path().join(path), bytes).unwrap();
            }
        }
        for engine in ["mir", "aot"] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
            command
                .current_dir(directory.path())
                .args(["test", "--engine", engine, "--report", "json"]);
            if in_memory {
                command.arg("--io-fixture").arg(&fixture);
            } else {
                command.args(["--profile", "normal", "--capability", "filesystem"]);
            }
            let output = command.arg(&source).output().unwrap();
            assert!(
                output.status.success(),
                "engine={engine} in_memory={in_memory}\nstdout={}\nstderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
            let report: reml_contracts::testing::TestReportV2 =
                serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report.counts.passed, 3);
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn standard_io_read_line_distinguishes_empty_lines_and_eof() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("lines.txt"), b"a\r\n\r\nb").unwrap();
    std::fs::write(directory.path().join("invalid.txt"), b"\xff\nok").unwrap();
    let source = directory.path().join("lines.reml");
    std::fs::write(
        &source,
        include_str!("fixtures/reliability/io/io_read_lines.reml"),
    )
    .unwrap();
    for engine in ["mir", "aot"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .current_dir(directory.path())
            .args([
                "run",
                "--engine",
                engine,
                "--profile",
                "debug",
                "--capability",
                "filesystem",
            ])
            .arg(&source)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine}\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
}

#[test]
fn architecture_check_reports_pass_and_forbidden_edge() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let positive = repository.join("tests/examples/spec-gap-closure/program-design/positive");
    let pass = run(&[
        "architecture",
        "check",
        "--policy",
        positive
            .join("architecture-policy.json")
            .to_str()
            .expect("policy"),
        "--output",
        "json",
        "--now-epoch-seconds",
        "100",
        positive.to_str().expect("positive root"),
    ]);
    assert_eq!(pass.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&pass.stdout).expect("report");
    assert_eq!(report["schema"], "reml.architecture-report/1");
    assert_eq!(report["status"], "pass");
    assert_eq!(report["parsed_file_count"], 4);

    let forbidden = repository.join("tests/examples/spec-gap-closure/program-design/forbidden");
    let fail = run(&[
        "architecture",
        "check",
        "--policy",
        forbidden
            .join("architecture-policy.json")
            .to_str()
            .expect("policy"),
        "--output",
        "json",
        "--now-epoch-seconds",
        "100",
        forbidden.to_str().expect("forbidden root"),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&fail.stdout).expect("report");
    assert_eq!(
        report["problems"][0]["code"],
        "architecture.dependency.forbidden"
    );
}

#[test]
fn architecture_check_fails_closed_for_unknown_cycle_and_expired_exception() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    for (fixture, expected_codes) in [
        ("unknown", vec!["architecture.module.unknown"]),
        (
            "boundary",
            vec![
                "architecture.dependency.cycle",
                "architecture.policy.exception_expired",
            ],
        ),
    ] {
        let root = repository
            .join("tests/examples/spec-gap-closure/program-design")
            .join(fixture);
        let output = run(&[
            "architecture",
            "check",
            "--policy",
            root.join("architecture-policy.json")
                .to_str()
                .expect("policy"),
            "--output",
            "json",
            "--now-epoch-seconds",
            "100",
            root.to_str().expect("fixture root"),
        ]);
        assert_eq!(output.status.code(), Some(1), "{fixture}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("report");
        let codes = report["problems"]
            .as_array()
            .expect("problems")
            .iter()
            .filter_map(|problem| problem["code"].as_str())
            .collect::<Vec<_>>();
        for expected in expected_codes {
            assert!(
                codes.contains(&expected),
                "{fixture}: {expected}: {codes:?}"
            );
        }
    }
}

#[test]
fn architecture_check_distinguishes_pending_searches_from_confirmed_violations() {
    let root = tempfile::tempdir().unwrap();
    let policy = root.path().join("architecture-policy.json");
    let policy_contents = serde_json::json!({
        "schema":"reml.architecture-policy/1","strict_parse":true,"default_action":"allow",
        "rules":[{"id":"block-model","from":{"module":"App.Main"},"to":{"module":"Domain.Model"},"action":"deny"}]
    });
    std::fs::write(&policy, policy_contents.to_string()).unwrap();
    let write = |name: &str, text: &str| std::fs::write(root.path().join(name), text).unwrap();
    write(
        "app.reml",
        "module App.Main\nuse package.Domain.Model as Model\nfn main() -> int = 0\n",
    );
    write(
        "domain.reml",
        "module Domain.Model\nfn answer() -> int = 42\n",
    );
    write(
        "broken.reml",
        "module App.Broken\nuse package.\nfn main() -> int = 0\n",
    );
    let check = || {
        let output = run(&[
            "architecture",
            "check",
            "--policy",
            policy.to_str().unwrap(),
            "--output",
            "json",
            root.path().to_str().unwrap(),
        ]);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        (output.status.code(), report)
    };
    let (status, incomplete) = check();
    assert_eq!(status, Some(1), "{incomplete}");
    assert_eq!(incomplete["graph_status"], "incomplete");
    let problems = incomplete["problems"].as_array().unwrap();
    assert!(
        problems
            .iter()
            .any(|item| item["code"] == "architecture.dependency.pending"
                && item["path"] == "broken.reml"
                && item["line"] == 2
                && item["column"] == 1),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|item| item["code"] == "architecture.dependency.forbidden"
                && item["path"] == "app.reml"
                && item["rule_id"] == "block-model"),
        "{problems:?}"
    );
    assert!(!problems
        .iter()
        .any(|item| item["code"] == "architecture.module.unknown"));

    write(
        "broken.reml",
        "module App.Broken\nuse package.Missing.Target as Missing\nfn main() -> int = 0\n",
    );
    let (_, searched) = check();
    assert_eq!(searched["graph_status"], "complete");
    assert!(
        searched["problems"].as_array().unwrap().iter().any(|item| {
            item["code"] == "architecture.module.unknown"
                && item["message"].as_str().unwrap().contains("Missing.Target")
        }),
        "{searched}"
    );

    write("app.reml", "module App.Main\nfn main() -> int = 0\n");
    let large = " ".repeat(512 * 1024 + 1);
    write("skipped.reml", &large);
    let (status, incomplete) = check();
    assert_eq!(status, Some(1), "{incomplete}");
    assert!(
        incomplete["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| {
                item["code"] == "architecture.graph.incomplete"
                    && item["message"].as_str().unwrap().contains("サイズ超過 1件")
            }),
        "{incomplete}"
    );
    assert!(!incomplete["problems"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["code"] == "architecture.module.unknown"));
    let mut relaxed = policy_contents.clone();
    relaxed["strict_parse"] = false.into();
    std::fs::write(&policy, relaxed.to_string()).unwrap();
    let (status, relaxed) = check();
    assert_eq!(status, Some(0), "{relaxed}");
    assert_eq!(relaxed["graph_status"], "incomplete");
    std::fs::write(&policy, policy_contents.to_string()).unwrap();
    std::fs::remove_file(root.path().join("skipped.reml")).unwrap();
    let deep = (0..19).fold(root.path().to_path_buf(), |path, _| path.join("nested"));
    std::fs::create_dir_all(&deep).unwrap();
    std::fs::write(
        deep.join("target.reml"),
        "module Missing.Target\nfn main() -> int = 0\n",
    )
    .unwrap();
    let (status, limited) = check();
    assert_eq!(status, Some(1), "{limited}");
    assert!(
        limited["problems"].as_array().unwrap().iter().any(|item| {
            item["code"] == "architecture.graph.incomplete"
                && item["message"].as_str().unwrap().contains("上限到達 true")
        }),
        "{limited}"
    );
}

#[test]
fn release_verify_preserves_v1_wrapper_bytes_and_governs_v2_unknown() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let v1 = repository.join("tests/examples/schema/promotion-positive.json");
    let main = run(&[
        "release",
        "verify",
        v1.to_str().expect("v1"),
        "--now-epoch-seconds",
        "100",
        "--output",
        "json",
    ]);
    let wrapper = Command::new(env!("CARGO_BIN_EXE_reml_promotion_verify"))
        .args([v1.to_str().expect("v1"), "100"])
        .output()
        .expect("legacy wrapper");
    assert_eq!(main.status.code(), Some(0));
    assert_eq!(wrapper.status.code(), Some(0));
    assert_eq!(main.stdout, wrapper.stdout);

    let v2 = repository.join("tests/examples/schema/promotion-v2-unknown.json");
    let unknown = run(&[
        "release",
        "verify",
        v2.to_str().expect("v2"),
        "--now-epoch-seconds",
        "100",
        "--output",
        "json",
    ]);
    assert_eq!(unknown.status.code(), Some(1));
    let decision: serde_json::Value = serde_json::from_slice(&unknown.stdout).expect("v2 decision");
    assert_eq!(decision["schema"], "reml.promotion-decision/2");
    assert_eq!(decision["status"], "unknown");
    assert_eq!(decision["governance_checked"], true);
}

#[cfg(unix)]
#[test]
fn bounded_measurement_excludes_warmup_and_checks_oracle() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let source = directory.path().join("pass.reml");
    std::fs::write(&source, "fn main() -> int { 0 }").expect("source");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "measure",
            "--scenario",
            "shell-contract",
            "--warmup",
            "1",
            "--samples",
            "2",
            "--expect-exit",
            "0",
            "--",
            "--engine",
            "mir",
            source.to_str().expect("source"),
        ])
        .env("REML_FRONTEND", &tool)
        .output()
        .expect("measure");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("measurement report");
    assert_eq!(report["schema"], "reml.measurement-report/1");
    assert_eq!(report["summary"]["accepted_samples"], 2);
    assert_eq!(report["samples"][0]["warmup"], true);
    assert_eq!(report["samples"][1]["warmup"], false);
}

#[test]
fn planned_and_unknown_commands_have_distinct_failures() {
    let planned = run(&["plugin", "status"]);
    assert_eq!(planned.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&planned.stderr).contains("cli.command.unavailable"));

    let unknown = run(&["not-a-command"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("cli.command.unknown"));

    let removed = run(&["verify", "--help"]);
    assert_eq!(removed.status.code(), Some(2));
    assert!(removed.stdout.is_empty());
    assert!(String::from_utf8_lossy(&removed.stderr).contains("cli.command.unknown"));
}

#[test]
fn planned_command_help_reports_stage_without_running_stub() {
    let output = run(&["plugin", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).expect("planned help");
    for (subcommand, stage) in [
        ("install", "experimental"),
        ("verify", "experimental"),
        ("dry-run", "experimental"),
        ("status", "planned"),
        ("revoke", "planned"),
    ] {
        let invocation = format!("reml plugin {subcommand}");
        assert!(text
            .lines()
            .any(|line| { line.trim().starts_with(&invocation) && line.ends_with(stage) }));
        let child = run(&["plugin", subcommand, "-h"]);
        assert_eq!(child.status.code(), Some(0), "{invocation}");
        assert!(child.stderr.is_empty(), "{invocation}");
        let child_text = String::from_utf8(child.stdout).expect("plugin subcommand help");
        assert!(child_text.contains(&format!("{invocation} [OPTIONS]")));
        assert!(child_text.trim_end().ends_with(stage));
    }
    let unknown = run(&["plugin", "unknown", "--help"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("cli.command.unknown"));
}

#[test]
fn run_help_uses_stdout_and_completion_only_lists_active_surface() {
    let help = run(&["run", "--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(help.stderr.is_empty());
    assert!(String::from_utf8_lossy(&help.stdout).contains("reml run [--engine aot|llvm_jit|mir]"));
    assert!(String::from_utf8_lossy(&help.stdout).contains("ENGINE AVAILABILITY"));
    assert!(String::from_utf8_lossy(&help.stdout).contains("-c <code>"));
    let expected_orc_availability = if cfg!(feature = "orc-jit") {
        "orc: available"
    } else {
        "orc: not compiled"
    };
    assert!(String::from_utf8_lossy(&help.stdout).contains(expected_orc_availability));

    let completion = run(&["completion", "bash"]);
    assert_eq!(completion.status.code(), Some(0));
    let text = String::from_utf8(completion.stdout).expect("bash completion");
    assert!(text.contains("run"));
    assert!(text.contains("build"));
    assert!(text.contains("new"));
    assert!(text.contains("add"));
    assert!(!text.split_whitespace().any(|word| word == "verify"));
}

#[test]
fn inline_source_cli_enforces_exclusive_input_contract() {
    let missing = run(&["run", "--engine", "mir", "-c"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("-c requires a value"));

    let duplicate = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        "fn main() {}",
        "--code",
        "fn main() {}",
    ]);
    assert_eq!(duplicate.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&duplicate.stderr).contains("-c/--code may be specified only once")
    );

    let conflict = run(&["run", "--engine", "mir", "-c", "fn main() {}", "main.reml"]);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&conflict.stderr)
        .contains("source and -c/--code are mutually exclusive"));

    let program_arguments = run(&[
        "run",
        "--engine",
        "mir",
        "-c",
        "fn main() -> int { 0 }",
        "--",
        "arg1",
        "-c",
        "arg2",
    ]);
    assert_eq!(
        program_arguments.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&program_arguments.stderr)
    );

    let build = run(&["build", "-c", "fn main() {}"]);
    assert_eq!(build.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&build.stderr).contains("reml build does not accept -c/--code"));
}

#[test]
fn inline_source_temporary_is_removed_on_post_prepare_usage_failure() {
    let temporary_root = tempfile::tempdir().expect("temporary root");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--allow-jit-symbol",
            "puts",
            "-c",
            "fn main() -> int { 0 }",
        ])
        .env("TMPDIR", temporary_root.path())
        .output()
        .expect("run reml");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("--allow-jit-symbol is valid only with --engine llvm_jit"));
    assert_eq!(
        std::fs::read_dir(temporary_root.path())
            .expect("read temporary root")
            .count(),
        0
    );
}

#[test]
fn engine_inspection_distinguishes_jit_unavailability_causes() {
    let output = run(&["engine", "inspect", "--output", "json"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("engine inspection JSON");
    assert_eq!(
        value["std_parse_availability"]["operation_count"],
        serde_json::json!(209)
    );
    assert_eq!(
        value["std_parse_availability"]["engines"][0]["status"],
        "supported"
    );
    assert_eq!(
        value["std_parse_availability"]["engines"][2]["reason_code"],
        "std.parse.availability.public_e2e_verified"
    );
    let jit = value["engines"]
        .as_array()
        .expect("engine descriptors")
        .iter()
        .find(|engine| engine["engine"] == "llvm_jit")
        .expect("llvm_jit descriptor");

    if !cfg!(feature = "orc-jit") {
        assert_eq!(
            jit["availability_problems"][0]["code"],
            "execution.jit.orc_unavailable"
        );
        assert_eq!(
            jit["availability_problems"][0]["phase"],
            "build_configuration"
        );
        let directory = tempfile::tempdir().expect("temp directory");
        let source = directory.path().join("main.reml");
        std::fs::write(&source, "fn main() -> int { 0 }").expect("source");
        let run_output = run(&[
            "run",
            "--engine",
            "llvm_jit",
            "--jit-driver",
            "orc",
            source.to_str().expect("source path"),
        ]);
        assert_eq!(run_output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&run_output.stderr)
            .starts_with("execution.jit.orc_unavailable:"));
    } else if !jit["availability_problems"]
        .as_array()
        .is_some_and(Vec::is_empty)
    {
        assert!(matches!(
            jit["availability_problems"][0]["code"].as_str(),
            Some("execution.jit.executor_unavailable" | "execution.jit.compiler_unavailable")
        ));
    }

    let legacy = run(&[
        "engine",
        "inspect",
        "--output",
        "json",
        "--contract-version",
        "1",
    ]);
    assert_eq!(legacy.status.code(), Some(0));
    let legacy_value: serde_json::Value =
        serde_json::from_slice(&legacy.stdout).expect("legacy engine inspection JSON");
    assert_eq!(
        legacy_value["schema"],
        "reml.execution.engine-descriptors/1"
    );
}

#[test]
fn default_native_run_records_the_selection_before_rejecting_a_missing_tool() {
    let directory = tempfile::tempdir().unwrap();
    let outcome_path = directory.path().join("outcome.json");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--outcome-contract-version", "2", "--outcome"])
        .arg(&outcome_path)
        .args(["-c", "fn main() -> i64 { 42 }"])
        .env("TMPDIR", directory.path())
        .env("REML_LLC", directory.path().join("missing-llc"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let outcome: serde_json::Value =
        serde_json::from_slice(&std::fs::read(outcome_path).unwrap()).unwrap();
    assert_eq!(outcome["termination"], "rejected");
    assert_eq!(
        outcome["diagnostics"][0]["code"],
        "execution.aot.toolchain_unavailable"
    );
    assert_eq!(
        outcome["selection"]["target"],
        serde_json::json!({"value": "native", "source": "default"})
    );
    assert_eq!(
        outcome["selection"]["engine"],
        serde_json::json!({"value": "aot", "source": "default"})
    );
    assert_eq!(
        outcome["selection"]["profile"],
        serde_json::json!({"value": "normal", "source": "default"})
    );
    assert!(outcome["audit"].as_array().unwrap().iter().any(|event| {
        event["event"] == "execution.selection" && event["selection"] == outcome["selection"]
    }));
}

#[test]
fn wasm_conflicts_and_missing_tools_are_distinct_in_inspect_and_run() {
    let directory = tempfile::tempdir().unwrap();
    let command = || {
        let mut cli = Command::new(env!("CARGO_BIN_EXE_reml"));
        cli.env("TMPDIR", directory.path())
            .env("REML_WASM_CLANG", directory.path().join("missing-clang"));
        cli
    };
    let inspect = command()
        .args(["engine", "inspect", "--output", "json"])
        .output()
        .unwrap();
    assert!(inspect.status.success());
    let inspect: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    let rows = inspect["wasm_targets"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows
        .iter()
        .all(|row| { !(row["target"] == "wasm32-unknown-unknown" && row["entry"] == "command") }));
    let core = rows
        .iter()
        .find(|row| row["target"] == "wasm32-unknown-unknown")
        .unwrap();
    let missing = &core["availability_problems"][0];
    assert_eq!(missing["code"], "execution.wasm.toolchain_unavailable");
    for (entry, expected, status) in [
        (
            Some("command"),
            "execution.target.combination_unsupported",
            2,
        ),
        (None, missing["code"].as_str().unwrap(), 1),
    ] {
        let path = directory.path().join("outcome.json");
        let mut cli = command();
        cli.args([
            "run",
            "--target",
            "wasm32-unknown-unknown",
            "--outcome-contract-version",
            "2",
            "--outcome",
        ])
        .arg(&path);
        if let Some(entry) = entry {
            cli.args(["--entry", entry]);
        }
        let output = cli
            .args(["-c", "fn main() -> i64 { 42 }"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(status));
        let outcome: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(outcome["diagnostics"][0]["code"], expected);
        if entry.is_some() {
            assert_eq!(
                outcome["diagnostics"][0]["details"]["options"],
                serde_json::json!(["--target", "--entry"])
            );
        } else {
            assert_eq!(outcome["diagnostics"][0]["message"], missing["message"]);
            assert_eq!(
                outcome["selection"]["entry"],
                serde_json::json!({"value": "reactor", "source": "target"})
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn outcome_v2_preserves_target_host_and_source_identity() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let source = directory.path().join("pass.reml");
    let outcome = directory.path().join("outcome-v2.json");
    std::fs::write(&source, "fn main() -> int { 0 }").expect("source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "mir",
            "--outcome",
            outcome.to_str().expect("outcome path"),
            "--outcome-contract-version",
            "2",
            source.to_str().expect("source path"),
        ])
        .env("REML_FRONTEND", &tool)
        .output()
        .expect("run with outcome v2");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(outcome).expect("outcome bytes"))
            .expect("outcome v2 JSON");
    assert_eq!(value["schema"], "reml.execution.outcome/2");
    assert_eq!(value["build_engine"], "mir");
    assert_eq!(value["execution_host"], "native");
    assert_eq!(value["target_contract"]["environment"], "native");
    assert_eq!(value["target_contract"]["entry_model"], "native_main");
    let resolution = value["audit"]
        .as_array()
        .expect("audit")
        .iter()
        .find(|event| event["event"] == "execution.target_resolution")
        .expect("target resolution audit");
    assert_eq!(resolution["resolution"]["origin"], "builtin");
    assert_eq!(resolution["resolution"]["canonical_target"], "native");
    assert_eq!(resolution["build_profile"], "dev");
    assert_eq!(resolution["execution_profile"], "normal");
    assert_eq!(value["provenance"]["source"]["logical_id"], "pass.reml");
    assert_eq!(
        value["provenance"]["source"]["sha256"]
            .as_str()
            .map(str::len),
        Some(64)
    );
    assert!(value["output_capture"]["stdout"]["complete"].is_null());
}

#[test]
fn new_and_offline_add_are_deterministic_and_dry_run_is_read_only() {
    let directory = tempfile::tempdir().expect("temp directory");
    let project = directory.path().join("demo");
    let created = run(&[
        "new",
        project.to_str().expect("project path"),
        "--output",
        "json",
    ]);
    assert_eq!(created.status.code(), Some(0));

    let checksum = format!("sha256:{}", "b".repeat(64));
    let index = directory.path().join("index.json");
    std::fs::write(
        &index,
        serde_json::json!({"packages":{"demo.pkg":[
            {"version":"1.2.0","checksum":format!("sha256:{}", "a".repeat(64))},
            {"version":"1.3.0","checksum":checksum}
        ]}})
        .to_string(),
    )
    .expect("offline index");
    let before = std::fs::read(project.join("reml.toml")).expect("manifest before dry-run");
    let dry_run = run(&[
        "add",
        "demo.pkg@^1.2",
        "--offline-index",
        index.to_str().expect("index path"),
        "--project",
        project.to_str().expect("project path"),
        "--dry-run",
        "--output",
        "json",
    ]);
    assert_eq!(dry_run.status.code(), Some(0));
    let dry_run_json: serde_json::Value =
        serde_json::from_slice(&dry_run.stdout).expect("dry-run JSON");
    assert_eq!(dry_run_json["dependency"]["version"], "1.3.0");
    assert_eq!(dry_run_json["applied"], false);
    assert_eq!(
        std::fs::read(project.join("reml.toml")).expect("manifest after dry-run"),
        before
    );
    assert!(!project.join("reml.lock").exists());

    let audit_path = directory.path().join("add-audit.ndjson");
    let add_args = [
        "add",
        "demo.pkg@^1.2",
        "--offline-index",
        index.to_str().expect("index path"),
        "--project",
        project.to_str().expect("project path"),
        "--audit-log",
        audit_path.to_str().unwrap(),
        "--timings",
        "--output",
        "json",
    ];
    let added = run(&add_args);
    assert_eq!(added.status.code(), Some(0));
    let manifest_once = std::fs::read(project.join("reml.toml")).expect("manifest");
    let lock_once = std::fs::read(project.join("reml.lock")).expect("lock");
    assert!(String::from_utf8_lossy(&manifest_once).contains("\"demo.pkg\" = \"^1.2\""));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&lock_once).expect("lock JSON")["packages"][0]
            ["version"],
        "1.3.0"
    );
    let files =
        || ["reml.toml", "reml.lock"].map(|name| std::fs::metadata(project.join(name)).unwrap());
    let before = files();
    let repeated = run(&add_args);
    assert_eq!(repeated.status.code(), Some(0));
    let repeated: serde_json::Value = serde_json::from_slice(&repeated.stdout).unwrap();
    assert_eq!(repeated["status"], "unchanged");
    assert_eq!(repeated["timings"]["search"]["candidates_attempted"], 1);
    assert_eq!(
        repeated["timings"]["index_bytes"],
        std::fs::metadata(&index).unwrap().len()
    );
    for (before, after) in before.iter().zip(files()) {
        assert_eq!(before.modified().unwrap(), after.modified().unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(before.ino(), after.ino());
        }
    }
    assert_eq!(
        std::fs::read(project.join("reml.toml")).unwrap(),
        manifest_once
    );
    assert_eq!(std::fs::read(project.join("reml.lock")).unwrap(), lock_once);

    let failed = run(&[
        "add",
        "missing@^1",
        "--offline-index",
        index.to_str().expect("index path"),
        "--project",
        project.to_str().expect("project path"),
        "--audit-log",
        audit_path.to_str().unwrap(),
    ]);
    assert_eq!(failed.status.code(), Some(1));
    assert_eq!(
        std::fs::read(project.join("reml.toml")).unwrap(),
        manifest_once
    );
    assert_eq!(std::fs::read(project.join("reml.lock")).unwrap(), lock_once);
    let audit = std::fs::read_to_string(audit_path).unwrap();
    let results: Vec<_> = audit
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["result"].clone())
        .collect();
    assert_eq!(results, ["applied", "unchanged", "failed"]);

    let previous = format!("{:x}", Sha256::digest(&lock_once));
    let check_lock = |expected| {
        run(&[
            "update",
            "demo.pkg",
            "--offline-index",
            index.to_str().unwrap(),
            "--project",
            project.to_str().unwrap(),
            "--expected-lock-sha256",
            expected,
            "--output",
            "json",
        ])
    };
    let wrong = "0".repeat(64);
    let stale = check_lock(&wrong);
    assert_eq!(stale.status.code(), Some(1));
    let diagnostic = String::from_utf8_lossy(&stale.stderr);
    for detail in [
        "RevisionMismatch",
        previous.as_str(),
        wrong.as_str(),
        "読み直",
    ] {
        assert!(diagnostic.contains(detail), "{diagnostic}");
    }
    assert_eq!(std::fs::read(project.join("reml.lock")).unwrap(), lock_once);
    let retry = check_lock(&previous);
    assert!(retry.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&retry.stdout).unwrap()["status"],
        "unchanged"
    );
}

#[test]
fn management_common_options_write_redacted_log_and_audit() {
    let directory = tempfile::tempdir().expect("temp directory");
    let log = directory.path().join("cli.log");
    let audit = directory.path().join("audit.ndjson");
    let output = run(&[
        "commands",
        "inspect",
        "--output",
        "json",
        "--color",
        "never",
        "--summary",
        "always",
        "--locale",
        "ja-JP",
        "--log-path",
        log.to_str().expect("log path"),
        "--audit-log",
        audit.to_str().expect("audit path"),
        "--fail-on-warning",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stderr).contains("summary: command=commands.inspect"));
    assert!(std::fs::read_to_string(log)
        .expect("CLI log")
        .contains("command_id=commands.inspect status=success"));
    let event: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(audit).expect("audit log").trim())
            .expect("audit JSON");
    assert_eq!(event["schema"], "reml.cli-audit/1");
    assert_eq!(event["requested_locale"], "ja-JP");
    assert_eq!(event["effective_locale"], "en");
    assert_eq!(event["fail_on_warning"], true);
}

#[test]
fn invalid_common_option_values_are_usage_errors() {
    for args in [
        ["commands", "inspect", "--color", "ansi"].as_slice(),
        ["commands", "inspect", "--locale", "ja--JP"].as_slice(),
        ["commands", "inspect", "--summary", "sometimes"].as_slice(),
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn command_surface_has_lsp_projection_and_no_color_override() {
    let lsp = run(&["commands", "inspect", "--output", "lsp"]);
    assert_eq!(lsp.status.code(), Some(0));
    let notification: serde_json::Value =
        serde_json::from_slice(&lsp.stdout).expect("LSP notification JSON");
    assert_eq!(notification["jsonrpc"], "2.0");
    assert_eq!(notification["method"], "reml/commandSurface");

    let directory = tempfile::tempdir().expect("temp directory");
    let audit = directory.path().join("audit.ndjson");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "commands",
            "inspect",
            "--color",
            "always",
            "--audit-log",
            audit.to_str().expect("audit path"),
        ])
        .env("NO_COLOR", "1")
        .output()
        .expect("run reml with NO_COLOR");
    assert_eq!(output.status.code(), Some(0));
    let event: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(audit).expect("audit log").trim())
            .expect("audit JSON");
    assert_eq!(event["effective_color"], false);
}

#[test]
fn build_and_run_profiles_are_context_specific() {
    let build = run(&[
        "build",
        "--engine",
        "aot",
        "--profile",
        "deterministic",
        "--target",
        "wasm32-unknown-unknown",
        "missing.reml",
    ]);
    assert_eq!(build.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&build.stderr).contains("cli.build.profile_invalid"));

    let run_output = run(&[
        "run",
        "--engine",
        "mir",
        "--profile",
        "release",
        "missing.reml",
    ]);
    assert_eq!(run_output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&run_output.stderr).contains("unknown profile"));
}

#[test]
#[ignore = "LLVM 19とwasm-ldが必要"]
fn wasm_copies_long_arrays_without_a_c_library() {
    for target in [
        &["wasm32-unknown-unknown"][..],
        &["wasm32-wasip2", "--entry", "command"],
    ] {
        let mut args = vec!["run", "--engine", "aot", "--target"];
        args.extend(target);
        args.extend([
            "--code",
            r#"
fn build(k: int) -> int {
  let a = [1; 200]
  var b = a
  b[3] = k
  let z = [0; 100]
  b[4] + b[3] + z[5]
}
fn main() -> int = build(41)
"#,
        ]);
        let output = run(&args);
        assert_eq!(output.status.code(), Some(42), "{target:?}: {output:?}");
    }
}

#[test]
#[ignore = "LLVM 19とRustのwasm32-unknown-unknownターゲットが必要"]
fn wasm_observe_builds_event_through_a_function_value() {
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--target",
        "wasm32-unknown-unknown",
        "--host",
        "wasmtime",
        "--code",
        r#"
use std.observability.log as Log
fn verify(make: (LogLevel, string) -> Result<LogEvent, LogError>, text: string) -> i64 {
  match make(LogLevel.Warn, text) {
    | Ok(value) -> match Log.event(value.level, value.message) {
      | Ok(copy) -> match Log.emit(copy) {
        | Ok(_) -> 5
        | Err(error) -> match error { | LogError.SinkFailed(_) -> 42 | _ -> 6 }
      }
      | Err(_) -> 7
    }
    | Err(_) -> 8
  }
}
fn main() -> i64 = verify(Log.event, "fixture")
"#,
    ]);
    assert_eq!(output.status.code(), Some(42), "{:?}", output);
}

#[test]
#[ignore = "LLVM 19とRustのwasm32-unknown-unknownターゲットが必要"]
fn wasm_observe_converts_builder_arguments_through_function_values() {
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--target",
        "wasm32-unknown-unknown",
        "--host",
        "wasmtime",
        "--code",
        r#"
use std.observability.log as Log
fn verify(
  field: (LogEvent, string, uint) -> Result<LogEvent, LogError>,
  error: (LogEvent, string) -> Result<LogEvent, LogError>,
  event: LogEvent
) -> i64 {
  let maximum: uint = 18446744073709551615
  match field(event, "count", maximum) {
    | Ok(with_field) -> match error(with_field, "診断") {
      | Ok(with_error) -> match with_error.diagnostic {
        | Some(diagnostic) -> match Log.error(with_field, diagnostic) {
          | Ok(_) -> match event.diagnostic { | Option.None -> 42 | Some(_) -> 6 }
          | Err(_) -> 7
        }
        | Option.None -> 8
      }
      | Err(_) -> 9
    }
    | Err(_) -> 10
  }
}
fn main() -> i64 = match Log.event(LogLevel.Info, "fixture") {
  | Ok(event) -> verify(Log.field, Log.error, event)
  | Err(_) -> 11
}
"#,
    ]);
    assert_eq!(output.status.code(), Some(42), "{output:?}");
}

#[test]
#[ignore = "LLVM 19とRustのwasm32-unknown-unknownターゲットが必要"]
fn wasm_observe_applies_user_witnesses_through_generic_calls() {
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--target",
        "wasm32-unknown-unknown",
        "--host",
        "wasmtime",
        "--code",
        r#"
use std.observability.log as Log
type Entry = | RejectedValue
impl LogValue<Entry> for Entry {
  fn to_log_value(self: Entry) -> Result<Json, LogError> =
    Err(LogError.InvalidField("fixture.rejected"))
}
fn add<T>(event: LogEvent, entry: T) -> Result<LogEvent, LogError> where T: LogValue {
  Log.field(event, "key", entry)
}
fn main() -> i64 = match Log.event(LogLevel.Info, "fixture") {
  | Ok(event) -> match add(event, true) {
    | Ok(with_flag) -> match add(with_flag, Entry.RejectedValue) {
      | Ok(_) -> 5
      | Err(error) -> match error { | LogError.SerializationFailed(_) -> 42 | _ -> 6 }
    }
    | Err(_) -> 7
  }
  | Err(_) -> 8
}
"#,
    ]);
    assert_eq!(output.status.code(), Some(42), "{output:?}");
}

#[test]
fn target_sources_are_exclusive_and_unresolved_sources_fail_explicitly() {
    let conflict = run(&[
        "build",
        "--engine",
        "aot",
        "--target",
        "wasm32-wasip2",
        "--target-json",
        "target.json",
        "missing.reml",
    ]);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("cli.target.selector_conflict"));

    let named = run(&[
        "build",
        "--engine",
        "aot",
        "--target",
        "edge",
        "missing.reml",
    ]);
    assert_eq!(named.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&named.stderr).contains("target.profile.not_found: edge"));
}

#[test]
fn build_defaults_to_aot_and_rejects_ambient_environment() {
    let ambient = run(&[
        "build",
        "--target",
        "wasm32-unknown-unknown",
        "--inherit-env",
        "missing.reml",
    ]);
    assert_eq!(ambient.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&ambient.stderr).contains("build.environment.not_allowed"));
}

#[cfg(unix)]
#[test]
fn plugin_and_capability_commands_use_explicit_process_protocols() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());

    let plugin = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["plugin", "verify", "--bundle", "fixture.json"])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("public plugin command");
    assert_eq!(plugin.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(plugin.stdout).expect("plugin forwarding"),
        "protocol=reml.cli-subsystem/1\nplugin\nverify\n--bundle\nfixture.json\n"
    );

    let capability = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["capability", "list", "--output", "json"])
        .env("REML_CLI_CAPABILITY", &tool)
        .output()
        .expect("public capability command");
    assert_eq!(capability.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(capability.stdout).expect("capability forwarding"),
        "protocol=reml.cli-subsystem/1\nlist\n--format\njson\n"
    );
}

#[test]
fn plugin_mutating_management_commands_remain_planned() {
    for subcommand in ["status", "revoke"] {
        let output = run(&["plugin", subcommand]);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("cli.command.unavailable"));
    }
}

#[cfg(unix)]
#[test]
fn fmt_and_check_route_to_the_shared_frontend_protocol() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let format = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["fmt", "--check", "sample.reml"])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("public fmt command");
    assert_eq!(format.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(format.stdout).expect("fmt forwarding"),
        "protocol=reml.cli-subsystem/1\n--format-document\n--check\nsample.reml\n"
    );

    let check = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["check", "sample.reml", "--output", "json"])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("public check command");
    assert_eq!(check.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(check.stdout).expect("check forwarding"),
        "protocol=reml.cli-subsystem/1\nsample.reml\n--output\njson\n"
    );
}

#[cfg(unix)]
#[test]
fn lsp_requires_stdio_and_routes_to_the_shared_frontend_protocol() {
    let invalid = run(&["lsp"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("lsp.transport.invalid"));

    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["lsp", "--stdio"])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("public lsp command");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).expect("lsp forwarding"),
        "protocol=reml.cli-subsystem/1\n--lsp\n--stdio\n"
    );
}

#[cfg(unix)]
#[test]
fn check_sarif_is_projected_from_frontend_json() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["check", "sample.reml", "--report", "sarif"])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("SARIF check");
    assert_eq!(output.status.code(), Some(1));
    let sarif: serde_json::Value = serde_json::from_slice(&output.stdout).expect("SARIF JSON");
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["results"][0]["ruleId"], "parser.test");
    assert_eq!(sarif["runs"][0]["results"][0]["message"]["text"], "broken");
}

#[cfg(unix)]
#[test]
fn test_runner_classifies_failure_and_emits_junit() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "test",
            "--compat-main",
            "case.reml",
            "--engine",
            "mir",
            "--report",
            "junit",
        ])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("JUnit test command");
    assert_eq!(output.status.code(), Some(1));
    let xml = String::from_utf8(output.stdout).expect("JUnit XML");
    assert!(xml.contains("<testsuite name=\"reml\" tests=\"1\" failures=\"1\""));
    assert!(xml.contains("<testcase name=\"case.reml\"><failure"));
}

#[cfg(unix)]
#[test]
fn test_runner_distinguishes_terminal_classes() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "test",
            "--compat-main",
            "pass.reml",
            "skip.reml",
            "target.reml",
            "infra.reml",
            "--report",
            "json",
        ])
        .env("REML_CLI_FRONTEND", &tool)
        .output()
        .expect("JSON test command");
    assert_eq!(output.status.code(), Some(2));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("test JSON");
    let statuses: Vec<_> = report["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .map(|case| case["status"].as_str().unwrap_or("unknown"))
        .collect();
    assert_eq!(
        statuses,
        [
            "infrastructure_error",
            "skipped",
            "target_failure",
            "infrastructure_error"
        ]
    );
    assert_eq!(report["summary"]["executed_count"], 0);
    assert_eq!(report["cases"][0]["phases"]["main_executed"], false);
}

#[cfg(unix)]
#[test]
fn test_runner_executes_main_and_reports_truthful_counts() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let pass = directory.path().join("pass.reml");
    let exit_seven = directory.path().join("exit-seven.reml");
    std::fs::write(&pass, "fn main() -> int { 0 }").expect("pass source");
    std::fs::write(&exit_seven, "fn main() -> int { 7 }").expect("failure source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "test",
            "--compat-main",
            pass.to_str().expect("pass path"),
            exit_seven.to_str().expect("failure path"),
            "--engine",
            "mir",
            "--report",
            "json",
        ])
        .env("REML_CLI_FRONTEND", &tool)
        .env("REML_FRONTEND", &tool)
        .output()
        .expect("truthful test command");
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("test JSON");
    assert_eq!(report["summary"]["discovered_count"], 2);
    assert_eq!(report["summary"]["executed_count"], 2);
    assert_eq!(report["summary"]["assertion_count"], 0);
    assert_eq!(report["summary"]["operation_count"], 0);
    assert_eq!(report["cases"][0]["status"], "passed");
    assert_eq!(report["cases"][0]["phases"]["source_checked"], true);
    assert_eq!(report["cases"][0]["phases"]["harness_accepted"], true);
    assert_eq!(report["cases"][0]["phases"]["main_executed"], true);
    assert_eq!(report["cases"][0]["execution"]["exit_status"], 0);
    assert_eq!(report["cases"][1]["status"], "failed");
    assert_eq!(report["cases"][1]["phases"]["main_executed"], true);
    assert_eq!(report["cases"][1]["execution"]["exit_status"], 7);
}

#[cfg(unix)]
#[test]
fn test_runner_separates_engine_contract_and_capability_policy() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let engine_error = directory.path().join("engine-error.reml");
    let capability_denied = directory.path().join("capability-denied.reml");
    std::fs::write(&engine_error, "fn main() -> int { 0 }").expect("engine source");
    std::fs::write(&capability_denied, "fn main() -> int { 0 }").expect("capability source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "test",
            "--compat-main",
            engine_error.to_str().expect("engine path"),
            capability_denied.to_str().expect("capability path"),
            "--engine",
            "mir",
            "--report",
            "json",
        ])
        .env("REML_CLI_FRONTEND", &tool)
        .env("REML_FRONTEND", &tool)
        .output()
        .expect("classified test command");
    assert_eq!(output.status.code(), Some(2));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("test JSON");
    assert_eq!(report["cases"][0]["status"], "engine_error");
    assert_eq!(report["cases"][0]["exit_code"], 2);
    assert_eq!(report["cases"][1]["status"], "capability_denied");
    assert_eq!(report["cases"][1]["exit_code"], 1);
}

#[cfg(unix)]
#[test]
fn compat_mir_events_keep_v1_shape_and_preserve_report_details() {
    let temp = tempfile::tempdir().expect("テストの作業領域");
    let events = temp.path().join("events.ndjson");
    std::fs::write(
        temp.path().join("compat.reml"),
        r#"
use std.tools.test as Test
fn render(value: string) -> string = value
fn main() -> int {
    let result = Test.table_test([{ input: "a", expected: "a" }], render)
    match result with
        | Ok(_) -> 0
        | Err(_) -> 1
}
"#,
    )
    .unwrap();
    let run = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args(["run", "--engine", "mir", "compat.reml"])
        .env("REML_TEST_EVENTS_PATH", &events)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let records = std::fs::read_to_string(&events).unwrap();
    assert_eq!(records.lines().count(), 1);
    let event: serde_json::Value = serde_json::from_str(records.trim()).unwrap();
    assert_eq!(event["schema_version"], 1);
    assert_eq!(event["case"], "row-0");
    assert!(event.get("details").is_none());

    let run = Command::new(env!("CARGO_BIN_EXE_reml"))
        .current_dir(temp.path())
        .args([
            "test",
            "--compat-main",
            "--engine",
            "mir",
            "--report",
            "json",
            "compat.reml",
        ])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["summary"]["executed_count"], 1);
    assert_eq!(report["summary"]["assertion_count"], 1);
    let assertion = &report["cases"][0]["assertions"][0];
    assert_eq!(assertion["id"], "row-0");
    assert_eq!(
        assertion["details"]["operation"],
        "std.tools.test.table_test"
    );
}

#[cfg(unix)]
#[test]
fn test_runner_reports_named_assertion_operation_and_reproduction_identity() {
    let directory = tempfile::tempdir().expect("temp directory");
    let tool = fake_internal_tool(directory.path());
    let source = directory.path().join("check-pass.reml");
    std::fs::write(
        &source,
        "fn main() -> bool { Test.check(true, case = \"named-check\") }",
    )
    .expect("check source");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "test",
            "--compat-main",
            source.to_str().expect("source path"),
            "--engine",
            "mir",
            "--profile",
            "deterministic",
            "--env",
            "TEST_KEY=value",
            "--report",
            "json",
        ])
        .env("REML_CLI_FRONTEND", &tool)
        .env("REML_FRONTEND", &tool)
        .output()
        .expect("test report command");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("report JSON");
    let case = &report["cases"][0];
    assert_eq!(case["assertions"][0]["id"], "named-check");
    assert_eq!(case["assertions"][0]["status"], "passed");
    assert_eq!(
        case["operations"][0]["operation_path"],
        "std.tools.test.check"
    );
    assert_eq!(case["counts"]["assertion_count"], 1);
    assert_eq!(case["counts"]["operation_count"], 1);
    assert_eq!(case["execution"]["termination"], "exited");
    assert_eq!(case["reproduction"]["options"]["engine"], "mir");
    assert_eq!(
        case["reproduction"]["options"]["execution_profile"],
        "deterministic"
    );
    assert_eq!(
        case["reproduction"]["options"]["environment"]["TEST_KEY"],
        "value"
    );
    assert_eq!(
        case["reproduction"]["source"]["sha256"]
            .as_str()
            .map(str::len),
        Some(64)
    );
    assert_eq!(
        case["reproduction"]["binary"]["sha256"]
            .as_str()
            .map(str::len),
        Some(64)
    );
}

#[test]
fn test_runner_rejects_snapshot_update_in_ci_even_with_legacy_override() {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["test", "--compat-main", "unused.reml", "--update-snapshots"])
        .env("CI", "1")
        .env("REML_ALLOW_SNAPSHOT_UPDATE", "1")
        .output()
        .expect("test command");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("snapshot.update_ci_denied: snapshot updates are forbidden when CI is set"));
}

#[test]
fn new_project_is_transactional_and_dry_run_has_no_side_effect() {
    let directory = tempfile::tempdir().expect("temp directory");
    let project = directory.path().join("demo");
    let dry = run(&[
        "new",
        project.to_str().expect("project path"),
        "--dry-run",
        "--output",
        "json",
    ]);
    assert_eq!(dry.status.code(), Some(0));
    assert!(!project.exists());

    let created = run(&["new", project.to_str().expect("project path")]);
    assert_eq!(created.status.code(), Some(0));
    assert!(project.join("reml.toml").is_file());
    assert!(project.join("src/main.reml").is_file());
    assert!(project.join(".reml/targets/native.json").is_file());

    std::fs::write(project.join("marker"), "keep").expect("marker");
    let conflict = run(&["new", project.to_str().expect("project path")]);
    assert_eq!(conflict.status.code(), Some(2));
    assert_eq!(
        std::fs::read_to_string(project.join("marker")).expect("marker retained"),
        "keep"
    );
}

#[test]
fn target_management_uses_typed_profiles_and_project_precedence() {
    let directory = tempfile::tempdir().expect("temp directory");
    let project = directory.path().join("project");
    assert_eq!(
        run(&["new", project.to_str().expect("project path")])
            .status
            .code(),
        Some(0)
    );
    let edge = project.join(".reml/targets/edge.json");
    let scaffold = run(&[
        "target",
        "scaffold",
        "edge",
        "--canonical-target",
        "wasm32-wasip2",
        "--workspace",
        project.to_str().expect("project path"),
    ]);
    assert_eq!(scaffold.status.code(), Some(0));
    let validate = run(&[
        "target",
        "validate",
        edge.to_str().expect("profile path"),
        "--output",
        "json",
    ]);
    assert_eq!(validate.status.code(), Some(0));
    let list = run(&[
        "target",
        "list",
        "--workspace",
        project.to_str().expect("project path"),
        "--output",
        "json",
    ]);
    assert_eq!(list.status.code(), Some(0));
    let profiles: serde_json::Value = serde_json::from_slice(&list.stdout).expect("profile list");
    assert!(profiles.as_array().expect("records").iter().any(|record| {
        record["profile"]["id"] == "edge"
            && record["profile"]["canonical_target"] == "wasm32-wasip2"
    }));
    let conflict = run(&[
        "target",
        "scaffold",
        "edge",
        "--workspace",
        project.to_str().expect("project path"),
    ]);
    assert_eq!(conflict.status.code(), Some(1));

    let toolchain_home = directory.path().join("toolchain");
    std::fs::create_dir_all(toolchain_home.join("profiles")).expect("toolchain profiles");
    std::fs::write(
        toolchain_home.join("profiles/remote.json"),
        r#"{"schema":"reml.target-profile/1","id":"remote","canonical_target":"native","capabilities":[]}"#,
    )
    .expect("installed profile");
    let sync = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "target",
            "sync",
            "remote",
            "--workspace",
            project.to_str().expect("project path"),
        ])
        .env("REML_TOOLCHAIN_HOME", &toolchain_home)
        .output()
        .expect("target sync");
    assert_eq!(sync.status.code(), Some(0));
    assert!(project.join(".reml/targets/remote.json").is_file());

    let external = directory.path().join("external");
    std::fs::create_dir(&external).expect("external profiles");
    std::fs::write(
        external.join("priority.json"),
        r#"{"schema":"reml.target-profile/1","id":"priority","canonical_target":"wasm32-unknown-unknown","capabilities":[]}"#,
    )
    .expect("external profile");
    std::fs::write(
        toolchain_home.join("profiles/priority.json"),
        r#"{"schema":"reml.target-profile/1","id":"priority","canonical_target":"native","capabilities":[]}"#,
    )
    .expect("toolchain priority profile");
    let priority = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "target",
            "show",
            "priority",
            "--workspace",
            project.to_str().expect("project path"),
            "--output",
            "json",
        ])
        .env("REML_TARGET_PROFILE_PATH", &external)
        .env("REML_TOOLCHAIN_HOME", &toolchain_home)
        .output()
        .expect("target priority");
    assert_eq!(priority.status.code(), Some(0));
    let priority: serde_json::Value =
        serde_json::from_slice(&priority.stdout).expect("priority JSON");
    assert_eq!(priority["selector"]["value"], "priority");
    assert_eq!(priority["origin"], "environment");
    assert_eq!(
        priority["source"],
        serde_json::json!(external.join("priority.json"))
    );
    assert_eq!(
        priority["profile"]["canonical_target"],
        "wasm32-unknown-unknown"
    );
    assert!(priority["source"]
        .as_str()
        .expect("source")
        .contains("external"));
}

#[cfg(unix)]
#[test]
fn toolchain_install_verifies_http_hash_signature_capability_and_rolls_back() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
    fn manifest_text(manifest: &ToolchainManifest) -> String {
        let mut text = format!(
            "profile_id = \"{}\"\ncanonical_target = \"{}\"\nruntime_revision = \"{}\"\nstdlib_version = \"{}\"\ncapabilities = [{}]\nsignature = \"{}\"\n",
            manifest.profile_id,
            manifest.canonical_target.as_str(),
            manifest.runtime_revision,
            manifest.stdlib_version,
            manifest.capabilities.iter().map(|value| format!("\"{value}\"")).collect::<Vec<_>>().join(", "),
            manifest.signature
        );
        for artifact in &manifest.artifacts {
            text.push_str(&format!(
                "\n[[artifacts]]\npath = \"{}\"\nurl = \"{}\"\nsha256 = \"{}\"\n",
                artifact.path, artifact.url, artifact.sha256
            ));
        }
        text
    }

    let directory = tempfile::tempdir().expect("temp directory");
    let home = directory.path().join("home");
    let artifact = b"verified-runtime".to_vec();
    let artifact_hash = format!("{:x}", Sha256::digest(&artifact));
    let listener = TcpListener::bind("127.0.0.1:0").expect("HTTP listener");
    let address = listener.local_addr().expect("HTTP address");
    let signing = SigningKey::from_bytes(&[7_u8; 32]);
    let public_key = hex(signing.verifying_key().as_bytes());
    let mut manifest = ToolchainManifest {
        profile_id: "local-http".into(),
        canonical_target: CanonicalTarget::Native,
        runtime_revision: "r1".into(),
        stdlib_version: "s1".into(),
        capabilities: Vec::new(),
        artifacts: vec![ToolchainArtifact {
            path: "runtime/runtime.bin".into(),
            url: format!("http://{address}/runtime.bin"),
            sha256: artifact_hash,
        }],
        signature: String::new(),
    };
    manifest.signature = hex(&signing
        .sign(signature_payload(&manifest).as_bytes())
        .to_bytes());
    let manifest_bytes = manifest_text(&manifest).into_bytes();
    let server = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().expect("HTTP request");
            let mut request = Vec::new();
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                let mut chunk = [0_u8; 512];
                let size = stream.read(&mut chunk).expect("request bytes");
                if size == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..size]);
            }
            let request = String::from_utf8_lossy(&request);
            let body = if request.starts_with("GET /manifest.toml ") {
                &manifest_bytes
            } else {
                &artifact
            };
            write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .expect("response headers");
            stream.write_all(body).expect("response body");
            stream.flush().expect("response flush");
            stream
                .shutdown(std::net::Shutdown::Both)
                .expect("response shutdown");
        }
    });
    let installed = run_with_env(
        &[
            "toolchain",
            "install",
            "--manifest",
            &format!("http://{address}/manifest.toml"),
            "--public-key",
            &public_key,
            "--home",
            home.to_str().expect("home"),
            "--output",
            "json",
        ],
        &[],
    );
    assert_eq!(
        installed.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    server.join().expect("HTTP server");
    assert_eq!(
        std::fs::read(home.join("toolchains/local-http/runtime/runtime.bin"))
            .expect("installed artifact"),
        b"verified-runtime"
    );
    let listed = run(&[
        "toolchain",
        "list",
        "--home",
        home.to_str().expect("home"),
        "--output",
        "json",
    ]);
    assert_eq!(listed.status.code(), Some(0));
    let profiles: serde_json::Value = serde_json::from_slice(&listed.stdout).expect("profiles");
    assert_eq!(profiles["toolchains"], serde_json::json!(["local-http"]));
    let verified = run(&[
        "toolchain",
        "verify",
        "local-http",
        "--public-key",
        &public_key,
        "--home",
        home.to_str().expect("home"),
        "--output",
        "json",
    ]);
    assert_eq!(verified.status.code(), Some(0));
    let status: serde_json::Value = serde_json::from_slice(&verified.stdout).expect("verification");
    assert_eq!(status["valid"], true);
    assert_eq!(status["manifest"]["runtime_revision"], "r1");
    assert_eq!(status["manifest"]["stdlib_version"], "s1");

    let bad_artifact = directory.path().join("bad.bin");
    std::fs::write(&bad_artifact, b"corrupt").expect("bad artifact");
    let mut bad = ToolchainManifest {
        profile_id: "bad".into(),
        canonical_target: CanonicalTarget::Native,
        runtime_revision: "r1".into(),
        stdlib_version: "s1".into(),
        capabilities: Vec::new(),
        artifacts: vec![ToolchainArtifact {
            path: "runtime.bin".into(),
            url: bad_artifact.display().to_string(),
            sha256: "a".repeat(64),
        }],
        signature: String::new(),
    };
    bad.signature = hex(&signing.sign(signature_payload(&bad).as_bytes()).to_bytes());
    let bad_manifest = directory.path().join("bad.toml");
    std::fs::write(&bad_manifest, manifest_text(&bad)).expect("bad manifest");
    let signature_rejected = run(&[
        "toolchain",
        "install",
        "--manifest",
        bad_manifest.to_str().expect("manifest"),
        "--public-key",
        &"00".repeat(32),
        "--home",
        home.to_str().expect("home"),
    ]);
    assert_eq!(signature_rejected.status.code(), Some(1));
    assert!(!home.join("toolchains/bad").exists());
    let rejected = run(&[
        "toolchain",
        "install",
        "--manifest",
        bad_manifest.to_str().expect("manifest"),
        "--public-key",
        &public_key,
        "--home",
        home.to_str().expect("home"),
    ]);
    assert_eq!(rejected.status.code(), Some(1));
    assert!(!home.join("toolchains/bad").exists());
    assert!(!home.join("profiles/bad.json").exists());

    let mut denied = bad.clone();
    denied.profile_id = "denied".into();
    denied.capabilities = vec!["native.secret".into()];
    denied.signature = hex(&signing
        .sign(signature_payload(&denied).as_bytes())
        .to_bytes());
    let denied_manifest = directory.path().join("denied.toml");
    std::fs::write(&denied_manifest, manifest_text(&denied)).expect("denied manifest");
    let capability_rejected = run(&[
        "toolchain",
        "install",
        "--manifest",
        denied_manifest.to_str().expect("manifest"),
        "--public-key",
        &public_key,
        "--home",
        home.to_str().expect("home"),
    ]);
    assert_eq!(capability_rejected.status.code(), Some(1));
    assert!(!home.join("toolchains/denied").exists());

    let cache = directory.path().join("cache");
    std::fs::create_dir(&cache).expect("cache");
    std::fs::write(cache.join("one"), b"1").expect("cache entry");
    std::fs::write(cache.join("two"), b"2").expect("cache entry");
    let outside = directory.path().join("outside");
    std::fs::write(&outside, b"keep").expect("outside marker");
    let audit = directory.path().join("prune-audit.ndjson");
    let pruned = run(&[
        "toolchain",
        "prune",
        "--cache-root",
        cache.to_str().expect("cache"),
        "--keep-latest",
        "0",
        "--audit-log",
        audit.to_str().expect("audit"),
        "--output",
        "json",
    ]);
    assert_eq!(pruned.status.code(), Some(0));
    assert_eq!(std::fs::read_dir(&cache).expect("cache entries").count(), 0);
    assert_eq!(
        std::fs::read_to_string(outside).expect("outside retained"),
        "keep"
    );
    assert!(std::fs::read_to_string(audit)
        .expect("prune audit")
        .contains("toolchain.prune"));
}

#[cfg(unix)]
#[test]
fn publish_dry_run_is_offline_and_loopback_publish_is_idempotent_and_redacted() {
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let directory = tempfile::tempdir().expect("temp directory");
    let project = directory.path().join("project");
    assert_eq!(
        run(&["new", project.to_str().expect("project")])
            .status
            .code(),
        Some(0)
    );
    let artifact = directory.path().join("artifact");
    let manifest_path = project.join("reml.toml");
    let manifest = std::fs::read_to_string(&manifest_path).unwrap();
    std::fs::write(
        &manifest_path,
        manifest.replace("[project]", "[project]\nlicense = \"MIT\""),
    )
    .unwrap();
    std::fs::create_dir(&artifact).expect("artifact");
    std::fs::write(artifact.join("program"), b"artifact").expect("artifact file");
    let manifest_bytes = std::fs::read(project.join("reml.toml")).expect("manifest");
    let manifest_sha = format!("{:x}", Sha256::digest(&manifest_bytes));
    let metadata = RunArtifactMetadata {
        schema: RUN_ARTIFACT_METADATA_SCHEMA.into(),
        compiler_version: env!("CARGO_PKG_VERSION").into(),
        profile: BuildProfileId::Dev,
        target: CanonicalTarget::Native,
        artifact_kind: BuildArtifactKind::NativeExecutable,
        artifact_path: artifact.display().to_string(),
        digests: BTreeMap::from([(
            "program".into(),
            format!("{:x}", Sha256::digest(b"artifact")),
        )]),
        target_resolution: Some(reml_contracts::target_profile::ResolvedTargetProfile {
            selector: reml_contracts::cli::TargetSelector::Canonical(CanonicalTarget::Native),
            canonical_target: CanonicalTarget::Native,
            profile: None,
            source: "canonical".into(),
            origin: reml_contracts::target_profile::TargetProfileOrigin::Builtin,
        }),
        toolchain_versions: BTreeMap::new(),
        runtime_profiles: Vec::new(),
        project: Some(ProjectArtifactMetadata {
            manifest_sha256: manifest_sha,
            lock_sha256: None,
            entry: "src/main.reml".into(),
            stdlib_revision: "current".into(),
            optimization: Some("0".into()),
            distribution_inputs: BTreeMap::new(),
            effective_inputs: reml_execution::project::capture_build_inputs(
                &reml_execution::project::load_project_build_context(&project).unwrap(),
            )
            .unwrap(),
        }),
    };
    let metadata_path = directory.path().join("metadata.json");
    std::fs::write(
        &metadata_path,
        serde_json::to_vec_pretty(&metadata).expect("metadata JSON"),
    )
    .expect("metadata");
    let signing_key = "11".repeat(32);
    let dry_run = run(&[
        "publish",
        "--project",
        project.to_str().expect("project"),
        "--metadata",
        metadata_path.to_str().expect("metadata"),
        "--signing-key",
        &signing_key,
        "--registry",
        "http://127.0.0.1:1/must-not-connect",
        "--dry-run",
        "--output",
        "json",
    ]);
    assert_eq!(dry_run.status.code(), Some(0));
    let plan: serde_json::Value = serde_json::from_slice(&dry_run.stdout).expect("publish plan");
    assert_eq!(plan["schema"], "reml.publish-request/1");
    assert!(!String::from_utf8_lossy(&dry_run.stdout).contains(&signing_key));

    let denied = run(&[
        "publish",
        "--project",
        project.to_str().expect("project"),
        "--metadata",
        metadata_path.to_str().expect("metadata"),
        "--signing-key",
        &signing_key,
        "--registry",
        "http://127.0.0.1:1/must-not-connect",
        "--token",
        "secret-token",
    ]);
    assert_eq!(denied.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&denied.stderr).contains("capability_required"));

    let credential = directory.path().join("credentials.json");
    let login_audit = directory.path().join("login-audit.ndjson");
    let login = run(&[
        "registry",
        "login",
        "local",
        "--local-test",
        "--registry",
        "http://127.0.0.1:1",
        "--token",
        "secret-token",
        "--credential-store",
        credential.to_str().expect("credential"),
        "--audit-log",
        login_audit.to_str().expect("audit"),
    ]);
    assert_eq!(login.status.code(), Some(0));
    let visible = format!(
        "{}{}{}",
        String::from_utf8_lossy(&login.stdout),
        String::from_utf8_lossy(&login.stderr),
        std::fs::read_to_string(&login_audit).expect("login audit")
    );
    assert!(!visible.contains("secret-token"));

    let listener = TcpListener::bind("127.0.0.1:0").expect("registry listener");
    let address = listener.local_addr().expect("registry address");
    let server = std::thread::spawn(move || {
        let mut registered = None;
        for attempt in 0..3 {
            let (mut stream, _) = listener.accept().expect("publish request");
            let mut request = Vec::new();
            let header_end = loop {
                if let Some(index) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                    break index + 4;
                }
                let mut chunk = [0_u8; 1024];
                let size = stream.read(&mut chunk).expect("request read");
                request.extend_from_slice(&chunk[..size]);
            };
            let headers = String::from_utf8_lossy(&request[..header_end]);
            let length = headers
                .lines()
                .find_map(|line| line.strip_prefix("Content-Length: "))
                .and_then(|value| value.parse::<usize>().ok())
                .expect("content length");
            while request.len() < header_end + length {
                let mut chunk = [0_u8; 1024];
                let size = stream.read(&mut chunk).expect("body read");
                request.extend_from_slice(&chunk[..size]);
            }
            let request_body = &request[header_end..header_end + length];
            let plan: serde_json::Value = serde_json::from_slice(request_body).expect("plan");
            let status = if let Some(registered) = &registered {
                assert_eq!(registered, request_body);
                "unchanged"
            } else {
                registered = Some(request_body.to_vec());
                "published"
            };
            let receipt = serde_json::json!({
                "schema":"reml.publish-receipt/1",
                "package":plan["package"],
                "idempotency_key":plan["idempotency_key"],
                "status":status
            });
            let body = receipt.to_string();
            let body_sent = if attempt == 0 { "{" } else { &body };
            write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{body_sent}",
                body.len()
            )
            .expect("receipt response");
            stream.flush().expect("receipt flush");
            stream.shutdown(std::net::Shutdown::Both).expect("shutdown");
        }
    });
    let audit = directory.path().join("publish-audit.ndjson");
    let mut receipts = Vec::new();
    for attempt in 0..2 {
        let receipt = directory.path().join(format!("receipt-{attempt}.json"));
        let output = run(&[
            "publish",
            "--project",
            project.to_str().expect("project"),
            "--metadata",
            metadata_path.to_str().expect("metadata"),
            "--signing-key",
            &signing_key,
            "--registry",
            &format!("http://{address}/publish"),
            "--token",
            "secret-token",
            "--network-capability",
            "--audit-log",
            audit.to_str().expect("audit"),
            "--receipt",
            receipt.to_str().expect("receipt"),
            "--output",
            "json",
        ]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains("secret-token"));
        receipts.push(
            serde_json::from_slice::<serde_json::Value>(&std::fs::read(receipt).expect("receipt"))
                .expect("receipt JSON"),
        );
    }
    server.join().expect("registry server");
    assert_eq!(
        receipts[0]["idempotency_key"],
        receipts[1]["idempotency_key"]
    );
    assert_eq!(receipts[0]["status"], "unchanged");
    assert_eq!(receipts[1]["status"], "unchanged");
    let audit = std::fs::read_to_string(audit).expect("publish audit");
    let attempts: Vec<_> = audit
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|event| event["command"] == "registry.publish.attempt")
        .collect();
    assert_eq!(attempts.len(), 3);
    assert_eq!(attempts[0]["result"], "response_interrupted");
    assert_eq!(attempts[1]["detail"]["attempt"], 2);
    assert_eq!(attempts[1]["result"], "unchanged");
    assert_eq!(
        attempts[0]["detail"]["idempotency_key"],
        attempts[1]["detail"]["idempotency_key"]
    );
    assert!(!audit.contains("secret-token"));
    assert!(!audit.contains(&signing_key));
}

fn run_with_env(args: &[&str], environment: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
    command.args(args);
    for (key, value) in environment {
        command.env(key, value);
    }
    command.output().expect("run reml")
}

#[test]
fn mir_resumes_a_source_generator_through_an_outer_handler() {
    let source = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Counter : state {
  operation next : Unit -> i64
}

fn values() -> Generator<i64> {
  yield 1
  let value = perform Counter::next(())
  yield value
}

fn evaluate() -> i64 {
  let iter = values() |> std.collections.iter.from_generator
  iter |> std.collections.iter.fold(0, fn(acc: i64, value: i64) { acc + value })
}

fn main() -> i64 {
  handle evaluate() with
    handler Counter {
      operation next(resume) { resume(41) }
    }
}
"#;
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "--experimental-effects",
        "-c",
        source,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_resumes_a_handler_after_the_target_return_and_cleanup() {
    let source = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Counter : state {
  operation next : Unit -> i64
}

fn evaluate() -> i64 {
  defer println("cleanup")
  let value = perform Counter::next(())
  println("target")
  value + 1
}

fn main() -> i64 {
  handle evaluate() with
    handler Counter {
      operation next(resume) {
        println("clause")
        let value = resume(39)
        println("continued")
        value + 1
      }
      return result {
        println("return")
        result + 1
      }
    }
}
"#;
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "--experimental-effects",
        "-c",
        source,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        output.stdout,
        b"clause\ntarget\ncleanup\nreturn\ncontinued\n"
    );

    let twice = source.replace(
        "value + 1\n      }",
        "let _ = resume(value)\n        value + 1\n      }",
    );
    let output = run(&[
        "run",
        "--engine",
        "mir",
        "--experimental-effects",
        "-c",
        &twice,
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("effects.handler.invalid_resume"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_runs_generic_trait_dictionary_dispatch_across_two_impls() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let source =
        repository.join("spec/values/cases/matrix/S1-2-B3-P01-trait-dict-passing-multi-impl.reml");
    let output = run(&[
        "run",
        "--engine",
        "mir",
        source.to_str().expect("UTF-8 source path"),
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mir_runs_first_class_constrained_function_boundaries() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    for fixture in [
        "constrained_trait_return.reml",
        "constrained_trait_closure.reml",
        "constrained_trait_recursion.reml",
    ] {
        let source = repository
            .join("docs/books/programming/examples/V04/check")
            .join(fixture);
        let output = run(&[
            "run",
            "--engine",
            "mir",
            source.to_str().expect("UTF-8 source path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "fixture={fixture} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn llvm_aot_runs_nested_list_match_in_defer_in_lifo_order() {
    let source = r#"
type Packet = | Entries(List<List<i64>>)

fn main() -> i64 {
  let empty: List<i64> = []
  let next: List<i64> = [42]
  let items: List<List<i64>> = [empty, next]
  defer { let _ = std.io.println("関数の後始末") }
  match Packet.Entries(items) with
  | Packet.Entries([[], ..rest]) -> {
      defer { let _ = std.io.println("先に登録した後始末") }
      defer {
        match rest with
        | [[42]] -> { let _ = std.io.println("残りの後始末") }
        | _ -> { let _ = std.io.println("不一致") }
      }
      defer { let _ = std.io.println("最後に登録した後始末") }
      match rest with
      | [[value]] -> value
      | _ -> 0
    }
  | Packet.Entries(_) -> 1
}
"#;
    let output = run(&[
        "run",
        "--engine",
        "aot",
        "--backend",
        "llvm",
        "--target",
        "native",
        "-c",
        source,
    ]);
    assert_eq!(
        output.status.code(),
        Some(42),
        "通常 LLVM AOT の標準エラー: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        "最後に登録した後始末\n残りの後始末\n先に登録した後始末\n関数の後始末\n".as_bytes()
    );
}

#[test]
fn effect_abandon_runs_registered_defers_once_in_both_engines() {
    let source = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Counter : state {
  operation next : Unit -> i64
}

fn inner() -> i64 {
  var message = "initial"
  defer println("registered-first")
  defer println(message)
  message = "inner"
  let value = perform Counter::next(())
  defer println("after-perform")
  value + 1
}

fn outer() -> i64 {
  defer println("outer")
  inner() + 1
}

fn evaluate(should_resume: bool) -> i64 =
  handle outer() with
    handler Counter {
      operation next(resume) {
        println("clause")
        if should_resume then resume(40) else 42
      }
      return value { value }
    }

fn main() -> i64 {
  defer println("main")
  let _ = evaluate(true)
  evaluate(false)
}
"#;
    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--experimental-effects",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.stdout,
            b"clause\nafter-perform\ninner\nregistered-first\nouter\nclause\ninner\nregistered-first\nouter\nmain\n",
            "engine={engine}",
        );
    }
}

#[test]
fn effect_abandon_delivers_the_result_to_the_waiting_operation_clause() {
    let source = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Counter : state { operation next : bool -> i64 }

fn evaluate() -> i64 {
  defer println("target")
  let _ = perform Counter::next(true)
  perform Counter::next(false)
}

fn main() -> i64 =
  handle evaluate() with
    handler Counter {
      operation next(keep_going, resume) {
        if keep_going then {
          let answer = resume(0)
          println("continued")
          answer + 1
        } else 41
      }
      return value {
        println("completed-normally")
        value
      }
    }
"#;
    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--experimental-effects",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"target\ncontinued\n", "engine={engine}");
    }
}

#[test]
fn effect_abandon_unwinds_a_waiting_inner_operation_before_the_outer_target() {
    let source = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Outer : state { operation next : bool -> i64 }
@effect_stage("experimental")
@effect_realm("local")
effect Inner : state { operation next : Unit -> i64 }

fn leaf() -> i64 {
  defer println("inner-target")
  let _ = perform Inner::next(())
  perform Outer::next(false)
}

fn run_inner() -> i64 =
  handle leaf() with
    handler Inner {
      operation next(resume) {
        defer println("inner-operation")
        let value = resume(11)
        println("inner-continued")
        value
      }
      return value { value }
    }

fn outer_target() -> i64 {
  defer println("outer-target")
  let _ = perform Outer::next(true)
  run_inner()
}

fn main() -> i64 =
  handle outer_target() with
    handler Outer {
      operation next(keep_going, resume) {
        if keep_going then {
          let value = resume(0)
          println("outer-continued")
          value + 1
        } else {
          println("outer-abandon")
          41
        }
      }
      return value { value }
    }
"#;
    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--experimental-effects",
            "-c",
            source,
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            output.stdout,
            b"outer-abandon\ninner-target\ninner-operation\nouter-target\nouter-continued\n",
            "engine={engine}",
        );
    }
}

#[test]
fn mir_keeps_same_trait_constraints_for_two_generic_targets_distinct() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let source = repository.join(
        "spec/values/cases/matrix/S1-2-B3-P02-trait-dict-passing-same-trait-two-targets.reml",
    );
    let temp = tempfile::tempdir().expect("temporary outcome workspace");
    let mut witness_events = Vec::new();
    for engine in ["mir", "aot"] {
        let outcome_path = temp.path().join(format!("{engine}.json"));
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--outcome",
            outcome_path.to_str().expect("UTF-8 outcome path"),
            source.to_str().expect("UTF-8 source path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let outcome: serde_json::Value =
            serde_json::from_slice(&std::fs::read(outcome_path).expect("read execution outcome"))
                .expect("parse execution outcome");
        let event = outcome["audit"]
            .as_array()
            .and_then(|events| {
                events
                    .iter()
                    .find(|event| event["event"] == "execution.trait_witness")
            })
            .cloned()
            .expect("trait witness audit event");
        let slots = event["payload"]["slots"].as_array().expect("witness slots");
        assert!(slots.len() >= 2, "event={event}");
        assert_ne!(slots[0]["impl_identity"], slots[1]["impl_identity"]);
        witness_events.push(event);
    }
    assert_eq!(witness_events[0], witness_events[1]);
}

#[test]
fn practical_trait_oracle_has_mir_aot_parity() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let source = repository.join("tests/examples/practical/std_iter/traits/canonical.reml");
    let temp = tempfile::tempdir().expect("temporary outcome workspace");
    let mut witness_events = Vec::new();
    for engine in ["mir", "aot"] {
        let outcome_path = temp.path().join(format!("{engine}.json"));
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--outcome",
            outcome_path.to_str().expect("UTF-8 outcome path"),
            source.to_str().expect("UTF-8 source path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let outcome: serde_json::Value =
            serde_json::from_slice(&std::fs::read(outcome_path).expect("read execution outcome"))
                .expect("parse execution outcome");
        let event = outcome["audit"]
            .as_array()
            .and_then(|events| {
                events
                    .iter()
                    .find(|event| event["event"] == "execution.trait_witness")
            })
            .cloned()
            .expect("trait witness audit event");
        assert_eq!(
            event["payload"]["schema"],
            "reml.execution-trait-witness-audit/1"
        );
        assert!(
            event["payload"]["slots"]
                .as_array()
                .is_some_and(|slots| !slots.is_empty()),
            "event={event}"
        );
        witness_events.push(event);
    }
    assert_eq!(witness_events[0], witness_events[1]);
}

/// 依存パッケージと利用側の両方が、Reml のソースで書いた標準モジュールを使う。
#[test]
fn dependency_and_consumer_can_both_use_linear_algebra() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    let temp = tempfile::tempdir().expect("temporary package workspace");
    let path = |name: &str| {
        temp.path()
            .join(name)
            .to_str()
            .expect("UTF-8 path")
            .to_owned()
    };
    let identity = PackageIdentity {
        name: "shapes".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "registry:https://packages.reml.dev/index".into(),
        checksum_sha256: "b".repeat(64),
    };
    std::fs::write(
        path("identity.json"),
        serde_json::to_vec(&identity).expect("serialize dependency identity"),
    )
    .expect("write dependency identity");
    std::fs::write(
        path("shapes.reml"),
        "module shapes\nuse std.math.linear.vec3\npub fn height(k: float) -> float = (vec3(0, 3, 4) * k).length\n",
    )
    .expect("write dependency source");
    let export = Command::new(&frontend)
        .args(["--emit-trait-artifact", &path("traits.json")])
        .args(["--emit-trait-code-artifact", &path("code.json")])
        .args(["--package-identity", &path("identity.json")])
        .arg(path("shapes.reml"))
        .output()
        .expect("export dependency artifact");
    assert!(export.status.success(), "{export:?}");
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(path("traits.json")).expect("read dependency artifact"),
    )
    .expect("validate dependency artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "Shapes".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash dependency artifact"),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    std::fs::write(
        path("lock.json"),
        serde_json::to_vec(&lock).expect("serialize package lock"),
    )
    .expect("write package lock");
    std::fs::write(
        path("app.reml"),
        "module app\nuse package(Shapes).shapes.height\nuse std.math.linear.vec3\nfn main() -> int { let _ = println(\"{height(2.0)} {vec3(1, 2, 2).length}\"); 0 }\n",
    )
    .expect("write consumer source");
    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--trait-lock",
            &path("lock.json"),
            "--trait-artifact",
            &path("traits.json"),
            "--trait-code-artifact",
            &path("code.json"),
            &path("app.reml"),
        ]);
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(output.stdout, b"10 3\n", "{engine}: {output:?}");
    }
}

#[test]
fn public_cli_links_and_runs_dependency_impl_body_in_mir_and_aot() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("temporary package workspace");
    let dependency_source = temp.path().join("external.reml");
    let dependency_identity_path = temp.path().join("external.identity.json");
    let dependency_artifact_path = temp.path().join("external.traits.json");
    let dependency_code_path = temp.path().join("external.trait-code.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let root_source = temp.path().join("consumer.reml");

    std::fs::write(
        &dependency_source,
        r#"module Packages.External
pub trait External<T> { fn run(value: T) -> i64; }
fn dependency_answer() -> i64 { 42 }
impl<T> External<T> for T {
  fn run(value: T) -> i64 = dependency_answer()
}
"#,
    )
    .expect("write dependency source");
    let dependency_identity = PackageIdentity {
        name: "external-contract".into(),
        resolved_version: "1.0.0".into(),
        source_identity: "registry:https://packages.reml.dev/index".into(),
        checksum_sha256: "b".repeat(64),
    };
    std::fs::write(
        &dependency_identity_path,
        serde_json::to_vec(&dependency_identity).expect("serialize dependency identity"),
    )
    .expect("write dependency identity");

    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            dependency_artifact_path
                .to_str()
                .expect("UTF-8 artifact path"),
            "--emit-trait-code-artifact",
            dependency_code_path.to_str().expect("UTF-8 code path"),
            "--package-identity",
            dependency_identity_path
                .to_str()
                .expect("UTF-8 identity path"),
            dependency_source.to_str().expect("UTF-8 dependency path"),
        ])
        .output()
        .expect("export dependency trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let dependency_artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&dependency_artifact_path).expect("read dependency artifact"),
    )
    .expect("validate dependency artifact");
    let dependency_code = TraitCodeArtifact::from_json(
        &std::fs::read(&dependency_code_path).expect("read dependency code artifact"),
    )
    .expect("validate dependency code artifact");
    assert_eq!(dependency_code.package, dependency_artifact.package);
    let dependency_id = dependency_identity.canonical_id();
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "External".into(),
            package_id: dependency_id,
        }],
        packages: vec![ResolvedPackageNode {
            identity: dependency_identity,
            artifact_sha256: trait_artifact_sha256(&dependency_artifact)
                .expect("hash dependency artifact"),
            dependencies: vec![],
            reexported_packages: vec![],
        }],
    };
    std::fs::write(
        &lock_path,
        serde_json::to_vec(&lock).expect("serialize package lock"),
    )
    .expect("write package lock");
    std::fs::write(
        &root_source,
        r#"module Packages.Consumer
use package(External).Packages.External.External as DependencyTrait
fn main() -> i64 { DependencyTrait.run(0) }
"#,
    )
    .expect("write consumer source");

    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--trait-lock",
            lock_path.to_str().expect("UTF-8 lock path"),
            "--trait-artifact",
            dependency_artifact_path
                .to_str()
                .expect("UTF-8 artifact path"),
            "--trait-code-artifact",
            dependency_code_path.to_str().expect("UTF-8 code path"),
            root_source.to_str().expect("UTF-8 root source path"),
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let cache = temp.path().join("aot-cache");
    let first_outcome = temp.path().join("cache-first.json");
    let second_outcome = temp.path().join("cache-second.json");
    for outcome_path in [&first_outcome, &second_outcome] {
        let output = run(&[
            "run",
            "--engine",
            "aot",
            "--cache-dir",
            cache.to_str().expect("UTF-8 cache path"),
            "--outcome",
            outcome_path.to_str().expect("UTF-8 outcome path"),
            "--trait-lock",
            lock_path.to_str().expect("UTF-8 lock path"),
            "--trait-artifact",
            dependency_artifact_path
                .to_str()
                .expect("UTF-8 artifact path"),
            "--trait-code-artifact",
            dependency_code_path.to_str().expect("UTF-8 code path"),
            root_source.to_str().expect("UTF-8 root source path"),
        ]);
        assert_eq!(output.status.code(), Some(42));
    }
    let first: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&first_outcome).expect("read first cache outcome"))
            .expect("parse first cache outcome");
    let second: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&second_outcome).expect("read second cache outcome"))
            .expect("parse second cache outcome");
    assert_eq!(first["cache_status"], "miss");
    assert_eq!(second["cache_status"], "hit");

    let changed_environment_path = temp.path().join("external.changed.traits.json");
    let changed_code_path = temp.path().join("external.changed.trait-code.json");
    let changed_lock_path = temp.path().join("reml.package-resolution.changed.json");
    let changed_outcome_path = temp.path().join("cache-changed.json");
    let mut changed_environment = dependency_artifact.clone();
    changed_environment.compiler_fingerprint = "changed-compiler-fingerprint".into();
    std::fs::write(
        &changed_environment_path,
        changed_environment.to_canonical_json().unwrap(),
    )
    .expect("write changed environment");
    let mut changed_code = dependency_code.clone();
    changed_code.trait_environment_sha256 = trait_artifact_sha256(&changed_environment).unwrap();
    std::fs::write(
        &changed_code_path,
        changed_code.to_canonical_json().unwrap(),
    )
    .expect("write changed code");
    let mut changed_lock = lock.clone();
    changed_lock.packages[0].artifact_sha256 = trait_artifact_sha256(&changed_environment).unwrap();
    std::fs::write(
        &changed_lock_path,
        serde_json::to_vec(&changed_lock).unwrap(),
    )
    .expect("write changed lock");
    let changed = run(&[
        "run",
        "--engine",
        "aot",
        "--cache-dir",
        cache.to_str().expect("UTF-8 cache path"),
        "--outcome",
        changed_outcome_path.to_str().expect("UTF-8 outcome path"),
        "--trait-lock",
        changed_lock_path.to_str().expect("UTF-8 lock path"),
        "--trait-artifact",
        changed_environment_path
            .to_str()
            .expect("UTF-8 artifact path"),
        "--trait-code-artifact",
        changed_code_path.to_str().expect("UTF-8 code path"),
        root_source.to_str().expect("UTF-8 root source path"),
    ]);
    assert_eq!(changed.status.code(), Some(42));
    let changed_outcome: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&changed_outcome_path).expect("read changed cache outcome"),
    )
    .expect("parse changed cache outcome");
    assert_eq!(changed_outcome["cache_status"], "miss");

    let missing_code = run(&[
        "run",
        "--engine",
        "mir",
        "--trait-lock",
        lock_path.to_str().expect("UTF-8 lock path"),
        "--trait-artifact",
        dependency_artifact_path
            .to_str()
            .expect("UTF-8 artifact path"),
        root_source.to_str().expect("UTF-8 root source path"),
    ]);
    assert_ne!(missing_code.status.code(), Some(0));
    assert_ne!(missing_code.status.code(), Some(42));

    let tampered_code_path = temp.path().join("external.trait-code.tampered.json");
    let mut tampered_code: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&dependency_code_path).expect("read dependency code artifact"),
    )
    .expect("parse dependency code artifact");
    tampered_code["module"]["functions"][0]["name"] = serde_json::json!("tampered");
    std::fs::write(
        &tampered_code_path,
        serde_json::to_vec(&tampered_code).expect("serialize tampered code artifact"),
    )
    .expect("write tampered code artifact");
    let rejected_code = run(&[
        "run",
        "--engine",
        "mir",
        "--trait-lock",
        lock_path.to_str().expect("UTF-8 lock path"),
        "--trait-artifact",
        dependency_artifact_path
            .to_str()
            .expect("UTF-8 artifact path"),
        "--trait-code-artifact",
        tampered_code_path.to_str().expect("UTF-8 code path"),
        root_source.to_str().expect("UTF-8 root source path"),
    ]);
    assert_ne!(rejected_code.status.code(), Some(42));
    assert!(
        String::from_utf8_lossy(&rejected_code.stderr).contains("frontend_failed"),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&rejected_code.stdout),
        String::from_utf8_lossy(&rejected_code.stderr)
    );

    let tampered_lock_path = temp.path().join("reml.package-resolution.tampered.json");
    let mut tampered_lock = lock;
    tampered_lock.packages[0].artifact_sha256 = "d".repeat(64);
    std::fs::write(
        &tampered_lock_path,
        serde_json::to_vec(&tampered_lock).expect("serialize tampered package lock"),
    )
    .expect("write tampered package lock");
    let rejected = run(&[
        "run",
        "--engine",
        "mir",
        "--trait-lock",
        tampered_lock_path.to_str().expect("UTF-8 lock path"),
        "--trait-artifact",
        dependency_artifact_path
            .to_str()
            .expect("UTF-8 artifact path"),
        "--trait-code-artifact",
        dependency_code_path.to_str().expect("UTF-8 code path"),
        root_source.to_str().expect("UTF-8 root source path"),
    ]);
    assert_ne!(rejected.status.code(), Some(0));
    assert_ne!(rejected.status.code(), Some(42));
    assert!(
        String::from_utf8_lossy(&rejected.stderr).contains("frontend_failed"),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&rejected.stdout),
        String::from_utf8_lossy(&rejected.stderr)
    );
}

#[test]
fn public_cli_uses_import_aliases_for_same_named_package_traits() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    let temp = tempfile::tempdir().expect("temporary alias package workspace");
    let (left_identity, left_environment, left_code, left_artifact) =
        export_same_trait_package(temp.path(), &frontend, "left", '1', 20);
    let (right_identity, right_environment, right_code, right_artifact) =
        export_same_trait_package(temp.path(), &frontend, "right", '2', 22);
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "alias-consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "path:alias-consumer".into(),
            checksum_sha256: "3".repeat(64),
        },
        direct_dependencies: vec![
            ResolvedDependencyEdge {
                import_alias: "Left".into(),
                package_id: left_identity.canonical_id(),
            },
            ResolvedDependencyEdge {
                import_alias: "Right".into(),
                package_id: right_identity.canonical_id(),
            },
        ],
        packages: vec![
            ResolvedPackageNode {
                identity: left_identity,
                artifact_sha256: trait_artifact_sha256(&left_artifact).unwrap(),
                dependencies: vec![],
                reexported_packages: vec![],
            },
            ResolvedPackageNode {
                identity: right_identity,
                artifact_sha256: trait_artifact_sha256(&right_artifact).unwrap(),
                dependencies: vec![],
                reexported_packages: vec![],
            },
        ],
    };
    let lock_path = temp.path().join("reml.package-resolution.json");
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write alias lock");
    let source = temp.path().join("consumer.reml");
    std::fs::write(
        &source,
        "module Packages.Consumer\nuse package(Left).Packages.left.Same as LeftTrait\nuse package(Right).Packages.right.Same as RightTrait\nfn main() -> i64 { LeftTrait.run(0) + RightTrait.run(0) }\n",
    )
    .expect("write alias consumer");

    for engine in ["mir", "aot"] {
        let output = run(&[
            "run",
            "--engine",
            engine,
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            left_environment.to_str().unwrap(),
            "--trait-artifact",
            right_environment.to_str().unwrap(),
            "--trait-code-artifact",
            left_code.to_str().unwrap(),
            "--trait-code-artifact",
            right_code.to_str().unwrap(),
            source.to_str().unwrap(),
        ]);
        assert_eq!(
            output.status.code(),
            Some(42),
            "engine={engine} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    std::fs::write(
        &source,
        "module Packages.Consumer\nfn main() -> i64 { Same.run(0) }\n",
    )
    .expect("write ambiguous consumer");
    let rejected = run(&[
        "run",
        "--engine",
        "mir",
        "--trait-lock",
        lock_path.to_str().unwrap(),
        "--trait-artifact",
        left_environment.to_str().unwrap(),
        "--trait-artifact",
        right_environment.to_str().unwrap(),
        "--trait-code-artifact",
        left_code.to_str().unwrap(),
        "--trait-code-artifact",
        right_code.to_str().unwrap(),
        source.to_str().unwrap(),
    ]);
    assert_ne!(rejected.status.code(), Some(0));
    assert_ne!(rejected.status.code(), Some(42));
}

#[test]
fn official_db_resolved_artifact_reaches_aot_without_core_registration() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("official DB package workspace");
    let package_source = temp.path().join("official-db.reml");
    let identity_path = temp.path().join("official-db.identity.json");
    let artifact_path = temp.path().join("official-db.traits.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &package_source,
        "module Official.Db\npub trait DbResource {}\npub trait DbEncode {}\npub trait DbDecode {}\npub trait DbSession {}\npub trait RowDecode {}\n",
    )
    .expect("write official DB package source");
    let identity = PackageIdentity {
        name: "reml-official-db".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:packages/reml-official-db".into(),
        checksum_sha256: "d".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export official DB trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read official DB artifact"),
    )
    .expect("validate official DB artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "DbPackage".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash artifact"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    std::fs::write(
        &consumer,
        r#"module Packages.Consumer
use package(DbPackage).official.db as Db

fn open(url: SecretText, options: ConnectOptions) -> Result<Connection, DbError> {
  Db.connect(url, options)
}

fn close(connection: Connection) -> Result<(), DbError> {
  Db.close(connection)
}

fn prepare<C: DbSession>(connection: &write C, sql: string) -> Result<Statement, DbError> {
  Db.query.prepare(connection, sql)
}

fn execute<C: DbSession>(connection: &write C, statement: Statement, deadline: Option<Deadline>) -> Result<ExecuteResult, DbError> {
  Db.query.execute(connection, statement, deadline)
}

fn query<C: DbSession>(connection: &write C, statement: Statement, options: QueryOptions) -> Result<RowStream, DbError> {
  Db.query.query(connection, statement, options)
}

fn next(rows: &write RowStream) -> Result<Option<Row>, DbError> {
  Db.query.next(rows)
}

fn get(row: Row, column: Column) -> Result<string, DbError> {
  Db.query.get(row, column)
}

fn decode(row: Row) -> Result<string, DbError> {
  Db.query.decode(row)
}

fn register(driver: Driver) -> Result<(), DbError> {
  Db.register_driver(driver)
}

fn release(connection: PooledConnection) -> Result<(), DbError> {
  Db.release(connection)
}

fn begin(connection: &write Connection, options: TransactionOptions) -> Result<Transaction, DbError> {
  Db.transaction.begin(connection, options)
}

fn commit(transaction: Transaction) -> Result<(), DbError> {
  Db.transaction.commit(transaction)
}

fn rollback(transaction: Transaction) -> Result<(), DbError> {
  Db.transaction.rollback(transaction)
}

fn savepoint(transaction: &write Transaction, name: string) -> Result<Savepoint, DbError> {
  Db.transaction.savepoint(transaction, name)
}

fn rollback_to(transaction: &write Transaction, savepoint: Savepoint) -> Result<(), DbError> {
  Db.transaction.rollback_to(transaction, savepoint)
}

fn transact(connection: &write Connection, options: TransactionOptions) -> Result<int, DbError> {
  Db.transaction.with_transaction(connection, options, _transaction => Ok(1))
}

fn migration_validate<T>(old: Schema<T>, next_schema: Schema<T>) -> Result<MigrationPlan<T>, MigrationError> {
  Db.migration.validate_migration(old, next_schema)
}

fn migration_backup<T>(schema: Schema<T>, data: T, backup_path: Path) -> Result<BackupHandle, MigrationError> {
  Db.migration.backup_before_migration(schema, data, backup_path)
}

fn migration_rollback(backup: BackupHandle) -> Result<Json, MigrationError> {
  Db.migration.rollback_migration(backup)
}

fn migration_verify<T>(old_data: T, new_data: T, schema: Schema<T>) -> Result<(), ValidationError> {
  Db.migration.verify_migration(old_data, new_data, schema)
}

fn migration_summary(diff: ChangeSet, format: OutputFormat) -> string {
  Db.migration.render_summary(diff, format)
}

fn migration_table(diff: ChangeSet) -> Table<string, Json> {
  Db.migration.diff_to_table(diff)
}

fn main() -> i64 { 0 }
"#,
    )
    .expect("write consumer");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run official DB AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::write(&consumer, include_str!("fixtures/db-query-arguments.reml"))
        .expect("DB実行引数の対照入力を書き出す");
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--capability",
            "db",
            "--capability",
            "io.async",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("公開LLVM AOTでDBクエリを実行する");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    for resource in ["Transaction", "Savepoint"] {
        std::fs::write(
            &consumer,
            format!(
                "module Packages.Consumer\nuse package(DbPackage).official.db as Db\n\
                 fn close(value: {resource}) -> Result<(), DbError> {{ Db.close(value) }}\n"
            ),
        )
        .expect("write DB close rejection fixture");
        let rejected = run(&[
            "check",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ]);
        let diagnostics = String::from_utf8_lossy(&rejected.stdout);
        assert_eq!(rejected.status.code(), Some(1), "{diagnostics}");
        assert!(diagnostics.contains("DbResource"), "{diagnostics}");
    }
}

#[test]
fn official_encoding_resolved_artifacts_reach_aot_without_core_registration() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("official encoding package workspace");
    let mut artifacts = Vec::new();
    let mut identities = Vec::new();
    for (package_name, module_name, namespace) in [
        (
            "reml-official-archive",
            "Official.Archive",
            "official.archive",
        ),
        ("reml-official-encode", "Official.Encode", "official.encode"),
    ] {
        let source = temp.path().join(format!("{package_name}.reml"));
        let identity_path = temp.path().join(format!("{package_name}.identity.json"));
        let artifact_path = temp.path().join(format!("{package_name}.traits.json"));
        std::fs::write(&source, format!("module {module_name}\n")).expect("write package source");
        let identity = PackageIdentity {
            name: package_name.into(),
            resolved_version: "0.1.0".into(),
            source_identity: format!("fixture:packages/{package_name}"),
            checksum_sha256: "e".repeat(64),
        };
        std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap())
            .expect("write identity");
        let export = Command::new(&frontend)
            .args([
                "--emit-trait-artifact",
                artifact_path.to_str().unwrap(),
                "--package-identity",
                identity_path.to_str().unwrap(),
                source.to_str().unwrap(),
            ])
            .output()
            .expect("export official encoding artifact");
        assert_eq!(
            export.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&export.stderr)
        );
        let artifact = TraitEnvironmentArtifact::from_json(
            &std::fs::read(&artifact_path).expect("read package artifact"),
        )
        .expect("validate package artifact");
        artifacts.push((artifact_path, artifact));
        identities.push((identity, namespace));
    }

    let lock_path = temp.path().join("reml.package-resolution.json");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: identities
            .iter()
            .enumerate()
            .map(|(index, (identity, _))| ResolvedDependencyEdge {
                import_alias: format!("Official{index}"),
                package_id: identity.canonical_id(),
            })
            .collect(),
        packages: identities
            .into_iter()
            .zip(artifacts.iter())
            .map(|((identity, _), (_, artifact))| ResolvedPackageNode {
                identity,
                artifact_sha256: trait_artifact_sha256(artifact).expect("artifact hash"),
                dependencies: Vec::new(),
                reexported_packages: Vec::new(),
            })
            .collect(),
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &consumer,
        r#"module Packages.Consumer
use package(Official0).official.archive as Archive
use package(Official1).official.encode.mime as Mime

fn close(reader: ArchiveReader) -> Result<(), ArchiveError> { Archive.close(reader) }
fn compress<R: Reader, W: Writer>(format: Compression, reader: &write R, writer: &write W, limits: ArchiveLimits) -> Result<CompressionReport, ArchiveError> { Archive.compress(format, reader, writer, limits) }
fn create<W: Writer>(format: ArchiveFormat, writer: &write W, entries: Iter<ArchiveEntry>, options: CreateOptions) -> Result<(), ArchiveError> { Archive.create(format, writer, entries, options) }
fn decompress<R: Reader, W: Writer>(format: Compression, reader: &write R, writer: &write W, limits: ArchiveLimits) -> Result<CompressionReport, ArchiveError> { Archive.decompress(format, reader, writer, limits) }
fn entries(reader: &write ArchiveReader) -> Iter<Result<ArchiveEntryInfo, ArchiveError>> { Archive.entries(reader) }
fn extract(reader: &write ArchiveReader, destination: Path, policy: ExtractPolicy) -> Result<ExtractReport, ArchiveError> { Archive.extract(reader, destination, policy) }
fn open<R: Reader>(format: ArchiveFormat, reader: R, limits: ArchiveLimits) -> Result<ArchiveReader, ArchiveError> { Archive.open(format, reader, limits) }
fn finish<W: Writer>(writer: MultipartWriter, output: &write W) -> Result<(), MimeError> { Mime.finish(writer, output) }

fn main() -> i64 { 0 }
"#,
    )
    .expect("write consumer");

    let mut command = Command::new(env!("CARGO_BIN_EXE_reml"));
    command.args([
        "run",
        "--engine",
        "aot",
        "--trait-lock",
        lock_path.to_str().unwrap(),
    ]);
    for (artifact_path, _) in &artifacts {
        command.args(["--trait-artifact", artifact_path.to_str().unwrap()]);
    }
    let output = command
        .arg(consumer.to_str().unwrap())
        .output()
        .expect("run official encoding AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let mut wasm = Command::new(env!("CARGO_BIN_EXE_reml"));
    wasm.args([
        "run",
        "--engine",
        "aot",
        "--target",
        "wasm32-wasip2",
        "--entry",
        "reactor",
        "--trait-lock",
        lock_path.to_str().unwrap(),
    ]);
    for (artifact_path, _) in &artifacts {
        wasm.args(["--trait-artifact", artifact_path.to_str().unwrap()]);
    }
    let wasm = wasm
        .arg(consumer.to_str().unwrap())
        .output()
        .expect("reject official encoding Wasm consumer");
    assert_ne!(wasm.status.code(), Some(0));
    let wasm_stderr = String::from_utf8_lossy(&wasm.stderr);
    assert!(
        wasm_stderr.contains("target.wasm.native_ffi_unsupported")
            || wasm_stderr.contains("execution.wasm.frontend_failed"),
        "stderr={wasm_stderr}"
    );
}

#[test]
fn profile_host_resolved_artifact_reaches_aot_without_core_registration() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("profile host workspace");
    let package_source = temp.path().join("profile-host.reml");
    let identity_path = temp.path().join("profile-host.identity.json");
    let artifact_path = temp.path().join("profile-host.traits.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &package_source,
        "module Profile.Host\npub trait HostMessage {}\nimpl HostMessage for int {}\n",
    )
    .expect("write profile host source");
    let identity = PackageIdentity {
        name: "reml-profile-host".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-host".into(),
        checksum_sha256: "e".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export profile host trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read profile host artifact"),
    )
    .expect("validate profile host artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "HostProfile".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash artifact"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    std::fs::write(
        &consumer,
        r#"module Profiles.Consumer
use package(HostProfile).profile.host as HostProfile

fn manifest() -> CapabilityManifest { HostProfile.capability.manifest() }
fn require_capability(manifest: CapabilityManifest, id: CapabilityId, limits: ResourceLimitSet) -> CapabilityManifest { HostProfile.capability.require(manifest, id, limits) }
fn instantiate(manifest: CapabilityManifest) -> Result<Host, HostError> { HostProfile.capability.instantiate(manifest) }
fn query(host: Host, id: CapabilityId) -> CapabilityStatus { HostProfile.capability.query(host, id) }
fn request(host: &write Host, id: CapabilityId) -> Result<CapabilityGrant, HostError> { HostProfile.capability.request(host, id) }
fn revoke(host: &write Host, grant: CapabilityGrant) -> Result<(), HostError> { HostProfile.capability.revoke(host, grant) }
fn shutdown(host: Host) -> Result<(), HostError> { HostProfile.capability.shutdown(host) }
fn create_loop(options: EventLoopOptions) -> EventLoop { HostProfile.event.create_loop(options) }
fn post(event_loop: &write EventLoop, message: int) -> Result<(), HostError> { HostProfile.event.post(event_loop, message) }
fn receive(event_loop: &write EventLoop, cancellation: Cancellation) -> Result<int, HostError> { HostProfile.event.receive(event_loop, cancellation) }
fn suspend(event_loop: &write EventLoop) -> Result<SuspendToken, HostError> { HostProfile.event.suspend(event_loop) }
fn resume(event_loop: &write EventLoop, token: SuspendToken) -> Result<(), HostError> { HostProfile.event.resume(event_loop, token) }
fn terminate(event_loop: EventLoop, deadline: Deadline) -> Result<(), HostError> { HostProfile.event.terminate(event_loop, deadline) }
fn main() -> i64 {
  let manifest = HostProfile.capability.manifest()
  let _host = HostProfile.capability.instantiate(manifest)
  0
}
"#,
    )
    .expect("write consumer");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run profile host AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn profile_platform_resolved_artifact_reaches_darwin_aot_without_core_registration() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("profile platform workspace");
    let package_source = temp.path().join("profile-platform.reml");
    let identity_path = temp.path().join("profile-platform.identity.json");
    let artifact_path = temp.path().join("profile-platform.traits.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &package_source,
        "module Profile.Platform\npub trait PlatformHandle {}\npub trait PortableAdapter<T> {}\nimpl PlatformHandle for int {}\nimpl PortableAdapter<int> for int {}\n",
    )
    .expect("write profile platform source");
    let identity = PackageIdentity {
        name: "reml-profile-platform".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-platform".into(),
        checksum_sha256: "27c037653196ae8d337734f85086ec272f9257b1c82174a8b96d0dda1febe4c5".into(),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export profile platform trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read profile platform artifact"),
    )
    .expect("validate profile platform artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "PlatformProfile".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash artifact"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    std::fs::write(
        &consumer,
        r#"module Profiles.PlatformConsumer
use package(PlatformProfile).std.platform as Platform

fn capability(id: CapabilityId) -> CapabilityStatus { Platform.capability(id) }
fn require_capability(id: CapabilityId) -> Result<CapabilityInfo, AvailabilityError> { Platform.require(id) }
fn main() -> i64 { 0 }
"#,
    )
    .expect("write consumer");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run profile platform AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn profile_net_resolved_artifact_reaches_darwin_aot_without_core_registration() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("profile net workspace");
    let package_source = temp.path().join("profile-net.reml");
    let identity_path = temp.path().join("profile-net.identity.json");
    let artifact_path = temp.path().join("profile-net.traits.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &package_source,
        "module Profile.Net\npub trait SocketResource {}\n",
    )
    .expect("write profile net source");
    let identity = PackageIdentity {
        name: "reml-profile-net".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-net".into(),
        checksum_sha256: "9".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export profile net trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read profile net artifact"),
    )
    .expect("validate profile net artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "NetProfile".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash artifact"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    std::fs::write(
        &consumer,
        r#"module Profiles.NetConsumer
use package(NetProfile).profile.net as Net

fn profile_local_bind(name: LocalSocketName) -> Result<LocalListener, NetError> { Net.local.bind(name) }
fn profile_local_connect(name: LocalSocketName, deadline: Option<Deadline>) -> Result<LocalStream, NetError> { Net.local.connect(name, deadline) }
fn profile_tcp_accept(listener: &write TcpListener, cancellation: Cancellation) -> Result<(TcpStream, SocketAddress), NetError> { Net.tcp.accept(listener, cancellation) }
fn profile_tcp_bind(address: SocketAddress, options: ListenOptions) -> Result<TcpListener, NetError> { Net.tcp.bind(address, options) }
fn profile_tcp_close(stream: &TcpStream) -> Result<(), NetError> { Net.tcp.close(stream) }
fn profile_tcp_connect(address: SocketAddress, options: ConnectOptions) -> Result<TcpStream, NetError> { Net.tcp.connect(address, options) }
fn profile_tcp_read(stream: &write TcpStream, max_bytes: uint, cancellation: Cancellation) -> Result<bytes, NetError> { Net.tcp.read(stream, max_bytes, cancellation) }
fn profile_tcp_shutdown(stream: &write TcpStream, direction: ShutdownDirection) -> Result<(), NetError> { Net.tcp.shutdown(stream, direction) }
fn profile_tcp_write(stream: &write TcpStream, bytes: bytes, cancellation: Cancellation) -> Result<uint, NetError> { Net.tcp.write(stream, bytes, cancellation) }
fn profile_udp_bind(address: SocketAddress, options: UdpOptions) -> Result<UdpSocket, NetError> { Net.udp.bind(address, options) }
fn profile_udp_close(socket: &UdpSocket) -> Result<(), NetError> { Net.udp.close(socket) }
fn profile_udp_receive(socket: &write UdpSocket, limit: uint, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<Datagram, NetError> { Net.udp.receive_from(socket, limit, deadline, cancellation) }
fn profile_udp_send(socket: &write UdpSocket, bytes: bytes, peer: SocketAddress, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<uint, NetError> { Net.udp.send_to(socket, bytes, peer, deadline, cancellation) }

fn main() -> i64 {
  let name = LocalSocketName { value: "/tmp/reml-profile-net-aot.sock" }
  let _result = Net.local.bind(name)
  0
}
"#,
    )
    .expect("write consumer");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run profile net AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn profile_service_resolved_artifact_reaches_darwin_aot_without_core_registration() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("profile service workspace");
    let package_source = temp.path().join("profile-service.reml");
    let identity_path = temp.path().join("profile-service.identity.json");
    let artifact_path = temp.path().join("profile-service.traits.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &package_source,
        "module Profile.Service\npub trait ServiceProviderMarker {}\n",
    )
    .expect("write profile service source");
    let identity = PackageIdentity {
        name: "reml-profile-service".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-service".into(),
        checksum_sha256: "8".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export profile service trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read profile service artifact"),
    )
    .expect("validate profile service artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "ServiceProfile".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash artifact"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    std::fs::write(
        &consumer,
        r#"module Profiles.ServiceConsumer
use package(ServiceProfile).profile.service.http as Http
use package(ServiceProfile).profile.service.lifecycle as Lifecycle
use package(ServiceProfile).profile.service.supervisor as SupervisorApi

fn profile_close(server: Server) -> Result<(), ServiceError> { Http.close(server) }
fn profile_json(status: ResponseStatus, value: Json) -> Result<Response, ServiceError> { Http.json(status, value) }
fn profile_listen(address: SocketAddress, options: ServerOptions) -> Result<Server, ServiceError> { Http.listen(address, options) }
fn profile_read_body(request: &write Request, limit: uint) -> Result<bytes, ServiceError> { Http.read_body(request, limit) }
fn profile_route(router: Router, method: HttpMethod, pattern: string, callback: (Request) -> Result<Response, ServiceError>) -> Result<Router, ServiceError> { Http.route(router, method, pattern, callback) }
fn profile_router() -> Router { Http.router() }
fn profile_serve(server: Server, router: Router, shutdown: Shutdown) -> Result<ServeReport, ServiceError> { Http.serve(server, router, shutdown) }
fn profile_text(status: ResponseStatus, value: string) -> Response { Http.text(status, value) }
fn profile_controller(options: ShutdownOptions) -> Result<ShutdownController, LifecycleError> { Lifecycle.controller(options) }
fn profile_mark_ready(controller: &write ShutdownController) -> Result<(), LifecycleError> { Lifecycle.mark_ready(controller) }
fn profile_readiness(controller: ShutdownController) -> Readiness { Lifecycle.readiness(controller) }
fn profile_request_shutdown(controller: &write ShutdownController, reason: ShutdownReason) -> Result<(), LifecycleError> { Lifecycle.request_shutdown(controller, reason) }
fn profile_begin_drain(controller: &write ShutdownController, deadline: Deadline) -> Result<(), LifecycleError> { Lifecycle.begin_drain(controller, deadline) }
fn profile_await_stopped(controller: ShutdownController) -> Result<ShutdownReport, LifecycleError> { Lifecycle.await_stopped(controller) }
fn profile_child(name: string, start: () -> Result<Worker, WorkerError>) -> Result<ChildSpec, LifecycleError> { SupervisorApi.child(name, start) }
fn profile_events(supervisor: Supervisor) -> AsyncStream<SupervisorEvent> { SupervisorApi.events(supervisor) }
fn profile_restart(child: ChildSpec, strategy: RestartStrategy) -> ChildSpec { SupervisorApi.restart(child, strategy) }
fn profile_supervisor(options: SupervisorOptions) -> Result<Supervisor, SupervisorError> { SupervisorApi.supervisor(options) }
fn profile_start_child(supervisor: &write Supervisor, child: ChildSpec) -> Result<ChildId, SupervisorError> { SupervisorApi.start_child(supervisor, child) }
fn profile_status(supervisor: Supervisor, child: ChildId) -> Result<ChildStatus, SupervisorError> { SupervisorApi.status(supervisor, child) }
fn profile_stop_child(supervisor: &write Supervisor, child: ChildId, deadline: Deadline) -> Result<(), SupervisorError> { SupervisorApi.stop_child(supervisor, child, deadline) }
fn profile_supervisor_shutdown(supervisor: Supervisor, deadline: Deadline) -> Result<SupervisorReport, SupervisorError> { SupervisorApi.shutdown(supervisor, deadline) }

fn main() -> i64 {
  let _router = Http.router()
  let _response = Http.text(ResponseStatus.Ok, "ok")
  let options = { max_children: 1 as uint, event_capacity: 2 as uint, restart_limit: 0 as uint, max_backoff_ms: 1 as uint }
  match SupervisorApi.supervisor(options) with
  | Err(_) -> 1
  | Ok(supervisor) -> {
    let stream = SupervisorApi.events(supervisor)
    match std.concurrency.stream.request(stream, 2, 2) with
    | Err(_) -> 2
    | Ok(batch) -> if std.concurrency.stream.stream_batch.completed(batch) then 0 else 3
  }
}
"#,
    )
    .expect("write consumer");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run profile service AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn profile_web_resolved_artifact_links_all_wrappers_and_runs_clone() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    assert!(
        frontend.is_file(),
        "missing frontend: {}",
        frontend.display()
    );

    let temp = tempfile::tempdir().expect("profile web workspace");
    let package_source = temp.path().join("profile-web.reml");
    let identity_path = temp.path().join("profile-web.identity.json");
    let artifact_path = temp.path().join("profile-web.traits.json");
    let lock_path = temp.path().join("reml.package-resolution.json");
    let consumer = temp.path().join("consumer.reml");
    std::fs::write(
        &package_source,
        "module Profile.Web\npub trait StructuredClone {}\nimpl StructuredClone for int {}\n",
    )
    .expect("write profile web source");
    let identity = PackageIdentity {
        name: "reml-profile-web".into(),
        resolved_version: "0.1.0".into(),
        source_identity: "fixture:runtime-profiles/reml-profile-web".into(),
        checksum_sha256: "e".repeat(64),
    };
    std::fs::write(&identity_path, serde_json::to_vec(&identity).unwrap()).expect("write identity");
    let export = Command::new(&frontend)
        .args([
            "--emit-trait-artifact",
            artifact_path.to_str().unwrap(),
            "--package-identity",
            identity_path.to_str().unwrap(),
            package_source.to_str().unwrap(),
        ])
        .output()
        .expect("export profile web trait artifact");
    assert_eq!(
        export.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&export.stdout),
        String::from_utf8_lossy(&export.stderr)
    );
    let artifact = TraitEnvironmentArtifact::from_json(
        &std::fs::read(&artifact_path).expect("read profile web artifact"),
    )
    .expect("validate profile web artifact");
    let lock = PackageResolutionLock {
        schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
        root: PackageIdentity {
            name: "consumer".into(),
            resolved_version: "1.0.0".into(),
            source_identity: "fixture:consumer".into(),
            checksum_sha256: "c".repeat(64),
        },
        direct_dependencies: vec![ResolvedDependencyEdge {
            import_alias: "WebProfile".into(),
            package_id: identity.canonical_id(),
        }],
        packages: vec![ResolvedPackageNode {
            identity,
            artifact_sha256: trait_artifact_sha256(&artifact).expect("hash artifact"),
            dependencies: Vec::new(),
            reexported_packages: Vec::new(),
        }],
    };
    std::fs::write(&lock_path, serde_json::to_vec(&lock).unwrap()).expect("write lock");
    std::fs::write(
        &consumer,
        r#"module Profiles.WebConsumer
use package(WebProfile).profile.web as Web

fn abort(controller: AbortController, reason: string) -> () { Web.abort(controller, reason) }
fn body_stream(response: WebResponse) -> AsyncStream<bytes> { Web.body_stream(response) }
fn clone_value(value: int, limits: CloneLimits) -> Result<int, WebError> { Web.clone(value, limits) }
fn fetch(request: WebRequest, options: FetchOptions) -> Result<WebResponse, WebError> { Web.fetch(request, options) }
fn load(storage: WebStorage, key: string) -> Result<Option<int>, WebError> { Web.load(storage, key) }
fn parse_url(text: string, base: Option<Url>) -> Result<Url, UrlError> { Web.parse_url(text, base) }
fn storage(namespace: string) -> Result<WebStorage, WebError> { Web.storage(namespace) }
fn store(storage: WebStorage, key: string, value: int) -> Result<(), WebError> { Web.store(storage, key, value) }
fn main() -> i64 {
  let limits: CloneLimits = { max_depth: 4, max_bytes: 64, max_items: 8 }
  match Web.clone(42, limits) with
  | Ok(_) -> match Web.parse_url("https://example.com/a", None) with
    | Ok(_) -> match Web.storage("aot") with
      | Ok(storage) -> match Web.store(storage, "answer", 42) with
        | Ok(_) -> match Web.load(storage, "answer") with
          | Ok(Some(_)) -> 0
          | Ok(None) -> 3
          | Err(_) -> 4
        | Err(_) -> 5
      | Err(_) -> 6
    | Err(_) -> 7
  | Err(_) -> 1
}
"#,
    )
    .expect("write consumer");

    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args([
            "run",
            "--engine",
            "aot",
            "--trait-lock",
            lock_path.to_str().unwrap(),
            "--trait-artifact",
            artifact_path.to_str().unwrap(),
            consumer.to_str().unwrap(),
        ])
        .output()
        .expect("run profile web AOT consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
