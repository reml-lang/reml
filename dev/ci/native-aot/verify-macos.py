"""macOS、GNU 系 Linux、Windows の公開 CLI で代替ネイティブ AOT を検証する。"""

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path.cwd()
REML = Path(os.environ.get("REML_TEST_CLI", ROOT / "tools/reml/target/debug/reml")).absolute()
if work_directory := os.environ.get("REML_VERIFY_WORK_DIR"):
    WORK = Path(work_directory).resolve()
    WORK.mkdir(parents=True)
else:
    WORK = Path(tempfile.mkdtemp(prefix="reml-native-aot-verify-"))
BACKENDS = {
    "llvm": ["frontend", "backend", "llvm_object", "link"],
    "qbe": ["frontend", "backend", "qbe", "assemble", "link"],
    "cranelift": ["frontend", "backend", "link"],
}
LINKERS = ("default", "lld", "mold")
HOST = (platform.system(), platform.machine())
WINDOWS = HOST[0] == "Windows"
COMMAND_TIMEOUT = int(os.environ.get("REML_VERIFY_TIMEOUT_SECONDS", "120"))
LINUX_MATRIX_JOBS = int(os.environ.get("REML_VERIFY_JOBS", "1"))


def source(name, text):
    path = WORK / f"{name}.reml"
    path.write_text(text)
    return path


def invoke(label, args, expected, env=None):
    result = subprocess.run(args, capture_output=True, env=env, timeout=COMMAND_TIMEOUT)
    (WORK / f"{label}.stdout").write_bytes(result.stdout)
    (WORK / f"{label}.stderr").write_bytes(result.stderr)
    if result.returncode != expected:
        raise RuntimeError(f"{label} 期待 {expected} 実際 {result.returncode}\n{result.stderr.decode(errors='replace')}")
    return result


def cli(label, command, options, path, expected, env=None):
    outcome = WORK / f"{label}.json"
    result = invoke(label, [REML, command, *options, "--outcome", outcome, path], expected, env)
    return result, json.loads(outcome.read_text())


def require_stages(outcome, expected):
    stages = [event["stage"] for event in outcome["audit"] if event["event"] == "execution.stage_completed"]
    assert stages[:len(expected)] == expected, outcome
    assert "link" not in stages[len(expected):], outcome


def audit_selection(outcome, backend, linker):
    assert any(event.get("event") == "execution.native_aot_toolchain"
               and event.get("backend") == backend and event.get("linker") == linker
               for event in outcome["audit"]), outcome


def verify_float64():
    loop = source("float64-loop", """
fn compute(rounds: Float64, seed: Float64) -> Float64 {
  var remaining: Float64 = rounds
  var value: Float64 = seed
  while remaining > 0.0 {
    value := value * 1.75 + 0.3125
    if value >= 256.0 { value := value - 256.0 } else { () }
    remaining := remaining - 1.0
  }
  value
}

fn main() -> Int64 {
  compute(30000000.0, 17.0) as Int64
}
""")
    compare = source("float64-compare", """
fn divide(n: Float64, d: Float64) -> Float64 { n / d }
fn compare(nan: Float64, inf: Float64, neg_zero: Float64) -> Int64 {
  if nan == nan { 1 }
  else if nan < inf { 2 }
  else if nan >= inf { 3 }
  else if nan != nan {
    if nan as Bool {
      if neg_zero == 0.0 {
        if neg_zero as Bool { 4 }
        else if divide(1.0, neg_zero) < 0.0 {
          if divide(1.0, -neg_zero) > 0.0 { 42 } else { 5 }
        }
        else { 9 }
      }
      else { 6 }
    }
    else { 7 }
  }
  else { 8 }
}

fn main() -> Int64 {
  compare(divide(0.0, 0.0), divide(1.0, 0.0), -0.0)
}
""")
    casts = source("float64-casts", """
fn from_int(x: Int64) -> Float64 { x as Float64 }
fn from_bool(x: Bool) -> Float64 { x as Float64 }
fn to_int(x: Float64) -> Int64 { x as Int64 }

fn main() -> Int64 {
  if from_int(9007199254740993) == 9007199254740992.0 {
    if to_int(-3.75) == -3 {
      if to_int(-9223372036854775808.0) == (-9223372036854775807 - 1) {
        to_int(if true { from_bool(true) + 41.0 } else { from_bool(false) })
      }
      else { 3 }
    }
    else { 2 }
  }
  else { 1 }
}
""")
    # C 言語の f64 と同じ丸めで、ソースから独立に結果を計算する。
    value = 17.0
    for _ in range(30_000_000):
        value = value * 1.75 + 0.3125
        if value >= 256.0:
            value -= 256.0
    outcomes = ((loop, int(value), None), (compare, 42, None), (casts, 42, None))
    failures = []
    for name, operand in (("nan", "divide(0.0, 0.0)"), ("inf", "divide(1.0, 0.0)"),
                          ("upper", "9223372036854775808.0"),
                          ("lower", "-9223372036854777856.0")):
        path = source(f"float64-{name}", """
fn divide(n: Float64, d: Float64) -> Float64 { n / d }
fn to_int(x: Float64) -> Int64 { x as Int64 }
""" + f"fn main() -> Int64 {{ to_int({operand}) }}\n")
        failures.append((path, 1, "E7102"))

    verify_float_cases((*outcomes, *failures))


def verify_float32():
    rounding = source("float32-rounding", """
fn rounded_add(x: Float32, one: Float32) -> Float32 { (x + one) - x }
fn from_int(x: Int64) -> Float32 { x as Float32 }
fn narrow(x: Float64) -> Float32 { x as Float32 }
fn main() -> Int64 {
  let result = rounded_add(from_int(16777216), from_int(1))
  if (result as Float64) != 0.0 { 1 }
  else if (narrow(16777217.0) as Int64) != 16777216 { 2 }
  else if (from_int(18014399583223809) as Int64) == 18014400656965632 { 42 }
  else { 3 }
}
""")
    arithmetic = source("float32-loop", """
fn calculate(start: Float32, step: Float32, count: Int64) -> Float32 {
  var x: Float32 = start
  var n: Int64 = count
  while n > 0 {
    x := ((x + step) * step) / (step * step)
    n := n - 1
  }
  x
}
fn main() -> Int64 {
  let z = -(false as Float32)
  if z as Bool { 1 }
  else if ((true as Float32) / z) < (0.0 as Float32) {
    let x = calculate(82 as Float32, 2 as Float32, 1)
    let wide = x as Float64
    wide as Int64
  }
  else { 2 }
}
""")
    nan = source("float32-nan", """
fn divide(x: Float32, y: Float32) -> Float32 { x / y }
fn main() -> Int64 {
  let nan = divide(0 as Float32, 0 as Float32)
  if nan != nan { nan as Int64 } else { 2 }
}
""")
    verify_float_cases(((rounding, 42, None), (arithmetic, 42, None), (nan, 1, "E7102")))


def verify_float_cases(cases):
    for path, expected, diagnostic in cases:
        for backend, stages in BACKENDS.items():
            result, outcome = cli(f"{path.stem}-{backend}", "run",
                                  ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                                  path, expected)
            require_stages(outcome, stages)
            assert not result.stdout and outcome["termination"] == "exited", outcome
            if diagnostic is None:
                assert not result.stderr, outcome
            else:
                assert diagnostic.encode() in result.stderr, outcome
        print(f"{path.stem} 3経路が一致（終了 {expected}）", flush=True)


def verify_fixed_integers():
    cases = []
    for ty in ("Int8", "Int16", "Int32", "UInt8", "UInt16", "UInt32", "UInt64"):
        path = source(ty.lower(), f"""
fn two() -> {ty} {{ 2 as {ty} }}
fn calculate(a: {ty}, b: {ty}) -> {ty} {{
  var value: {ty} = a + b
  value := value * b
  value - b
}}
fn main() -> Int64 {{
  let answer = calculate(20 as {ty}, two())
  if answer >= (42 as {ty}) {{
    if answer / two() == (21 as {ty}) {{
      if answer % (5 as {ty}) != (3 as {ty}) {{ answer as Int64 }} else {{ 3 }}
    }} else {{ 2 }}
  }} else {{ 1 }}
}}
""")
        cases.append((path, 42, None))
    high = source("uint64-high-bit", """
fn divide(a: UInt64, b: UInt64) -> UInt64 { a / b }
fn main() -> Int64 {
  let max_signed = 9223372036854775807 as UInt64
  let high = (1 as UInt64) + max_signed
  let max_value = high + max_signed
  let identity = (max_value * (1 as UInt64)) as UInt64
  let nearest = (high + (549755813889 as UInt64)) as Float32
  if high > max_signed {
    if divide(max_value, high) != (1 as UInt64) { 2 }
    else if max_value % high != max_signed { 3 }
    else if (high as Float64) != 9223372036854775808.0 { 4 }
    else if (9223372036854775808.0 as UInt64) != high { 5 }
    else if (nearest as Float64) != 9223373136366403584.0 { 6 }
    else if identity != max_value { 8 }
    else if max_value as Bool { 42 }
    else { 7 }
  } else { 1 }
}
""")
    signed = source("signed-division", """
fn calculate(x: Int8, y: Int8) -> Int64 {
  if x < (0 as Int8) {
    if x / y == (-2 as Int8) {
      if x % y == (-1 as Int8) { 42 } else { 3 }
    } else { 2 }
  } else { 1 }
}
fn main() -> Int64 { calculate(-7 as Int8, 3 as Int8) }
""")
    conversions = source("width-conversions", """
fn main() -> Int64 {
  let narrow = (-1.75 as Float32) as Int16
  let wide = 4294967295 as UInt32
  if narrow == (-1 as Int16) {
    if (wide as Int64) == 4294967295 {
      if (true as Int32) == (1 as Int32) {
        if ((0 as UInt8) as Bool) { 4 } else { 42 }
      } else { 3 }
    } else { 2 }
  } else { 1 }
}
""")
    cases.extend((path, 42, None) for path in (high, signed, conversions))
    failures = (
        ("int8-add-overflow", "Int8", "127", "+", "1"),
        ("int16-sub-overflow", "Int16", "-32768", "-", "1"),
        ("int32-mul-overflow", "Int32", "1073741824", "*", "2"),
        ("signed-div-overflow", "Int8", "-128", "/", "-1"),
        ("uint8-add-overflow", "UInt8", "255", "+", "1"),
        ("uint16-mul-overflow", "UInt16", "32768", "*", "2"),
        ("uint32-sub-overflow", "UInt32", "0", "-", "1"),
        ("uint64-div-zero", "UInt64", "1", "/", "0"),
        ("int16-rem-zero", "Int16", "1", "%", "0"),
    )
    for name, ty, left, operator, right in failures:
        path = source(name, f"""
fn compute(a: {ty}, b: {ty}) -> {ty} {{ a {operator} b }}
fn main() -> Int64 {{ compute({left} as {ty}, {right} as {ty}) as Int64 }}
""")
        diagnostic = "division by zero" if right == "0" else "integer overflow"
        cases.append((path, 1, diagnostic))
    cases.append((source("uint64-add-overflow", """
fn main() -> Int64 {
  let first = 9223372036854775807 as UInt64
  let max_value = first + first + (1 as UInt64)
  let overflow = max_value + (1 as UInt64)
  overflow as Int64
}
"""), 1, "integer overflow"))
    for name, expression, diag in (
        ("cast-unsigned-to-signed", "((1 as UInt64) + (9223372036854775807 as UInt64)) as Int64", "E7101"),
        ("cast-negative-to-unsigned", "(-1 as UInt64) as Int64", "E7101"),
        ("cast-narrow", "(256 as UInt8) as Int64", "E7101"),
        ("cast-unsigned-float-upper", "(18446744073709551616.0 as UInt64) as Int64", "E7102"),
        ("cast-unsigned-float-negative", "(-1.5 as UInt32) as Int64", "E7102"),
    ):
        path = source(name, f"fn main() -> Int64 {{ {expression} }}\n")
        cases.append((path, 1, diag))

    for path, expected, diagnostic in cases:
        for backend, stages in BACKENDS.items():
            result, outcome = cli(f"{path.stem}-{backend}", "run",
                                  ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                                  path, expected)
            require_stages(outcome, stages)
            assert not result.stdout, outcome
            assert outcome["termination"] == "exited", outcome
            if diagnostic:
                assert f"Message: {diagnostic}".encode() in result.stderr, outcome
                assert any(d["code"] == "execution.program.panic" for d in outcome["diagnostics"]), outcome
            else:
                assert not result.stderr, outcome
        print(f"{path.stem} {len(BACKENDS)}経路が一致（終了 {expected}）", flush=True)


def verify_integer_literals():
    bounds = source("integer-literal-bounds", """
fn maximum() -> UInt64 { 18446744073709551615 }
fn minimum() -> Int64 { -9223372036854775808 }
fn narrow(flag: Bool) -> Int8 {
  if flag { -128 } else { 127 }
}
fn main() -> Int64 {
  if maximum() == 0xffff_ffff_ffff_ffff {
    if minimum() == -0x8000_0000_0000_0000 {
      if narrow(true) == -128 {
        if narrow(false) == 127 { 42 } else { 4 }
      } else { 3 }
    } else { 2 }
  } else { 1 }
}
""")
    contexts = source("integer-literal-contexts", """
fn add(a: Int8, b: Int8 = 2) -> Int8 { a + b }
fn echo(x: UInt64) -> UInt64 { x }
fn main() -> Int64 {
  let annotated: Int8 = { 38 + 2 }
  var digit: UInt8 = 0
  digit := 255
  let answer = add(annotated)
  let high = echo(0x8000_0000_0000_0000)
  if digit == 255 {
    if high > 9223372036854775807 {
      if add(40, 2) == answer { answer as Int64 } else { 3 }
    } else { 2 }
  } else { 1 }
}
""")
    for path in (bounds, contexts):
        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{path.stem}-{backend}-{linker}"
                result, outcome = cli(label, "run", ["--engine", "aot", "--backend", backend,
                                                       "--linker", linker], path, 42)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, linker)
                assert outcome["termination"] == "exited" and not (result.stdout or result.stderr)
        print(f"{path.stem} {len(BACKENDS) * 2}構成が一致（終了 42）", flush=True)

    invalid_bodies = (
        ("literal-default-positive-overflow", "let _ = 9223372036854775808\n  42",
         "language.literal.integer_out_of_range"),
        ("literal-default-negative-overflow", "let _ = -9223372036854775809\n  42",
         "language.literal.integer_out_of_range"),
        ("literal-context-overflow", "let _ : Int8 = 128\n  42",
         "language.literal.integer_out_of_range"),
        ("literal-context-negative-unsigned", "let _ : UInt8 = -1\n  42",
         "language.literal.integer_out_of_range"),
        ("literal-embedded-overflow", "let _ = [9223372036854775808]\n  42",
         "language.literal.integer_out_of_range"),
        ("literal-already-typed", "let value: Int = 42\n  let _ : Int8 = value\n  42",
         "type.mismatch"),
        ("literal-parser-overflow", "let _ = 18446744073709551616\n  42",
         "parser.syntax.expected_tokens"),
    )
    invalid_sources = [(source(name, f"fn main() -> Int64 {{\n  {body}\n}}\n"), diagnostic)
                       for name, body, diagnostic in invalid_bodies]
    invalid_sources.append((source("literal-discarded-module", """
let _ = 9223372036854775808
fn main() -> Int64 { 42 }
"""), "language.literal.integer_out_of_range"))
    for path, diagnostic in invalid_sources:
        for backend in BACKENDS:
            result, outcome = cli(f"{path.stem}-{backend}", "run",
                                  ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                                  path, 1)
            require_stages(outcome, [])
            assert diagnostic.encode() in result.stderr, outcome
            assert outcome["termination"] == "rejected", outcome
            assert all(event.get("stage", "frontend") == "frontend" for event in outcome["audit"])
        print(f"{path.stem} {len(BACKENDS)}経路で frontend 拒否", flush=True)


def verify_strings():
    copy = source("string-copy", """
fn combine(left: Str, right: Str) -> Str { left + right }
fn main() -> Int64 {
  let result = combine("Reml ", "文字列")
  let copy = result
  std.io.println(copy)
  if result == "Reml 文字列" { 42 } else { 1 }
}
""")
    lifecycle = source("string-lifecycle", """
fn forward(value: Str) -> Str { value }
fn choose(flag: Bool, value: Str) -> Str {
  if flag {
    let local = value + ""
    local
  } else {
    let local = "" + value
    local
  }
}
fn main() -> Int64 {
  var value: Str = "初" + "期"
  let snapshot = value
  var count: Int64 = 0
  while count < 20 {
    let value = choose(count == 0, forward("毎" + "回"))
    let _ = "unused" + value
    count := count + 1
  }
  value := value
  value := choose(false, "差" + "分")
  std.io.println(value)
  std.io.println("" + snapshot)
  if value != snapshot { 42 } else { 1 }
}
""")
    mixed = source("string-arguments", """
fn choose(a: Int64, b: Int64, c: Int64, d: Int64, e: Int64, f: Int64,
          g: Int64, text: Str, flag: Bool, suffix: Str) -> Str {
  if flag {
    if a + b + c + d + e + f + g == 28 { text + suffix } else { "integer" }
  } else { "flag" }
}
fn main() -> Int64 {
  let combined = choose(1, 2, 3, 4, 5, 6, 7, "長", true, "さ")
  let empty = "" + ""
  std.io.println(empty)
  std.io.println(combined)
  if combined == "長さ" {
    if empty == "" { 42 } else { 2 }
  } else { 1 }
}
""")
    for path, stdout in ((copy, "Reml 文字列\n"), (lifecycle, "差分\n初期\n"), (mixed, "\n長さ\n")):
        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{path.stem}-{backend}-{linker}"
                options = ["--backend", backend, "--linker", linker]
                if path == lifecycle:
                    # 同じソースで公開 build の成果物も残す。
                    artifact = WORK / f"artifact-{label}"
                    _, built = cli(label, "build", [*options, "--keep-artifacts", artifact], path, 0)
                    require_stages(built, stages)
                    audit_selection(built, backend, linker)
                    result = invoke(f"{label}-program", [artifact / "program"], 42)
                else:
                    result, outcome = cli(label, "run", ["--engine", "aot", *options], path, 42)
                    require_stages(outcome, stages)
                    audit_selection(outcome, backend, linker)
                    assert outcome["termination"] == "exited", outcome
                assert result.stdout == stdout.encode() and not result.stderr, label
        print(f"{path.stem} {len(BACKENDS) * 2}構成が一致（終了 42）", flush=True)
    verify_owners("string-lifecycle", "差分\n初期\n", 42, "文字列")


def verify_owners(case, expected_stdout, allocations, owner_label, *, backends=BACKENDS, exit_code=42):
    runtime = ROOT / "runtime"
    sdk = os.environ.get("SDKROOT") or subprocess.check_output(
        ["xcrun", "--show-sdk-path"], text=True).strip()
    linker = os.environ.get("REML_LD64_LLD") or shutil.which("ld64.lld")
    common = ["clang", "-mmacosx-version-min=15.0", "-isysroot", sdk]
    allocator = WORK / f"{case}-mem-alloc-debug.o"
    invoke(f"{case}-debug-allocator", [*common, "-O2", "-DDEBUG", "-c",
                              runtime / "native/src/mem_alloc.c", "-o", allocator], 0)
    archives = [
        os.environ.get("REML_RUST_RUNTIME_PATH") or runtime / "target/debug/libreml_runtime.a",
        os.environ.get("REML_RUNTIME_PATH") or runtime / "native/build/libreml_runtime.a",
    ]
    pcre = os.environ.get("PCRE2_PREFIX")
    checks = {}
    for backend in backends:
        expected = allocations[backend] if isinstance(allocations, dict) else allocations
        if expected not in checks:
            check = WORK / f"{case}-check-owners-{expected}.o"
            invoke(f"{case}-owner-assertions-{expected}", [
                *common, "-DDEBUG", "-I", runtime / "native/include", "-c",
                f"-DREML_EXPECTED_ALLOCATIONS={expected}", f'-DREML_OWNER_LABEL="{owner_label}"',
                Path(__file__).with_name("check-string-owners.c"), "-o", check,
            ], 0)
            checks[expected] = check
        module = WORK / f"artifact-{case}-{backend}-lld/module.o"
        program = WORK / f"{case}-owner-check-{backend}"
        invoke(f"{case}-owner-link-{backend}", [
            *common, f"--ld-path={linker}", f"-Wl,-syslibroot,{sdk}", checks[expected], allocator,
            module, *archives, *(["-L", Path(pcre) / "lib"] if pcre else []), "-lpcre2-8",
            "-Wl,-u,_reml_runtime_unicode_to_casefold", "-framework", "CoreFoundation",
            "-framework", "CoreServices", "-o", program,
        ], 0)
        result = invoke(f"{case}-owner-run-{backend}", [program], exit_code)
        assert result.stdout == expected_stdout.encode()
        assert f"{owner_label}の割り当て={expected} 解放={expected}".encode() in result.stderr
        print(f"{backend} の{owner_label}試験で{expected}件確保・解放", flush=True)


def verify_aggregate_cases(cases, run_case):
    for path, stdout in cases:
        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{path.stem}-{backend}-{linker}"
                artifact = WORK / f"artifact-{label}"
                _, outcome = cli(label, "build", ["--backend", backend, "--linker", linker,
                                                   "--keep-artifacts", artifact], path, 0)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, linker)
                result = invoke(f"{label}-program", [artifact / "program"], 42)
                assert result.stdout == stdout.encode() and not result.stderr
                (artifact / "program").unlink()
            if path == run_case:
                result, outcome = cli(f"{path.stem}-{backend}-run", "run",
                                      ["--engine", "aot", "--backend", backend,
                                       "--linker", "mold", "--optimization", "2"], path, 42)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, "mold")
                assert result.stdout == stdout.encode() and not result.stderr
        print(f"{path.stem} {len(BACKENDS) * 2}構成が一致（終了 42）", flush=True)


def verify_tuples():
    mixed = source("tuple-strings", """
fn make_pair(number: Int64, label: Str) -> (Int64, Str) {
  (number, label + "確認")
}
fn use_pair(pair: (Int64, Str)) -> Int64 {
  std.io.println(pair.1)
  pair.0
}
fn main() -> Int64 { use_pair(make_pair(42, "組")) }
""")
    nested = source("tuple-lifecycle", """
fn make_pair(number: Int64, label: Str) -> (Int64, Str) { (number, label + "値") }
fn wrap(pair: (Int64, Str)) -> ((Int64, Str), Bool) { (pair, true) }
fn as_pair(pair: (Int64, Str)) -> (Int64, Str) { pair }
fn main() -> Int64 {
  var bundle = wrap(make_pair(42, "旧"))
  let copy = bundle
  bundle := bundle
  bundle := wrap(make_pair(1, "新"))
  let preserved = if true { as_pair(copy.0) } else { bundle.0 }
  let fresh = bundle.0
  std.io.println(preserved.1)
  std.io.println(fresh.1)
  preserved.0
}
""")
    numeric = source("tuple-carriers", """
fn report(label: Str, n: Int8) -> Int8 {
  std.io.println(label)
  n
}
fn create() -> (Int8, UInt64, Float32, Float64, Bool, ()) {
  let n: Int8 = -2
  let result: (Int8, UInt64, Float32, Float64, Bool, ()) =
    (report("先", n), 18446744073709551615, 0.25, 1.5, report("後", 1) == 1, ())
  result
}
fn main() -> Int64 {
  let result = create()
  let _ = result.5
  if result.4 {
    if result.0 == -2 {
      if result.1 == 18446744073709551615 {
        if result.2 == (0.25 as Float32) {
          if result.3 == 1.5 { 42 } else { 5 }
        } else { 4 }
      } else { 3 }
    } else { 2 }
  } else { 1 }
}
""")
    verify_aggregate_cases(((mixed, "組確認\n"), (nested, "旧値\n新値\n"),
                            (numeric, "先\n後\n")), nested)
    verify_owners(mixed.stem, "組確認\n", 4, "タプル")
    verify_owners(nested.stem, "旧値\n新値\n", 12, "タプル")

    range_error = source("tuple-literal-range", """
fn data() -> ((Int8, UInt64), Bool) { ((128, 18446744073709551615), false) }
fn main() -> Int64 { 42 }
""")
    for backend in BACKENDS:
        _, outcome = cli(f"tuple-literal-range-{backend}", "build",
                         ["--backend", backend, "--linker", "lld"], range_error, 1)
        require_stages(outcome, [])
        assert outcome["termination"] == "rejected"
        assert any(d["code"] == "language.literal.integer_out_of_range"
                   for d in outcome["diagnostics"]), outcome

    unsupported = source("tuple-unsupported", "fn main() -> Int64 { let pair = ('a', 42)\n pair.1 }\n")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"tuple-unsupported-{backend}", "run",
                         ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                         unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert outcome["termination"] == "rejected"
        assert any(d["code"] == "execution.aot.backend_unsupported"
                   for d in outcome["diagnostics"]), outcome
        assert all(e.get("stage") not in ("qbe", "assemble", "link") for e in outcome["audit"])


def verify_records():
    mixed = source("record-strings", """
type Entry = { number: Int64, label: Str }
fn make_item(number: Int64, label: Str) -> Entry {
  Entry { label: label + "確認", number: number }
}
fn read_item(entry: Entry) -> Int64 {
  std.io.println(entry.label)
  entry.number
}
fn take_label() -> Str { make_item(0, "射影").label }
fn main() -> Int64 {
  std.io.println(take_label())
  read_item(make_item(42, "記録"))
}
""")
    nested = source("record-lifecycle", """
type Entry = { number: Int64, label: Str }
type Parcel = { pair: (Entry, Bool), mark: Str }
fn make_item(number: Int64, label: Str) -> Entry { Entry { label: label + "値", number: number } }
fn package(item: Entry) -> Parcel { Parcel { mark: item.label + "袋", pair: (item, true) } }
fn keep(item: Parcel) -> Parcel { item }
fn main() -> Int64 {
  var parcel = package(make_item(42, "旧"))
  let saved = parcel
  parcel := parcel
  parcel := package(make_item(1, "新"))
  let chosen = if true { keep(saved) } else { parcel }
  let tuple = chosen.pair
  let item = tuple.0
  std.io.println(chosen.mark)
  std.io.println(parcel.mark)
  std.io.println(item.label)
  item.number
}
""")
    numeric = source("record-carriers", """
type Samples = { unsigned: UInt64, signed: Int8, fraction: Float32, ok: Bool, end: Bool, blank: () }
fn report(message: Str) -> Bool {
  std.io.println(message)
  true
}
fn produce() -> Samples {
  Samples { ok: report("先"), blank: (), signed: -2, end: report("後"), unsigned: 18446744073709551615, fraction: 0.25 }
}
fn main() -> Int64 {
  let item = produce()
  let surface: { z: Bool, j: UInt8, a: Bool } = { z: item.ok, j: 255, a: report("構造") }
  let _ = item.blank
  if false && report("評価されない") { 6 }
  else if (surface.a || report("評価されない")) && surface.z && surface.j == 255 && item.end {
    if item.signed == -2 {
      if item.unsigned == 18446744073709551615 {
        if item.fraction == (0.25 as Float32) { 42 } else { 4 }
      } else { 3 }
    } else { 2 }
  } else { 1 }
}
""")
    shadowed = source("record-stdlib-name-shadow", """
type AuditEnvelope = { note: Int64 }
fn main() -> Int64 {
  let custom = AuditEnvelope { note: 42 }
  custom.note
}
""")
    coexisting = source("record-audit-coexists", r"""
use std.collections.list as List
use std.collections.iter as Iter
use std.collections.map as Map
use std.encode.json as Json

type AuditEnvelope = { note: Int64, metadata: Int64 }
fn user_audit(note: Int64) -> AuditEnvelope { AuditEnvelope { note: note, metadata: 5 } }
fn user_note(value: AuditEnvelope) -> Int64 { value.note - value.metadata }

fn main() -> Int64 {
  let custom = user_audit(47)
  let pairs = List.singleton((2, 42))
  match Iter.collect_map(List.iter(pairs)) {
    | Ok(outcome) -> {
        let standard = outcome.audit
        let message = Map.get(standard.metadata, "collections.ordering")
        if Json.stringify(message) == "\"sorted_key_order\"" { user_note(custom) } else { 7 }
      }
    | Err(_) -> 5
  }
}
""")
    verify_aggregate_cases(((mixed, "射影確認\n記録確認\n"), (nested, "旧値袋\n新値袋\n旧値\n"),
                            (numeric, "先\n後\n構造\n"), (shadowed, ""),
                            (coexisting, "")), nested)
    verify_owners(mixed.stem, "射影確認\n記録確認\n", 8, "レコード")
    verify_owners(nested.stem, "旧値袋\n新値袋\n旧値\n", 18, "レコード")

    range_error = source("record-literal-range", """
type Small = { number: Int8 }
fn main() -> Int64 { let _ = Small { number: 128 }\n 42 }
""")
    for backend in BACKENDS:
        _, outcome = cli(f"record-literal-range-{backend}", "build",
                         ["--backend", backend, "--linker", "lld"], range_error, 1)
        require_stages(outcome, [])
        assert outcome["termination"] == "rejected"
        assert any(d["code"] == "language.literal.integer_out_of_range"
                   for d in outcome["diagnostics"]), outcome

    unsupported = source("record-unsupported", """
type Payload = { items: Map<Int64, Int64>, number: Int64 }
fn main() -> Int64 {
  let item = Payload { items: std.collections.map.empty(), number: 42 }
  item.number
}
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"record-unsupported-{backend}", "run",
                         ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                         unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert outcome["termination"] == "rejected"
        assert any(d["code"] == "execution.aot.backend_unsupported"
                   for d in outcome["diagnostics"]), outcome
        assert all(e.get("stage") not in ("backend", "qbe", "assemble", "link")
                   for e in outcome["audit"] if e["event"] == "execution.stage_completed")


def verify_tagged_values():
    simple = source("tagged-values", """
type Reply = | Ready(Int64, Str) | Empty
fn create(number: Int64, text: Str) -> Reply { Ready(number, text + "確認") }
fn read(reply: Reply) -> Int64 {
  match reply {
    | Ready(number, message) -> {
      std.io.println(message)
      number
    }
    | Empty -> 0
  }
}
fn main() -> Int64 { read(create(42, "タグ")) }
""")
    nested = source("tagged-lifecycle", """
type Message = | Text(Str) | Blank
type Reply = | Wrap(Message, Int64) | Miss
fn make(label: Str, number: Int64) -> Reply { Wrap(Text(label + "値"), number) }
fn detach(reply: Reply) -> Str {
  match reply {
    | Wrap(Text(message), number) when number == 99 -> "誤った枝"
    | Wrap(Text(message), _) -> message
    | _ -> "空"
  }
}
fn main() -> Int64 {
  var reply = make("元", 42)
  let saved = reply
  reply := reply
  reply := Miss
  let kept = detach(saved)
  let temporary = match make("一時", 42) {
    | Wrap(Text(message), _) -> message
    | _ -> "空"
  }
  std.io.println(kept)
  std.io.println(temporary)
  if detach(reply) == "空" { 42 } else { 1 }
}
""")
    recursive = source("tagged-recursive", """
type Chain = | Link(Int8, Chain) | Tail(Float32, UInt64) | Stop
fn seed(small: Int8, value: Float32, number: UInt64) -> Chain {
  Link(small, Tail(value, number))
}
fn main() -> Int64 {
  match seed(-7, 0.25, 18446744073709551615) {
    | Link(small, Tail(value, number)) when small == -7 && value == (0.25 as Float32) && number == 18446744073709551615 -> 42
    | _ -> 1
  }
}
""")
    qualified = source("tagged-qualified", """
type Reply = | Ready(Int64) | Empty
fn main() -> Int64 {
  match Reply::Ready(42) with
  | Ready(number) -> number
  | Empty -> 1
}
""")
    verify_aggregate_cases(((simple, "タグ確認\n"), (nested, "元値\n一時値\n"),
                            (recursive, ""), (qualified, "")), nested)
    verify_owners(simple.stem, "タグ確認\n", 5, "タグ付き値")
    verify_owners(nested.stem, "元値\n一時値\n", 13, "タグ付き値")

    shared_name = source("tagged-shared-name", """
type First = | Skip | Shared(Int64)
type Second = | Shared(Str) | SkipTwo
fn decode(first: First, second: Second) -> Int64 {
  let number = match first { | First::Shared(value) -> value | _ -> 0 }
  let text = match second { | Second::Shared(value) -> value | _ -> "" }
  std.io.println(text)
  number
}
fn main() -> Int64 { decode(First::Shared(42), Second::Shared("同名")) }
""")
    for backend, stages in BACKENDS.items():
        result, outcome = cli(f"tagged-shared-name-{backend}", "run",
                              ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                              shared_name, 42)
        require_stages(outcome, stages)
        assert result.stdout == "同名\n".encode() and not result.stderr

    ambiguous = source("tagged-unqualified-shared", """
type First = | Shared(Int64) | Skip
type Second = | Shared(Str) | SkipTwo
fn main() -> Int64 {
  let item = Shared("同名")
  match item { | Shared(_) -> 42 | _ -> 0 }
}
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"{ambiguous.stem}-{backend}", "run",
                         ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                         ambiguous, 1)
        require_stages(outcome, ["frontend"])
        assert outcome["termination"] == "rejected"
        assert any(d["code"] == "execution.aot.backend_unsupported"
                   for d in outcome["diagnostics"]), outcome
        assert all(e.get("stage") not in ("backend", "qbe", "assemble", "link")
                   for e in outcome["audit"] if e["event"] == "execution.stage_completed")


def verify_option_result():
    lifecycle = source("option-result-lifecycle", """
fn optional(label: Str, enabled: Bool) -> Option<Str> {
  let message = label + "値"
  if enabled { Some(message) } else { None }
}
fn result(value: Option<Str>, enabled: Bool) -> Result<Str, Str> {
  match value {
    | Some(message) when enabled -> Ok(message)
    | Some(message) -> Err(message + "失敗")
    | None -> Err("空")
  }
}
fn read(value: Result<Str, Str>) -> Str {
  match value { | Ok(message) -> message | Err(message) -> message }
}
fn main() -> Int64 {
  var saved = optional("元", true)
  let copy = saved
  saved := optional("省略", false)
  let first = read(result(copy, true))
  let second = match result(optional("一時", true), false) {
    | Ok(message) -> message
    | Err(message) -> message
  }
  std.io.println(first)
  std.io.println(second)
  std.io.println(read(result(saved, true)))
  if first == "元値" && second == "一時値失敗" { 42 } else { 1 }
}
""")
    nested_option = source("option-nested", """
fn absent() -> Option<Int64> { None }
fn make(level: Int64) -> Option<Option<Option<Int64>>> {
  if level == 0 { None }
  else if level == 1 { Some(None) }
  else if level == 2 { Some(Some(absent())) }
  else { Some(Some(Some(39))) }
}
fn score(value: Option<Option<Option<Int64>>>) -> Int64 {
  match value {
    | Some(Some(Some(number))) -> number
    | Some(Some(None)) -> 2
    | Some(None) -> 1
    | None -> 0
  }
}
fn main() -> Int64 { score(make(0)) + score(make(1)) + score(make(2)) + score(make(3)) }
""")
    unit = source("option-unit", """
fn make(flag: Bool) -> Option<Unit> { if flag { Some(()) } else { None } }
fn read(value: Option<Unit>) -> Int64 {
  match value { | Some(()) -> 40 | None -> 2 }
}
fn main() -> Int64 { read(make(true)) + read(make(false)) }
""")
    scalars = source("result-scalar-width", """
fn some_value(n: UInt8) -> Option<UInt8> { Some(n) }
fn no_value() -> Option<UInt8> { None }
fn check(value: Option<UInt8>) -> Result<UInt8, Float32> {
  match value { | Some(n) -> Ok(n) | None -> Err(10.5 as Float32) }
}
fn score(value: Result<UInt8, Float32>) -> Int64 {
  match value {
    | Ok(n) -> (n as Int64) - 215
    | Err(n) -> if n == (10.5 as Float32) { 2 } else { 1 }
  }
}
fn main() -> Int64 { score(check(some_value(255))) + score(check(no_value())) }
""")
    nested_result = source("result-nested-miss", """
fn outcome(flag: Bool) -> Option<Result<Result<Int64, Str>, Str>> {
  if flag { Some(Ok(Ok(42))) } else { Some(Err("違う型")) }
}
fn pick(input: Option<Result<Result<Int64, Str>, Str>>) -> Int64 {
  match input {
    | Some(Ok(Ok(number))) -> number
    | Some(Err(_)) -> 0
    | _ -> 1
  }
}
fn main() -> Int64 { pick(outcome(false)) + pick(outcome(true)) }
""")
    verify_aggregate_cases(((lifecycle, "元値\n一時値失敗\n空\n"), (nested_option, ""),
                            (unit, ""), (scalars, ""), (nested_result, "")), lifecycle)
    verify_owners(lifecycle.stem, "元値\n一時値失敗\n空\n", 12, "OptionとResult")
    verify_owners(nested_option.stem, "", 4, "入れ子のOption")
    inline = source("option-inline-array", """
fn choose() -> Option<Option<Int64>> {
  let items: [Option<Option<Int64>>; 1] = [Some(None)]
  items[0]
}
fn main() -> Int64 { match choose() { | Some(None) -> 42 | _ -> 1 } }
""")
    result, outcome = cli(inline.stem, "run", ["--engine", "aot"], inline, 42)
    require_stages(outcome, BACKENDS["llvm"])
    assert not result.stdout and not result.stderr
    array_payload = source("option-array-payload", """
fn make() -> Option<[Int64; 1]> { Some([7]) }
fn main() -> Int64 {
  match make() { | Some(_) -> 42 | None -> 1 }
}
""")
    verify_aggregate_cases(((array_payload, ""),), None)
    unsupported = source("option-unsupported-payload", """
fn make() -> Option<Bytes> { None }
fn main() -> Int64 {
  match make() { | None -> 42 | Some(_) -> 1 }
}
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"{unsupported.stem}-{backend}", "run",
                         ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                         unsupported, 1)
        assert outcome["termination"] == "rejected"
        assert [e["stage"] for e in outcome["audit"]
                if e["event"] == "execution.stage_completed"] == ["frontend"], outcome
        assert any(d["code"] == "execution.aot.backend_unsupported"
                   and "Bytes" in d["message"] for d in outcome["diagnostics"]), outcome


def verify_patterns():
    tuple_case = source("pattern-tuple-lifetime", """
fn make(prefix: Str) -> (Int64, Str) { (42, prefix + "値") }
fn read(enabled: Bool) -> Str {
  match make("組") {
    | (41, _) -> "不一致"
    | pair @ (42, text) when enabled && pair.0 == 42 -> text
    | (42, text) -> text
    | _ -> "空"
  }
}
fn main() -> Int64 {
  let text = read(false)
  std.io.println(text)
  if text == "組値" { 42 } else { 1 }
}
""")
    record_case = source("pattern-record", """
type Entry = { key: Int64, label: Str, enabled: Bool }
fn read(item: Entry) -> Int64 {
  match item {
    | { key: 41, .. } -> 1
    | { enabled: false, .. } -> 2
    | { key, label: name, .. } when name == "記録" -> key
    | _ -> 3
  }
}
fn main() -> Int64 { read(Entry { enabled: true, label: "記" + "録", key: 42 }) }
""")
    nested = source("pattern-nested", """
type Detail = { checked: Bool, count: UInt64, text: Str }
type Packet = | Packet(Detail, (Int8, Char, Float32)) | Empty
fn make(value: Float32, code: Char, small: Int8) -> Packet {
  let detail = Detail { count: 18446744073709551615, checked: true, text: "入れ" + "子" }
  Packet(detail, (small, code, value))
}
fn read(packet: Packet) -> Str {
  match packet {
    | Packet({ checked: false, .. }, _) -> "停止"
    | Packet({ count: 18446744073709551615, text, .. }, (-7, '𠮷', 0.1)) -> text
    | _ -> "空"
  }
}
fn main() -> Int64 {
  let hit = read(make(0.1, '𠮷', -7))
  let miss = read(make(0.2, '𠮷', -7))
  std.io.println(hit)
  if hit == "入れ子" && miss == "空" { 42 } else { 1 }
}
""")
    scalar = source("pattern-literals", """
fn select(value: Float64, number: Int8, letter: Char) -> Int64 {
  let a = match value { | -0.0 -> 10 | _ -> 4 }
  let b = match number { | -7 -> 3 | _ -> 1 }
  let c = match letter { | '𠮷' -> 8 | _ -> 1 }
  a + b + c
}
fn main() -> Int64 {
  let word = match "文" + "字" { | "文字" -> 14 | _ -> 0 }
  let unit = match () { | () -> 1 }
  select(0.0, -7, '𠮷') + select(0.0 / 0.0, 0, '字') + word + unit
}
""")
    scope = source("pattern-scope", """
fn main() -> Int64 {
  let code = '外'
  let value = match ('𠮷', 40) {
    | (code, _) when code == '字' -> 1
    | (code, n) when code == '𠮷' -> n
    | _ -> 2
  }
  if code == '外' { value + 2 } else { 1 }
}
""")
    verify_aggregate_cases(((tuple_case, "組値\n"), (record_case, ""),
                            (nested, "入れ子\n"), (scalar, ""), (scope, "")), tuple_case)
    verify_owners(tuple_case.stem, "組値\n", 4, "タプルのパターン")

    outside = source("pattern-out-of-range", """
fn check(number: UInt8) -> Int64 { match number { | 256 -> 1 | _ -> 42 } }
fn main() -> Int64 { check(42) }
""")
    for backend in BACKENDS:
        _, outcome = cli(f"{outside.stem}-{backend}", "build", ["--backend", backend], outside, 1)
        assert any(d["code"] == "language.literal.integer_out_of_range" for d in outcome["diagnostics"]), outcome
        assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome


def verify_range_or():
    signed = source("range-signed", """
type Reply = | Ready(Int8) | Empty
fn check(value: Int8) -> Int64 {
  match Ready(value) { | Ready(-6..-3) -> 1 | _ -> 0 }
}
fn open(value: Int8) -> Int64 {
  match value { | ..=-7 -> 1 | 3.. -> 2 | _ -> 0 }
}
fn main() -> Int64 {
  if check(-6) == 1 && check(-4) == 1 && check(-3) == 0 &&
     check(100) == 0 && open(-7) == 1 && open(-6) == 0 && open(3) == 2 {
    42
  } else { 1 }
}
""")
    unsigned = source("range-unsigned", """
type Reply = | Ready(UInt64) | Empty
fn boxed(value: UInt64) -> Int64 {
  match Ready(value) { | Ready(9223372036854775808..=18446744073709551615) -> 1 | _ -> 0 }
}
fn direct(value: UInt64) -> Int64 {
  match value {
    | ..9223372036854775808 -> 0
    | 9223372036854775808..18446744073709551615 -> 1
    | 18446744073709551615 -> 2
  }
}
fn main() -> Int64 {
  if boxed(9223372036854775807) == 0 && boxed(9223372036854775808) == 1 &&
     boxed(18446744073709551615) == 1 && direct(9223372036854775807) == 0 &&
     direct(9223372036854775808) == 1 && direct(18446744073709551615) == 2 {
    42
  } else { 1 }
}
""")
    choices = source("or-nested", """
type Reply = | Cell((Int64, Str), (Int64, Str)) | Empty
type Pair = | Duo((Str, Str), Int64) | Unset
fn select(reply: Reply) -> Str {
  match reply {
    | Cell((0, text), _) | Cell(_, (1, text)) -> text
    | _ -> "空"
  }
}
fn nested(pair: Pair) -> Int64 {
  match pair {
    | Duo(("前", text) | (text, "後"), 0) when text == "元値" -> 42
    | _ -> 1
  }
}
fn main() -> Int64 {
  std.io.println(select(Cell((0, "先" + "値"), (1, "別" + "値"))))
  std.io.println(select(Cell((2, "別" + "値"), (1, "後" + "値"))))
  nested(Duo(("元" + "値", "後"), 0))
}
""")
    guards = source("or-first-guard", """
fn selected(value: (Int64, Int64)) -> Int64 {
  match value { | (n, 0) | (1, n) -> n | _ -> 1 }
}
fn guarded(value: (Int64, Int64)) -> Int64 {
  match value { | (n, _) | (_, n) when n == 42 -> 1 | _ -> 42 }
}
fn main() -> Int64 {
  if selected((1, 42)) == 42 { guarded((1, 42)) } else { 1 }
}
""")
    cases = ((signed, ""), (unsigned, ""), (choices, "先値\n後値\n"), (guards, ""))
    for path, expected_stdout in cases:
        result, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert result.stdout == expected_stdout.encode() and not result.stderr
    verify_aggregate_cases(cases, choices)
    verify_owners(choices.stem, "先値\n後値\n", 27, "選択パターン")

    overflow = source("range-bound-overflow", """
fn check(value: UInt8) -> Int64 { match value { | 0..=256 -> 1 | _ -> 42 } }
fn main() -> Int64 { check(0) }
""")
    inverted = source("range-bound-inverted", """
fn check(value: UInt64) -> Int64 {
  match value { | 18446744073709551615..=9223372036854775808 -> 1 | _ -> 42 }
}
fn main() -> Int64 { check(0) }
""")
    for path, code in ((overflow, "language.literal.integer_out_of_range"),
                       (inverted, "pattern.range.bound_inverted")):
        for backend in BACKENDS:
            _, outcome = cli(f"{path.stem}-{backend}", "build", ["--backend", backend], path, 1)
            assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome
            assert any(d["code"] == code for d in outcome["diagnostics"]), outcome

    dynamic = source("range-dynamic-bound", """
fn check(value: Int64, threshold: Int64) -> Int64 {
  match value { | threshold..=42 -> 1 | _ -> 42 }
}
fn main() -> Int64 { check(0, 1) }
""")
    different_name = source("or-different-name", """
fn main() -> Int64 {
  let pair = (1, 0)
  match pair { | (n, 42) | (1, m) -> n | _ -> 1 }
}
""")
    different_type = source("or-different-type", """
fn check(pair: (Int64, UInt8)) -> Int64 {
  match pair { | (n, 0) | (42, n) -> 42 | _ -> 1 }
}
fn main() -> Int64 { check((42, 1)) }
""")
    for path in (dynamic, different_name, different_type):
        for backend in ("qbe", "cranelift"):
            _, outcome = cli(f"{path.stem}-{backend}", "build",
                             ["--backend", backend, "--linker", "lld"], path, 1)
            assert [e["stage"] for e in outcome["audit"]
                    if e["event"] == "execution.stage_completed"] == ["frontend"], outcome
            assert outcome["termination"] == "rejected"
            assert any(d["code"] == "execution.aot.backend_unsupported"
                       for d in outcome["diagnostics"]), outcome


def verify_regex():
    direct = source("regex-whole-string", """
fn classify(value: Str) -> Int64 { match value with | r"a|a+" -> 1 | _ -> 0 }
fn main() -> Int64 {
  let empty = match "" { | r"" -> 1 | _ -> 0 }
  if classify("aaa") == 1 && classify("baaa") == 0 &&
     classify("aaab") == 0 && classify("") == 0 && empty == 1 {
    42
  } else { 1 }
}
""")
    nested = source("regex-nested-owned", """
type Message = { code: Str, text: Str }
type Ticket = | Ready((Message, Option<Str>)) | Empty
fn read(ticket: Ticket) -> Str {
  match ticket {
    | Ready(({ code: r"票[0-9]+", text }, Some(r"ok"))) when text != "" -> text
    | _ -> "空"
  }
}
fn make(code: Str, text: Str, tag: Option<Str>) -> Ticket {
  Ready((Message { code: code, text: text }, tag))
}
fn main() -> Int64 {
  let value = read(make("票" + "12", "標" + "題", Some("o" + "k")))
  std.io.println(value)
  if value == "標題" && read(make("前票12", "他", Some("ok"))) == "空" &&
     read(make("票12", "", Some("ok"))) == "空" &&
     read(make("票12", "他", None)) == "空" { 42 } else { 1 }
}
""")
    nul = source("regex-nul", """
fn check(value: Str) -> Int64 { match value { | r"a<NULL>b" -> 1 | _ -> 0 } }
fn main() -> Int64 {
  if check("a<NULL>b") == 1 && check("a") == 0 && check("a<NULL>bc") == 0 {
    42
  } else { 1 }
}
""".replace("<NULL>", chr(0)))
    cases = ((direct, ""), (nested, "標題\n"), (nul, ""))
    for path, stdout in cases:
        result, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert result.stdout == stdout.encode() and not result.stderr
    verify_aggregate_cases(cases, nested)

    invalid = source("regex-invalid", """
fn main() -> Int64 { match "abc" { | r"[" -> 1 | _ -> 42 } }
""")
    _, outcome = cli(f"{invalid.stem}-mir", "run", ["--engine", "mir"], invalid, 1)
    assert any(d["code"] == "execution.mir.regex_pattern_invalid" for d in outcome["diagnostics"]), outcome
    for backend, stages in BACKENDS.items():
        result, outcome = cli(f"{invalid.stem}-{backend}", "run",
                              ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                              invalid, 42)
        require_stages(outcome, stages)
        assert not result.stdout and not result.stderr

    wrong_type = source("regex-nested-wrong-type", """
type Reply = | Ready((Str, UInt8)) | Empty
fn check(value: Reply) -> Int64 {
  match value { | Ready((r"ok", r"5")) -> 1 | _ -> 42 }
}
fn main() -> Int64 { check(Ready(("ok", 5))) }
""")
    line, column = next((index, text.index('r"5"') + 1)
                        for index, text in enumerate(wrong_type.read_text().splitlines(), 1)
                        if 'r"5"' in text)
    for backend in BACKENDS:
        _, outcome = cli(f"{wrong_type.stem}-{backend}", "build", ["--backend", backend], wrong_type, 1)
        assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome
        diagnostics = [d for d in outcome["diagnostics"] if d["code"] == "pattern.regex.unsupported_target"]
        assert len(diagnostics) == 1 and f":{line}:{column}:" in diagnostics[0]["message"], diagnostics

    bytes_case = source("regex-bytes", """
fn check(value: Bytes) -> Int64 { match value { | r"abc" -> 42 | _ -> 1 } }
fn main() -> i64 { check(std.text.utf8.encode("abc")) }
""")
    for mode in ("mir", "llvm"):
        options = ["--engine", "mir"] if mode == "mir" else ["--engine", "aot"]
        result, _ = cli(f"{bytes_case.stem}-{mode}", "run", options, bytes_case, 42)
        assert not result.stdout and not result.stderr
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"{bytes_case.stem}-{backend}", "build", ["--backend", backend], bytes_case, 1)
        assert [e["stage"] for e in outcome["audit"]
                if e["event"] == "execution.stage_completed"] == ["frontend"], outcome
        assert any(d["code"] == "execution.aot.backend_unsupported" for d in outcome["diagnostics"]), outcome


def verify_slices():
    edges = source("slice-edges", """
fn classify(xs: [Int64]) -> Int64 {
  match xs {
    | [] -> 1
    | [1] -> 2
    | [1, .., 2, 3] -> 4
    | _ -> 0
  }
}
fn main() -> Int64 {
  if classify([]) == 1 && classify([1]) == 2 &&
     classify([1, 9]) == 0 && classify([1, 2, 3]) == 4 &&
     classify([1, 5, 2, 3]) == 4 && classify([0, 2, 3]) == 0 &&
     classify([1, 3, 2]) == 0 {
    42
  } else { 1 }
}
""")
    ownership = source("slice-owner", """
fn middle(values: [Str], guard_value: Int64) -> [Str] {
  match values {
    | ["先", ..rest, "後"] when guard_value == 0 -> ["誤"]
    | ["先", ..rest, "後"] -> rest
    | _ -> []
  }
}
fn main() -> Int64 {
  var original = ["先", "中" + "央", "後"]
  let saved = middle(original, 1)
  original := []
  let text = saved[0]
  std.io.println(text)
  if text == "中央" { 42 } else { 1 }
}
""")
    nested = source("slice-nested-or", """
type Envelope = | Packet([[Int64]], Int64) | Empty
fn make(first: Int64, value: Int64) -> Envelope {
  let one = [first, value]
  Packet([one, [3]], 9)
}
fn main() -> Int64 {
  let kept = match make(2, 42) {
    | Packet([[_, ..middle], [3]], 0) | Packet([[2, ..middle], [3]], 9) -> middle
    | _ -> [0]
  }
  match kept { | [n] -> n | _ -> 1 }
}
""")
    widths = source("slice-integers", """
fn make() -> [Int8] { [-7, 2, 9] }
fn read(xs: [Int8]) -> Int64 {
  match xs { | [-8..=-6, ..middle, 9] -> middle[0] as Int64 | _ -> 0 }
}
fn pick(values: [Char]) -> Char {
  match values { | [_, picked, ..] -> picked | _ -> '?' }
}
fn main() -> Int64 {
  let picked = pick(['前', '𠮷', '後'])
  match picked { | '𠮷' -> 40 + read(make()) | _ -> 1 }
}
""")
    cases = ((edges, ""), (ownership, "中央\n"), (nested, ""), (widths, ""))
    for path, stdout in cases:
        result, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert result.stdout == stdout.encode() and not result.stderr
    verify_aggregate_cases(cases, ownership)
    verify_owners(ownership.stem, "中央\n", 8, "スライス")

    incomplete = source("slice-incomplete", """
fn check(values: [Int64]) -> Int64 {
  match values { | [] -> 0 | [1, ..] -> 42 }
}
fn main() -> Int64 { check([2]) }
""")
    for backend in BACKENDS:
        _, outcome = cli(f"{incomplete.stem}-{backend}", "build",
                         ["--backend", backend], incomplete, 1)
        assert any(d["code"] == "pattern.exhaustiveness.missing" for d in outcome["diagnostics"]), outcome
        assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome


def verify_active_patterns():
    canonical = ROOT / "tests/conformance/documents/spec/1-1-syntax/active_patterns.reml"
    direct = source("active-direct", canonical.read_text())
    nested = source("active-nested", """
pattern (|Positive|_|)(value: Int64) =
  if value > 0 then Some(value) else None
pattern (|Quotient|)(value: Int64) = 42 / value
fn check(value: (Int64, Int64)) -> Int64 {
  match value {
    | (1, (|Positive|_|) n) when n > 0 -> n
    | (0, (|Quotient|) 42) -> 42
    | _ -> 0
  }
}
fn main() -> Int64 { check((1, -1)) + check((2, 0)) + check((0, 1)) }
""")
    ownership = source("active-ownership", """
pattern (|Decorate|)(value: Str) = value + "央"
pattern (|Take|_|)(value: Str) =
  if value == "中" then Some(value + "央") else None
fn select(value: Str, guard_value: Bool) -> Str {
  match value {
    | (|Take|_|) "誤" -> "誤"
    | (|Decorate|) result when guard_value -> result
    | (|Take|_|) result -> result
    | _ -> ""
  }
}
fn main() -> Int64 {
  let text = select("中", false)
  std.io.println(text)
  if text == "中央" && select("中", true) == "中央" && select("不一致", false) == "" {
    42
  } else { 1 }
}
""")
    nullable = source("active-option", """
pattern (|Wrapped|_|)(value: Int64) =
  if value > 0 then Some(if value == 42 then Some(value) else None) else None
fn check(value: Int64) -> Int64 {
  match value {
    | (|Wrapped|_|) None -> 1
    | (|Wrapped|_|) Some(n) -> n
    | _ -> 0
  }
}
fn main() -> Int64 { check(-1) + check(1) + check(41 + 1) - 1 }
""")
    cases = ((direct, ""), (nested, ""), (ownership, "中央\n"), (nullable, ""))
    for path, stdout in cases:
        result, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert result.stdout == stdout.encode() and not result.stderr
    verify_aggregate_cases(cases, ownership)
    verify_owners(ownership.stem, "中央\n", 9, "アクティブパターン")

    incomplete = source("active-incomplete", """
pattern (|ToInt|)(value: Bool) = if value { 1 } else { 0 }
fn check(value: Bool) -> Int64 { match value { | (|ToInt|) 1 -> 42 } }
fn main() -> Int64 { check(false) }
""")
    for backend in BACKENDS:
        _, outcome = cli(f"{incomplete.stem}-{backend}", "build",
                         ["--backend", backend], incomplete, 1)
        assert any(d["code"] == "pattern.exhaustiveness.missing" for d in outcome["diagnostics"]), outcome
        assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome

    effects = source("active-effect", """
fn log(value: Int64) -> Int64 {
  std.io.println("副作用")
  value
}
pattern (|Log|)(value: Int64) = log(value)
fn main() -> Int64 { match 42 { | (|Log|) value -> value } }
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"{effects.stem}-{backend}", "build",
                         ["--backend", backend], effects, 1)
        assert [e["stage"] for e in outcome["audit"]
                if e["event"] == "execution.stage_completed"] == ["frontend"], outcome
        assert any(d["code"] == "execution.aot.backend_unsupported" and "io" in d["message"]
                   for d in outcome["diagnostics"]), outcome


def verify_closures():
    cases = (
        (source("function-value", """
fn plus(value: Int64) -> Int64 { value + 2 }
fn apply(value: Int64, function: fn(Int64) -> Int64) -> Int64 {
  function(value)
}
fn step() -> Int64 { 2 }
fn no_args(function: fn() -> Int64) -> Int64 { function() }
fn main() -> Int64 { apply(38, plus) + no_args(step) }
"""), ''),
        (source("closure-capture", """
fn build(prefix: Str) -> fn(Str) -> Str {
  |suffix: Str| -> Str { prefix + suffix }
}
fn apply(value: Str, function: fn(Str) -> Str) -> Str { function(value) }
fn main() -> Int64 {
  let built = build("前" + "半")
  let line = apply("後半", built)
  std.io.println(line)
  if line == "前半後半" { 42 } else { 1 }
}
"""), '前半後半\n'),
        (source("closure-call-order", """
fn mark(label: Str, value: Int64) -> Int64 {
  std.io.println(label)
  value
}
fn main() -> Int64 {
  ({ std.io.println("callee"); |left: Int64, right: Int64| -> Int64 { left + right } })(
    mark("first", 40),
    mark("second", 2)
  )
}
"""), 'callee\nfirst\nsecond\n'),
        (source("closure-in-aggregate", """
fn plus(value: Int64) -> Int64 { value + 2 }
fn main() -> Int64 {
  let stored = (Some(plus), 40)
  match stored { | (Some(function), input) -> function(input) | _ -> 1 }
}
"""), ''),
        (source("closure-nested", """
fn plus(value: Int64) -> Int64 { value + 2 }
fn compose(function: fn(Int64) -> Int64, delta: Int64) -> fn(Int64) -> Int64 {
  |value: Int64| -> Int64 { function(value) + delta }
}
fn main() -> Int64 {
  var selected = compose(plus, 90)
  let saved = selected
  selected := compose(saved, 8)
  if saved(1) == 93 { selected(-58) } else { 1 }
}
"""), ''),
        (source("closure-scalars", """
fn narrow(value: Int8) -> Int8 { value - 1 }
fn apply_narrow(f: fn(Int8) -> Int8, value: Int8) -> Int8 { f(value) }
fn apply_float(f: fn(Float32) -> Float32, value: Float32) -> Float32 { f(value) }
fn main() -> Int64 {
  let scale = |value: Float32| -> Float32 { value * 2.0 }
  let scaled = apply_float(scale, 5.0)
  40 + (scaled as Int64) + (apply_narrow(narrow, -7) as Int64)
}
"""), ''),
    )
    for path, stdout in cases:
        result, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert result.stdout == stdout.encode() and not result.stderr
    capture = cases[1][0]
    verify_aggregate_cases(cases, capture)
    verify_owners(capture.stem, "前半後半\n", 7, "クロージャ")

    mutable_capture = source("closure-mutable", """
fn main() -> Int64 {
  var value: Int64 = 40
  let update = |delta: Int64| -> Int64 { value := value + delta; value }
  update(2)
}
""")
    for backend in BACKENDS:
        _, outcome = cli(f"{mutable_capture.stem}-{backend}", "build",
                         ["--backend", backend], mutable_capture, 1)
        assert not any(event["event"] == "execution.stage_completed" for event in outcome["audit"]), outcome
        assert any(d["code"] == "typeck.lambda.capture_mut_unsupported"
                   for d in outcome["diagnostics"]), outcome

    active_indirect = source("closure-active-effect", """
fn apply(f: fn(Int64) -> Int64, value: Int64) -> Int64 { f(value) }
fn log(value: Int64) -> Int64 {
  std.io.println("副作用")
  value
}
pattern (|Log|)(value: Int64) = apply(log, value)
fn main() -> Int64 { match 42 { | (|Log|) value -> value } }
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"{active_indirect.stem}-{backend}", "build",
                         ["--backend", backend], active_indirect, 1)
        assert [event["stage"] for event in outcome["audit"]
                if event["event"] == "execution.stage_completed"] == ["frontend"], outcome
        assert any(d["code"] == "execution.aot.backend_unsupported" and "間接呼び出し" in d["message"]
                   for d in outcome["diagnostics"]), outcome


def verify_modules():
    fixtures = ROOT / "tools/reml/tests/fixtures/reliability/modules"
    cases = {"alias": 0, "static_import": 0, "qualified": 0, "relative": 0,
             "workload12": 0, "same_names": 42, "local_shadow": 42}

    def verify_project(name, code):
        path = fixtures / name
        reference, _ = cli(f"{name}-mir", "run", ["--engine", "mir"], path, code)
        assert not reference.stderr
        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{name}-{backend}-{linker}"
                options = ["--backend", backend, "--linker", linker]
                if name == "workload12" and linker == "lld":
                    artifact = WORK / f"artifact-{label}"
                    _, outcome = cli(label, "build", [*options, "--keep-artifacts", artifact], path, 0)
                    result = invoke(f"{label}-program", [artifact / "program"], code)
                    if backend != "llvm":
                        symbols = invoke(f"{label}-symbols", ["/usr/bin/nm", "-gUj", artifact / "module.o"], 0)
                        assert symbols.stdout.splitlines() == [b"_main"], symbols.stdout
                else:
                    result, outcome = cli(label, "run", ["--engine", "aot", *options], path, code)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, linker)
                assert result.stdout == reference.stdout and not result.stderr, label
        print(f"{name} の6構成が MIR と一致", flush=True)

    with ThreadPoolExecutor(max_workers=3) as jobs:
        results = [jobs.submit(verify_project, name, code) for name, code in cases.items()]
        for result in results:
            result.result()

    errors = {
        "private_item": "language.module.item_unresolved",
        "unknown_module": "language.module.item_unresolved",
        "case_mismatch": "language.module.item_unresolved",
        "duplicate_header": "language.module.duplicate",
        "initialization_cycle": "language.module.initialization_cycle",
    }
    for name, diagnostic in errors.items():
        for backend in BACKENDS:
            result, outcome = cli(f"{name}-{backend}", "run", ["--engine", "aot", "--backend", backend],
                                  fixtures / name, 1)
            assert not any(e.get("stage") in ("backend", "qbe", "assemble", "llvm_object", "link")
                           for e in outcome["audit"]), outcome
            assert any(d["code"] == diagnostic
                       or (d["code"] == "execution.aot.frontend_failed" and diagnostic.encode() in result.stderr)
                       for d in outcome["diagnostics"]), outcome
    print("5種類の無効なモジュール構成でオブジェクト生成前の診断を確認", flush=True)

    generic = fixtures / "generic_types"
    reference, _ = cli("generic-types-mir", "run", ["--engine", "mir"], generic, 42)
    assert not reference.stderr
    for backend in BACKENDS:
        for linker in ("lld", "mold"):
            result, outcome = cli(f"generic-types-{backend}-{linker}", "run",
                                  ["--engine", "aot", "--backend", backend, "--linker", linker], generic, 42)
            require_stages(outcome, BACKENDS[backend])
            audit_selection(outcome, backend, linker)
            assert result.stdout == reference.stdout and not result.stderr
    print("集約値と文字列のジェネリックを6構成で MIR と照合", flush=True)

    def verify_module_cache(backend):
        project = WORK / f"edited-module-{backend}"
        shutil.copytree(fixtures / "qualified", project)
        helper = project / "helper.reml"
        original = helper.read_text()
        options = ["--engine", "aot", "--backend", backend, "--linker", "lld",
                   "--cache-dir", WORK / "module-cache"]
        _, first = cli(f"module-edit-{backend}-miss", "run", options, project, 0)
        _, second = cli(f"module-edit-{backend}-hit", "run", options, project, 0)
        helper.write_text(original.replace("42", "43"))
        _, changed = cli(f"module-edit-{backend}-changed", "run", options, project, 1)
        assert first["cache_status"] == "miss" and second["cache_status"] == "hit"
        assert first["cache_key"] == second["cache_key"]
        assert changed["cache_status"] == "miss" and changed["cache_key"] != first["cache_key"]
        assert changed["termination"] == "exited", changed

    with ThreadPoolExecutor(max_workers=len(BACKENDS)) as jobs:
        list(jobs.map(verify_module_cache, BACKENDS))
    print("依存モジュール変更時のキャッシュ無効化を3バックエンドで確認", flush=True)


def verify_generic_layout():
    project = ROOT / "tools/reml/tests/fixtures/reliability/modules/generic_types"
    choose = """
fn choose<T>(flag: Bool, first: T, second: T) -> T {
  if flag { first } else { second }
}
"""
    tuple_only = source("generic-tuple-only", choose + """
fn main() -> Int64 {
  let pair = choose(true, (40, 2), (0, 0))
  pair.0 + pair.1
}
""")
    string_only = source("generic-string-only", """
fn identity<T>(value: T) -> T { value }
fn repeat<T>(n: Int64, value: T) -> T {
  if n == 0 { value } else { repeat(n - 1, value) }
}
fn main() -> Int64 {
  let name = repeat(2, identity("検" + "証"))
  if name == "検証" { 42 } else { 1 }
}
""")
    function_value = source("generic-function-value", """
fn identity<T>(value: T) -> T { value }
fn pass(apply: fn(Str) -> Str, text: Str) -> Str { apply(text) }
fn main() -> Int64 {
  let text = pass(identity, "検" + "証")
  if text == "検証" { 42 } else { 1 }
}
""")
    record = source("generic-owned-record", choose + """
type Row = { text: Str, number: Int64 }
fn main() -> Int64 {
  let row = choose(false, Row { text: "失" + "敗", number: 1 }, Row { text: "検" + "証", number: 42 })
  if row.text == "検証" { row.number } else { 2 }
}
""")
    array = source("generic-owned-array", choose + """
fn main() -> Int64 {
  let values = choose(true, ["検" + "証"], ["失" + "敗"])
  if values[0] == "検証" { 42 } else { 1 }
}
""")
    option = source("generic-owned-option", choose + """
fn main() -> Int64 {
  let picked: Option<Str> = choose(false, Some("失" + "敗"), Some("検" + "証"))
  match picked {
    | Some(text) -> if text == "検証" { 42 } else { 1 }
    | None -> 2
  }
}
""")
    shadowed = source("generic-shadowed", """
fn identity<T>(value: T) -> T { value }
fn local(value: Str) -> Str {
  let identity = |text: Str| -> Str { text + "証" }
  identity(value)
}
fn main() -> Int64 {
  if local("検") == "検証" { 42 } else { 1 }
}
""")

    def verify_pair(path, backend, linker):
        label = f"{path.stem}-{backend}-{linker}"
        flags = ["--backend", backend, "--linker", linker]
        if linker == "lld" and path in (string_only, function_value):
            artifact = WORK / f"artifact-{label}"
            _, outcome = cli(label, "build", [*flags, "--keep-artifacts", artifact], path, 0)
            result = invoke(f"{label}-program", [artifact / "program"], 42)
            if backend == "llvm":
                symbols = invoke(f"{label}-symbols", ["/usr/bin/nm", "-gUj", artifact / "module.o"], 0)
                assert b"__reml_specialized_" not in symbols.stdout, symbols.stdout
                assert "define internal " in (artifact / "module.ll").read_text()
        else:
            result, outcome = cli(label, "run", ["--engine", "aot", *flags], path, 42)
        require_stages(outcome, BACKENDS[backend])
        audit_selection(outcome, backend, linker)
        assert not result.stdout and not result.stderr and not outcome["diagnostics"], outcome

    with ThreadPoolExecutor(max_workers=3) as jobs:
        for path in (project, tuple_only, string_only, function_value, record, array, option, shadowed):
            result, outcome = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
            assert not result.stdout and not result.stderr and not outcome["diagnostics"], outcome
            results = [jobs.submit(verify_pair, path, backend, linker)
                       for backend in BACKENDS for linker in ("lld", "mold")]
            for run in results:
                run.result()
            print(f"{path.stem} の6構成が MIR と一致", flush=True)

    verify_owners(string_only.stem, "", 1, "再帰ジェネリックの所有参照")
    verify_owners(function_value.stem, "", 4, "ジェネリック関数値の所有参照")

    returned = source("generic-early-return", """
fn identity<T>(value: T) -> T { return value }
fn main() -> Int64 {
  let text = identity("検" + "証")
  if text == "検証" { 42 } else { 1 }
}
""")
    cli("generic-early-return-mir", "run", ["--engine", "mir"], returned, 42)
    for backend in BACKENDS:
        for linker in ("lld", "mold"):
            verify_pair(returned, backend, linker)
    print("明示 return で文字列の結果を保持", flush=True)


def verify_early_return():
    cases = [
        (source("early-branch", """
fn choose(flag: Bool, text: Str) -> Str {
  let replacement = "別" + "物"
  if flag { return text } else { () }
  replacement
}
fn main() -> Int64 {
  let text = choose(true, "検" + "証")
  if text == "検証" { 42 } else { 1 }
}
"""), '', 2),
        (source("early-all-branches", """
fn select(flag: Bool) -> Int64 {
  if flag { return 42 } else { return 1 }
  2
}
fn main() -> Int64 { select(true) }
"""), '', None),
        (source("early-loop", """
fn select(limit: Int64) -> Str {
  var i = 0
  while i < limit {
    let found = "検" + "証"
    if i == 1 { return found } else { () }
    i := i + 1
  }
  "未使用"
}
fn main() -> Int64 {
  if select(3) == "検証" { 42 } else { 1 }
}
"""), '', 2),
        (source("early-match", """
fn select(flag: Bool) -> Str {
  match (if flag { Some("検" + "証") } else { None }) {
    | Some(text) -> { return text }
    | None -> ()
  }
  "未使用"
}
fn main() -> Int64 {
  if select(true) == "検証" { 42 } else { 1 }
}
"""), '', 2),
        (source("early-lambda", """
fn main() -> Int64 {
  let prefix = "検" + "証"
  let apply = |flag: Bool| -> Str {
    if flag { return prefix } else { () }
    "未使用"
  }
  if apply(true) == "検証" { 42 } else { 1 }
}
"""), '', 6),
        (source("early-defer", """
fn select(flag: Bool) -> Str {
  let text = "検" + "証"
  defer std.io.println("外側")
  if flag {
    defer std.io.println("内側")
    return text
  } else { () }
  defer std.io.println("未登録")
  "別"
}
fn main() -> Int64 {
  if select(true) == "検証" { 42 } else { 1 }
}
"""), '内側\n外側\n', 1),
        (source("early-defer-continue", """
fn select(flag: Bool) -> Str {
  let text = "検" + "証"
  defer std.io.println("外側")
  if flag {
    defer std.io.println("内側")
    return text
  } else { () }
  defer std.io.println("未登録")
  "別"
}
fn main() -> Int64 {
  if select(false) == "別" { 42 } else { 1 }
}
"""), '未登録\n外側\n', None),
        (source("early-argument", """
fn add(text: Str, number: Int64) -> Int64 {
  std.io.println(text)
  number + 1
}
fn select(flag: Bool) -> Int64 {
  add("引数" + "一時値", if flag { return 42 } else { 1 })
}
fn main() -> Int64 { select(true) }
"""), '', 1),
        (source("early-argument-continue", """
fn add(text: Str, number: Int64) -> Int64 {
  std.io.println(text)
  number + 1
}
fn select(flag: Bool) -> Int64 {
  add("引数" + "一時値", if flag { return 40 } else { 1 })
}
fn main() -> Int64 { select(true) + select(false) }
"""), '引数一時値\n', 2),
        (source("early-short-circuit", """
fn decide(flag: Bool) -> Int64 {
  if flag && (if flag { return 41 } else { false }) { 2 } else { 1 }
}
fn main() -> Int64 { decide(true) + decide(false) }
"""), '', None),
        (source("early-condition", """
fn select(flag: Bool) -> Int64 {
  if (if flag { return 41 } else { true }) { 1 } else { 2 }
}
fn main() -> Int64 { select(true) + select(false) }
"""), '', None),
        (source("early-match-input", """
fn select(flag: Bool) -> Int64 {
  match (if flag { return 41 } else { 1 }) {
    | 1 -> 1
    | _ -> 2
  }
}
fn main() -> Int64 { select(true) + select(false) }
"""), '', None),
        (source("early-match-guard", """
fn select(flag: Bool) -> Int64 {
  match 1 {
    | n when (if flag { return 41 } else { true }) -> n
    | _ -> 2
  }
}
fn main() -> Int64 { select(true) + select(false) }
"""), '', None),
    ]

    verify_exit_cases(cases)
    verify_early_return_rejections()


def verify_exit_cases(cases):
    def verify_pair(path, backend, linker, expected, allocations):
        label = f"{path.stem}-{backend}-{linker}"
        options = ["--backend", backend, "--linker", linker]
        if linker == "lld" and allocations is not None:
            artifact = WORK / f"artifact-{label}"
            _, outcome = cli(label, "build", [*options, "--keep-artifacts", artifact], path, 0)
            result = invoke(f"{label}-program", [artifact / "program"], 42)
            (artifact / "program").unlink()
        else:
            result, outcome = cli(label, "run", ["--engine", "aot", *options], path, 42)
        require_stages(outcome, BACKENDS[backend])
        audit_selection(outcome, backend, linker)
        assert result.stdout == expected.encode() and not result.stderr and not outcome["diagnostics"], outcome

    with ThreadPoolExecutor(max_workers=3) as jobs:
        for path, expected, allocations in cases:
            result, outcome = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
            assert result.stdout == expected.encode() and not result.stderr and not outcome["diagnostics"], outcome
            results = [jobs.submit(verify_pair, path, backend, linker, expected, allocations)
                       for backend in BACKENDS for linker in ("lld", "mold")]
            for run in results:
                run.result()
            print(f"{path.stem} の6構成が MIR と一致", flush=True)

    for path, expected, allocations in cases:
        if allocations is not None:
            verify_owners(path.stem, expected, allocations, path.stem)
            for backend in BACKENDS:
                (WORK / f"{path.stem}-owner-check-{backend}").unlink()


def verify_early_return_rejections():
    path = source("return-in-defer", """
fn marker() -> () {
  defer { return }
  ()
}
fn main() -> Int64 {
  marker()
  42
}
""")
    verify_defer_control_rejection(path, "return")


def verify_defer_control_rejection(path, operator):
    variants = [("run", "mir", ["--engine", "mir"])]
    for backend in BACKENDS:
        for linker in ("lld", "mold"):
            selection = ["--backend", backend, "--linker", linker]
            label = f"{backend}-{linker}"
            variants.extend([
                ("run", label, ["--engine", "aot", *selection]),
                ("build", label, [*selection, "--keep-artifacts", WORK / f"artifact-{path.stem}-{label}"]),
            ])
    for command, label, options in variants:
        result, outcome = cli(f"{path.stem}-{command}-{label}", command, options, path, 1)
        assert not result.stdout and outcome["termination"] == "rejected", outcome
        assert not any(event["event"] == "execution.stage_completed"
                       for event in outcome["audit"]), outcome
        assert any(d["code"] == "language.control_flow.defer_escape"
                   for d in outcome["diagnostics"]), outcome
        assert f"`{operator}`".encode() in result.stderr, result.stderr
    print(f"{path.stem} は MIR とネイティブの run/build で frontend が診断", flush=True)


def verify_defer_propagation_rejection():
    path = source("propagate-in-defer", """
fn check() -> Option<()> { None }
fn run() -> Option<Int64> {
  defer { if false { check()? } else { () } }
  Some(42)
}
fn main() -> Int64 { match run() { | Some(n) -> n | None -> 1 } }
""")
    verify_defer_control_rejection(path, "?")


def verify_defer_local_control():
    path = source("defer-local-callable-control", """
fn absent() -> Option<Int64> { None }
fn named(value: Option<Int64>) -> Option<Int64> {
  let n = value?
  return Some(n)
}
fn call(value: Option<Int64>, callback: fn(Option<Int64>) -> Option<Int64>) -> Option<Int64> {
  callback(value)
}
fn main() -> Int64 {
  defer {
    let direct = named(Some(40))
    let negative = call(absent(), |value| -> Option<Int64> {
      let n = value?
      return Some(n)
    })
    let local = |value: Option<Int64>| -> Option<Int64> {
      let n = value?
      return Some(n + 2)
    }
    let positive = local(direct)
    match (negative, positive) {
      | (None, Some(42)) -> std.io.println("関数とラムダの後始末")
      | _ -> panic("後始末の呼び出しの結果が異なる")
    }
  }
  42
}
""")
    verify_exit_cases(((path, "関数とラムダの後始末\n", None),))
    for backend in BACKENDS:
        _, outcome = cli(f"{path.stem}-{backend}-optimized", "run", [
            "--engine", "aot", "--backend", backend, "--linker", "mold", "--optimization", "2",
        ], path, 42)
        assert outcome["stdout"] == "関数とラムダの後始末\n" and not outcome["diagnostics"], outcome


def verify_panic(backends):
    long_message = "長い理由。" * 48
    cases = (
        (source("panic-local", """
fn stop(flag: Bool) -> Int64 {
  defer { std.io.println("外") }
  let _ = if flag {
    defer { std.io.println("内") }
    panic("停止")
  } else { () }
  defer { std.io.println("退出後に登録") }
  42
}
fn main() -> Int64 { stop(true) }
"""), '内\n外\n', '停止', None),
        (source("panic-direct-call", """
fn crash() -> Int64 {
  defer { std.io.println("末端") }
  panic("呼び出し先の失敗")
}
fn forward() -> Int64 {
  defer { std.io.println("中継") }
  crash()
}
fn main() -> Int64 {
  defer { std.io.println("入口") }
  forward()
}
"""), '末端\n中継\n入口\n', '呼び出し先の失敗', None),
        (source("panic-preserved", """
fn crash() -> Int64 {
  defer { std.io.println("残る後始末") }
  defer { panic("後始末の失敗") }
  panic("元の失敗")
}
fn main() -> Int64 {
  defer { std.io.println("呼び出し元") }
  crash()
}
"""), '残る後始末\n呼び出し元\n', '元の失敗', None),
        (source("panic-closure", """
fn crash(message: Str) -> Float64 {
  defer { std.io.println("名前付き関数") }
  panic(message)
}
fn invoke(callback: fn(Str) -> Float64, message: Str) -> Float64 {
  defer { std.io.println("間接呼び出し") }
  callback(message)
}
fn main() -> Int64 {
  defer { std.io.println("入口") }
  let named = crash
  let callback = |message: Str| -> Float64 {
    defer { std.io.println("ラムダ") }
    named(message)
  }
  let value = invoke(callback, "クロージャの" + "失敗")
  std.io.println("失敗後")
  value as Int64
}
"""), '名前付き関数\nラムダ\n間接呼び出し\n入口\n', 'クロージャの失敗', None),
        (source("panic-module-binding", """
let first = earlier()
let second = fail(first)

fn earlier() -> Str {
  std.io.println("初期化済み")
  "先に" + "確保"
}
fn fail(value: Str) -> Str {
  defer { std.io.println("初期化の後始末") }
  panic(value + "された値")
}
fn main() -> Int64 {
  std.io.println(second)
  42
}
"""), '初期化済み\n初期化の後始末\n', '先に確保された値', 2),
        (source("panic-unchosen", """
fn maybe(flag: Bool) -> Int64 {
  defer { std.io.println("後始末") }
  if flag { panic("失敗") } else { 42 }
}
fn main() -> Int64 { maybe(false) }
"""), '後始末\n', None, None),
        (source("panic-long-message", """
fn stop(message: Str) -> Int64 {
  defer { std.io.println("停止の後始末") }
  panic(message)
}
fn main() -> Int64 {
  let owned = "LONG_MESSAGE" + "末尾"
  defer { std.io.println("入口の後始末") }
  stop(owned)
}
""".replace("LONG_MESSAGE", long_message)), '停止の後始末\n入口の後始末\n', long_message + "末尾", 1),
        (source("panic-deferred-call", """
fn fail(message: Str) -> () {
  defer { std.io.println("失敗側の後始末") }
  panic(message)
}
fn make() -> Str {
  defer { std.io.println("同じスコープに残る予約") }
  defer { fail("後始末の" + "失敗") }
  "返らない" + "文字列"
}
fn main() -> Int64 {
  defer { std.io.println("呼び出し元") }
  let value = make()
  std.io.println(value)
  42
}
"""), '失敗側の後始末\n同じスコープに残る予約\n呼び出し元\n', '後始末の失敗', 2),
        (source("panic-loop", """
fn main() -> Int64 {
  var n = 0
  defer { std.io.println("外") }
  while n < 3 {
    n := n + 1
    defer { std.io.println("反復の後始末") }
    if n == 2 { panic("二回目") } else { () }
    std.io.println("反復を継続")
  }
  42
}
"""), '反復を継続\n反復の後始末\n反復の後始末\n外\n', '二回目', None),
        (source("panic-branching-defer", """
fn run(fail: Bool) -> Int64 {
  defer {
    if fail {
      match 7 { | 7 -> std.io.println("失敗側") | _ -> std.io.println("未選択") }
    } else {
      std.io.println("成功側")
    }
  }
  if fail { panic("分岐した後始末") } else { 42 }
}
fn main() -> Int64 {
  let _ = run(false)
  run(true)
}
"""), '成功側\n失敗側\n', '分岐した後始末', None),
        (source("panic-assert", """
fn checked(ok: Bool) -> Int64 {
  defer { std.io.println("検査終了") }
  assert(ok)
  std.io.println("検査後")
  42
}
fn main() -> Int64 {
  defer { std.io.println("入口終了") }
  checked(false)
}
"""), '検査終了\n入口終了\n', 'assertion failed', None),
        (source("panic-explicit-return", """
fn stop() -> () {
  panic("return の後始末で失敗")
}
fn make() -> Str {
  defer { stop() }
  return "失う" + "戻り値"
}
fn main() -> Int64 {
  defer { std.io.println("入口で解放") }
  let value = make()
  std.io.println(value)
  42
}
"""), '入口で解放\n', 'return の後始末で失敗', 1),
        (source("panic-on-propagation", """
fn failed() -> Result<Int64, Str> { Err("元の" + "Err") }
fn run() -> Result<Int64, Str> {
  defer { panic("伝播時の後始末で失敗") }
  let value = failed()?
  Ok(value)
}
fn main() -> Int64 {
  defer { std.io.println("入口で解放") }
  match run() { | Ok(value) -> value | _ -> 42 }
}
"""), '入口で解放\n', '伝播時の後始末で失敗', 3),
    )
    verify_panic_cases(cases, backends)


def verify_scoped_io():
    input_path = WORK / "scoped-input.bin"
    output_path = WORK / "scoped-output.bin"
    payload = b"\x00Reml\xff"
    input_path.write_bytes(payload)

    def io_source(name, text):
        text = text.replace("INPUT_PATH", json.dumps(str(input_path)))
        text = text.replace("OUTPUT_PATH", json.dumps(str(output_path)))
        text = text.replace("MISSING_PATH", json.dumps(str(WORK / "absent" / "out.bin")))
        return source(name, text)

    cases = (
        (io_source("scoped-copy", """
fn main() -> Int64 !{io, io_blocking} {
  let expected: UInt = 6
  let result = std.io.with_reader(std.path.from_string(INPUT_PATH), |reader| {
    std.io.with_writer(std.path.from_string(OUTPUT_PATH), |writer| {
      std.io.stream.copy(reader, writer)
    })
  })
  match result {
    | Ok(size) -> if size == expected { 42 } else { 2 }
    | Err(_) -> 1
  }
}
"""), 42, "", True, None),
        (io_source("scoped-result-error", """
fn main() -> Int64 !{io, io_blocking} {
  let result = std.io.with_reader(std.path.from_string(INPUT_PATH), |reader| -> Result<UInt, IoError> {
    defer { std.io.println("Result の後始末") }
    let size = std.io.with_writer(std.path.from_string(MISSING_PATH), |writer| {
      std.io.stream.copy(reader, writer)
    })?
    Ok(size)
  })
  match result { | Err(_) -> 42 | Ok(_) -> 1 }
}
"""), 42, "Result の後始末\n", False, None),
        (io_source("scoped-panic", """
fn fail(reader: Reader, writer: Writer) -> Result<UInt, IoError> !{io, io_blocking} {
  defer { std.io.println("Writer の後始末") }
  let _ = std.io.stream.copy(reader, writer)?
  panic("コールバック本体の失敗")
}
fn main() -> Int64 !{io, io_blocking} {
  defer { std.io.println("呼び出し元の後始末") }
  let _ = std.io.with_reader(std.path.from_string(INPUT_PATH), |reader| {
    defer {
      std.io.println("Reader の後始末")
      panic("Reader の後始末の失敗")
    }
    std.io.with_writer(std.path.from_string(OUTPUT_PATH), |writer| {
      fail(reader, writer)
    })
  })
  42
}
"""), 1, "Writer の後始末\nReader の後始末\n呼び出し元の後始末\n", True,
         ("コールバック本体の失敗", "Reader の後始末の失敗")),
    )
    lanes = [("mir", ["--engine", "mir"])]
    for backend in BACKENDS:
        for linker in LINKERS:
            lanes.append((f"{backend}-{linker}", ["--engine", "aot", "--backend",
                         backend, "--linker", linker, "--optimization", "2"]))
    for path, code, stdout, copied, failure in cases:
        for name, options in lanes:
            output_path.unlink(missing_ok=True)
            label = f"{path.stem}-{name}"
            run, outcome = cli(label, "run", [*options, "--capability", "filesystem"], path, code)
            assert run.stdout == stdout.encode(), (label, outcome)
            assert output_path.exists() is copied, (label, outcome)
            if copied:
                assert output_path.read_bytes() == payload, label
            if failure:
                diagnostic, = outcome["diagnostics"]
                primary, related = failure
                assert (diagnostic["code"], diagnostic["message"]) == (
                    "execution.program.panic", primary), (label, diagnostic)
                assert diagnostic["details"]["cleanup_failures"] == [{
                    "code": "execution.program.panic", "message": related,
                }], (label, diagnostic)
            else:
                assert not outcome["diagnostics"], (label, outcome)
        print(f"{path.stem} の出力・ファイル・診断を MIR とネイティブで照合", flush=True)

    panic_source = cases[-1][0]
    for backend, stages in BACKENDS.items():
        artifact = WORK / f"scoped-object-{backend}"
        _, outcome = cli(f"scoped-build-{backend}", "build", [
            "--backend", backend, "--linker", "lld", "--capability", "filesystem",
            "--keep-artifacts", artifact,
        ], panic_source, 0)
        require_stages(outcome, stages)
        symbols = invoke(f"scoped-symbols-{backend}", ["nm", "-u", artifact / "module.o"], 0)
        for symbol in ("reml_io_with_reader_propagating", "reml_io_with_writer_propagating"):
            assert f"_{symbol}".encode() in symbols.stdout.split(), symbols.stdout
        (artifact / "program").unlink()

    module = json.loads((WORK / "scoped-object-llvm" / "module.mir.json").read_text())
    for reference in module["dict_refs"]:
        if reference["impl_id"] == "std.io.Writer.native_resource":
            reference["witness"]["impl_identity"] = "fixture.Writer.override"
            break
    else:
        raise AssertionError("変更する Writer の witness がありません")
    invalid_mir = WORK / "scoped-invalid-witness.mir.json"
    invalid_mir.write_text(json.dumps(module))
    for backend, suffix in (("qbe", "ssa"), ("cranelift", "o")):
        output = WORK / f"scoped-invalid-witness.{suffix}"
        run = invoke(f"scoped-invalid-witness-{backend}", [
            REML, "__native-aot-codegen", backend, invalid_mir, output, "2",
        ], 65)
        assert b"witness" in run.stderr and not output.exists(), run.stderr
    print("3バックエンドのオブジェクトと不正な Writer witness の事前診断を確認", flush=True)


def verify_cleanup_failures():
    cases = (
        (
            source("cleanup-body-panic", r"""
fn fail_in_cleanup() -> Unit {
  defer { std.io.println("内側の後始末") }
  panic("呼び出し先の失敗")
}
fn main() -> Int64 {
  defer { std.io.println("残る後始末") }
  defer {
    std.io.println("次の失敗")
    panic("二番目の失敗")
  }
  defer {
    fail_in_cleanup()
    std.io.println("到達しない後始末の続き")
  }
  panic("本体の \"失敗\"\n二行目")
}
"""),
            "内側の後始末\n次の失敗\n残る後始末\n",
            '本体の "失敗"\n二行目',
            ["呼び出し先の失敗", "二番目の失敗"],
            False,
        ),
        (
            source("cleanup-return-panic", """
fn pending_return() -> Str {
  let value = "解放する" + "戻り値"
  defer { std.io.println("残る局所の後始末") }
  defer { panic("正常退出時の後始末の失敗") }
  return value
}
fn main() -> Int64 {
  defer { std.io.println("呼び出し元の後始末") }
  let value = pending_return()
  std.io.println(value)
  42
}
"""),
            "残る局所の後始末\n呼び出し元の後始末\n",
            "正常退出時の後始末の失敗",
            [],
            True,
        ),
        (
            source("cleanup-tail-panic", """
fn main() -> Int64 {
  defer { std.io.println("外側の後始末") }
  let value = {
    defer { std.io.println("内側の後始末") }
    defer { panic("ブロックの後始末の失敗") }
    "末尾" + "の値"
  }
  std.io.println(value)
  42
}
"""),
            "内側の後始末\n外側の後始末\n",
            "ブロックの後始末の失敗",
            [],
            True,
        ),
        (
            source("cleanup-lambda-panic", """
fn work() -> Str {
  defer { std.io.println("呼び出し元の残る後始末") }
  defer {
    let reason = "ラムダの" + "失敗"
    let fail = |marker: Int64| -> Unit {
      defer { std.io.println("ラムダ内の後始末") }
      panic(reason)
    }
    fail(0)
    std.io.println("到達しない後始末の続き")
  }
  return "破棄する" + "戻り値"
}
fn main() -> Int64 {
  std.io.println(work())
  42
}
"""),
            "ラムダ内の後始末\n呼び出し元の残る後始末\n",
            "ラムダの失敗",
            [],
            True,
        ),
        (
            source("cleanup-propagate-panic", """
fn early_error() -> Result<Int, Str> { Err("通常の失敗値") }
fn work() -> Result<Int, Str> {
  defer { std.io.println("伝播時の残る後始末") }
  defer { panic("伝播時の後始末の失敗") }
  let value = early_error()?
  Ok(value)
}
fn main() -> Int64 {
  let _ = work()
  42
}
"""),
            "伝播時の残る後始末\n",
            "伝播時の後始末の失敗",
            [],
            True,
        ),
    )
    targets = [("mir", None)] + [
        (backend, linker) for backend in BACKENDS for linker in ("lld", "mold")
    ]
    for path, stdout, message, related, cleanup_origin in cases:
        for backend, linker in targets:
            label = f"{path.stem}-{backend}"
            options = ["--engine", "mir"]
            if linker is not None:
                label += f"-{linker}"
                options = ["--engine", "aot", "--backend", backend, "--linker", linker,
                           "--optimization", "2"]
            result, outcome = cli(label, "run", options, path, 1)
            assert result.stdout == stdout.encode(), (label, outcome)
            panic, = outcome["diagnostics"]
            assert (panic["code"], panic["message"]) == ("execution.program.panic", message), outcome
            details = panic.get("details", {})
            assert (details.get("failure_origin") == "cleanup") is cleanup_origin, outcome
            assert details.get("cleanup_failures", []) == [
                {"code": "execution.program.panic", "message": reason} for reason in related
            ], outcome
        print(f"{path.stem} の MIR とネイティブ6構成で後始末と診断が一致", flush=True)
    timed = source("cleanup-body-budget", """
fn main() -> Int64 {
  defer { std.io.println("予算切れ後の後始末") }
  defer { panic("後始末の失敗") }
  var remaining: Int64 = 10000
  while remaining > 0 { remaining := remaining - 1 }
  42
}
""")
    _, outcome = cli(timed.stem, "run", ["--engine", "mir", "--mir-max-steps", "40"], timed, 124)
    budget, = outcome["diagnostics"]
    assert outcome["stdout"] == "予算切れ後の後始末\n", outcome
    assert budget["code"] == "execution.mir.budget_exhausted", outcome
    assert budget["details"]["cleanup_failures"] == [
        {"code": "execution.program.panic", "message": "後始末の失敗"}
    ], outcome
    print("MIR の本体予算超過を主診断に残し、後始末の失敗と残る予約を確認", flush=True)


def verify_panic_cases(cases, backends):
    for path, stdout, message, allocations in cases:
        status = 1 if message is not None else 42
        result, outcome = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, status)
        assert result.stdout == stdout.encode(), result.stdout
        if message is not None:
            assert any(d["code"] == "execution.program.panic" and message == d["message"]
                       for d in outcome["diagnostics"]), outcome
        else:
            assert not result.stderr, result.stderr

        for backend in backends:
            for linker in ("lld", "mold"):
                label = f"{path.stem}-{backend}-{linker}"
                options = ["--backend", backend, "--linker", linker]
                result, outcome = cli(label, "run", ["--engine", "aot", *options], path, status)
                require_stages(outcome, BACKENDS[backend])
                audit_selection(outcome, backend, linker)
                assert result.stdout == stdout.encode(), result.stdout
                if message is not None:
                    assert any(d["code"] == "execution.program.panic" for d in outcome["diagnostics"]), outcome
                    assert f"Message: {message}\n".encode() in result.stderr, result.stderr
                else:
                    assert not result.stderr and not outcome["diagnostics"], outcome
                if allocations is not None and linker == "lld":
                    artifact = WORK / f"artifact-{label}"
                    _, built = cli(f"{label}-build", "build", [*options, "--keep-artifacts", artifact], path, 0)
                    require_stages(built, BACKENDS[backend])
                    (artifact / "program").unlink()
        if allocations is not None:
            verify_owners(path.stem, stdout, allocations, path.stem, backends=backends, exit_code=status)
            for backend in backends:
                (WORK / f"{path.stem}-owner-check-{backend}").unlink()
        print(f"{path.stem} の{len(backends) * 2}構成で MIR と出力・終了値・失敗理由が一致", flush=True)


def verify_iter_callbacks():
    cases = (
        (source("iter-fold-scalar", """
fn main() -> Int64 {
  Generator.from_fn(|| Some(2))
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(38, |acc: Int64, value: Int64| { acc + value })
}
"""), "", None, None),
        (source("iter-fold-empty", """
fn end() -> Option<Int64> { None }
fn never_called() -> Option<Int64> { panic("空列で生成器が呼ばれた") }
fn main() -> Int64 {
  let from_end = Generator.from_fn(end)
    |> std.collections.iter.from_generator
    |> std.collections.iter.fold(40, |acc: Int64, value: Int64| { panic("終端を誤認した") })
  let from_zero = Generator.from_fn(never_called)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(0)
    |> std.collections.iter.fold(from_end, |acc: Int64, value: Int64| { panic("空でない") })
  Generator.from_fn(never_called)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(-1)
    |> std.collections.iter.fold(from_zero + 2, |acc: Int64, value: Int64| { panic("空でない") })
}
"""), "", None, None),
        (source("iter-fold-null", """
fn next_value() -> Option<Option<Int64>> { Some(None) }
fn combine(acc: Option<Int64>, value: Option<Int64>) -> Option<Int64> {
  match value {
    | None -> { std.io.println("要素は None"); None }
    | Some(x) -> Some(x)
  }
}
fn main() -> Int64 {
  let total = Generator.from_fn(next_value)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(Some(0), combine)
  match total { | None -> 42 | Some(value) -> value }
}
"""), "要素は None\n要素は None\n", None, None),
        (source("iter-fold-string", """
fn piece() -> Option<Str> { Some("入" + "力") }
fn main() -> Int64 {
  let total = Generator.from_fn(piece)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold("開" + "始", |acc: Str, value: Str| { acc + value })
  std.io.println(total)
  if total == "開始入力入力" { 42 } else { 2 }
}
"""), "開始入力入力\n", None, 15),
        (source("iter-fold-callback-panic", """
fn next_value() -> Option<Int64> { std.io.println("生成"); Some(2) }
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let total = Generator.from_fn(next_value)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(3)
    |> std.collections.iter.fold(0, |acc: Int64, value: Int64| {
      defer { std.io.println("コールバック後始末") }
      if acc == 2 { panic("コールバックの失敗") } else { acc + value }
    })
  std.io.println("未到達")
  total
}
"""), "生成\nコールバック後始末\n生成\nコールバック後始末\n入口の後始末\n",
         "コールバックの失敗", None),
        (source("iter-fold-generator-panic", """
fn next_value() -> Option<Int64> {
  defer { std.io.println("生成器の後始末") }
  Some([2][1])
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  Generator.from_fn(next_value)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(0, |acc: Int64, value: Int64| {
      std.io.println("未到達")
      acc + value
    })
}
"""), "生成器の後始末\n入口の後始末\n", "array index is out of range", None),
        (source("iter-fold-string-panic", """
fn piece() -> Option<Str> { Some("入" + "力") }
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let total = Generator.from_fn(piece)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold("開" + "始", |acc: Str, value: Str| {
      if acc == "開始" { acc + value } else { panic("蓄積後の失敗") }
    })
  std.io.println(total)
  42
}
"""), "入口の後始末\n", "蓄積後の失敗", 13),
        (source("iter-fold-reuse", """
fn next_value() -> Option<Int64> { std.io.println("生成"); Some(2) }
fn add(acc: Int64, value: Int64) -> Int64 { acc + value }
fn main() -> Int64 {
  let input = Generator.from_fn(next_value)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
  let first = std.collections.iter.fold(input, 0, add)
  std.collections.iter.fold(input, 38 + first, add)
}
"""), "生成\n生成\n", None, None),
        (source("iter-fold-narrow", """
fn next_char() -> Option<Char> { Some('猫') }
fn next_narrow() -> Option<Int8> { Some(2 as Int8) }
fn main() -> Int64 {
  let character = Generator.from_fn(next_char)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(1)
    |> std.collections.iter.fold('犬', |acc: Char, value: Char| { value })
  let number = Generator.from_fn(next_narrow)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(1)
    |> std.collections.iter.fold(40 as Int8, |acc: Int8, value: Int8| { acc + value })
  if character == '猫' { number as Int64 } else { 2 }
}
"""), "", None, None),
    )
    verify_panic_cases(cases, BACKENDS)


def verify_iter_map():
    cases = (
        (source("iter-map-lazy", """
fn next_item() -> Option<Int64> { std.io.println("生成"); Some(2) }
fn convert(value: Int64) -> Int64 { std.io.println("変換"); value }
fn main() -> Int64 {
  let mapped = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(convert)
  std.io.println("準備")
  mapped
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(38, |acc: Int64, value: Int64| {
      std.io.println("畳み込み")
      acc + value
    })
}
"""), "準備\n生成\n変換\n畳み込み\n生成\n変換\n畳み込み\n", None, None),
        (source("iter-map-empty", """
fn never_pull() -> Option<Int64> { panic("生成が未到達") }
fn never_map(value: Int64) -> Int64 { panic("変換が未到達") }
fn main() -> Int64 {
  let first = Generator.from_fn(never_pull)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(0)
    |> std.collections.iter.map(never_map)
    |> std.collections.iter.fold(42, |acc: Int64, value: Int64| { acc + value })
  Generator.from_fn(never_pull)
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(never_map)
    |> std.collections.iter.take(-1)
    |> std.collections.iter.fold(first, |acc: Int64, value: Int64| { acc + value })
}
"""), "", None, None),
        (source("iter-map-null", """
fn nothing(value: Int64) -> Option<Int64> { None }
fn count_none(acc: Int64, value: Option<Int64>) -> Int64 {
  match value { | None -> acc + 1 | Some(x) -> x }
}
fn main() -> Int64 {
  Generator.from_fn(|| Some(2))
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(nothing)
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(40, count_none)
}
"""), "", None, None),
        (source("iter-map-input-panic", """
fn next_item() -> Option<Int64> {
  defer { std.io.println("生成の後始末") }
  Some([2][1])
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(|value: Int64| { std.io.println("未到達"); value })
    |> std.collections.iter.fold(0, |acc: Int64, value: Int64| { acc + value })
}
"""), "生成の後始末\n入口の後始末\n", "array index is out of range", None),
        (source("iter-map-chain-panic", """
fn next_item() -> Option<Str> { Some("入" + "力") }
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(|value: Str| { value + "済" })
    |> std.collections.iter.map(|value: Str| {
      defer { std.io.println(value) }
      panic("変換に失敗")
    })
    |> std.collections.iter.map(|value: Str| { std.io.println("未到達"); value })
    |> std.collections.iter.fold("開" + "始", |acc: Str, value: Str| { acc + value })
  42
}
"""), "入力済\n入口の後始末\n", "変換に失敗", 16),
        (source("iter-map-nested", """
fn sum(value: Int64) -> Int64 {
  Generator.from_fn(|| Some(value))
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(|n: Int64| { n + 1 })
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(0, |acc: Int64, n: Int64| { acc + n })
}
fn main() -> Int64 {
  Generator.from_fn(|| Some(3))
    |> std.collections.iter.from_generator
    |> std.collections.iter.map(sum)
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(26, |acc: Int64, value: Int64| { acc + value })
}
"""), "", None, None),
        (source("iter-map-list-lazy", """
fn project(value: Str) -> Str { std.io.println(value); value + "済" }
fn main() -> Int64 {
  let empty: List<Str> = std.collections.list.empty()
  let mapped = empty
    |> std.collections.list.push_front("後" + "半")
    |> std.collections.list.push_front("前" + "半")
    |> std.collections.list.iter
    |> std.collections.iter.map(project)
  std.io.println("準備")
  let result = mapped
    |> std.collections.iter.take(1)
    |> std.collections.iter.fold("開" + "始", |acc: Str, value: Str| { acc + value })
  std.io.println(result)
  if result == "開始前半済" { 42 } else { 2 }
}
"""), "準備\n前半\n開始前半済\n", None, 19),
        (source("iter-map-list-panic", """
fn convert(value: Str) -> Str {
  defer { std.io.println(value) }
  if value == "二番" { panic("変換に失敗") } else { value + "済" }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = std.collections.list.singleton("三" + "番")
    |> std.collections.list.push_front("二" + "番")
    |> std.collections.list.push_front("一" + "番")
    |> std.collections.list.iter
    |> std.collections.iter.map(convert)
    |> std.collections.iter.fold("開" + "始", |acc: Str, value: Str| {
      std.io.println(value)
      acc + value
    })
  std.io.println(result)
  42
}
"""), "一番\n一番済\n二番\n入口の後始末\n", "変換に失敗", 21),
        (source("iter-map-list-singleton", """
fn main() -> Int64 {
  let text = std.collections.list.singleton("唯" + "一")
    |> std.collections.list.iter
    |> std.collections.iter.map(|value: Str| { value + "件" })
    |> std.collections.iter.fold("", |acc: Str, value: Str| { acc + value })
  let number = std.collections.list.singleton(250 as UInt8)
    |> std.collections.list.iter
    |> std.collections.iter.map(|x: UInt8| { x as Int64 })
    |> std.collections.iter.fold(0, |acc: Int64, value: Int64| { acc + value })
  if text == "唯一件" { number - 208 } else { 2 }
}
"""), "", None, None),
    )
    verify_panic_cases(cases, BACKENDS)


def verify_iter_filter():
    cases = (
        (source("iter-filter-list-order", """
fn selected(value: Str) -> Bool {
  std.io.println(value)
  value == "採用"
}
fn main() -> Int64 {
  let accepted = std.collections.list.singleton("未" + "到達")
    |> std.collections.list.push_front("採" + "用")
    |> std.collections.list.push_front("不" + "採用")
    |> std.collections.list.iter
    |> std.collections.iter.filter(selected)
  std.io.println("準備")
  let answer = accepted
    |> std.collections.iter.take(1)
    |> std.collections.iter.fold("", |acc: Str, value: Str| { acc + value })
  std.io.println(answer)
  if answer == "採用" { 42 } else { 2 }
}
"""), "準備\n不採用\n採用\n採用\n", None, 20),
        (source("iter-filter-take-before", """
fn next_item() -> Option<Int64> { std.io.println("生成"); Some(2) }
fn reject(value: Int64) -> Bool { std.io.println("判定"); value == 0 }
fn main() -> Int64 {
  Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.filter(reject)
    |> std.collections.iter.fold(42, |acc: Int64, value: Int64| {
      std.io.println("未到達")
      acc + value
    })
}
"""), "生成\n判定\n生成\n判定\n", None, 12),
        (source("iter-filter-empty", """
fn source_end() -> Option<Int64> { None }
fn never_pull() -> Option<Int64> { panic("未到達の取得") }
fn never_select(value: Int64) -> Bool { panic("未到達の判定") }
fn main() -> Int64 {
  let empty = Generator.from_fn(source_end)
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(never_select)
    |> std.collections.iter.fold(40, |acc: Int64, value: Int64| { acc + value })
  Generator.from_fn(never_pull)
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(never_select)
    |> std.collections.iter.take(0)
    |> std.collections.iter.fold(empty + 2, |acc: Int64, value: Int64| { acc + value })
}
"""), "", None, None),
        (source("iter-filter-null", """
fn next_item() -> Option<Option<Int64>> { Some(None) }
fn selected(value: Option<Int64>) -> Bool {
  match value { | None -> true | Some(_) -> false }
}
fn count_none(acc: Int64, value: Option<Int64>) -> Int64 {
  match value { | None -> acc + 1 | Some(x) -> x }
}
fn main() -> Int64 {
  Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(selected)
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(40, count_none)
}
"""), "", None, None),
        (source("iter-filter-predicate-panic", """
fn selected(value: Str) -> Bool {
  defer { std.io.println(value) }
  if value == "失敗済" { panic("選別に失敗") } else { value == "採用済" }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let answer = std.collections.list.singleton("未" + "到達")
    |> std.collections.list.push_front("失" + "敗")
    |> std.collections.list.push_front("採" + "用")
    |> std.collections.list.push_front("破" + "棄")
    |> std.collections.list.iter
    |> std.collections.iter.map(|value: Str| { value + "済" })
    |> std.collections.iter.filter(selected)
    |> std.collections.iter.fold("開" + "始", |acc: Str, value: Str| {
      std.io.println("畳み込み")
      acc + value
    })
  std.io.println(answer)
  42
}
"""), "破棄済\n採用済\n畳み込み\n失敗済\n入口の後始末\n", "選別に失敗", 32),
        (source("iter-filter-source-panic", """
fn next_item() -> Option<Int64> {
  defer { std.io.println("生成の後始末") }
  Some([2][1])
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(|item: Int64| { std.io.println("未到達"); true })
    |> std.collections.iter.fold(0, |acc: Int64, item: Int64| { acc + item })
}
"""), "生成の後始末\n入口の後始末\n", "array index is out of range", None),
        (source("iter-filter-nested-terminal", """
fn paired(value: Int64) -> Bool {
  let answer = Generator.from_fn(|| Some(value))
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(|n: Int64| { n > 0 })
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(0, |acc: Int64, n: Int64| { acc + n })
  answer == 4
}
fn main() -> Int64 {
  Generator.from_fn(|| Some(2))
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(paired)
    |> std.collections.iter.take(2)
    |> std.collections.iter.fold(38, |acc: Int64, n: Int64| { acc + n })
}
"""), "", None, None),
        (source("iter-filter-chained", """
fn main() -> Int64 {
  let answer = std.collections.list.singleton(3)
    |> std.collections.list.push_front(2)
    |> std.collections.list.push_front(1)
    |> std.collections.list.iter
    |> std.collections.iter.filter(|n: Int64| { n > 1 })
    |> std.collections.iter.map(|n: Int64| { n + 39 })
    |> std.collections.iter.filter(|n: Int64| { n > 41 })
    |> std.collections.iter.fold(0, |acc: Int64, n: Int64| { acc + n })
  answer
}
"""), "", None, None),
    )
    verify_panic_cases(cases, BACKENDS)


def verify_iter_try_fold():
    cases = (
        (source("iter-try-fold-short", """
fn next_item() -> Option<Int64> { std.io.println("生成"); Some(2) }
fn stop(acc: Int64, value: Int64) -> Result<Int64, Str> {
  std.io.println("畳み込み")
  Err("中断")
}
fn main() -> Int64 {
  let result = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(3)
    |> std.collections.iter.try_fold(0, stop)
  match result { | Err(reason) -> { std.io.println(reason); 42 } | _ -> 2 }
}
"""), "生成\n畳み込み\n中断\n", None, None),
        (source("iter-try-fold-empty", """
fn next_item() -> Option<Int64> { panic("未到達の取得") }
fn never_step(acc: UInt8, item: Int64) -> Result<UInt8, Str> { panic("未到達の畳み込み") }
fn main() -> Int64 {
  let result = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(0)
    |> std.collections.iter.try_fold(250 as UInt8, never_step)
  match result { | Ok(value) -> (value as Int64) - 208 | _ -> 2 }
}
"""), "", None, None),
        (source("iter-try-fold-null", """
fn update(acc: Option<Str>, item: Int64) -> Result<Option<Str>, Str> {
  match acc {
    | None -> { std.io.println("None を保持"); Ok(None) }
    | Some(_) -> Err("想定外の値")
  }
}
fn main() -> Int64 {
  let initial: Option<Str> = None
  let result = Generator.from_fn(|| Some(2))
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.try_fold(initial, update)
  match result { | Ok(None) -> 42 | _ -> 2 }
}
"""), "None を保持\nNone を保持\n", None, None),
        (source("iter-try-fold-owned-err", """
fn update(acc: Str, value: Str) -> Result<Str, Str> {
  std.io.println(value)
  if value == "失敗" { Err(acc + value) } else { Ok(acc + value) }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton("未" + "到達")
    |> std.collections.list.push_front("失" + "敗")
    |> std.collections.list.push_front("前" + "半")
    |> std.collections.list.iter
    |> std.collections.iter.try_fold("開" + "始", update)
  match result {
    | Err(reason) -> { std.io.println(reason); if reason == "開始前半失敗" { 42 } else { 2 } }
    | _ -> 1
  }
}
"""), "前半\n失敗\n開始前半失敗\n", None, 21),
        (source("iter-try-fold-owned-ok", """
use std.collections.iter as Iter

fn update(acc: Str, value: Str) -> Result<Str, Str> { Ok(acc + value) }
fn main() -> Int64 {
  let result = std.collections.list.singleton("取" + "得")
    |> std.collections.list.iter
    |> Iter.map(|item: Str| { item + "済" })
    |> Iter.try_fold("収" + "集", update)
  match result {
    | Ok(value) -> { std.io.println(value); if value == "収集取得済" { 42 } else { 2 } }
    | _ -> 1
  }
}
"""), "収集取得済\n", None, 17),
        (source("iter-try-fold-predicate-panic", """
fn next_item() -> Option<Int64> {
  std.io.println("生成")
  Some(2)
}
fn accept(item: Int64) -> Bool {
  defer { std.io.println("判定の後始末") }
  panic("判定に失敗")
}
fn update(acc: Int64, item: Int64) -> Result<Int64, Str> {
  std.io.println("未到達")
  Ok(acc + item)
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.filter(accept)
    |> std.collections.iter.try_fold(0, update)
  match result { | Ok(value) -> value | _ -> 42 }
}
"""), "生成\n判定の後始末\n入口の後始末\n", "判定に失敗", None),
        (source("iter-try-fold-callback-panic", """
fn update(acc: Str, value: Str) -> Result<Str, Str> {
  defer { std.io.println(value) }
  if value == "失敗" { panic("畳み込みに失敗") } else { Ok(acc + value) }
}
fn run_fold() -> Result<Str, Str> {
  defer { std.io.println("走査の後始末") }
  std.collections.list.singleton("未" + "到達")
    |> std.collections.list.push_front("失" + "敗")
    |> std.collections.list.push_front("前" + "半")
    |> std.collections.list.iter
    |> std.collections.iter.try_fold("開" + "始", update)
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = run_fold()
  std.io.println("未到達")
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "前半\n失敗\n走査の後始末\n入口の後始末\n", "畳み込みに失敗", 18),
        (source("iter-try-fold-generator-panic", """
fn next_item() -> Option<Int64> {
  defer { std.io.println("生成の後始末") }
  Some([2][1])
}
fn update(acc: Int64, value: Int64) -> Result<Int64, Str> {
  std.io.println("未到達")
  Ok(acc + value)
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.try_fold(0, update)
  match result { | Ok(value) -> value | _ -> 42 }
}
"""), "生成の後始末\n入口の後始末\n", "array index is out of range", None),
    )
    verify_panic_cases(cases, BACKENDS)


def verify_iter_collect_list():
    cases = (
        (source("iter-collect-list-order", """
use std.collections.iter as Iter
fn collect(source: Iter<Int64>) -> Result<CollectOutcome<List<Int64>>, CollectError> {
  Iter.collect_list(source)
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(2)
    |> std.collections.list.push_front(4)
    |> std.collections.list.iter
    |> collect
  match result {
    | Ok(outcome) -> outcome.value
        |> std.collections.list.iter
        |> Iter.fold(0, |acc: Int64, n: Int64| { 10 * acc + n })
    | Err(error) -> match error.kind {
        | CollectErrorKind::IteratorFailure -> 3
        | _ -> 2
      }
  }
}
"""), "", None, None),
        (source("iter-collect-list-audit", """
fn check(metadata: Map<Str, Json>, fields: (Option<Str>, Option<Json>, Option<Str>)) -> Int64 {
  match fields { | (None, None, None) -> 42 | _ -> 2 }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(3)
    |> std.collections.list.iter
    |> std.collections.iter.collect_list
  match result {
    | Ok(outcome) -> {
        let audit = outcome.audit
        check(audit.metadata, (audit.audit_id, audit.change_set, audit.capability))
      }
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-list-empty", """
fn never_called() -> Option<UInt8> { panic("空列で生成器が呼ばれた") }
fn main() -> Int64 {
  let result = Generator.from_fn(never_called)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(0)
    |> std.collections.iter.collect_list
  match result {
    | Ok(outcome) -> outcome.value
        |> std.collections.list.iter
        |> std.collections.iter.fold(42, |acc: Int64, item: UInt8| { 2 })
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-list-null-element", """
fn append(acc: Int64, item: Option<Int64>) -> Int64 {
  match item { | None -> 10 * acc + 4 | Some(n) -> 10 * acc + n }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(Some(2))
    |> std.collections.list.push_front(None)
    |> std.collections.list.iter
    |> std.collections.iter.collect_list
  match result {
    | Ok(outcome) -> outcome.value
        |> std.collections.list.iter
        |> std.collections.iter.fold(0, append)
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-list-owned", """
fn gather(tail: Str) -> Result<CollectOutcome<List<Str>>, CollectError> {
  std.collections.list.singleton("二" + tail)
    |> std.collections.list.push_front("一" + tail)
    |> std.collections.list.iter
    |> std.collections.iter.map(|item: Str| { item + "追加" })
    |> std.collections.iter.collect_list
}
fn main() -> Int64 {
  match gather("番") {
    | Ok(outcome) -> {
        let text = outcome.value |> std.collections.list.iter
          |> std.collections.iter.fold("", |acc: Str, item: Str| { acc + item })
        std.io.println(text)
        if text == "一番追加二番追加" { 42 } else { 2 }
      }
    | _ -> 1
  }
}
"""), "一番追加二番追加\n", None, {"llvm": 32, "qbe": 29, "cranelift": 29}),
        (source("iter-collect-list-map-panic", """
fn convert(value: Str) -> Str {
  defer { std.io.println(value) }
  if value == "失敗" { panic("収集前の変換に失敗") } else { value + "収集済み" }
}
fn gather() -> Int64 {
  defer { std.io.println("収集の後始末") }
  let result = std.collections.list.singleton("何" + "も起きない")
    |> std.collections.list.push_front("失" + "敗")
    |> std.collections.list.push_front("成" + "功")
    |> std.collections.list.iter
    |> std.collections.iter.map(convert)
    |> std.collections.iter.collect_list
  match result { | Ok(_) -> 42 | _ -> 2 }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  gather()
}
"""), "成功\n失敗\n収集の後始末\n入口の後始末\n", "収集前の変換に失敗", 16),
        (source("iter-collect-list-filter-panic", """
fn accept(value: Str) -> Bool {
  defer { std.io.println(value) }
  if value == "失敗" { panic("収集前の選別に失敗") } else { value != "除外" }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = std.collections.list.singleton("失" + "敗")
    |> std.collections.list.push_front("成" + "功")
    |> std.collections.list.push_front("除" + "外")
    |> std.collections.list.iter
    |> std.collections.iter.filter(accept)
    |> std.collections.iter.collect_list
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "除外\n成功\n失敗\n入口の後始末\n", "収集前の選別に失敗", 16),
        (source("iter-collect-list-generator-panic", """
fn next_item() -> Option<Int64> {
  defer { std.io.println("生成の後始末") }
  panic("収集前の生成に失敗")
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.collect_list
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "生成の後始末\n入口の後始末\n", "収集前の生成に失敗", None),
        (source("iter-collect-list-nested", """
fn collect_inner(n: Int64) -> List<Int64> {
  let result = Generator.from_fn(|| Some(n))
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.collect_list
  match result { | Ok(outcome) -> outcome.value | _ -> std.collections.list.empty() }
}
fn add_inner(acc: Int64, values: List<Int64>) -> Int64 {
  values |> std.collections.list.iter
    |> std.collections.iter.fold(acc, |sum: Int64, n: Int64| { sum + n })
}
fn main() -> Int64 {
  let result = Generator.from_fn(|| Some(2))
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(2)
    |> std.collections.iter.map(collect_inner)
    |> std.collections.iter.collect_list
  match result {
    | Ok(outcome) -> outcome.value |> std.collections.list.iter |> std.collections.iter.fold(34, add_inner)
    | _ -> 1
  }
}
"""), "", None, None),
    )
    verify_panic_cases(cases, BACKENDS)


def verify_iter_collect_vec():
    cases = (
        (source("iter-collect-vec-order", """
use std.collections.vec as Vector
fn gather(tail: Str) -> Result<CollectOutcome<Vec<Str>>, CollectError> {
  std.collections.list.singleton("二" + tail)
    |> std.collections.list.push_front("一" + tail)
    |> std.collections.list.iter
    |> std.collections.iter.map(|item: Str| { item + "追加" })
    |> std.collections.iter.collect_vec
}
fn main() -> Int64 {
  match gather("番") {
    | Ok(outcome) -> {
      let values = outcome.value
      let other = values
      match Vector.pop(values) {
        | Some(last) -> match Vector.pop(other) {
          | Some(first) -> {
            std.io.println(last)
            std.io.println(first)
            match Vector.pop(values) { | None -> 42 | _ -> 3 }
          }
          | _ -> 2
        }
        | _ -> 1
      }
    }
    | _ -> 4
  }
}
"""), "二番追加\n一番追加\n", None, {"llvm": 23, "qbe": 20, "cranelift": 20}),
        (source("iter-collect-vec-audit", """
fn check(metadata: Map<Str, Json>, fields: (Option<Str>, Option<Json>, Option<Str>)) -> Int64 {
  match fields { | (None, None, None) -> 42 | _ -> 2 }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(3)
    |> std.collections.list.iter
    |> std.collections.iter.collect_vec
  match result {
    | Ok(outcome) -> {
      let audit = outcome.audit
      check(audit.metadata, (audit.audit_id, audit.change_set, audit.capability))
    }
    | Err(error) -> match error.kind {
      | CollectErrorKind::IteratorFailure -> 3
      | _ -> 1
    }
  }
}
"""), "", None, None),
        (source("iter-collect-vec-empty", """
fn never_called() -> Option<UInt8> { panic("空列で生成器が呼ばれた") }
fn main() -> Int64 {
  let result = Generator.from_fn(never_called)
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(0)
    |> std.collections.iter.collect_vec
  match result {
    | Ok(outcome) -> match std.collections.vec.pop(outcome.value) { | None -> 42 | _ -> 2 }
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-vec-null-element", """
fn inspect(values: Vec<Option<Option<Int64>>>) -> Int64 {
  let a = std.collections.vec.pop(values)
  let b = std.collections.vec.pop(values)
  let c = std.collections.vec.pop(values)
  let d = std.collections.vec.pop(values)
  match (a, b, c, d) {
    | (Some(None), Some(Some(None)), Some(Some(Some(n))), None) -> n
    | _ -> 2
  }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(None)
    |> std.collections.list.push_front(Some(None))
    |> std.collections.list.push_front(Some(Some(42)))
    |> std.collections.list.iter
    |> std.collections.iter.collect_vec
  match result { | Ok(outcome) -> inspect(outcome.value) | _ -> 1 }
}
"""), "", None, None),
        (source("iter-collect-vec-growth", """
fn sum(values: Vec<Int64>, acc: Int64) -> Int64 {
  match std.collections.vec.pop(values) {
    | Some(value) -> sum(values, acc + value)
    | None -> acc
  }
}
fn main() -> Int64 {
  let result = Generator.from_fn(|| Some(4))
    |> std.collections.iter.from_generator
    |> std.collections.iter.take(10)
    |> std.collections.iter.collect_vec
  match result { | Ok(outcome) -> sum(outcome.value, 2) | _ -> 1 }
}
"""), "", None, None),
        (source("iter-collect-vec-map-panic", """
fn convert(value: Str) -> Str {
  defer { std.io.println(value) }
  if value == "失敗" { panic("Vec 収集前の変換に失敗") } else { value + "収集済み" }
}
fn gather() -> Int64 {
  defer { std.io.println("収集の後始末") }
  let result = std.collections.list.singleton("何" + "も起きない")
    |> std.collections.list.push_front("失" + "敗")
    |> std.collections.list.push_front("成" + "功")
    |> std.collections.list.iter
    |> std.collections.iter.map(convert)
    |> std.collections.iter.collect_vec
  match result { | Ok(_) -> 42 | _ -> 2 }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  gather()
}
"""), "成功\n失敗\n収集の後始末\n入口の後始末\n", "Vec 収集前の変換に失敗", 17),
        (source("iter-collect-vec-filter-panic", """
fn accept(value: Str) -> Bool {
  defer { std.io.println(value) }
  if value == "失敗" { panic("Vec 収集前の選別に失敗") } else { value != "除外" }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = std.collections.list.singleton("失" + "敗")
    |> std.collections.list.push_front("成" + "功")
    |> std.collections.list.push_front("除" + "外")
    |> std.collections.list.iter
    |> std.collections.iter.filter(accept)
    |> std.collections.iter.collect_vec
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "除外\n成功\n失敗\n入口の後始末\n", "Vec 収集前の選別に失敗", 17),
        (source("iter-collect-vec-generator-panic", """
fn next_item() -> Option<Int64> {
  defer { std.io.println("生成の後始末") }
  panic("Vec 収集前の生成に失敗")
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = Generator.from_fn(next_item)
    |> std.collections.iter.from_generator
    |> std.collections.iter.collect_vec
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "生成の後始末\n入口の後始末\n", "Vec 収集前の生成に失敗", None),
    )
    verify_panic_cases(cases, BACKENDS)

    unsupported = source("iter-collect-vec-unsupported-mut", """
fn main() -> Int64 {
  let result = std.collections.list.singleton(41)
    |> std.collections.list.iter
    |> std.collections.iter.collect_vec
  match result {
    | Ok(outcome) -> {
      let updated = std.collections.vec.push(outcome.value, 42)
      match std.collections.vec.pop(updated) { | Some(value) -> value | _ -> 2 }
    }
    | _ -> 1
  }
}
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"{unsupported.stem}-{backend}", "build", ["--backend", backend], unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert any(d["code"] == "execution.aot.backend_unsupported" and "std.collections.vec.push" in d["message"]
                   for d in outcome["diagnostics"]), outcome
    print("未対応の vec.push を代替構成でオブジェクト生成前に診断", flush=True)


def verify_iter_collect_set():
    cases = (
        (source("iter-collect-set-signed", """
fn place(acc: Int64, item: Int8) -> Int64 {
  if acc == 0 && item == -2 { 1 }
  else if acc == 1 && item == 7 { 42 }
  else { 2 }
}
fn gather() -> Result<CollectOutcome<Set<Int8>>, CollectError> {
  std.collections.list.singleton(7 as Int8)
    |> std.collections.list.push_front(-2 as Int8)
    |> std.collections.list.push_front(7 as Int8)
    |> std.collections.list.iter
    |> std.collections.iter.collect_set
}
fn main() -> Int64 {
  match gather() {
    | Ok(outcome) -> {
      let values = outcome.value
      if std.collections.set.len(values) == 2 && std.collections.set.contains(values, -2 as Int8) {
        values |> std.collections.set.to_list |> std.collections.list.iter |> std.collections.iter.fold(0, place)
      } else { 3 }
    }
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-set-strings", """
use std.collections.set as Sets
fn gather(tail: Str) -> Result<CollectOutcome<Set<Str>>, CollectError> {
  let captured = "甲" + tail
  std.collections.list.singleton(3)
    |> std.collections.list.push_front(2)
    |> std.collections.list.push_front(1)
    |> std.collections.list.iter
    |> std.collections.iter.map(|item: Int64| {
        if item == 1 { captured } else if item == 2 { "甲種" } else { "乙" + tail }
    })
    |> std.collections.iter.collect_set
}
fn main() -> Int64 {
  match gather("種") {
    | Ok(outcome) -> {
      let values = outcome.value
      if Sets.len(values) == 2 && Sets.contains(values, "甲" + "種") && !Sets.contains(values, "未" + "登録") {
        let text = values |> Sets.to_list |> std.collections.list.iter
          |> std.collections.iter.fold("", |acc: Str, item: Str| { acc + item })
        std.io.println(text)
        if text == "乙種甲種" { 42 } else { 2 }
      } else { 3 }
    }
    | _ -> 1
  }
}
"""), "乙種甲種\n", None, {"llvm": 44, "qbe": 41, "cranelift": 41}),
        (source("iter-collect-set-uint32", """
fn place(acc: Int64, item: UInt32) -> Int64 {
  if acc == 0 && item == 1 { 1 }
  else if acc == 1 && item == 4294967295 { 42 }
  else { 2 }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(1 as UInt32)
    |> std.collections.list.push_front(4294967295 as UInt32)
    |> std.collections.list.iter
    |> std.collections.iter.collect_set
  match result {
    | Ok(outcome) -> outcome.value |> std.collections.set.to_list
        |> std.collections.list.iter |> std.collections.iter.fold(0, place)
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-set-bool-char-unit", """
fn chars() -> Int64 {
  let result = std.collections.list.singleton('乙')
    |> std.collections.list.push_front('甲')
    |> std.collections.list.push_front('乙')
    |> std.collections.list.iter |> std.collections.iter.collect_set
  match result {
    | Ok(outcome) -> {
      if std.collections.set.len(outcome.value) == 2 && std.collections.set.contains(outcome.value, '乙') { 20 } else { 1 }
    }
    | _ -> 2
  }
}
fn units() -> Int64 {
  let result = std.collections.list.singleton(())
    |> std.collections.list.push_front(())
    |> std.collections.list.iter |> std.collections.iter.collect_set
  match result { | Ok(outcome) -> std.collections.set.len(outcome.value) | _ -> 2 }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(false)
    |> std.collections.list.push_front(true)
    |> std.collections.list.push_front(false)
    |> std.collections.list.iter |> std.collections.iter.collect_set
  match result {
    | Ok(outcome) -> {
      if std.collections.set.len(outcome.value) == 2 && std.collections.set.contains(outcome.value, false) {
        21 + chars() + units()
      } else { 3 }
    }
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-set-audit-empty", """
fn check(metadata: Map<Str, Json>, fields: (Option<Str>, Option<Json>, Option<Str>)) -> Int64 {
  match fields { | (None, None, None) -> 42 | _ -> 2 }
}
fn never_called() -> Option<Int64> { panic("空列で生成器が呼ばれた") }
fn main() -> Int64 {
  let result = Generator.from_fn(never_called) |> std.collections.iter.from_generator
    |> std.collections.iter.take(0) |> std.collections.iter.collect_set
  match result {
    | Ok(outcome) -> {
      let audit = outcome.audit
      if std.collections.set.len(outcome.value) == 0 && !std.collections.set.contains(outcome.value, 3) {
        check(audit.metadata, (audit.audit_id, audit.change_set, audit.capability))
      } else { 3 }
    }
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-set-map-panic", """
fn convert(item: Int64) -> Str {
  defer { std.io.println("変換の後始末") }
  if item == 3 { panic("集合の変換に失敗") }
  else if item <= 2 { "重" + "複" }
  else { panic("失敗の後に走査した") }
}
fn gather() -> Int64 {
  defer { std.io.println("収集の後始末") }
  let result = std.collections.list.singleton(4)
    |> std.collections.list.push_front(3)
    |> std.collections.list.push_front(2)
    |> std.collections.list.push_front(1)
    |> std.collections.list.iter
    |> std.collections.iter.map(convert)
    |> std.collections.iter.collect_set
  match result { | Ok(_) -> 42 | _ -> 2 }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  gather()
}
"""), "変換の後始末\n変換の後始末\n変換の後始末\n収集の後始末\n入口の後始末\n", "集合の変換に失敗", 20),
        (source("iter-collect-set-filter-panic", """
fn accept(value: Str) -> Bool {
  defer { std.io.println(value) }
  if value == "失敗" { panic("集合の選別に失敗") } else { value != "除外" }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = std.collections.list.singleton("失" + "敗")
    |> std.collections.list.push_front("採" + "用")
    |> std.collections.list.push_front("採" + "用")
    |> std.collections.list.push_front("除" + "外")
    |> std.collections.list.iter
    |> std.collections.iter.filter(accept)
    |> std.collections.iter.collect_set
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "除外\n採用\n採用\n失敗\n入口の後始末\n", "集合の選別に失敗", 23),
        (source("iter-collect-set-generator-panic", """
fn next_item() -> Option<Int64> {
  defer { std.io.println("生成の後始末") }
  panic("集合の生成に失敗")
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let result = Generator.from_fn(next_item) |> std.collections.iter.from_generator
    |> std.collections.iter.collect_set
  match result { | Ok(_) -> 42 | _ -> 2 }
}
"""), "生成の後始末\n入口の後始末\n", "集合の生成に失敗", None),
    )
    verify_panic_cases(cases, BACKENDS)

    for name, value in (("tuple-option", "(1, Some(2))"), ("option", "Some(1)")):
        unsupported = source(f"iter-collect-set-{name}", f"""
fn main() -> Int64 {{
  let result = std.collections.list.singleton({value}) |> std.collections.list.iter |> std.collections.iter.collect_set
  match result {{ | Ok(_) -> 42 | _ -> 2 }}
}}
""")
        for backend in ("qbe", "cranelift"):
            _, outcome = cli(f"{unsupported.stem}-{backend}", "build", ["--backend", backend], unsupported, 1)
            require_stages(outcome, ["frontend"])
            assert any(d["code"] == "execution.aot.backend_unsupported" and "collect_set の要素型" in d["message"]
                       for d in outcome["diagnostics"]), outcome
    print("値比較を保証できない Set の要素型をオブジェクト生成前に診断", flush=True)


def verify_iter_collect_map():
    cases = (
        (source("iter-collect-map-value", """
use std.collections.map as Maps
fn item_order(acc: Int64, pair: (Str, Option<(Str, Int64)>)) -> Int64 {
  match pair {
    | ("乙種", None) -> if acc == 0 { 1 } else { 2 }
    | ("甲種", Some(("保管", 41))) -> if acc == 1 { 42 } else { 3 }
    | _ -> 4
  }
}
fn gather(tail: Str) -> Result<CollectOutcome<Map<Str, Option<(Str, Int64)>>>, CollectError> {
  let key = "甲" + tail
  let value = "保" + "管"
  let pair: (Str, Option<(Str, Int64)>) = ("乙" + tail, None)
  std.collections.list.singleton(pair)
    |> std.collections.list.push_front((key, Some((value, 41))))
    |> std.collections.list.iter |> std.collections.iter.collect_map
}
fn main() -> Int64 {
  match gather("種") {
    | Ok(outcome) -> {
      let map = outcome.value
      if Maps.contains_key(map, "乙" + "種") && !Maps.contains_key(map, "未" + "登録") {
        map |> Maps.to_list |> std.collections.list.iter |> std.collections.iter.fold(0, item_order)
      } else { 5 }
    }
    | _ -> 6
  }
}
"""), "", None, {"llvm": 48, "qbe": 45, "cranelift": 45}),
        (source("iter-collect-map-empty", """
fn never_called() -> Option<(Int64, Str)> { panic("空列から取得した") }
fn main() -> Int64 {
  let result = Generator.from_fn(never_called) |> std.collections.iter.from_generator
    |> std.collections.iter.take(0) |> std.collections.iter.collect_map
  match result {
    | Ok(outcome) -> {
      let audit = outcome.audit
      if std.collections.map.contains_key(outcome.value, 1)
        || std.collections.map.contains_key(audit.metadata, "監査") { 2 }
      else { match (audit.audit_id, audit.change_set, audit.capability) {
        | (None, None, None) -> 42 | _ -> 3
      } }
    }
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-map-duplicate", """
fn item(index: Int64, key: Str) -> (Str, Str) {
  if index == 1 { ("先" + "行", "保" + "管") }
  else if index == 2 { (key, "最" + "初") }
  else if index == 3 { ("共通鍵", "衝" + "突") }
  else { panic("衝突後に取得した") }
}
fn gather(tail: Str) -> Result<CollectOutcome<Map<Str, Str>>, CollectError> {
  let key = "共通" + tail
  std.collections.list.singleton(4) |> std.collections.list.push_front(3)
    |> std.collections.list.push_front(2) |> std.collections.list.push_front(1)
    |> std.collections.list.iter |> std.collections.iter.map(|index: Int64| { item(index, key) })
    |> std.collections.iter.collect_map
}
fn main() -> Int64 {
  match gather("鍵") {
    | Err(error) -> {
      match (error.kind, error.key, error.detail, error.capability) {
        | (DuplicateKey, Some("共通鍵"), None, None) -> {
          let audit = error.audit
          if std.collections.map.contains_key(audit.metadata, "監査") { 2 }
          else { match (audit.audit_id, audit.change_set, audit.capability) {
            | (None, None, None) -> {
              std.io.println(error.message)
              42
            }
            | _ -> 3
          } }
        }
        | _ -> 4
      }
    }
    | _ -> 1
  }
}
"""), "collector rejected duplicate key\n", None, {"llvm": 57, "qbe": 54, "cranelift": 54}),
        (source("iter-collect-map-pull-order", """
fn item() -> Option<(Str, Int64)> { std.io.println("取得"); Some(("鍵", 1)) }
fn main() -> Int64 {
  let result = Generator.from_fn(item) |> std.collections.iter.from_generator
    |> std.collections.iter.take(3) |> std.collections.iter.collect_map
  match result { | Err(_) -> 42 | _ -> 2 }
}
"""), "取得\n取得\n", None, None),
        (source("iter-collect-map-key-text", """
fn wide_key() -> Int64 {
  let pair = (4294967295 as UInt32, 2)
  let result = std.collections.list.singleton(pair) |> std.collections.list.push_front(pair)
    |> std.collections.list.iter |> std.collections.iter.collect_map
  match result { | Err(error) -> match error.key { | Some("4294967295") -> 10 | _ -> 1 } | _ -> 2 }
}
fn unit_key() -> Int64 {
  let result = std.collections.list.singleton(((), 1))
    |> std.collections.list.push_front(((), 2))
    |> std.collections.list.iter |> std.collections.iter.collect_map
  match result { | Err(error) -> match error.key { | Some("()") -> 10 | _ -> 1 } | _ -> 2 }
}
fn bool_key() -> Int64 {
  let result = std.collections.list.singleton((false, 1))
    |> std.collections.list.push_front((false, 2))
    |> std.collections.list.iter |> std.collections.iter.collect_map
  match result { | Err(error) -> match error.key { | Some("false") -> 10 | _ -> 1 } | _ -> 2 }
}
fn char_key() -> Int64 {
  let result = std.collections.list.singleton(('鍵', 1))
    |> std.collections.list.push_front(('鍵', 2))
    |> std.collections.list.iter |> std.collections.iter.collect_map
  match result { | Err(error) -> match error.key { | Some("鍵") -> 10 | _ -> 1 } | _ -> 2 }
}
fn main() -> Int64 {
  let result = std.collections.list.singleton((-2 as Int8, 1))
    |> std.collections.list.push_front((-2 as Int8, 2))
    |> std.collections.list.iter |> std.collections.iter.collect_map
  match result {
    | Err(error) -> match error.key {
      | Some("-2") -> 2 + wide_key() + unit_key() + bool_key() + char_key()
      | _ -> 3
    }
    | _ -> 4
  }
}
"""), "", None, None),
        (source("iter-collect-map-map-panic", """
fn convert(value: Int64) -> (Str, Str) {
  defer { std.io.println("変換の後始末") }
  if value == 1 { ("保" + "持", "中" + "身") }
  else { panic("Map の変換に失敗") }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = std.collections.list.singleton(2) |> std.collections.list.push_front(1)
    |> std.collections.list.iter |> std.collections.iter.map(convert)
    |> std.collections.iter.collect_map
  std.io.println("収集を継続")
  42
}
"""), "変換の後始末\n変換の後始末\n入口の後始末\n", "Map の変換に失敗", 16),
        (source("iter-collect-map-filter-panic", """
fn accept(pair: (Str, Str)) -> Bool {
  defer { std.io.println("選別の後始末") }
  let (key, _) = pair
  if key == "破棄" { panic("Map の選別に失敗") } else { true }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = std.collections.list.singleton(("破" + "棄", "候" + "補"))
    |> std.collections.list.push_front(("保" + "持", "中" + "身"))
    |> std.collections.list.iter |> std.collections.iter.filter(accept)
    |> std.collections.iter.collect_map
  std.io.println("収集を継続")
  42
}
"""), "選別の後始末\n選別の後始末\n入口の後始末\n", "Map の選別に失敗", 20),
        (source("iter-collect-map-generator-panic", """
fn from_source() -> Option<(Str, Str)> {
  let text = "生成器の" + "後始末"
  defer { std.io.println(text) }
  panic("Map の生成に失敗")
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = Generator.from_fn(from_source) |> std.collections.iter.from_generator |> std.collections.iter.collect_map
  std.io.println("収集を継続")
  42
}
"""), "生成器の後始末\n入口の後始末\n", "Map の生成に失敗", 5),
    )
    verify_panic_cases(cases, ("llvm", "qbe", "cranelift"))
    for name, key in (("tuple-option", "(1, Some(2))"), ("option", "Some(1)")):
        unsupported = source(f"iter-collect-map-{name}", f"""
fn main() -> Int64 {{
  let result = std.collections.list.singleton(({key}, 1))
    |> std.collections.list.iter |> std.collections.iter.collect_map
  match result {{ | Ok(_) -> 42 | _ -> 2 }}
}}
""")
        for backend in ("qbe", "cranelift"):
            label = f"{unsupported.stem}-{backend}"
            artifacts = WORK / f"artifact-{label}"
            _, outcome = cli(label, "build", ["--backend", backend, "--keep-artifacts", artifacts], unsupported, 1)
            completed = [event["stage"] for event in outcome["audit"] if event["event"] == "execution.stage_completed"]
            assert completed == ["frontend"] and not (artifacts / "module.o").exists(), outcome
            assert any(d["code"] == "execution.aot.backend_unsupported" and "collect_map のキー型" in d["message"]
                       for d in outcome["diagnostics"]), outcome
    print("値比較を保証できない Map のキー型をオブジェクト生成前に診断", flush=True)


def verify_iter_collect_table():
    cases = (
        (source("iter-collect-table-order", """
fn gather(suffix: Str) -> Iter<(Str, Option<Str>)> {
  let first: (Str, Option<Str>) = ("z" + suffix, Some("内" + "側"))
  let second: (Str, Option<Str>) = ("a" + suffix, None)
  let result = std.collections.list.singleton(second)
    |> std.collections.list.push_front(first)
    |> std.collections.list.iter |> std.collections.iter.collect_table
  match result {
    | Ok(outcome) -> match (outcome.audit.audit_id, outcome.audit.change_set, outcome.audit.capability) {
      | (None, None, None) -> std.collections.table.iter(outcome.value)
      | _ -> panic("予期しない監査情報")
    }
    | _ -> panic("収集に失敗")
  }
}
fn check(index: Int64, pair: (Str, Option<Str>)) -> Int64 {
  match pair {
    | ("z鍵", Some("内側")) -> if index == 0 { 1 } else { -1 }
    | ("a鍵", None) -> if index == 1 { 42 } else { -1 }
    | _ -> -1
  }
}
fn main() -> Int64 {
  gather("鍵") |> std.collections.iter.fold(0, check)
}
"""), "", None, {"llvm": 40, "qbe": 37, "cranelift": 37}),
        (source("iter-collect-table-empty", """
fn fail() -> Option<(Int64, Str)> { panic("空列から取得した") }
fn main() -> Int64 {
  let result = Generator.from_fn(fail) |> std.collections.iter.from_generator
    |> std.collections.iter.take(0) |> std.collections.iter.collect_table
  match result {
    | Ok(outcome) -> std.collections.table.iter(outcome.value)
      |> std.collections.iter.fold(42, |acc: Int64, item: (Int64, Str)| { acc - 1 })
    | _ -> 1
  }
}
"""), "", None, None),
        (source("iter-collect-table-vs-map-order", """
fn concat(text: Str, pair: (Str, Int64)) -> Str {
  let (key, _) = pair
  text + key
}
fn main() -> Int64 {
  let result = std.collections.list.singleton(("a", 20))
    |> std.collections.list.push_front(("z", 22))
    |> std.collections.list.iter |> std.collections.iter.collect_table
  match result {
    | Ok(outcome) -> {
      let table = outcome.value
      let visit = table |> std.collections.table.iter |> std.collections.iter.fold("", concat)
      let sorted = table |> std.collections.table.to_map |> std.collections.map.to_list
         |> std.collections.list.iter |> std.collections.iter.fold("", concat)
      std.io.println(visit)
      std.io.println(sorted)
      if visit == "za" && sorted == "az" { 42 } else { 3 }
    }
    | _ -> 2
  }
}
"""), "za\naz\n", None, None),
        (source("iter-collect-table-duplicate", """
fn item() -> Option<(Str, Str)> {
  std.io.println("取得")
  Some(("共通" + "鍵", "中" + "身"))
}
fn main() -> Int64 {
  let result = Generator.from_fn(item) |> std.collections.iter.from_generator
    |> std.collections.iter.take(3) |> std.collections.iter.collect_table
  match result {
    | Err(error) -> match (error.kind, error.key, error.detail, error.capability) {
      | (DuplicateKey, Some("共通鍵"), None, None) -> {
        let audit = error.audit
        if std.collections.map.contains_key(audit.metadata, "監査") { 3 }
        else { match (audit.audit_id, audit.change_set, audit.capability) {
          | (None, None, None) -> 42 | _ -> 4
        } }
      }
      | _ -> 2
    }
    | _ -> 1
  }
}
"""), "取得\n取得\n", None, {"llvm": 42, "qbe": 39, "cranelift": 39}),
        (source("iter-collect-table-key-text", """
fn main() -> Int64 {
  let result = std.collections.list.singleton((-2 as Int8, 1))
    |> std.collections.list.push_front((-2 as Int8, 2))
    |> std.collections.list.iter |> std.collections.iter.collect_table
  match result {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some("-2")) -> 42
      | _ -> 3
    }
    | _ -> 2
  }
}
"""), "", None, None),
        (source("iter-collect-table-map-panic", """
fn convert(value: Int64) -> (Str, Str) {
  defer { std.io.println("変換の後始末") }
  if value == 1 { ("保" + "持", "中" + "身") }
  else { panic("Table の変換に失敗") }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = std.collections.list.singleton(2) |> std.collections.list.push_front(1)
    |> std.collections.list.iter |> std.collections.iter.map(convert)
    |> std.collections.iter.collect_table
  std.io.println("収集を継続")
  42
}
"""), "変換の後始末\n変換の後始末\n入口の後始末\n", "Table の変換に失敗", 17),
        (source("iter-collect-table-filter-panic", """
fn gather() -> Iter<(Str, Str)> {
  let result = std.collections.list.singleton(("破" + "棄", "候" + "補"))
    |> std.collections.list.push_front(("保" + "持", "中" + "身"))
    |> std.collections.list.iter |> std.collections.iter.collect_table
  match result {
    | Ok(outcome) -> std.collections.table.iter(outcome.value)
    | _ -> panic("最初の収集に失敗")
  }
}
fn accept(pair: (Str, Str)) -> Bool {
  defer { std.io.println("選別の後始末") }
  let (key, _) = pair
  if key == "破棄" { panic("Table の選別に失敗") } else { true }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = gather() |> std.collections.iter.filter(accept) |> std.collections.iter.collect_table
  std.io.println("収集を継続")
  42
}
"""), "選別の後始末\n選別の後始末\n入口の後始末\n", "Table の選別に失敗", {"llvm": 43, "qbe": 40, "cranelift": 40}),
        (source("iter-collect-table-generator-panic", """
fn fail() -> Option<(Str, Str)> {
  let message = "生成器の" + "後始末"
  defer { std.io.println(message) }
  panic("Table の生成に失敗")
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = Generator.from_fn(fail) |> std.collections.iter.from_generator |> std.collections.iter.collect_table
  std.io.println("収集を継続")
  42
}
"""), "生成器の後始末\n入口の後始末\n", "Table の生成に失敗", 6),
    )
    verify_panic_cases(cases, ("llvm", "qbe", "cranelift"))
    for name, key in (("tuple-option", "(1, Some(2))"), ("option", "Some(1)")):
        unsupported = source(f"iter-collect-table-{name}", f"""
fn main() -> Int64 {{
  let result = std.collections.list.singleton(({key}, 1))
    |> std.collections.list.iter |> std.collections.iter.collect_table
  match result {{ | Ok(_) -> 42 | _ -> 2 }}
}}
""")
        for backend in ("qbe", "cranelift"):
            label = f"{unsupported.stem}-{backend}"
            artifacts = WORK / f"artifact-{label}"
            _, outcome = cli(label, "build", ["--backend", backend, "--keep-artifacts", artifacts], unsupported, 1)
            completed = [event["stage"] for event in outcome["audit"] if event["event"] == "execution.stage_completed"]
            assert completed == ["frontend"] and not (artifacts / "module.o").exists(), outcome
            assert any(d["code"] == "execution.aot.backend_unsupported" and "collect_table のキー型" in d["message"]
                       for d in outcome["diagnostics"]), outcome
    print("値比較を保証できない Table のキー型をオブジェクト生成前に診断", flush=True)


def verify_unsigned_collection_keys():
    keys = """
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table
use std.encode.json as Json

fn maximum() -> UInt64 { 18446744073709551615 }
fn boundary() -> UInt64 { 9223372036854775808 }
fn signed_maximum() -> UInt64 { 9223372036854775807 }
fn pairs() -> List<(UInt64, Int64)> {
  List.singleton((0 as UInt64, 4))
    |> List.push_front((signed_maximum(), 3))
    |> List.push_front((maximum(), 2))
    |> List.push_front((boundary(), 1))
}
fn signed_boundary_order(index: Int64, pair: (UInt64, Int64)) -> Int64 {
  match pair {
    | (0, 4) -> if index == 0 { 1 } else { -1 }
    | (9223372036854775807, 3) -> if index == 1 { 2 } else { -1 }
    | (9223372036854775808, 1) -> if index == 2 { 3 } else { -1 }
    | (18446744073709551615, 2) -> if index == 3 { 42 } else { -1 }
    | _ -> -1
  }
}
"""
    cases = [
        (source("uint64-map-order", keys + """
fn main() -> Int64 {
  match pairs() |> List.iter |> Iter.collect_map {
    | Ok(outcome) -> {
      let map = outcome.value
      if Map.contains_key(map, maximum()) && Map.contains_key(map, boundary())
          && Map.contains_key(map, 0 as UInt64) && !Map.contains_key(map, 1 as UInt64) {
        map |> Map.to_list |> List.iter |> Iter.fold(0, signed_boundary_order)
      } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
        (source("uint64-set-order", keys + """
fn order(index: Int64, key: UInt64) -> Int64 {
  if index == 0 && key == 0 { 1 }
  else if index == 1 && key == signed_maximum() { 2 }
  else if index == 2 && key == boundary() { 3 }
  else if index == 3 && key == maximum() { 42 }
  else { -1 }
}
fn main() -> Int64 {
  let captured = maximum()
  let input = List.singleton(0) |> List.push_front(1)
    |> List.push_front(2) |> List.push_front(3) |> List.push_front(2)
  let values = input |> List.iter |> Iter.map(|item: Int64| {
    if item == 0 { 0 as UInt64 }
    else if item == 1 { boundary() }
    else if item == 2 { captured }
    else { signed_maximum() }
  }) |> Iter.collect_set
  match values {
    | Ok(outcome) -> {
      let set = outcome.value
      if Set.len(set) == 4 && Set.contains(set, maximum()) && Set.contains(set, boundary())
          && !Set.contains(set, 1 as UInt64) {
        set |> Set.to_list |> List.iter |> Iter.fold(0, order)
      } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
        (source("uint64-table-order", keys + """
fn insertion_order(index: Int64, pair: (UInt64, Int64)) -> Int64 {
  match pair {
    | (9223372036854775808, 1) -> if index == 0 { 1 } else { -1 }
    | (18446744073709551615, 2) -> if index == 1 { 2 } else { -1 }
    | (9223372036854775807, 3) -> if index == 2 { 3 } else { -1 }
    | (0, 4) -> if index == 3 { 42 } else { -1 }
    | _ -> -1
  }
}
fn main() -> Int64 {
  match pairs() |> List.iter |> Iter.collect_table {
    | Ok(outcome) -> {
      let table = outcome.value
      let in_order = table |> Table.iter |> Iter.fold(0, insertion_order)
      if in_order == 42 {
        table |> Table.to_map |> Map.to_list |> List.iter |> Iter.fold(0, signed_boundary_order)
      } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
    ]
    for label, collect in (
        ("map", "input |> List.iter |> Iter.collect_map"),
        ("table", "input |> List.iter |> Iter.collect_table"),
        ("from-pairs", "input |> Map.from_pairs"),
    ):
        cases.append((source(f"uint64-{label}-duplicate", keys + r"""
fn main() -> Int64 {
  let input = List.singleton((maximum(), 1))
    |> List.push_front((boundary(), 2))
    |> List.push_front((maximum(), 3))
  match COLLECT {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> {
        std.io.println(text)
        if Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key")) == "\"18446744073709551615\""
        { 42 } else { 5 }
      }
      | _ -> 3
    }
    | _ -> 2
  }
}
""".replace("COLLECT", collect)), "18446744073709551615\n"))

    verify_collection_key_cases(cases)


def verify_float_collection_keys():
    common = """
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table
use std.encode.json as Json

fn zero() -> FLOAT_TYPE { 0.0 as FLOAT_TYPE }
fn negative_zero() -> FLOAT_TYPE { -zero() }
fn infinity() -> FLOAT_TYPE { (1.0 as FLOAT_TYPE) / zero() }
fn negative_infinity() -> FLOAT_TYPE { -infinity() }
fn nan() -> FLOAT_TYPE { zero() / zero() }
fn entries() -> List<(FLOAT_TYPE, Int64)> {
  let same_nan = nan()
  List.singleton((same_nan, 6))
    |> List.push_front((infinity(), 4))
    |> List.push_front((-1.0 as FLOAT_TYPE, 2))
    |> List.push_front((same_nan, 5))
    |> List.push_front((negative_infinity(), 1))
    |> List.push_front((negative_zero(), 3))
}
fn append_digit(acc: Int64, pair: (FLOAT_TYPE, Int64)) -> Int64 {
  let (_, digit) = pair
  acc * 10 + digit
}
fn key_order(map: Map<FLOAT_TYPE, Int64>) -> Bool {
  let order = map |> Map.to_list |> List.iter |> Iter.fold(0, append_digit)
  order == 123456 || order == 561234
}
"""
    cases = []
    for ty in ("Float32", "Float64"):
        def fixture(name, body):
            return source(f"{ty.lower()}-{name}", (common + body).replace("FLOAT_TYPE", ty))

        cases.extend((
            (fixture("map-order", """
fn main() -> Int64 {
  match entries() |> List.iter |> Iter.collect_map {
    | Ok(outcome) -> {
      let map = outcome.value
      if Map.contains_key(map, zero()) && Map.contains_key(map, negative_zero())
          && !Map.contains_key(map, nan()) && key_order(map) { 42 } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
            (fixture("set-order", """
fn append_key(acc: Int64, key: FLOAT_TYPE) -> Int64 {
  let digit =
    if key != key { 5 }
    else if key == negative_infinity() { 1 }
    else if key == zero() && (1.0 as FLOAT_TYPE) / key == negative_infinity() { 2 }
    else if key == (1.0 as FLOAT_TYPE) { 3 }
    else if key == infinity() { 4 }
    else { 9 }
  acc * 10 + digit
}
fn main() -> Int64 {
  let same_nan = nan()
  let items = List.singleton(same_nan)
    |> List.push_front(negative_zero())
    |> List.push_front(infinity())
    |> List.push_front(same_nan)
    |> List.push_front(zero())
    |> List.push_front(negative_infinity())
    |> List.push_front(1.0 as FLOAT_TYPE)
  match items |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
      let set = outcome.value
      if Set.len(set) == 6 && Set.contains(set, zero()) && Set.contains(set, negative_zero())
          && !Set.contains(set, same_nan) {
        let order = set |> Set.to_list |> List.iter |> Iter.fold(0, append_key)
        if order == 123455 || order == 551234 { 42 } else { 2 }
      } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
            (fixture("table-order", """
fn main() -> Int64 {
  match entries() |> List.iter |> Iter.collect_table {
    | Ok(outcome) -> {
      let table = outcome.value
      let order = table |> Table.iter |> Iter.fold(0, append_digit)
      if order != 315246 { 5 }
      else if key_order(Table.to_map(table)) { 42 } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
        ))
        for name, collect, first, last, expected_text in (
            ("map-zero", "input |> List.iter |> Iter.collect_map", "zero()", "negative_zero()", "-0"),
            ("table-zero", "input |> List.iter |> Iter.collect_table", "negative_zero()", "zero()", "0"),
            ("from-pairs-infinite", "input |> Map.from_pairs", "infinity()", "infinity()", "inf"),
        ):
            body = r"""
fn main() -> Int64 {
  let input = List.singleton((LAST_KEY, 3))
    |> List.push_front((nan(), 2))
    |> List.push_front((FIRST_KEY, 1))
  match COLLECT_EXPR {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> {
        std.io.println(text)
        if Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key")) == "\"EXPECTED_TEXT\""
        { 42 } else { 2 }
      }
      | _ -> 3
    }
    | _ -> 4
  }
}
"""
            body = (body.replace("COLLECT_EXPR", collect).replace("FIRST_KEY", first)
                    .replace("LAST_KEY", last).replace("EXPECTED_TEXT", expected_text))
            cases.append((fixture(name, body), expected_text + "\n"))

    verify_collection_key_cases(cases)


def verify_tuple_collection_keys():
    imports = """
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table
use std.encode.json as Json
"""
    order = imports + """
fn key(outer: UInt64, inner: Int64, suffix: Str) -> (UInt64, (Int64, Str)) {
  (outer, (inner, "鍵" + suffix))
}
fn pairs() -> List<((UInt64, (Int64, Str)), Int64)> {
  let maximum: UInt64 = 18446744073709551615
  List.singleton((key(10 as UInt64, 0, "三"), 3))
    |> List.push_front((key(2 as UInt64, 12, "二"), 2))
    |> List.push_front((key(2 as UInt64, 3, "一"), 1))
    |> List.push_front((key(maximum, -1, "四"), 4))
}
fn append_rank(acc: Int64, pair: ((UInt64, (Int64, Str)), Int64)) -> Int64 {
  let (_, rank) = pair
  acc * 10 + rank
}
"""
    cases = [
        (source("tuple-map-order", order + """
fn main() -> Int64 {
  match pairs() |> List.iter |> Iter.collect_map {
    | Ok(outcome) -> {
      let map = outcome.value
      if Map.contains_key(map, key(2 as UInt64, 3, "一"))
          && !Map.contains_key(map, key(2 as UInt64, 3, "二")) {
        let digits = map |> Map.to_list |> List.iter |> Iter.fold(0, append_rank)
        if digits == 1234 { 42 } else { 2 }
      } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
        (source("tuple-table-order", order + """
fn main() -> Int64 {
  match pairs() |> List.iter |> Iter.collect_table {
    | Ok(outcome) -> {
      let table = outcome.value
      let visited = table |> Table.iter |> Iter.fold(0, append_rank)
      let ordered = table |> Table.to_map |> Map.to_list |> List.iter |> Iter.fold(0, append_rank)
      if visited == 4123 && ordered == 1234 { 42 } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
        (source("tuple-set-float-members", imports + """
fn zero() -> Float64 { 0.0 }
fn negative_zero() -> Float64 { -zero() }
fn append_rank(acc: Int64, key: (Float64, Int64)) -> Int64 {
  let (number, index) = key
  let digit = if number != number { 3 }
    else if 1.0 / number == -(1.0 / zero()) { index }
    else { 9 }
  acc * 10 + digit
}
fn main() -> Int64 {
  let nan = zero() / zero()
  let values = List.singleton((nan, 3))
    |> List.push_front((zero(), 1))
    |> List.push_front((nan, 3))
    |> List.push_front((negative_zero(), 1))
    |> List.push_front((zero(), 1))
    |> List.push_front((negative_zero(), 2))
  match values |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
      let set = outcome.value
      if Set.len(set) == 4 && Set.contains(set, (zero(), 1))
          && Set.contains(set, (negative_zero(), 1)) && !Set.contains(set, (nan, 3)) {
        let digits = set |> Set.to_list |> List.iter |> Iter.fold(0, append_rank)
        if digits == 1233 || digits == 3312 { 42 } else { 2 }
      } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
    ]
    for name, collect in (
        ("tuple-map-duplicate", "input |> List.iter |> Iter.collect_map"),
        ("tuple-table-duplicate", "input |> List.iter |> Iter.collect_table"),
        ("tuple-from-pairs-duplicate", "input |> Map.from_pairs"),
    ):
        cases.append((source(name, imports + r"""
fn key(suffix: Str) -> (Str, (), (Int64, UInt32)) {
  ("甲" + suffix, (), (7, 4294967295 as UInt32))
}
fn main() -> Int64 {
  let input = List.singleton((key("鍵"), 3))
    |> List.push_front((key("別"), 2))
    |> List.push_front((key("鍵"), 1))
  match COLLECT_EXPR {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> {
        std.io.println(text)
        if Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key")) == "\"(甲鍵, (), (7, 4294967295))\""
        { 42 } else { 2 }
      }
      | _ -> 3
    }
    | _ -> 4
  }
}
""".replace("COLLECT_EXPR", collect)), "(甲鍵, (), (7, 4294967295))\n"))

    verify_collection_key_cases(cases)


def verify_record_collection_keys():
    imports = """
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table
use std.encode.json as Json
"""
    ordered = imports + """
type Detail = { text: Str, rank: Int64 }
type Key = { payload: Detail, index: UInt64 }
fn key(index: UInt64, rank: Int64, suffix: Str) -> Key {
  Key { payload: Detail { text: "鍵" + suffix, rank: rank }, index: index }
}
fn query(index: UInt64, rank: Int64, suffix: Str) -> Key {
  Key { index: index, payload: Detail { rank: rank, text: "鍵" + suffix } }
}
fn entries() -> List<(Key, Int64)> {
  let maximum: UInt64 = 18446744073709551615
  List.singleton((key(10 as UInt64, 0, "三"), 3))
    |> List.push_front((key(2 as UInt64, 12, "二"), 2))
    |> List.push_front((key(2 as UInt64, 3, "一"), 1))
    |> List.push_front((key(maximum, -1, "四"), 4))
}
fn append_digit(acc: Int64, entry: (Key, Int64)) -> Int64 {
  let (_, digit) = entry
  acc * 10 + digit
}
"""
    cases = [
        (source("record-map-order", ordered + """
fn main() -> Int64 {
  match entries() |> List.iter |> Iter.collect_map {
    | Ok(outcome) -> {
      let map = outcome.value
      if Map.contains_key(map, query(2 as UInt64, 3, "一"))
          && !Map.contains_key(map, query(2 as UInt64, 3, "二")) {
        let order = map |> Map.to_list |> List.iter |> Iter.fold(0, append_digit)
        if order == 1234 { 42 } else { 2 }
      } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
        (source("record-table-order", ordered + """
fn main() -> Int64 {
  match entries() |> List.iter |> Iter.collect_table {
    | Ok(outcome) -> {
      let table = outcome.value
      let visited = table |> Table.iter |> Iter.fold(0, append_digit)
      let ordered = table |> Table.to_map |> Map.to_list |> List.iter |> Iter.fold(0, append_digit)
      if visited == 4123 && ordered == 1234 { 42 } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
        (source("record-set-float-members", imports + """
type Key = { rank: Int64, number: Float64 }
fn zero() -> Float64 { 0.0 }
fn negative_zero() -> Float64 { -zero() }
fn key(number: Float64, rank: Int64) -> Key { Key { rank: rank, number: number } }
fn append_digit(acc: Int64, item: Key) -> Int64 {
  let number = item.number
  let digit = if number != number { 3 }
    else if 1.0 / number == -(1.0 / zero()) { item.rank }
    else { 9 }
  acc * 10 + digit
}
fn main() -> Int64 {
  let same_nan = key(zero() / zero(), 3)
  let keys = List.singleton(same_nan)
    |> List.push_front(key(zero(), 1))
    |> List.push_front(same_nan)
    |> List.push_front(key(negative_zero(), 1))
    |> List.push_front(key(zero(), 1))
    |> List.push_front(key(negative_zero(), 2))
  match keys |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
      let set = outcome.value
      if Set.len(set) == 4 && Set.contains(set, key(zero(), 1))
          && Set.contains(set, key(negative_zero(), 1)) && !Set.contains(set, same_nan) {
        let digits = set |> Set.to_list |> List.iter |> Iter.fold(0, append_digit)
        if digits == 1233 || digits == 3312 { 42 } else { 2 }
      } else { 3 }
    }
    | _ -> 4
  }
}
"""), ""),
        (source("record-row-duplicate", imports + """
fn main() -> Int64 {
  let first: { code: Int64, label: Str } = { code: 2, label: "構造" }
  let second: { label: Str, code: Int64 } = { label: "構" + "造", code: 2 }
  let input = List.singleton((first, 1)) |> List.push_front((second, 2))
  match input |> List.iter |> Iter.collect_map {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> { std.io.println(text); 42 }
      | _ -> 2
    }
    | _ -> 3
  }
}
"""), "{code: 2, label: 構造}\n"),
    ]
    for name, collector in (
        ("record-map-duplicate", "input |> List.iter |> Iter.collect_map"),
        ("record-table-duplicate", "input |> List.iter |> Iter.collect_table"),
        ("record-from-pairs-duplicate", "input |> Map.from_pairs"),
    ):
        cases.append((source(name, imports + r"""
type Leaf = { value: UInt32, text: Str }
type Key = { nested: (Leaf, ()), name: Str }
fn key(suffix: Str) -> Key {
  Key { nested: (Leaf { value: 4294967295 as UInt32, text: "保" + "管" }, ()), name: "甲" + suffix }
}
fn main() -> Int64 {
  let input = List.singleton((key("鍵"), 3))
    |> List.push_front((key("別"), 2))
    |> List.push_front((key("鍵"), 1))
  match COLLECT_EXPR {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> {
        std.io.println(text)
        let audited = Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key"))
        if audited == ("\"" + text + "\"")
        { 42 } else { 2 }
      }
      | _ -> 3
    }
    | _ -> 4
  }
}
""".replace("COLLECT_EXPR", collector)), "{name: 甲鍵, nested: ({text: 保管, value: 4294967295}, ())}\n"))

    verify_collection_key_cases(cases)
    unsupported = source("record-key-array-field", imports + """
type Key = { value: Array<Int64> }
fn main() -> Int64 {
  let input = List.singleton((Key { value: [1] }, 2))
  match input |> List.iter |> Iter.collect_map { | Ok(_) -> 42 | _ -> 2 }
}
""")
    for backend in ("qbe", "cranelift"):
        output = WORK / f"{unsupported.stem}-{backend}-artifacts"
        _, outcome = cli(f"{unsupported.stem}-{backend}", "build",
                         ["--backend", backend, "--keep-artifacts", output], unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert not (output / "module.o").exists()
        assert any(d["code"] == "execution.aot.backend_unsupported" and "collect_map のキー型" in d["message"]
                   for d in outcome["diagnostics"]), outcome
    print("配列を含むレコードキーの生成前診断を確認", flush=True)


def verify_tagged_collection_keys():
    imports = """
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table
use std.encode.json as Json
"""
    cases = [
        (source("tagged-key-order", imports + """
type Key = | Zebra(Int64) | Alpha(Int64)
fn digit(acc: Int64, entry: (Key, Int64)) -> Int64 { acc * 10 + entry.1 }
fn main() -> Int64 {
  let input = List.singleton((Alpha(10), 2))
    |> List.push_front((Zebra(0), 3))
    |> List.push_front((Alpha(2), 1))
  match input |> List.iter |> Iter.collect_table {
    | Ok(outcome) -> {
        let table = outcome.value
        let visited = table |> Table.iter |> Iter.fold(0, digit)
        let map = Table.to_map(table)
        let ordered = map |> Map.to_list |> List.iter |> Iter.fold(0, digit)
        if visited == 132 && ordered == 123 && Map.contains_key(map, Key::Alpha(2))
            && !Map.contains_key(map, Zebra(2)) { 42 } else { 2 }
      }
    | _ -> 3
  }
}
"""), ""),
        (source("tagged-key-recursive", imports + """
type Key = | Link(Int64, Key) | End
fn first() -> Key { Link(2, Link(10, End)) }
fn second() -> Key { Key::Link(2, Key::Link(10, Key::End)) }
fn main() -> Int64 {
  let keys = List.singleton(End)
    |> List.push_front(first())
    |> List.push_front(Link(2, End))
    |> List.push_front(second())
  match keys |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
        let set = outcome.value
        if Set.len(set) == 3 && Set.contains(set, second()) && Set.contains(set, Key::End)
            && !Set.contains(set, Link(2, Link(2, End))) { 42 } else { 2 }
      }
    | _ -> 3
  }
}
"""), ""),
        (source("tagged-key-float-members", imports + """
type Key = | Number(Float64, Int64) | Empty
fn zero() -> Float64 { 0.0 }
fn main() -> Int64 {
  let nan = Number(zero() / zero(), 3)
  let keys = List.singleton(nan)
    |> List.push_front(Number(zero(), 1))
    |> List.push_front(nan)
    |> List.push_front(Number(-zero(), 1))
    |> List.push_front(Number(zero(), 1))
    |> List.push_front(Number(-zero(), 2))
  match keys |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
        let set = outcome.value
        if Set.len(set) == 4 && Set.contains(set, Number(zero(), 1))
            && Set.contains(set, Number(-zero(), 1))
            && !Set.contains(set, nan) { 42 } else { 2 }
      }
    | _ -> 3
  }
}
"""), ""),
    ]
    for name, type_decl, first, second, display, collector in (
        ("tagged-key-qualified-collision", "| Code(Int64, Str) | Empty",
         'Code(7, "甲" + "鍵")', 'Key::Code(7, "甲鍵")', "Code(7, 甲鍵)",
         "input |> List.iter |> Iter.collect_map"),
        ("tagged-key-tuple-argument", "| Whole((Int64, Str)) | Empty",
         'Whole((7, "甲" + "鍵"))', 'Whole((7, "甲鍵"))', "Whole((7, 甲鍵))",
         "input |> List.iter |> Iter.collect_table"),
        ("tagged-key-unit-argument", "| With(()) | Empty",
         "With(())", "Key::With(())", "With(())", "input |> Map.from_pairs"),
        ("tagged-key-nullary", "| Empty | Other",
         "Empty", "Key::Empty", "Empty", "input |> Map.from_pairs"),
    ):
        text = imports + f"""
type Key = {type_decl}
fn first() -> Key {{ {first} }}
fn second() -> Key {{ {second} }}
"""
        text += r"""
fn main() -> Int64 {
  let input = List.singleton((first(), 1)) |> List.push_front((second(), 2))
  match COLLECT {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> {
          std.io.println(text)
          let audited = Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key"))
          if audited == "\"" + text + "\"" { 42 } else { 2 }
        }
      | _ -> 3
    }
    | _ -> 5
  }
}
""".replace("COLLECT", collector)
        cases.append((source(name, text), display + "\n"))
    verify_collection_key_cases(cases)

    unsupported = source("tagged-key-array-payload", imports + """
type Key = | Simple(Int64) | Unhandled(Array<Int64>)
fn main() -> Int64 {
  let input = List.singleton((Simple(7), 42))
  match input |> List.iter |> Iter.collect_map { | Ok(_) -> 42 | _ -> 2 }
}
""")
    for backend in ("qbe", "cranelift"):
        output = WORK / f"{unsupported.stem}-{backend}-artifacts"
        _, outcome = cli(f"{unsupported.stem}-{backend}", "build",
                         ["--backend", backend, "--keep-artifacts", output], unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert not (output / "module.o").exists()
        assert any(d["code"] == "execution.aot.backend_unsupported" and "collect_map のキー型" in d["message"]
                   for d in outcome["diagnostics"]), outcome
    print("配列をペイロードに持つタグ付きキーの生成前診断を確認", flush=True)


def verify_option_result_collection_keys():
    imports = """
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.collections.set as Set
use std.collections.table as Table
use std.encode.json as Json
"""
    cases = [
        (source("option-key-set-nested", imports + """
fn empty() -> Option<Option<Unit>> { None }
fn wrapped() -> Option<Option<Unit>> { Some(None) }
fn unit() -> Option<Option<Unit>> { Some(Some(())) }
fn digit(acc: Int64, value: Option<Option<Unit>>) -> Int64 {
  let n = match value {
    | None -> 1
    | Some(inner) -> match inner { | None -> 2 | Some(_) -> 3 }
  }
  acc * 10 + n
}
fn main() -> Int64 {
  let keys = List.singleton(unit())
    |> List.push_front(wrapped()) |> List.push_front(empty()) |> List.push_front(wrapped())
  match keys |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
      let set = outcome.value
      if Set.len(set) == 3 && Set.contains(set, wrapped())
          && Set.contains(set, empty()) && Set.contains(set, unit())
          && (set |> Set.to_list |> List.iter |> Iter.fold(0, digit)) == 123
      { 42 } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
        (source("option-key-table-map", imports + """
fn to_map() -> Result<Map<Option<Str>, Option<Int64>>, CollectError> {
  let tail: List<(Option<Str>, Option<Int64>)> = List.singleton((Some("乙"), Some(42)))
  let rows = List.push_front(tail, (None, Some(2)))
    |> List.push_front((Some("甲"), None))
  match rows |> List.iter |> Iter.collect_table {
    | Ok(outcome) -> Ok(Table.to_map(outcome.value))
    | Err(error) -> Err(error)
  }
}
fn main() -> Int64 {
  match to_map() {
    | Ok(map) -> {
      match (Map.get(map, Some("甲")), Map.get(map, Some("乙")), Map.get(map, Some("不在"))) {
        | (Some(None), Some(Some(n)), None) when Map.contains_key(map, None) -> n
        | _ -> 2
      }
    }
    | _ -> 3
  }
}
"""), ""),
        (source("result-key-order", imports + """
fn digit(acc: Int64, item: (Result<Int64, Int64>, Int64)) -> Int64 { acc * 10 + item.1 }
fn main() -> Int64 {
  let tail: List<(Result<Int64, Int64>, Int64)> = List.singleton((Ok(10), 4))
  let rows = List.push_front(tail, (Err(10), 2))
    |> List.push_front((Ok(2), 3)) |> List.push_front((Err(2), 1))
  match rows |> List.iter |> Iter.collect_map {
    | Ok(outcome) -> {
      let map = outcome.value
      if Map.contains_key(map, Err(2)) && !Map.contains_key(map, Ok(3))
          && (map |> Map.to_list |> List.iter |> Iter.fold(0, digit)) == 1234
      { 42 } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
        (source("option-key-float-members", imports + """
fn zero() -> Float64 { 0.0 }
fn main() -> Int64 {
  let nan = Some(zero() / zero())
  let keys = List.singleton(nan)
    |> List.push_front(Some(zero()))
    |> List.push_front(nan)
    |> List.push_front(Some(-zero()))
    |> List.push_front(None)
  match keys |> List.iter |> Iter.collect_set {
    | Ok(outcome) -> {
      let set = outcome.value
      if Set.len(set) == 4 && Set.contains(set, None) && Set.contains(set, Some(zero()))
          && Set.contains(set, Some(-zero())) && !Set.contains(set, nan) { 42 } else { 2 }
    }
    | _ -> 3
  }
}
"""), ""),
    ]
    for name, declarations, expression, display, collector in (
        ("option-key-collision", 'fn make() -> Option<Str> { Some("甲" + "鍵") }',
         "make()", "Some(甲鍵)", "input |> List.iter |> Iter.collect_map"),
        ("result-key-collision", 'fn make() -> Result<Int64, Str> { Err("失" + "敗") }',
         "make()", "Err(失敗)", "input |> Map.from_pairs"),
        ("option-result-record-key", """
type Key = { mode: Option<Str>, result: Result<(Option<Unit>, Int64), Str> }
fn make() -> Key { Key { result: Ok((Some(()), 7)), mode: None } }
""", "make()", "{mode: None, result: Ok((Some(()), 7))}",
         "input |> List.iter |> Iter.collect_table"),
        ("option-recursive-sum-key", """
type Key = | Step(Option<Int64>, Key) | End
fn make() -> Key { Step(Some(7), Step(None, End)) }
""", "make()", "Step(Some(7), Step(None, End))", "input |> List.iter |> Iter.collect_map"),
    ):
        text = imports + declarations + "\n" + r"""
fn main() -> Int64 {
  let input = List.singleton((MAKE, 1)) |> List.push_front((MAKE, 2))
  match COLLECT {
    | Err(error) -> match (error.kind, error.key) {
      | (DuplicateKey, Some(text)) -> {
          std.io.println(text)
          let audited = Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key"))
          if audited == "\"" + text + "\"" { 42 } else { 2 }
        }
      | _ -> 3
    }
    | _ -> 5
  }
}
""".replace("MAKE", expression).replace("COLLECT", collector)
        cases.append((source(name, text), display + "\n"))
    verify_collection_key_cases(cases)

    unsupported = source("result-key-array-payload", imports + """
fn make() -> Result<Int64, Array<Int64>> { Ok(7) }
fn main() -> Int64 {
  let input = List.singleton((make(), 42))
  match input |> List.iter |> Iter.collect_map { | Ok(_) -> 42 | _ -> 2 }
}
""")
    for backend in ("qbe", "cranelift"):
        output = WORK / f"{unsupported.stem}-{backend}-artifacts"
        _, outcome = cli(f"{unsupported.stem}-{backend}", "build",
                         ["--backend", backend, "--keep-artifacts", output], unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert not (output / "module.o").exists()
        assert any(d["code"] == "execution.aot.backend_unsupported" and "collect_map のキー型" in d["message"]
                   for d in outcome["diagnostics"]), outcome
    print("配列を含む Result キーの生成前診断を確認", flush=True)

    factories = source("typed-key-factories", imports + """
fn item() -> Option<Option<Int64>> { Some(None) }
fn make_map() -> Map<Option<Option<Int64>>, Int64> {
  let empty: Map<Option<Option<Int64>>, Int64> = Map.empty()
  let initial = Map.insert(empty, item(), 7)
  Map.insert(initial, item(), 42)
}
fn make_set() -> Set<Option<Option<Int64>>> {
  let values = List.singleton(item()) |> List.push_front(item()) |> List.push_front(None)
  Set.from_list(values)
}
fn count(acc: Int64, item: (Option<Option<Int64>>, Int64)) -> Int64 { acc + 1 }
fn main() -> Int64 {
  let map = make_map()
  let set = make_set()
  let pairs = Map.to_list(map)
  if (pairs |> List.iter |> Iter.fold(0, count)) == 1 && Set.len(set) == 2 && Set.contains(set, item()) {
    match Map.get(map, item()) { | Some(value) -> value | _ -> 3 }
  } else { 5 }
}
""")
    interpreted, _ = cli(f"{factories.stem}-mir", "run", ["--engine", "mir"], factories, 42)
    for linker in ("lld", "mold"):
        result, outcome = cli(f"{factories.stem}-llvm-{linker}", "run",
                              ["--engine", "aot", "--linker", linker, "--optimization", "2"],
                              factories, 42)
        require_stages(outcome, BACKENDS["llvm"])
        audit_selection(outcome, "llvm", linker)
        assert result.stdout == interpreted.stdout == b"" and not outcome["diagnostics"], outcome
    print("型付き Map.empty と Set.from_list を既定の LLVM と両リンカで確認", flush=True)


def verify_collection_key_cases(cases):
    def check(case):
        path, stdout = case
        interpreted, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert interpreted.stdout == stdout.encode() and not interpreted.stderr, interpreted
        for backend in BACKENDS:
            for linker in ("lld", "mold"):
                result, outcome = cli(
                    f"{path.stem}-{backend}-{linker}", "run",
                    ["--engine", "aot", "--backend", backend, "--linker", linker, "--optimization", "2"],
                    path, 42,
                )
                require_stages(outcome, BACKENDS[backend])
                audit_selection(outcome, backend, linker)
                assert result.stdout == interpreted.stdout and not outcome["diagnostics"], outcome
        return path.stem

    with ThreadPoolExecutor(max_workers=3) as executor:
        for name in executor.map(check, cases):
            print(f"{name} の MIR とネイティブ {len(BACKENDS) * 2} 構成を確認", flush=True)


def verify_iter_try_collect():
    def collector(name, push, finish, program, *, error="CollectError", extra_types=""):
        return source(name, """
use std.collections.iter as Iter
use std.collections.list as List
""" + extra_types + """
type LocalCollector = new Str
impl Collector<Int, CollectOutcome<List<Int>>> for LocalCollector {
  type Error = ERROR_TYPE
  fn create() -> LocalCollector = LocalCollector("")
  fn with_capacity(capacity: Int) -> LocalCollector !{mem} = LocalCollector("")
  fn reserve(self: LocalCollector, additional: Int) -> Result<Unit, ERROR_TYPE> !{mut, mem} = Ok(())
  fn push(self: LocalCollector, value: Int) -> Result<Unit, ERROR_TYPE> !{mut} {
""".replace("ERROR_TYPE", error) + push + """
  }
  fn finish(self: LocalCollector) -> CollectOutcome<List<Int>> {
""" + finish + """
  }
  fn into_inner(self: LocalCollector) -> CollectOutcome<List<Int>> = panic("into_inner を呼んだ")
}
""" + program)

    stop = '    panic("短絡後に finish を呼んだ")'
    accept = "    Ok(())"
    finishes = """
    match List.singleton(42) |> List.iter |> Iter.collect_list {
      | Ok(outcome) -> outcome
      | _ -> panic("finish が失敗")
    }
"""
    cases = (
        (collector("iter-try-collect-item", accept, stop, """
fn item() -> Option<Result<Int, Str>> {
  std.io.println("取得")
  Some(Err("項目" + "失敗"))
}
fn main() -> Int {
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(3)
  let result: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  match result {
    | Err(TryCollectError::Item("項目失敗")) -> 42
    | _ -> 2
  }
}
"""), "取得\n", None, 13),
        (collector("iter-try-collect-builder", """
    let key = "重複" + "鍵"
    let duplicates = List.singleton((key, value)) |> List.push_front((key, value))
    match duplicates |> List.iter |> Iter.collect_map {
      | Err(error) -> Err(error)
      | _ -> panic("衝突を検出しなかった")
    }
""", stop, r"""
fn item() -> Option<Result<Int, Str>> {
  std.io.println("取得")
  Some(Ok(21))
}
fn main() -> Int {
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(3)
  let result: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  match result {
    | Err(TryCollectError::Collector(error)) -> match (error.kind, error.key, error.audit.audit_id) {
      | (DuplicateKey, Some("重複鍵"), None) ->
        if Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key")) == "\"重複鍵\""
        { 42 } else { 7 }
      | _ -> 3
    }
    | _ -> 2
  }
}
""", extra_types="""
use std.collections.map as Map
use std.encode.json as Json
"""), "取得\n", None, {"llvm": 52, "qbe": 49, "cranelift": 49}),
        (collector("iter-try-collect-distinct-error", '    Err(Rejected("独立" + "失敗"))', stop, """
fn item() -> Option<Result<Int, Bool>> {
  std.io.println("取得")
  Some(Ok(42))
}
fn main() -> Int {
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(3)
  let result: Result<List<Int>, TryCollectError<Bool, PushError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  match result {
    | Err(TryCollectError::Collector(Rejected("独立失敗"))) -> 42
    | _ -> 2
  }
}
""", error="PushError", extra_types="""
type PushError = | Rejected(Str) | Missing
impl IntoDiagnostic<PushError> for PushError {
  fn into_diagnostic(self: PushError) -> Diagnostic = panic("CollectorError を変換した")
}
"""), "取得\n", None, 16),
        (collector("iter-try-collect-success", accept, finishes, """
fn item() -> Option<Result<Int, Str>> {
  std.io.println("取得")
  Some(Ok(21))
}
fn main() -> Int {
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(2)
  let result: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  match result {
    | Ok(values) -> values |> List.iter |> Iter.fold(0, |sum: Int, value: Int| { sum + value })
    | _ -> 2
  }
}
"""), "取得\n取得\n", None, {"llvm": 34, "qbe": 31, "cranelift": 31}),
        (collector("iter-try-collect-finish-audit", accept, r"""
    let key = "監査" + "鍵"
    let duplicates = List.singleton((key, 1)) |> List.push_front((key, 2))
    match (List.singleton(42) |> List.iter |> Iter.collect_list, duplicates |> List.iter |> Iter.collect_map) {
      | (Ok(outcome), Err(error)) -> {
        if Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key")) != "\"監査鍵\""
        { panic("監査を取得できなかった") }
        else { () }
        CollectOutcome { value: outcome.value, audit: error.audit }
      }
      | _ -> panic("収集結果を取得できなかった")
    }
""", """
fn ending() -> Option<Result<Int, Str>> {
  std.io.println("終了")
  None
}
fn main() -> Int64 {
  let input = Generator.from_fn(ending) |> Iter.from_generator
  let result: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("監" + "査"))
  match result {
    | Ok(values) -> values |> List.iter |> Iter.fold(0, |sum: Int, value: Int| { sum + value })
    | _ -> 7
  }
}
""", extra_types="""
use std.collections.map as Map
use std.encode.json as Json
"""), "終了\n", None, None),
        (collector("iter-try-collect-exhausted", accept, '    std.io.println("完了")\n' + finishes, """
fn exhausted() -> Option<Result<Int, Str>> {
  std.io.println("末尾")
  None
}
fn main() -> Int {
  let input = Generator.from_fn(exhausted) |> Iter.from_generator
  let shared = input
  let first: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("最初"))
  let second: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(shared, LocalCollector("二回目"))
  match (first, second) {
    | (Ok(_), Ok(_)) -> 42
    | _ -> 2
  }
}
"""), "末尾\n完了\n完了\n", None, None),
        (collector("iter-try-collect-generator-panic", accept, stop, """
fn item() -> Option<Result<Int, Str>> {
  let message = "生成器の" + "後始末"
  defer { std.io.println(message) }
  panic("生成器の失敗")
}
fn main() -> Int {
  defer { std.io.println("入口の後始末") }
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(2)
  let _: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  std.io.println("収集に戻った")
  42
}
"""), "生成器の後始末\n入口の後始末\n", "生成器の失敗", 9),
        (collector("iter-try-collect-finish-panic", accept, '    panic("finish の失敗")', """
fn item() -> Option<Result<Int, Str>> { Some(Ok(21)) }
fn main() -> Int {
  defer { std.io.println("入口の後始末") }
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(1)
  let _: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  std.io.println("収集に戻った")
  42
}
"""), "入口の後始末\n", "finish の失敗", 11),
        (collector("iter-try-collect-push-panic", '    panic("push の失敗")', stop, """
fn item() -> Option<Result<Int, Str>> {
  std.io.println("取得")
  Some(Ok(21))
}
fn main() -> Int {
  defer { std.io.println("入口の後始末") }
  let input = Generator.from_fn(item) |> Iter.from_generator |> Iter.take(2)
  let _: Result<List<Int>, TryCollectError<Str, CollectError>> =
    Iter.try_collect(input, LocalCollector("構" + "築"))
  std.io.println("収集に戻った")
  42
}
"""), "取得\n入口の後始末\n", "push の失敗", 10),
    )
    verify_panic_cases(cases, ("llvm", "qbe", "cranelift"))

    distinct_error = WORK / "iter-try-collect-distinct-error.reml"
    mismatch = source("iter-try-collect-error-mismatch", distinct_error.read_text().replace(
        "TryCollectError<Bool, PushError>", "TryCollectError<Bool, CollectError>",
    ).replace('TryCollectError::Collector(Rejected("独立失敗"))', "TryCollectError::Collector(_)"))
    _, outcome = cli("try-collect-rejected-error-mismatch", "build", [], mismatch, 1)
    assert any(d["code"] == "type.mismatch" for d in outcome["diagnostics"]), outcome
    assert not any(event["event"] == "execution.stage_completed" for event in outcome["audit"]), outcome

    artifact = WORK / "artifact-iter-try-collect-distinct-error-llvm-lld"
    module = json.loads((artifact / "module.mir.json").read_text())
    witness, = (reference["witness"] for reference in module["dict_refs"])
    assert witness["trait_declaration_name"] == "Collector", witness
    # 関数本体とそのダイジェストを保持し、witness の trait identity だけを変える。
    other_trait = witness["nested_witnesses"][0]
    for key in ("trait_identity", "trait_declaration_id", "trait_declaration_name",
                "trait_definition_package", "trait_module_path", "trait_schema_version"):
        witness[key] = other_trait[key]
    invalid = WORK / "iter-try-collect-invalid-witness.mir.json"
    invalid.write_text(json.dumps(module, ensure_ascii=False))
    for backend, suffix in (("qbe", "ssa"), ("cranelift", "o")):
        output = WORK / f"invalid-witness-{backend}.{suffix}"
        rejected = invoke(f"iter-try-collect-invalid-witness-{backend}",
                          [REML, "__native-aot-codegen", backend, invalid, output, "0"], 65)
        assert "解決済みの try_collect witness".encode() in rejected.stderr
        assert not output.exists()
    print("関連 Error の不一致と解決済み witness に合わない MIR を生成前に診断", flush=True)


def verify_iter_collect_audit():
    cases = []
    for collector, name, ordering, allocations in (
        ("map", "MapCollector", "sorted_key_order", {"llvm": 76, "qbe": 70, "cranelift": 70}),
        ("table", "TableCollector", "insertion_order", {"llvm": 78, "qbe": 72, "cranelift": 72}),
    ):
        text = r"""
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.encode.json as Json

fn meta(metadata: Map<Str, Json>, key: Str) -> Str {
  Json.stringify(Map.get(metadata, key))
}

fn missing(metadata: Map<Str, Json>, key: Str) -> Bool {
  match Map.get(metadata, key) {
    | None -> true
    | Some(_) -> false
  }
}

fn main() -> Int64 {
  let key = "共通" + "鍵"
  let head = List.singleton((key, 2))
  let failure = List.push_front(head, (key, 1)) |> List.iter |> Iter.collect_KIND
  let success = List.push_front(head, ("別", 1)) |> List.iter |> Iter.collect_KIND
  match (failure, success) {
    | (Err(error), Ok(outcome)) -> match (error.kind, error.key) {
        | (DuplicateKey, Some("共通鍵")) -> {
            let collision = error.audit.metadata
            let complete = outcome.audit.metadata
            let absent = missing(collision, "collections.ordering")
              && missing(complete, "collections.conflict_key")
              && missing(complete, "collections.error_kind")
            if absent
              && meta(collision, "collections.conflict_key") == "\"共通鍵\""
              && meta(collision, "collections.error_kind") == "\"duplicate_key\""
              && meta(collision, "collections.collector") == "\"COLLECTOR\""
              && meta(complete, "collections.collector") == "\"COLLECTOR\""
              && meta(complete, "collections.ordering") == "\"ORDERING\""
            { 42 } else { 7 }
          }
        | _ -> 3
      }
    | _ -> 2
  }
}
"""
        text = text.replace("KIND", collector).replace("COLLECTOR", name).replace("ORDERING", ordering)
        cases.append((source(f"collect-{collector}-audit-values", text), "", None, allocations))
    cases.append((source("map-from-pairs-audit-values", r"""
use std.collections.list as List
use std.collections.map as Map
use std.encode.json as Json

fn main() -> Int64 {
  let head = List.singleton((4, 41))
  let failure = Map.from_pairs(List.push_front(head, (4, 40)))
  let success = Map.from_pairs(List.push_front(head, (2, 42)))
  match (failure, success) {
    | (Err(error), Ok(values)) -> match (error.kind, error.key) {
        | (DuplicateKey, Some("4")) -> {
            let metadata = error.audit.metadata
            if Map.contains_key(values, 2)
              && error.message == "Map.from_pairs rejected duplicate key"
              && Json.stringify(Map.get(metadata, "collections.conflict_key")) == "\"4\""
              && Json.stringify(Map.get(metadata, "collections.collector")) == "\"MapCollector\""
              && Json.stringify(Map.get(metadata, "collections.error_kind")) == "\"duplicate_key\""
            { 42 } else { 7 }
          }
        | _ -> 3
      }
    | _ -> 2
  }
}
"""), "", None, {"llvm": 51, "qbe": 48, "cranelift": 48}))
    verify_panic_cases(cases, BACKENDS)


def verify_collect_error_diagnostic():
    path = source("collect-error-diagnostic", r"""
use std.collections.iter as Iter
use std.collections.list as List
use std.collections.map as Map
use std.encode.json as Json
use std.errors.diagnostic as Diagnostic

fn make_diagnostic() -> Diagnostic {
  let key = "衝突" + "鍵"
  let pairs = List.singleton((key, 1)) |> List.push_front((key, 2))
  match pairs |> List.iter |> Iter.collect_table {
    | Err(error) -> {
      let diagnostic = Diagnostic.from_error(error)
      match error.key {
        | Some("衝突鍵") -> diagnostic
        | _ -> panic("元の衝突キーが失われた")
      }
    }
    | _ -> panic("重複を検出しなかった")
  }
}

fn main() -> Int64 {
  let diagnostic = make_diagnostic()
  let copied = Json.stringify(Map.get(diagnostic.audit_metadata, "collections.conflict_key"))
  let original = Json.stringify(Map.get(diagnostic.audit.metadata, "collections.conflict_key"))
  let collector = Json.stringify(Map.get(diagnostic.audit_metadata, "collections.collector"))
  match diagnostic.code {
    | Some("collections.collect") ->
      if diagnostic.message == "collector rejected duplicate key"
        && copied == "\"衝突鍵\"" && original == copied && collector == "\"TableCollector\""
      { 42 } else { 7 }
    | _ -> 3
  }
}
""")
    allocations = {"llvm": 76, "qbe": 66, "cranelift": 66}
    verify_panic_cases([(path, "", None, allocations)], BACKENDS)
    artifacts = WORK / "collect-error-diagnostic-mir"
    cli("collect-error-diagnostic-keep-mir", "build",
        ["--backend", "llvm", "--linker", "lld", "--keep-artifacts", artifacts], path, 0)
    (artifacts / "program").unlink()
    module = json.loads((artifacts / "module.mir.json").read_text())
    witness, = (reference["witness"] for reference in module["dict_refs"])
    assert witness["trait_declaration_name"] == "IntoDiagnostic", witness
    witness["self_type"] = "Str"
    invalid = WORK / "collect-error-diagnostic-invalid-witness.mir.json"
    invalid.write_text(json.dumps(module, ensure_ascii=False))
    for backend, ending in (("qbe", "ssa"), ("cranelift", "o")):
        output = WORK / f"collect-error-diagnostic-invalid-witness-{backend}.{ending}"
        rejected = invoke(f"collect-error-diagnostic-invalid-witness-{backend}",
                          [REML, "__native-aot-codegen", backend, invalid, output, "0"], 65)
        assert "CollectError の IntoDiagnostic witness".encode() in rejected.stderr
        assert not output.exists()
    print("CollectError に対応しない IntoDiagnostic witness を生成前に診断", flush=True)


def generic_collector_source():
    return """
use std.collections.iter as Iter
use std.collections.list as List

fn parse_all<C>(
  items: Iter<Str>,
  parse_item: (Str) -> Result<Int, Str>,
  builder: C,
) -> Result<
  List<Int>,
  TryCollectError<
    Str,
    via(Collector<Int, CollectOutcome<List<Int>>> for C)::Error
  >
>
where C: Collector<Int, CollectOutcome<List<Int>>> {
  items
    |> Iter.map(parse_item)
    |> Iter.try_collect(builder)
}

type LocalCollector = new Str
impl Collector<Int, CollectOutcome<List<Int>>> for LocalCollector {
  type Error = CollectError
  fn create() -> LocalCollector = LocalCollector("")
  fn with_capacity(capacity: Int) -> LocalCollector !{mem} = LocalCollector("")
  fn reserve(self: LocalCollector, additional: Int) -> Result<Unit, CollectError> !{mut, mem} = Ok(())
  fn push(self: LocalCollector, value: Int) -> Result<Unit, CollectError> !{mut} = Ok(())
  fn finish(self: LocalCollector) -> CollectOutcome<List<Int>> {
    match List.singleton(42) |> List.iter |> Iter.collect_list {
      | Ok(outcome) -> outcome
      | _ -> panic("finish が失敗")
    }
  }
  fn into_inner(self: LocalCollector) -> CollectOutcome<List<Int>> = panic("into_inner を呼んだ")
}
fn parse_item(value: Str) -> Result<Int, Str> {
  std.io.println("解析")
  if value == "項目エラー" then Err("項目" + "失敗") else Ok(21)
}
type SecondCollector = new Str
impl Collector<Int, CollectOutcome<List<Int>>> for SecondCollector {
  type Error = CollectError
  fn create() -> SecondCollector = SecondCollector("")
  fn with_capacity(capacity: Int) -> SecondCollector !{mem} = SecondCollector("")
  fn reserve(self: SecondCollector, additional: Int) -> Result<Unit, CollectError> !{mut, mem} = Ok(())
  fn push(self: SecondCollector, value: Int) -> Result<Unit, CollectError> !{mut} = Ok(())
  fn finish(self: SecondCollector) -> CollectOutcome<List<Int>> {
    match List.singleton(41) |> List.iter |> Iter.collect_list {
      | Ok(outcome) -> outcome
      | _ -> panic("finish が失敗")
    }
  }
  fn into_inner(self: SecondCollector) -> CollectOutcome<List<Int>> = panic("into_inner を呼んだ")
}

type PushError = | Rejected(Str) | Missing
type FailingCollector = new Str
impl IntoDiagnostic<PushError> for PushError {
  fn into_diagnostic(self: PushError) -> Diagnostic = panic("失敗を変換した")
}
impl Collector<Int, CollectOutcome<List<Int>>> for FailingCollector {
  type Error = PushError
  fn create() -> FailingCollector = FailingCollector("")
  fn with_capacity(capacity: Int) -> FailingCollector !{mem} = FailingCollector("")
  fn reserve(self: FailingCollector, additional: Int) -> Result<Unit, PushError> !{mut, mem} = Ok(())
  fn push(self: FailingCollector, value: Int) -> Result<Unit, PushError> !{mut} =
    Err(Rejected("独立" + "失敗"))
  fn finish(self: FailingCollector) -> CollectOutcome<List<Int>> = panic("短絡後に finish を呼んだ")
  fn into_inner(self: FailingCollector) -> CollectOutcome<List<Int>> = panic("into_inner を呼んだ")
}
fn main() -> Int {
  let positive = parse_all(List.singleton("成功") |> List.iter, parse_item, LocalCollector("構" + "築"))
  let second = parse_all(List.singleton("同じ型の別実装") |> List.iter, parse_item, SecondCollector("構" + "築"))
  let negative: Result<List<Int>, TryCollectError<Str, PushError>> =
    parse_all(List.singleton("失敗") |> List.iter, parse_item, FailingCollector("構" + "築"))
  let item = parse_all(List.singleton("二件目") |> List.push_front("項目エラー") |> List.iter,
                       parse_item, FailingCollector("構" + "築"))
  match (positive, second, negative, item) {
    | (Ok(values), Ok(other), Err(TryCollectError::Collector(Rejected("独立失敗"))), Err(TryCollectError::Item("項目失敗"))) -> {
        let first_sum = values |> List.iter |> Iter.fold(0, |sum: Int, value: Int| { sum + value })
        let second_sum = other |> List.iter |> Iter.fold(0, |sum: Int, value: Int| { sum + value })
        if first_sum == 42 && second_sum == 41 then 42 else 3
      }
    | _ -> 2
  }
}
"""


def verify_iter_try_collect_generic():
    source_path = source("iter-try-collect-generic", generic_collector_source())
    forwarding = """
fn forward<C>(
  items: Iter<Str>,
  parse_item: (Str) -> Result<Int, Str>,
  builder: C,
) -> Result<List<Int>, TryCollectError<Str, via(Collector<Int, CollectOutcome<List<Int>>> for C)::Error>>
where C: Collector<Int, CollectOutcome<List<Int>>> {
  let __dict__Collector = 99
  parse_all(items, parse_item, builder)
}

fn relay<C>(
  items: Iter<Str>,
  parse_item: (Str) -> Result<Int, Str>,
  builder: C,
) -> Result<List<Int>, TryCollectError<Str, via(Collector<Int, CollectOutcome<List<Int>>> for C)::Error>>
where C: Collector<Int, CollectOutcome<List<Int>>> {
  forward(items, parse_item, builder)
}
"""
    before_main, main = source_path.read_text().split("fn main()", 1)
    forwarded = source("iter-try-collect-forwarded",
                       before_main + forwarding + "\nfn main()" + main.replace("parse_all(", "relay("))
    allocations = {"llvm": 122, "qbe": 100, "cranelift": 100}
    cases = tuple((path, "解析\n解析\n解析\n解析\n", None, allocations)
                  for path in (source_path, forwarded))
    verify_panic_cases(cases, BACKENDS)

    wrong_error = source("iter-try-collect-generic-wrong-error", source_path.read_text().replace(
        "TryCollectError<Str, PushError>", "TryCollectError<Str, CollectError>",
    ).replace('TryCollectError::Collector(Rejected("独立失敗"))', "TryCollectError::Collector(_)"))
    _, rejected_type = cli("iter-try-collect-generic-wrong-error", "build", [], wrong_error, 1)
    assert any(d["code"] == "type.mismatch" for d in rejected_type["diagnostics"]), rejected_type
    assert not any(e["event"] == "execution.stage_completed" for e in rejected_type["audit"]), rejected_type

    for path in (source_path, forwarded):
        artifact = WORK / f"artifact-{path.stem}-llvm-lld"
        module = json.loads((artifact / "module.mir.json").read_text())
        refs = module["dict_refs"]
        requested = next(ref for ref in refs if ref["witness"]["self_type"] == "LocalCollector")
        other = next(ref for ref in refs if ref["witness"]["self_type"] == "SecondCollector")
        # 同じ消去後の型を持つ別実装に proof を差し替える。実行本体のダイジェストは保つ。
        requested["impl_id"] = other["impl_id"]
        requested["witness"] = other["witness"]
        invalid = WORK / f"{path.stem}-invalid-witness.mir.json"
        invalid.write_text(json.dumps(module, ensure_ascii=False))
        for backend, suffix in (("qbe", "ssa"), ("cranelift", "o")):
            output = WORK / f"{path.stem}-invalid-witness-{backend}.{suffix}"
            rejected = invoke(f"{path.stem}-invalid-witness-{backend}",
                              [REML, "__native-aot-codegen", backend, invalid, output, "0"], 65)
            assert "解決済みの try_collect witness".encode() in rejected.stderr
            assert not output.exists()
    print("関連 Error の不一致と辞書の選択に合わないコールバックを生成前に診断", flush=True)


def verify_iter_try_collect_modules():
    fixture = generic_collector_source()
    helper, declarations = fixture.split("\ntype LocalCollector", 1)
    builder = "type LocalCollector" + declarations.split("\nfn parse_item", 1)[0]
    imports, declaration = helper.split("\nfn parse_all", 1)
    signature, _ = declaration.split("  items\n", 1)
    failure = fixture.split("\ntype PushError", 1)[1].split("\nfn main()", 1)[0]
    audit_imports = """
use std.collections.map as Map
use std.encode.json as Json
"""
    audit_push = """
  fn push(self: LocalCollector, value: Int) -> Result<Unit, CollectError> !{mut} {
    let key = "転送" + "監査"
    let pairs = List.singleton((key, value)) |> List.push_front((key, value))
    match pairs |> List.iter |> Iter.collect_map {
      | Err(error) -> Err(error)
      | _ -> panic("衝突を検出しなかった")
    }
  }
"""
    audit_builder = builder.replace(
        "  fn push(self: LocalCollector, value: Int) -> Result<Unit, CollectError> !{mut} = Ok(())\n",
        audit_push,
    )
    audit_builder = re.sub(
        r"fn finish\(self: LocalCollector\) -> CollectOutcome<List<Int>> \{.*?\n  \}",
        'fn finish(self: LocalCollector) -> CollectOutcome<List<Int>> = panic("失敗後に完了した")',
        audit_builder,
        flags=re.S,
    )
    audit_arm = r"""
    | Err(TryCollectError::Collector(error)) -> match (error.kind, error.key) {
        | (DuplicateKey, Some("転送監査")) ->
          if Json.stringify(Map.get(error.audit.metadata, "collections.conflict_key")) == "\"転送監査\""
          { 44 } else { 7 }
        | _ -> 3
      }
"""

    for forward in (False, True):
        name = "collector-module-forward" if forward else "collector-module-direct"
        project = WORK / name
        project.mkdir()
        (project / "reml.toml").write_text('[package]\nname = "collectors"\nversion = "0.1.0"\n'
                                           '[build]\nentry = "main.reml"\n')
        if forward:
            (project / "helper.reml").write_text("module Helper\n" + helper.replace("fn parse_all", "pub fn parse_all"))
            (project / "relay.reml").write_text(
                "module Relay\nuse root.Helper::parse_all as collect_all\n" + imports
                + "\npub fn forward" + signature + "  collect_all(items, parse_item, builder)\n}\n"
            )
        for module, expected in (("Left", 41), ("Right", 42), ("Failure", 43), ("Refusal", 44)):
            if forward:
                use = "use root.Relay as Relay" if module == "Left" else "use root.Relay::forward"
                call = "Relay::forward" if module == "Left" else "forward"
                result = f"{call}(items, parse_item, LocalCollector(\"構\" + \"築\"))"
            else:
                use = ""
                result = 'Iter.try_collect(Iter.map(items, parse_item), LocalCollector("構" + "築"))'
            module_imports = imports
            items = 'List.singleton("項目") |> List.iter'
            if module == "Refusal":
                implementation = audit_builder
                error = "CollectError"
                arm = audit_arm
                module_imports += audit_imports
                items = 'List.singleton("未到達") |> List.push_front("項目") |> List.iter'
            elif module == "Failure":
                implementation = ("type PushError" + failure).replace("FailingCollector", "LocalCollector")
                error = "PushError"
                arm = '| Err(TryCollectError::Collector(Rejected("独立失敗"))) -> 43'
            else:
                implementation = builder.replace("List.singleton(42)", f"List.singleton({expected})")
                error = "CollectError"
                arm = "| Ok(values) -> values |> List.iter |> Iter.fold(0, |sum: Int, n: Int| { sum + n })"
            (project / f"{module.lower()}.reml").write_text(f"""module {module}
{use}
{module_imports}
{implementation}
fn parse_item(text: Str) -> Result<Int, Str> {{
  std.io.println("{module}")
  Ok(21)
}}
pub fn run() -> Int {{
  let items = {items}
  let result: Result<List<Int>, TryCollectError<Str, {error}>> = {result}
  match result {{
    {arm}
    | _ -> 2
  }}
}}
""")
        (project / "main.reml").write_text("""module Main
use root.Left as Left
use root.Right as Right
use root.Failure as Failure
use root.Refusal as Refusal
fn main() -> Int {
  if Left::run() == 41 && Right::run() == 42 && Failure::run() == 43 && Refusal::run() == 44 { 42 } else { 2 }
}
""")
        reference, _ = cli(f"{name}-mir", "run", ["--engine", "mir"], project, 42)
        assert reference.stdout == b"Left\nRight\nFailure\nRefusal\n" and not reference.stderr
        artifact = WORK / f"artifact-{name}"
        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{name}-{backend}-{linker}"
                flags = ["--backend", backend, "--linker", linker]
                if (backend, linker) == ("llvm", "lld"):
                    _, outcome = cli(label, "build", [*flags, "--keep-artifacts", artifact], project, 0)
                    result = invoke(f"{label}-program", [artifact / "program"], 42)
                else:
                    result, outcome = cli(label, "run", ["--engine", "aot", *flags], project, 42)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, linker)
                assert result.stdout == reference.stdout and not result.stderr, label

        module = json.loads((artifact / "module.mir.json").read_text())
        refs = {ref["impl_id"].split("::", 1)[0]: ref for ref in module["dict_refs"]}
        assert refs.keys() == {"root.Left", "root.Right", "root.Failure", "root.Refusal"}, refs
        assert len({ref["id"] for ref in refs.values()}) == 4, refs
        for owner, ref in refs.items():
            assert ref["witness"]["impl_identity"] == ref["impl_id"] and ref["impl_id"] in module["impls"]
            function = next(f for f in module["functions"] if f["name"] == f"{owner}.run")
            assert function["dict_ref_ids"] == [ref["id"]]
        if forward:
            relay = next(f for f in module["functions"] if f["name"] == "root.Relay.forward")
            assert relay["params"][-1]["name"] == "__dict__Collector.witness"
            assert any(e["kind"]["kind"] == "call" and len(e["kind"]["args"]) == 4
                       for e in relay["exprs"])
        audit_function = next(f for f in module["functions"]
                              if f["name"] == ("root.Helper.parse_all" if forward else "root.Refusal.run"))
        expressions = {expression["id"]: expression for expression in audit_function["exprs"]}
        call, = (
            expression["kind"] for expression in expressions.values()
            if expression["kind"]["kind"] == "call"
            and expressions[expression["kind"]["callee"]]["kind"].get("ident", {}).get("name")
            == "std.collections.iter.try_collect"
        )
        assert len(call["args"]) == 5, call
        audit_mode = expressions[call["args"][-1]]["kind"]
        if forward:
            modes = [expressions[arm["body"]]["kind"]["value"] for arm in audit_mode["arms"]]
            assert sorted(mode["value"] for mode in modes) == [0, 1, 1, 1], modes
            audit_value = next(mode for mode in modes if mode["value"] == 1)
        else:
            audit_value = audit_mode["value"]
            assert audit_value["value"] == 1, audit_value
        bad_mode = WORK / f"{name}-invalid-audit-mode.mir.json"
        audit_value.update(value=0, raw="0")
        # 本体を変えた負例では元の allocation 証跡を添えない。
        for field in ("allocation_summary_schema", "allocation_summary", "allocation_body_sha256",
                      "allocation_evidence"):
            audit_function.pop(field, None)
        bad_mode.write_text(json.dumps(module, ensure_ascii=False))
        module = json.loads((artifact / "module.mir.json").read_text())
        refs = {ref["impl_id"].split("::", 1)[0]: ref for ref in module["dict_refs"]}
        refs["root.Left"]["impl_id"] = refs["root.Right"]["impl_id"]
        refs["root.Left"]["witness"] = refs["root.Right"]["witness"]
        invalid = WORK / f"{name}-invalid-witness.mir.json"
        invalid.write_text(json.dumps(module, ensure_ascii=False))
        for backend, suffix in (("qbe", "ssa"), ("cranelift", "o")):
            output = WORK / f"{name}-invalid-witness-{backend}.{suffix}"
            rejected = invoke(f"{name}-invalid-witness-{backend}",
                              [REML, "__native-aot-codegen", backend, invalid, output, "0"], 65)
            assert "解決済みの try_collect witness".encode() in rejected.stderr
            assert not output.exists()
            output = WORK / f"{name}-invalid-audit-mode-{backend}.{suffix}"
            rejected = invoke(f"{name}-invalid-audit-mode-{backend}",
                              [REML, "__native-aot-codegen", backend, bad_mode, output, "0"], 65)
            assert "解決済みの try_collect witness".encode() in rejected.stderr
            assert not output.exists()
        print(f"{name} の全6構成、関連 Error の監査、改変された辞書と監査モードの拒否を確認", flush=True)


def verify_numeric_panic():
    cases = []
    for name, ty, left, op, right, message in (
        ("int64-division-zero", "Int64", "9", "/", "0", "division by zero"),
        ("uint64-remainder-zero", "UInt64", "9", "%", "0", "division by zero"),
        ("int8-add-overflow", "Int8", "127", "+", "1", "integer overflow"),
        ("int64-sub-overflow", "Int64", "-9223372036854775808", "-", "1", "integer overflow"),
        ("int64-mul-overflow", "Int64", "4611686018427387904", "*", "2", "integer overflow"),
        ("int64-div-overflow", "Int64", "-9223372036854775808", "/", "-1", "integer overflow"),
        ("uint64-add-overflow", "UInt64", "18446744073709551615", "+", "1", "integer overflow"),
    ):
        cases.append((source(f"numeric-{name}", f"""
fn calculate(a: {ty}, b: {ty}) -> {ty} {{
  let text = "末端の" + "後始末"
  defer {{ std.io.println(text) }}
  a {op} b
}}
fn main() -> Int64 {{
  defer {{ std.io.println("入口の後始末") }}
  let _ = calculate({left}, {right})
  std.io.println("未到達")
  42
}}
"""), "末端の後始末\n入口の後始末\n", message,
           1 if name == "int64-division-zero" else None))
    for name, source_type, target_type, value, message in (
        ("narrow", "Int64", "Int8", "128", "E7101: integer cast out of range"),
        ("negative-unsigned", "Int64", "UInt64", "-1", "E7101: integer cast out of range"),
        ("infinity", "Float64", "Int64", "1.0 / 0.0", "E7102: float to int cast out of range"),
        ("nan", "Float64", "UInt64", "0.0 / 0.0", "E7102: float to int cast out of range"),
        ("float32-upper", "Float32", "UInt8", "256.0", "E7102: float to int cast out of range"),
        ("surrogate", "Int64", "Char", "55296", "E7103: invalid char cast"),
        ("char-large", "UInt64", "Char", "18446744073709551615", "E7103: invalid char cast"),
    ):
        cases.append((source(f"numeric-cast-{name}", f"""
fn convert(value: {source_type}) -> {target_type} {{
  defer {{ std.io.println("変換の後始末") }}
  value as {target_type}
}}
fn main() -> Int64 {{
  defer {{ std.io.println("入口の後始末") }}
  let apply = convert
  let _ = apply({value})
  std.io.println("未到達")
  42
}}
"""), "変換の後始末\n入口の後始末\n", message, None))
    cases.extend((
        (source("numeric-success-bounds", """
fn remainder(a: Int64, b: Int64) -> Int64 { a % b }
fn code_point(value: Int64) -> Char { value as Char }
fn keep(ch: Char) -> Char { ch }
fn main() -> Int64 {
  defer { std.io.println("正常終了") }
  let rem = remainder(-9223372036854775808, -1)
  let truncated = (-0.25) as UInt8
  let convert = code_point
  let letter = keep(convert(12354))
  if rem == 0 && truncated == 0 && letter == 'あ' { 42 } else { 2 }
}
"""), "正常終了\n", None, None),
        (source("numeric-deferred-failure", """
fn stop(zero: Int64) -> () {
  defer { std.io.println("後始末の呼び出し先") }
  let _ = 7 / zero
  std.io.println("未到達")
}
fn make() -> Str {
  defer { stop(0) }
  return "戻らない" + "文字列"
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let message = make()
  std.io.println(message)
  42
}
"""), "後始末の呼び出し先\n入口の後始末\n", "division by zero", 1),
        (source("numeric-global-failure", """
let first = "初期化した" + "値"
let second = initialize(first, 0)
fn initialize(value: Str, divisor: Int64) -> Int64 {
  defer { std.io.println(value) }
  1 / divisor
}
fn main() -> Int64 {
  std.io.println("未到達")
  second
}
"""), "初期化した値\n", "division by zero", 1),
        (source("numeric-operand-temporary", """
fn combine(text: Str, number: Int64) -> Int64 {
  std.io.println(text)
  number
}
fn invoke_with_zero(divisor: Int64) -> Int64 {
  defer { std.io.println("引数評価の後始末") }
  combine("評価済みの" + "引数", 1 / divisor)
}
fn main() -> Int64 { invoke_with_zero(0) }
"""), "引数評価の後始末\n", "division by zero", 1),
        (source("numeric-active-failure", """
pattern (|Quotient|)(value: Int64) = 42 / value
fn check(value: Int64) -> Int64 {
  defer { std.io.println("照合の後始末") }
  match value { | (|Quotient|) result -> result }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  check(0)
}
"""), "照合の後始末\n入口の後始末\n", "division by zero", None),
    ))
    verify_panic_cases(cases, BACKENDS)


def verify_array_bounds():
    cases = []
    reason = "array index is out of range"
    for name, values, index in (
        ("negative", "[42]", "-1"),
        ("upper", "[42]", "1"),
        ("maximum", "[42]", "9223372036854775807"),
        ("empty", "[]", "0"),
    ):
        cases.append((source(f"array-bounds-{name}", f"""
fn get(values: [Int64], position: Int64) -> Int64 {{
  defer {{ std.io.println("取得の後始末") }}
  values[position]
}}
fn main() -> Int64 {{
  let values: [Int64] = {values}
  defer {{ std.io.println("入口の後始末") }}
  let result = get(values, {index})
  std.io.println("失敗後")
  result
}}
"""), "取得の後始末\n入口の後始末\n", reason, None))
    cases.extend((
        (source("array-bounds-temporary", """
fn build_values() -> [Str] {
  std.io.println("対象を評価")
  let values = ["前" + "半"]
  values
}
fn get_position(value: Int64) -> Int64 {
  std.io.println("添字を評価")
  value
}
fn get(position: Int64) -> Str {
  defer { std.io.println("取得の後始末") }
  build_values()[get_position(position)]
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let read = get
  let text = read(-1)
  std.io.println(text)
  42
}
"""), "対象を評価\n添字を評価\n取得の後始末\n入口の後始末\n", reason, 5),
        (source("array-bounds-nested", """
fn position() -> Int64 {
  defer { std.io.println("添字の後始末") }
  [0][1]
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let _ = ["評" + "価"][position()]
  42
}
"""), "添字の後始末\n入口の後始末\n", reason, 5),
        (source("array-bounds-valid-owner", """
fn get(position: Int64) -> Str {
  let values = ["先" + "頭", "末" + "尾"]
  defer { std.io.println("取得の後始末") }
  values[position]
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let first = get(0)
  let last = get(1)
  std.io.println(first)
  std.io.println(last)
  if first == "先頭" && last == "末尾" { 42 } else { 2 }
}
"""), "取得の後始末\n取得の後始末\n先頭\n末尾\n入口の後始末\n", None, 10),
        (source("array-bounds-valid-null", """
fn absent() -> Option<Int64> { None }
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let units = [()]
  let absent_values = [absent()]
  let _ = units[0]
  match absent_values[0] { | None -> 42 | Some(value) -> value }
}
"""), "入口の後始末\n", None, None),
        (source("array-bounds-valid-char", """
fn pick(values: [Char], position: Int64) -> Char { values[position] }
fn expected() -> Char { '𠮷' }
fn main() -> Int64 {
  let pair = (pick(['前', '𠮷'], 1), 42)
  if pair.0 == expected() { pair.1 } else { 2 }
}
"""), "", None, 6),
        (source("array-bounds-guard", """
fn choose(values: [Str]) -> Int64 {
  defer { std.io.println("照合の後始末") }
  match values {
    | ["先頭", ..rest] when rest[0] == "末尾" -> 42
    | _ -> 1
  }
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  choose(["先" + "頭"])
}
"""), "照合の後始末\n入口の後始末\n", reason, 4),
        (source("array-bounds-deferred", """
fn make() -> Str {
  defer { let _ = [42][1] }
  return "未" + "到"
}
fn main() -> Int64 {
  defer { std.io.println("入口の後始末") }
  let value = make()
  std.io.println(value)
  42
}
"""), "入口の後始末\n", reason, 3),
    ))
    verify_panic_cases(cases, BACKENDS)


def verify_propagation():
    cases = (
        (source("propagate-option", """
fn present(ok: Bool) -> Option<Str> {
  if ok { Some("前" + "後") } else { None }
}
fn choose(ok: Bool) -> Option<Str> {
  defer { std.io.println("先に登録") }
  let value = present(ok)?
  defer { std.io.println("成功後に登録") }
  Some(value)
}
fn main() -> Int64 {
  match choose(false) {
    | Some(_) -> 1
    | None -> match choose(true) {
        | Some(value) -> if value == "前後" { 42 } else { 2 }
        | None -> 3
      }
  }
}
"""), '先に登録\n成功後に登録\n先に登録\n', 3),
        (source("propagate-result", """
fn produce(ok: Bool) -> Result<Str, Str> {
  if ok { Ok("成" + "功") } else { Err("失" + "敗") }
}
fn adjust(ok: Bool) -> Result<Str, Str> {
  defer { std.io.println("外") }
  let value = {
    defer { std.io.println("内") }
    produce(ok)?
  }
  std.io.println("継続")
  Ok(value)
}
fn main() -> Int64 {
  match adjust(false) {
    | Ok(_) -> 1
    | Err(error) -> if error == "失敗" { 42 } else { 2 }
  }
}
"""), '内\n外\n', 3),
        (source("propagate-nested-option", """
fn nested(level: Int64) -> Option<Option<Str>> {
  if level == 0 { None }
  else if level == 1 { Some(None) }
  else { Some(Some("内" + "側")) }
}
fn map(level: Int64) -> Option<Int64> {
  let inner = nested(level)?
  match inner {
    | None -> Some(20)
    | Some(value) -> if value == "内側" { Some(22) } else { Some(1) }
  }
}
fn main() -> Int64 {
  match (map(0), map(1), map(2)) {
    | (None, Some(x), Some(y)) -> x + y
    | _ -> 1
  }
}
"""), '', None),
        (source("propagate-arguments", """
fn first() -> Result<Str, Str> {
  std.io.println("第一引数")
  Ok("第" + "一")
}
fn check(ok: Bool) -> Result<Int64, Str> {
  std.io.println("第二引数")
  if ok { Ok(42) } else { Err("元の" + "失敗") }
}
fn last() -> Int64 { std.io.println("第三引数"); 0 }
fn combine(text: Str, value: Int64, tail: Int64) -> Int64 {
  std.io.println(text)
  value + tail
}
fn run(ok: Bool) -> Result<Int64, Str> {
  let local = "局" + "所"
  defer { std.io.println(local) }
  Ok(combine(first()?, check(ok)?, last()))
}
fn main() -> Int64 {
  match run(false) {
    | Err(error) -> if error == "元の失敗" { match run(true) { | Ok(n) -> n | Err(_) -> 1 } } else { 2 }
    | Ok(_) -> 3
  }
}
"""), '第一引数\n第二引数\n局所\n第一引数\n第二引数\n第三引数\n第一\n局所\n', 15),
        (source("propagate-lambda", """
fn pick(flag: Bool) -> Option<Bool> {
  std.io.println("判定")
  if flag { Some(true) } else { None }
}
fn main() -> Int64 {
  let check = |take: Bool, pass: Bool| -> Option<Int64> {
    defer { std.io.println("後始末") }
    if take && pick(pass)? { Some(42) } else { Some(1) }
  }
  match (check(false, false), check(true, false), check(true, true)) {
    | (Some(1), None, Some(n)) -> n
    | _ -> 1
  }
}
"""), '後始末\n判定\n後始末\n判定\n後始末\n', None),
        (source("propagate-unit", """
fn source(present: Bool) -> Option<()> {
  if present { Some(()) } else { None }
}
fn run(present: Bool) -> Option<Int64> {
  let _ = source(present)?
  Some(42)
}
fn main() -> Int64 {
  match (run(false), run(true)) { | (None, Some(n)) -> n | _ -> 1 }
}
"""), "", None),
        (source("propagate-match-guard", """
fn guard(pass: Bool) -> Result<Bool, Str> {
  if pass { Ok(true) } else { Err("照" + "合") }
}
fn run(pass: Bool) -> Result<Int64, Str> {
  defer { std.io.println("照合後") }
  let value = match ("対" + "象", 42) {
    | (label, n) when guard(pass)? ->
        if label == "対象" { n } else { 1 }
    | _ -> { std.io.println("次の腕"); 2 }
  }
  Ok(value)
}
fn main() -> Int64 {
  match run(false) {
    | Err(error) -> if error == "照合" { match run(true) { | Ok(n) -> n | _ -> 1 } } else { 2 }
    | Ok(_) -> 3
  }
}
"""), "照合後\n照合後\n", None),
    )
    verify_exit_cases(cases)

    verify_defer_propagation_rejection()

    wrong_error = source("propagate-wrong-error", """
fn check() -> Result<Int64, Str> { Err("失敗") }
fn run() -> Result<Int64, Int64> { Ok(check()?) }
fn main() -> Int64 { match run() { | Ok(n) -> n | Err(n) -> n } }
""")
    for engine in ("mir", *BACKENDS):
        options = (["--engine", "mir"] if engine == "mir"
                   else ["--engine", "aot", "--backend", engine])
        _, outcome = cli(f"{wrong_error.stem}-{engine}", "run", options, wrong_error, 1)
        assert any(d["code"] == "type.propagate.error_type_incompatible"
                   for d in outcome["diagnostics"]), outcome
        assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome
    print("伝播の型不一致を frontend で診断", flush=True)


def verify_effect_boundary():
    cases = (
        (source("effect-arithmetic", """
fn main() -> Int64 { effect {unsafe} { 40 + 2 } }
"""), "", None),
        (source("effect-let-branch", """
fn choose(flag: Bool) -> Int64 {
  let value = effect {io} {
    if flag {
      std.io.println("選んだ枝")
      42
    } else {
      std.io.println("選ばない枝")
      1
    }
  }
  value
}
fn main() -> Int64 { choose(true) }
"""), "選んだ枝\n", None),
        (source("effect-call-owner", """
fn print(value: Str) -> Int64 {
  std.io.println(value)
  42
}
fn choose(flag: Bool, left: Str, right: Str) -> Int64 {
  print(effect {io} {
    if flag {
      std.io.println("選んだ枝")
      left + right
    } else {
      std.io.println("選ばない枝")
      right + left
    }
  })
}
fn main() -> Int64 { choose(true, "前半", "後半") }
"""), "選んだ枝\n前半後半\n", None),
        (source("effect-defer-return", """
fn run(flag: Bool) -> Int64 {
  defer { std.io.println("外") }
  let value = effect {io} {
    defer { std.io.println("内") }
    if flag { return 42 } else { 0 }
  }
  std.io.println("退出後")
  value
}
fn main() -> Int64 { run(true) }
"""), "内\n外\n", None),
        (source("effect-in-lambda", """
fn main() -> Int64 {
  let check = |flag: Bool| -> Int64 {
    if effect {io} {
      if flag {
        std.io.println("条件")
        true
      } else {
        std.io.println("選ばない条件")
        false
      }
    } { 42 } else { 1 }
  }
  check(true)
}
"""), "条件\n", None),
        (source("unsafe-authorized", """
unsafe fn add(a: Int64, b: Int64) -> Int64 { a + b }
unsafe fn main() -> Int64 { unsafe { add(40, 2) } }
"""), "", "execution.mir.unsafe_policy_denied"),
    )
    for path, stdout, mir_error in cases:
        result, outcome = cli(f"{path.stem}-mir", "run", ["--engine", "mir"],
                              path, 1 if mir_error else 42)
        assert result.stdout == stdout.encode()
        if mir_error:
            assert any(d["code"] == mir_error for d in outcome["diagnostics"]), outcome
        else:
            assert not result.stderr and not outcome["diagnostics"], outcome

        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{path.stem}-{backend}-{linker}"
                options = ["--backend", backend, "--linker", linker]
                if path.stem == "effect-call-owner" and linker == "lld":
                    artifact = WORK / f"artifact-{label}"
                    _, outcome = cli(label, "build", [*options, "--keep-artifacts", artifact],
                                     path, 0)
                    program = artifact / "program"
                    result = invoke(f"{label}-program", [program], 42)
                    program.unlink()
                else:
                    result, outcome = cli(label, "run", ["--engine", "aot", *options], path, 42)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, linker)
                assert result.stdout == stdout.encode() and not result.stderr, label
        print(f"{path.stem} の6構成で出力と終了42を確認", flush=True)

    verify_owners("effect-call-owner", "選んだ枝\n前半後半\n", 1, "効果ブロック")
    for backend in BACKENDS:
        (WORK / f"effect-call-owner-owner-check-{backend}").unlink()

    for path, diagnostic in (
        (source("unsafe-missing", """
fn main() -> Int64 { unsafe { 42 } }
"""), "effects.unsafe.missing_effect"),
        (source("unsafe-pure", """
@pure
fn main() -> Int64 { unsafe { 42 } }
"""), "effects.unsafe.pure_violation"),
    ):
        for engine in ("mir", *BACKENDS):
            options = (["--engine", "mir"] if engine == "mir"
                       else ["--engine", "aot", "--backend", engine])
            _, outcome = cli(f"{path.stem}-{engine}", "run", options, path, 1)
            assert any(d["code"] == diagnostic for d in outcome["diagnostics"]), outcome
            assert not any(e["event"] == "execution.stage_completed" for e in outcome["audit"]), outcome

    for path, detail, flags, status in (
        (source("effect-raw-inactive", """
unsafe fn main() -> Int64 {
  let flag = false
  effect {unsafe} {
    if flag {
      let value = 17
      let pointer = std.interop.c.raw.addr_of(value)
      if std.interop.c.raw.check_alignment(pointer) { 1 } else { 2 }
    } else { 42 }
  }
}
"""), "std.interop.c.raw.check_alignment", [], 42),
        (source("effect-raw-unused-generic", """
unsafe fn latent<T>(pointer: Ptr<T>) -> Bool { std.interop.c.raw.check_alignment(pointer) }
fn main() -> Int64 { 42 }
"""), "std.interop.c.raw.check_alignment", [], 42),
        (source("effect-active-unsafe", """
unsafe fn read(value: Int64) -> Int64 { value }
pattern (|Read|)(value: Int64) = effect {unsafe} { read(value) }
fn main() -> Int64 { match 42 { | (|Read|) value -> value } }
"""), "のunsafe 効果", [], 42),
        (ROOT / "docs/books/programming/examples/V05/experimental/handler_resume_nested.reml",
         "効果", ["--experimental-effects"], 0),
    ):
        _, outcome = cli(f"{path.stem}-llvm", "run",
                         ["--engine", "aot", "--backend", "llvm", "--linker", "lld", *flags],
                         path, status)
        require_stages(outcome, BACKENDS["llvm"])
        for backend in ("qbe", "cranelift"):
            for linker in ("lld", "mold"):
                _, outcome = cli(f"{path.stem}-{backend}-{linker}", "run",
                                 ["--engine", "aot", "--backend", backend, "--linker", linker,
                                  *flags], path, 1)
                assert any(d["code"] == "execution.aot.backend_unsupported"
                           and detail in d["message"] for d in outcome["diagnostics"]), outcome
                assert [e["stage"] for e in outcome["audit"]
                        if e["event"] == "execution.stage_completed"] == ["frontend"], outcome
    print("frontend とコード生成前の効果診断を確認", flush=True)


def ffi_test_environment(c_filename):
    c_source = Path(__file__).resolve().with_name(c_filename)
    fixture = c_source.stem
    obj = WORK / (f"{fixture}.obj" if WINDOWS else f"{fixture}.o")
    oracle = WORK / (f"{fixture}-oracle.exe" if WINDOWS else f"{fixture}-oracle")
    runtime = WORK / (f"reml_runtime_with_{fixture}.lib" if WINDOWS
                      else f"libreml_runtime_with_{fixture}.a")
    if HOST[0] == "Darwin":
        clang = ["xcrun", "--sdk", "macosx", "clang"]
    else:
        clang = [os.environ.get("REML_CLANG", "clang")]
        if not WINDOWS:
            clang.append("-fPIC")
    clang.extend(["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror"])
    invoke(f"{fixture}-object", [*clang, "-c", c_source, "-o", obj], 0)
    linker_flags = ["-fuse-ld=lld"] if WINDOWS else []
    invoke(f"{fixture}-oracle-build", [*clang, *linker_flags, "-DREML_VERIFY_FFI_ORACLE",
                                     c_source, obj, "-o", oracle], 0)
    invoke(f"{fixture}-oracle", [oracle], 42)
    if HOST[0] == "Darwin":
        invoke(f"{fixture}-archive", ["xcrun", "libtool", "-static", "-o", runtime,
                                     os.environ["REML_RUNTIME_PATH"], obj], 0)
    elif WINDOWS:
        native_runtime = os.environ.get("REML_RUNTIME_PATH", REML.with_name("reml_runtime_native.lib"))
        invoke(f"{fixture}-archive", ["llvm-lib", f"/OUT:{runtime}",
                                     native_runtime, obj], 0)
    else:
        shutil.copyfile(os.environ["REML_RUNTIME_PATH"], runtime)
        invoke(f"{fixture}-archive", ["ar", "rcs", runtime, obj], 0)
    return dict(os.environ, REML_RUNTIME_PATH=str(runtime))


def verify_ffi_calls(path, runtime_env, symbols, check_llvm=None, *, borrows=False):
    capability = ["--capability", "ffi"] if borrows else []
    launch_env = dict(os.environ, REML_C_BORROW_GRANT="ffi@stable") if borrows else None
    for backend in BACKENDS:
        for linker in (("lld",) if WINDOWS else ("lld", "mold")):
            label = f"{path.stem}-{backend}-{linker}"
            artifacts = WORK / f"{label}-artifacts"
            selection = ["--backend", backend, "--linker", linker, "--optimization", "2"]
            _, built = cli(label + "-build", "build", [*selection, "--keep-artifacts", artifacts],
                           path, 0, runtime_env)
            require_stages(built, BACKENDS[backend])
            audit_selection(built, backend, linker)
            payload = json.loads((artifacts / "module.mir.json").read_text())
            if check_llvm is not None and backend == "llvm":
                check_llvm((artifacts / "module.ll").read_text(), payload)
            main = next(function for function in payload["functions"] if function["name"] == "main")
            assert "ffi" in main["call_effects"]["effects"], main
            nm = {"Darwin": ["xcrun", "nm"], "Windows": ["llvm-nm"]}.get(HOST[0], ["nm"])
            obj = artifacts / ("module.obj" if WINDOWS else "module.o")
            undefined = invoke(label + "-symbols", [*nm, "-u", obj], 0)
            for symbol in symbols:
                spelling = symbol if HOST[0] == "Darwin" else symbol.removeprefix("_")
                assert spelling.encode() in undefined.stdout, undefined
            assert b"reml_verify_unused_symbol" not in undefined.stdout, undefined
            program = artifacts / ("program.exe" if WINDOWS else "program")
            result = invoke(label + "-program", [program], 42, launch_env)
            assert not result.stdout and not result.stderr, result
            result, run = cli(label + "-run", "run", ["--engine", "aot", *selection, *capability],
                              path, 42, runtime_env)
            require_stages(run, BACKENDS[backend])
            assert not result.stdout and not run["diagnostics"], run
            if borrows:
                insufficient_env = dict(launch_env, REML_C_BORROW_GRANT="ffi@beta")
                denied = invoke(label + "-stage-insufficient", [program], 1, insufficient_env)
                frame = json.loads(denied.stderr.splitlines()[-1].removeprefix(b"REML_PANIC_DIAGNOSTIC_V1 "))
                assert frame["code"] == "execution.capability.denied", frame
                assert frame["required_capability"] == "ffi" and frame["actual_stage"] == "beta", frame
    print(f"{path.stem} の{3 if WINDOWS else 6}構成で C ABI と公開 build/run を確認", flush=True)


def llvm_c_signature(text):
    if WINDOWS:
        # MSVC の拡張属性は _Bool に限られる。
        return re.sub(r"(?<!i1) zeroext(?! i1\b)| signext", "", text)
    if HOST == ("Linux", "aarch64"):
        return text.replace(" signext", "").replace(" zeroext", "")
    return text


def verify_extern_c_scalars():
    env = ffi_test_environment("check-extern-scalars.c")
    host_target = {
        ("Darwin", "arm64"): "arm64-apple-darwin",
        ("Darwin", "x86_64"): "x86_64-apple-darwin",
        ("Linux", "x86_64"): "x86_64-unknown-linux-gnu",
        ("Linux", "aarch64"): "aarch64-unknown-linux-gnu",
    }[HOST]
    foreign_target = "x86_64-unknown-linux-gnu" if HOST[0] == "Darwin" else "arm64-apple-darwin"
    libc = source("ffi-libc", """
extern "C" {
  @link_name("abs")
  @callconv("c")
  @target("arm64-apple-darwin")
  fn int_abs(value: Int32) -> Int32;
  @link_name("llabs")
  fn long_abs(value: Int64) -> Int64;
  @link_name("reml_verify_unused_symbol")
  fn unused(value: UInt64) -> UInt64;
}
unsafe fn main() -> Int64 {
  unsafe {
    if int_abs(-42 as Int32) == (42 as Int32) && long_abs(-4294967338) == 4294967338 {
      42
    } else { 1 }
  }
}
""".replace('"arm64-apple-darwin"', f'"{host_target}"'))
    mixed = source("ffi-c-scalars", """
extern "C" {
  @link_name("reml_verify_ffi_i32")
  fn signed32(value: Int32) -> Int32;
  @link_name("reml_verify_ffi_u32")
  fn unsigned32(value: UInt32) -> UInt32;
  @link_name("reml_verify_ffi_i64")
  fn signed64(value: Int64) -> Int64;
  @link_name("reml_verify_ffi_u64")
  fn unsigned64(value: UInt64) -> UInt64;
  @link_name("reml_verify_ffi_f32")
  fn single(value: Float32) -> Float32;
  @link_name("reml_verify_ffi_f64")
  fn double(value: Float64) -> Float64;
  @link_name("reml_verify_ffi_stack")
  fn mix(a: Int32, p: Float64, b: Int64, q: Float64, c: Int32, r: Float64,
         d: Int64, s: Float64, e: Int32, t: Float64, f: Int64, u: Float64,
         g: Int32, v: Float64, h: Int64, w: Float64, i: Int32, x: Float32,
         j: Int64, y: Float64) -> Int64;
}
unsafe fn main() -> Int64 {
  let upper: UInt64 = 17293822569102704640
  let expected: UInt64 = 17293822569102704682
  unsafe {
    if (signed32(-41 as Int32) as Int64) != -42 { 1 }
    else if (unsigned32(4026531840 as UInt32) as UInt64) != (4026531882 as UInt64) { 2 }
    else if signed64(-4294967296) != -4294967338 { 3 }
    else if unsigned64(upper) != expected { 4 }
    else if (single(-10.0 as Float32) as Float64) != -10.5 { 5 }
    else if double(16777216.0) != 16777216.25 { 6 }
    else {
      mix(-1 as Int32, 1.25, -2, 2.25, -3 as Int32, 3.25, -4, 4.25,
          -5 as Int32, 5.25, -6, 6.25, -7 as Int32, 7.25, -8, 8.25,
          -9 as Int32, 9.25 as Float32, -10, 10.25)
    }
  }
}
""")
    verify_ffi_calls(libc, None, ("_llabs",))
    verify_ffi_calls(mixed, env, ("_reml_verify_ffi_stack",))

    result, outcome = cli("ffi-default", "run", ["--engine", "aot"], libc, 42)
    require_stages(outcome, BACKENDS["llvm"])
    assert not result.stdout and not outcome["diagnostics"], outcome

    for name, declaration, detail, completed in (
        ("unit-parameter", 'extern "C" { @link_name("wrong") fn wrong(x: Unit) -> Int64; }',
         "type_shape_unsupported", ["frontend"]),
        # macOS arm64 では固定引数が C スカラーの宣言を受理する。対象外の固定引数を検査する。
        ("varargs", 'extern "C" { @link_name("variadic") fn variadic(x: Unit, ...) -> i64; }',
         "varargs_unsupported", ["frontend"]),
        ("target", f'extern "C" {{ @link_name("wrong") @target("{foreign_target}") fn wrong(x: Int64) -> Int64; }}',
         "target_mismatch", ["frontend"]),
        ("callconv", 'extern "C" { @link_name("wrong") @callconv("win64") fn wrong(x: Int64) -> Int64; }',
         "callconv_target_mismatch", ["frontend"]),
        ("unsafe", 'extern "C" { @link_name("abs") fn unmarked(x: Int32) -> Int32; }\nfn main() -> Int64 { unmarked(1 as Int32) as Int64 }',
         "ffi.contract.unsafe_required", []),
        ("unsafe-effect", '''
extern "C" { @link_name("abs") fn unmarked(x: Int32) -> Int32; }
fn main() -> i64 !{ffi} { (unsafe { unmarked(1 as i32) }) as i64 }
''', "effects.contract.mismatch", []),
        ("outside-block", '''
extern "C" { @link_name("abs") fn unmarked(x: Int32) -> Int32; }
unsafe fn main() -> Int64 {
  let value = unsafe { unmarked(1 as Int32) }
  unmarked(value) as Int64
}
''', "ffi.contract.unsafe_required", []),
        ("function-value", '''
extern "C" { @link_name("abs") @callconv("system") fn unmarked(x: Int32) -> Int32; }
unsafe fn main() -> Int64 {
  unsafe {
    let indirect = unmarked
    indirect(1 as Int32) as Int64
  }
}
''', "ffi.contract.function_value_unsupported", []),
    ):
        path = source(f"ffi-unsupported-{name}", declaration
                      + ("\nfn main() -> Int64 { 42 }\n" if completed else "\n"))
        for backend in BACKENDS:
            label = f"{path.stem}-{backend}"
            artifacts = WORK / f"{label}-artifacts"
            result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                                  "--keep-artifacts", artifacts], path, 1)
            if backend == "llvm" and completed:
                assert f"backend.mir.extern.{detail}".encode() in result.stderr, result.stderr
            else:
                assert any(detail in d["code"] or detail in d["message"]
                           for d in outcome["diagnostics"]), outcome
            assert [event["stage"] for event in outcome["audit"]
                    if event["event"] == "execution.stage_completed"] == completed, outcome
            assert not (artifacts / "module.o").exists()
        print(f"{path.stem} の生成前診断を確認", flush=True)

    borrowed_pointer = source("ffi-borrowed-pointer", """
extern "C" {
  @link_name("reml_verify_borrowed_ptr")
  @ownership(parameter: "data", mode: "borrowed", lifetime: "call", mutability: "const")
  fn read(data: Ptr<UInt8>) -> Int64;
}
fn main() -> Int64 { 42 }
""")
    for backend in BACKENDS:
        label = f"{borrowed_pointer.stem}-{backend}"
        artifacts = WORK / f"{label}-artifacts"
        _, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                         "--keep-artifacts", artifacts], borrowed_pointer, 0)
        require_stages(outcome, BACKENDS[backend])
        invoke(label + "-program", [artifacts / "program"], 42)
    print("未使用の借用ポインタ宣言を3バックエンドで確認", flush=True)


def verify_extern_c_narrow():
    env = ffi_test_environment("check-extern-narrow.c")
    narrow = source("ffi-c-narrow", """
type alias CSigned = Int8
type alias CByte = CSigned
type alias CUnsignedHalf = UInt16
type alias CFlag = Bool
type alias CVoid = Unit
extern "C" {
  @link_name("reml_verify_ffi_i8")
  fn signed_byte(value: CByte) -> CByte;
  @link_name("reml_verify_ffi_u8")
  fn unsigned_byte(value: UInt8) -> UInt8;
  @link_name("reml_verify_ffi_i16")
  fn signed_half(value: Int16) -> Int16;
  @link_name("reml_verify_ffi_u16")
  fn unsigned_half(value: CUnsignedHalf) -> CUnsignedHalf;
  @link_name("reml_verify_ffi_bool")
  fn invert(value: CFlag) -> CFlag;
  @link_name("reml_verify_ffi_reset")
  fn reset() -> CVoid;
  @link_name("reml_verify_ffi_count")
  fn count() -> UInt8;
  @link_name("reml_verify_ffi_note")
  fn note(a: CByte, b: UInt8, c: Int16, d: CUnsignedHalf, e: CFlag,
          f: CByte, g: UInt8, h: Int16, i: CUnsignedHalf, j: CFlag, k: CByte);
}
unsafe fn early(skip: Bool) -> Int64 {
  unsafe {
    let byte = signed_byte(if skip { return 42 } else { -125 as Int8 })
    if (byte as Int64) == -42 { 42 } else { 7 }
  }
}
unsafe fn main() -> Int64 {
  unsafe {
    reset()
    note(-125 as Int8, 240 as UInt8, -32000 as Int16, 64000 as UInt16, true,
         -19 as Int8, 219 as UInt8, -31003 as Int16, 65042 as UInt16, false, -100 as Int8)
    if (signed_byte(-125 as Int8) as Int64) != -42 { 1 }
    else if (unsigned_byte(240 as UInt8) as UInt64) != (250 as UInt64) { 2 }
    else if (signed_half(-32000 as Int16) as Int64) != -1042 { 3 }
    else if (unsigned_half(64000 as UInt16) as UInt64) != (65042 as UInt64) { 4 }
    else if invert(false) == false || invert(true) { 5 }
    else if (count() as Int64) != 1 { 6 }
    else if early(false) == 42 { early(true) }
    else { 8 }
  }
}
""")

    def check_llvm(ir, payload):
        for declaration in (
            "declare signext i8 @reml_verify_ffi_i8(i8 signext)",
            "declare zeroext i8 @reml_verify_ffi_u8(i8 zeroext)",
            "declare signext i16 @reml_verify_ffi_i16(i16 signext)",
            "declare zeroext i16 @reml_verify_ffi_u16(i16 zeroext)",
            "declare zeroext i1 @reml_verify_ffi_bool(i1 zeroext)",
            "declare void @reml_verify_ffi_reset()",
            "declare void @reml_verify_ffi_note(i8 signext, i8 zeroext, i16 signext, i16 zeroext, i1 zeroext,",
        ):
            assert llvm_c_signature(declaration) in ir, declaration
        assert re.search(llvm_c_signature(r"call signext i8 @reml_verify_ffi_i8\(i8 signext "), ir)
        assert re.search(llvm_c_signature(r"call void @reml_verify_ffi_note\(i8 signext "), ir)
        bindings = {binding["name"]: binding for binding in payload["externs"]}
        assert bindings["signed_byte"]["params"][0]["ty"] == bindings["signed_byte"]["return_type"] == "Int8"
        assert bindings["unsigned_half"]["return_type"] == "UInt16"
        assert bindings["invert"]["return_type"].lower() == "bool"
        assert bindings["reset"]["return_type"] in ("unit", "Unit", "()")

    verify_ffi_calls(narrow, env, ("_reml_verify_ffi_i8", "_reml_verify_ffi_bool", "_reml_verify_ffi_note"),
                     check_llvm)


def verify_extern_c_borrow():
    env = ffi_test_environment("check-extern-borrow.c")
    positive = source("ffi-c-borrow", """
extern "C" {
  @link_name("reml_verify_ffi_read_pair")
  @ownership(parameter = "left", mode = "borrowed", lifetime = "call", mutability = "const")
  @ownership(parameter = "right", mode = "borrowed", lifetime = "call", mutability = "const")
  @ownership(parameter = "ready", mode = "borrowed", lifetime = "call", mutability = "const")
  @ownership(parameter = "factor", mode = "borrowed", lifetime = "call", mutability = "const")
  @ownership(parameter = "marker", mode = "borrowed", lifetime = "call", mutability = "const")
  fn foreign_read(offset: Int16, left: Ptr<Int32>, right: Ptr<Int16>, enabled: Bool,
      ready: Ptr<Bool>, factor: Ptr<Float64>, marker: Ptr<UInt8>) -> Int64;
}
unsafe fn main() -> Int64 {
  unsafe {
    var left: Int32 = 7
    let pointer = std.interop.c.raw.addr_of(left)
    left = 34 as Int32
    foreign_read(-2 as Int16, pointer, std.interop.c.raw.addr_of(10 as Int16), true,
        std.interop.c.raw.addr_of(true), std.interop.c.raw.addr_of(1.25),
        std.interop.c.raw.addr_of(240 as UInt8))
  }
}
""")
    verify_ffi_calls(positive, env, (
        "_reml_verify_ffi_read_pair", "_reml_raw_memory_borrow_read_handle_v1",
    ), borrows=True)
    for backend, stages in BACKENDS.items():
        _, rejected = cli(f"ffi-c-borrow-denied-{backend}", "run", [
            "--engine", "aot", "--backend", backend, "--linker", "lld",
            "--env", "REML_C_BORROW_GRANT=ffi@stable",
        ], positive, 1, env)
        require_stages(rejected, stages)
        diagnostic = rejected["diagnostics"][0]
        assert diagnostic["code"] == "execution.capability.denied", diagnostic
        assert diagnostic["details"]["reason"] == "grant_missing", diagnostic
        assert diagnostic["details"]["required_capability"] == "ffi", diagnostic
    scoped = source("ffi-c-borrow-scoped", """
extern "C" {
  @link_name("reml_verify_ffi_print_borrow")
  @ownership(parameter = "value", mode = "borrowed", lifetime = "call", mutability = "const")
  fn print_borrow(value: Ptr<Int32>) -> Unit;
}
fn relay(value: Ptr<Int32>) -> Ptr<Int32> { value }
unsafe fn main() -> Int64 {
  unsafe {
    var index: Int64 = 0
    while index < 2 {
      let value: Int32 = index as Int32
      let pointer = relay(std.interop.c.raw.addr_of(value))
      defer { print_borrow(pointer) }
      index = index + 1
    }
    42
  }
}
""")
    for backend in BACKENDS:
        for linker in ("lld", "mold"):
            label = f"{scoped.stem}-{backend}-{linker}"
            result, run = cli(label, "run", ["--engine", "aot", "--backend", backend, "--linker", linker, "--capability", "ffi"],
                              scoped, 42, env)
            require_stages(run, BACKENDS[backend])
            assert result.stdout.decode() == "借用 0\n借用 1\n" and not result.stderr, result
    print("ループの各回で defer が借用を読み、後始末後にスコープを終了", flush=True)

    condition = source("ffi-c-borrow-while-condition", """
extern "C" {
  @link_name("reml_verify_ffi_print_borrow")
  @ownership(parameter = "value", mode = "borrowed", lifetime = "call", mutability = "const")
  fn print_borrow(value: Ptr<Int32>) -> Unit;
}
unsafe fn observe(pointer: Ptr<Int32>) -> Bool {
  unsafe {
    print_borrow(pointer)
    true
  }
}
unsafe fn count(limit: Int64) -> Int64 {
  unsafe {
    var index: Int64 = 0
    while index < limit && observe(std.interop.c.raw.addr_of(index as Int32)) {
      index = index + 1
    }
    index
  }
}
unsafe fn main() -> Int64 {
  unsafe { 40 + count(0) + count(2) }
}
""")
    for backend in BACKENDS:
        for linker in ("lld", "mold"):
            label = f"{condition.stem}-{backend}-{linker}"
            result, run = cli(label, "run", ["--engine", "aot", "--backend", backend, "--linker", linker, "--capability", "ffi"],
                              condition, 42, env)
            require_stages(run, BACKENDS[backend])
            assert result.stdout.decode() == "借用 0\n借用 1\n" and not result.stderr, result
    print("短絡する while 条件で一時値を借用し、0 回と 2 回の評価を確認", flush=True)

    stale = source("ffi-c-borrow-stale", """
extern "C" {
  @link_name("reml_verify_ffi_pointer_must_not_run")
  @ownership(parameter = "left", mode = "borrowed", lifetime = "call", mutability = "const")
  @ownership(parameter = "right", mode = "borrowed", lifetime = "call", mutability = "const")
  fn must_not_run(left: Ptr<Int32>, right: Ptr<Int32>) -> Int64;
}
unsafe fn expired() -> Ptr<Int32> {
  unsafe {
    let gone: Int32 = 42
    std.interop.c.raw.addr_of(gone)
  }
}
unsafe fn main() -> Int64 !{io} {
  unsafe {
    let live: Int32 = 7
    let dead = expired()
    defer { std.io.println("後始末") }
    must_not_run(std.interop.c.raw.addr_of(live), dead)
  }
}
""")
    for backend in BACKENDS:
        for linker in ("lld", "mold"):
            label = f"{stale.stem}-{backend}-{linker}"
            result, run = cli(label, "run", ["--engine", "aot", "--backend", backend, "--linker", linker, "--capability", "ffi"],
                              stale, 1, env)
            require_stages(run, BACKENDS[backend])
            assert result.stdout.decode() == "後始末\n", result
            assert b"E7201: FFI borrowed pointer is expired" in result.stderr, result
    print("失効した2番目の借用で C に到達せず、後始末を全6構成で確認", flush=True)

    mutable = source("ffi-c-borrow-mutable", """
extern "C" {
  @link_name("unselected")
  @ownership(parameter = "ptr", mode = "borrowed", lifetime = "call", mutability = "mut")
  fn unselected(ptr: Ptr<Int32>) -> Int64;
}
fn main() -> Int64 { 42 }
""")
    for backend in BACKENDS:
        label = f"{mutable.stem}-{backend}"
        artifacts = WORK / f"{label}-artifacts"
        result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                               "--keep-artifacts", artifacts], mutable, 1)
        require_stages(outcome, ["frontend"])
        assert b"pointer_bridge_unsupported" in result.stderr, result
        assert not (artifacts / "module.o").exists()
    print("可変の借用をオブジェクト生成前に診断", flush=True)


def verify_extern_c_owned():
    env = ffi_test_environment("check-extern-owned.c")
    externs = """
extern "C" {
  @link_name("reml_verify_ffi_allocate")
  @ownership(result = true, mode = "owned", allocator = "verify-ffi", destructor = "reml_verify_ffi_destroy", nullable = false)
  fn allocate(value: Int64) -> std.interop.c.memory.ForeignPtr<Int64>;
  @link_name("reml_verify_ffi_read_owned")
  @ownership(parameter = "value", mode = "borrowed", lifetime = "call", mutability = "const")
  fn observe(value: std.interop.c.memory.ForeignPtr<Int64>) -> Int64;
  @link_name("reml_verify_ffi_release_count")
  fn releases() -> Int64;
}
"""
    positive = source("ffi-c-owned", externs + """
fn relay(value: std.interop.c.memory.ForeignPtr<Int64>) -> std.interop.c.memory.ForeignPtr<Int64> {
  value
}
unsafe fn create() -> std.interop.c.memory.ForeignPtr<Int64> {
  unsafe {
    let original = allocate(42)
    let copy = original
    return relay(copy)
  }
}
unsafe fn fail() -> Result<Int64, Int64> {
  unsafe {
    let value = allocate(17)
    let _ = observe(value)
    let failure: Result<Int64, Int64> = Err(8)
    match failure { | Err(error) -> Err(error) | Ok(_) -> Ok(0) }
  }
}
unsafe fn main() -> Int64 {
  unsafe {
    let value = create()
    let _ = allocate(7)
    let failure = fail()
    let read = observe(value)
    let temporary = observe(allocate(11))
    match failure { | Err(8) -> if releases() == 3 && temporary == 11 { read } else { 2 }
                    | _ -> 3 }
  }
}
""")
    panicking = source("ffi-c-owned-panic", externs + """
unsafe fn main() -> Int64 !{io} {
  unsafe {
    let value = allocate(21)
    let copy = value
    defer {
      if observe(copy) == 21 { std.io.println("後始末") } else { () }
    }
    panic("所有値の片付け")
  }
}
""")
    invalid_source = externs + """
unsafe fn main() -> Int64 !{io} {
  unsafe {
    let value = allocate(9)
    defer { std.io.println("後始末") }
    observe(allocate(INVALID))
  }
}
"""
    null = source("ffi-c-owned-null", invalid_source.replace("INVALID", "-1"))
    misaligned = source("ffi-c-owned-misaligned", invalid_source.replace("INVALID", "-2"))
    expected_output = "解放 7\n解放 17\n解放 11\n解放 42\n".encode()
    for backend, stages in BACKENDS.items():
        for linker in ("lld", "mold"):
            label = f"{positive.stem}-{backend}-{linker}"
            selection = ["--backend", backend, "--linker", linker, "--optimization", "2"]
            artifacts = WORK / f"{label}-artifacts"
            _, outcome = cli(label + "-build", "build",
                             [*selection, "--keep-artifacts", artifacts], positive, 0, env)
            require_stages(outcome, stages)
            audit_selection(outcome, backend, linker)
            symbols = invoke(label + "-symbols", ["xcrun", "nm", "-u", artifacts / "module.o"], 0)
            for symbol in (b"_reml_verify_ffi_destroy", b"_reml_extern_owned_pointer_adopt_v2"):
                assert symbol in symbols.stdout, symbols
            result = invoke(label + "-program", [artifacts / "program"], 42,
                            dict(os.environ, REML_C_BORROW_GRANT="ffi@stable"))
            assert result.stdout == expected_output and not result.stderr, result
            for path, status, stdout, diagnostic in (
                (positive, 42, expected_output, None),
                (panicking, 1, "後始末\n解放 21\n".encode(), "所有値の片付け".encode()),
                (null, 1, "後始末\n解放 9\n".encode(), b"E7202: FFI owned pointer is null"),
                (misaligned, 1, "未整列の返却を解放\n後始末\n解放 9\n".encode(),
                 b"E7202: FFI owned pointer is misaligned"),
            ):
                result, outcome = cli(f"{path.stem}-{backend}-{linker}-run", "run",
                                      ["--engine", "aot", *selection, "--capability", "ffi"], path, status, env)
                require_stages(outcome, stages)
                assert result.stdout == stdout, result
                assert (not result.stderr if diagnostic is None else diagnostic in result.stderr), result
    print("所有ポインタの正常終了・Err・panic・NULL・整列違反を全6構成で確認", flush=True)

    for name, declarations, diagnostic in (
        ("nullable", externs.replace("nullable = false", "nullable = true"), "pointer_bridge_unsupported"),
        ("raw-result", externs.replace("std.interop.c.memory.ForeignPtr<Int64>", "Ptr<Int64>"),
         "pointer_bridge_unsupported"),
        ("destructor-conflict", externs.replace('link_name("reml_verify_ffi_release_count")',
                                                'link_name("reml_verify_ffi_destroy")'),
         "destructor_symbol_conflict"),
    ):
        path = source(f"ffi-c-owned-{name}", declarations + "fn main() -> Int64 { 42 }\n")
        for backend in BACKENDS:
            label = f"{path.stem}-{backend}"
            artifacts = WORK / f"{label}-artifacts"
            result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                                   "--keep-artifacts", artifacts], path, 1, env)
            require_stages(outcome, ["frontend"])
            assert diagnostic.encode() in result.stderr and not (artifacts / "module.o").exists(), result
    print("nullable・生ポインタ形状・destructor のシンボル衝突を生成前に診断", flush=True)


def verify_extern_c_transfer():
    env = ffi_test_environment("check-extern-transfer.c")
    pointer = "std.interop.c.memory.ForeignPtr<Int64>"
    allocation = 'allocator = "verify-ffi", destructor = "reml_verify_ffi_destroy"'

    def parameter(name, mutable=False, contract=allocation):
        flag = ', mutability = "mut"' if mutable else ""
        return f'@ownership(parameter = "{name}", mode = "transferred", {contract}{flag})'

    declarations = f"""
  @link_name("reml_verify_ffi_allocate")
  @ownership(result = true, mode = "owned", {allocation}, mutability = "mut")
  fn allocate(value: Int64) -> {pointer};
  @link_name("reml_verify_ffi_allocate_readonly")
  @ownership(result = true, mode = "owned", {allocation}, mutability = "const")
  fn allocate_readonly(value: Int64) -> {pointer};
  @link_name("reml_verify_ffi_read_owned")
  @ownership(parameter = "value", mode = "borrowed", lifetime = "call", mutability = "const")
  fn observe(value: {pointer}) -> Int64;
  @link_name("reml_verify_ffi_release_count")
  fn releases() -> Int64;
"""

    def fixture(name, extra, body):
        return source("ffi-c-transfer-" + name, 'extern "C" {\n' + declarations + extra + "}\n" + body)

    good = fixture("ok", f"""
  @link_name("reml_verify_ffi_take")
  {parameter("left", mutable=True)}
  @ownership(parameter = "view", mode = "borrowed", lifetime = "call", mutability = "const")
  {parameter("right")}
  fn consume(left: {pointer}, view: {pointer}, right: {pointer}) -> Int64;
  @link_name("reml_verify_ffi_destroy")
  {parameter("value")}
  fn destroy(value: {pointer});
""", """
unsafe fn main() -> Int64 {
  unsafe {
    let left = allocate(39)
    let view = allocate(2)
    let copy = left
    let prior = observe(copy)
    let answer = consume(left, view, allocate_readonly(1))
    destroy(allocate(7))
    if releases() == 3 && prior == 39 && observe(view) == 2 { answer } else { 3 }
  }
}
""")
    after = fixture("moved", f"""
  @link_name("reml_verify_ffi_destroy")
  {parameter("value")}
  fn destroy(value: {pointer});
  @link_name("reml_verify_ffi_reject_one")
  @ownership(parameter = "value", mode = "borrowed", lifetime = "call", mutability = "const")
  fn must_not_enter(value: {pointer}) -> Int64;
""", """
unsafe fn main() -> Int64 !{io} {
  unsafe {
    let value = allocate(8)
    let copy = value
    defer { std.io.println("後始末") }
    destroy(value)
    must_not_enter(copy)
  }
}
""")

    def reject_pair(name, right_annotation, right_ty, right_expr, setup=""):
        return fixture(name, f"""
  @link_name("reml_verify_ffi_reject_pair")
  {parameter("left")}
  {right_annotation}
  fn must_not_enter(left: {pointer}, right: {right_ty}) -> Int64;
""", setup + """
unsafe fn main() -> Int64 !{io} {
  unsafe {
    let value = allocate(12)
    let backup = value
    defer {
      if observe(backup) == 12 { std.io.println("所有権を保持") } else { () }
    }
    must_not_enter(value, RIGHT)
  }
}
""".replace("RIGHT", right_expr))

    contract_error = "allocator, destructor or mutability differs"
    rejects = [
        (after, "解放 8\n後始末\n", "ForeignPtr has moved"),
        (reject_pair("duplicate", parameter("right"), pointer, "backup"),
         "所有権を保持\n解放 12\n", "conflicting call arguments"),
        (reject_pair("alias-borrow", '@ownership(parameter = "right", mode = "borrowed", lifetime = "call")',
                     pointer, "backup"),
         "所有権を保持\n解放 12\n", "conflicting call arguments"),
        (reject_pair("domain", parameter("right", contract=allocation.replace("verify-ffi", "elsewhere")),
                     pointer, "allocate(13)"),
         "解放 13\n所有権を保持\n解放 12\n", contract_error),
        (reject_pair("destructor", parameter("right", contract=allocation.replace("ffi_destroy", "ffi_wrong_destroy")),
                     pointer, "allocate(13)"),
         "解放 13\n所有権を保持\n解放 12\n", contract_error),
        (reject_pair("read-only", parameter("right", mutable=True), pointer, "allocate_readonly(13)"),
         "解放 13\n所有権を保持\n解放 12\n", contract_error),
        (reject_pair("argument-panic", parameter("right"), pointer, "argument_failure()", f"""
fn argument_failure() -> {pointer} {{ panic("引数の評価で失敗") }}
"""),
         "所有権を保持\n解放 12\n", "引数の評価で失敗"),
        (reject_pair("raw-expired", '@ownership(parameter = "right", mode = "borrowed", lifetime = "call")',
                     "Ptr<Int64>", "expired()", """
unsafe fn expired() -> Ptr<Int64> {
  unsafe { let n: Int64 = 4; std.interop.c.raw.addr_of(n) }
}
"""),
         "所有権を保持\n解放 12\n", "E7201: FFI borrowed pointer is expired"),
    ]
    for backend, stages in BACKENDS.items():
        for linker in ("lld", "mold"):
            selection = ["--backend", backend, "--linker", linker, "--optimization", "2"]
            label = f"{good.stem}-{backend}-{linker}"
            keep = WORK / f"{label}-artifacts"
            _, built = cli(label + "-build", "build", [*selection, "--keep-artifacts", keep], good, 0, env)
            require_stages(built, stages)
            audit_selection(built, backend, linker)
            symbols = invoke(label + "-symbols", ["xcrun", "nm", "-u", keep / "module.o"], 0)
            assert b"_reml_extern_pointer_call_prepare_v1" in symbols.stdout
            result = invoke(label + "-program", [keep / "program"], 42,
                            dict(os.environ, REML_C_BORROW_GRANT="ffi@stable"))
            expected = "解放 40\n解放 1\n解放 7\n解放 2\n".encode()
            assert result.stdout == expected and not result.stderr, result
            result, outcome = cli(label + "-run", "run", ["--engine", "aot", *selection, "--capability", "ffi"], good, 42, env)
            require_stages(outcome, stages)
            assert result.stdout == expected and not result.stderr, result
            for path, stdout, diagnostic in rejects:
                label = f"{path.stem}-{backend}-{linker}"
                result, outcome = cli(label, "run", ["--engine", "aot", *selection, "--capability", "ffi"], path, 1, env)
                require_stages(outcome, stages)
                assert diagnostic.encode() in result.stderr, result
                assert "拒否予定".encode() not in result.stdout and "別の解放関数".encode() not in result.stdout, result
                assert result.stdout == stdout.encode(), result
    print("移譲・借用の同時呼び出し、移譲後の別名、全引数照合の失敗を全6構成で確認", flush=True)

    direct = fixture("direct-reuse", f"""
  @link_name("reml_verify_ffi_destroy")
  {parameter("value")}
  fn destroy(value: {pointer});
""", """
unsafe fn main() -> Int64 {
  unsafe {
    let value = allocate(8)
    destroy(value)
    observe(value)
  }
}
""")
    for backend in BACKENDS:
        label = f"{direct.stem}-{backend}"
        artifacts = WORK / f"{label}-artifacts"
        result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                               "--keep-artifacts", artifacts], direct, 1, env)
        require_stages(outcome, ["frontend"])
        assert b"backend.mir.extern.ownership.use_after_transfer" in result.stderr, result
        assert not (artifacts / "module.o").exists()
    print("移譲後に同じ束縛を直接使う入力を生成前に診断", flush=True)


def verify_extern_c_indirect():
    env = ffi_test_environment("check-extern-indirect.c")
    named = """
extern "C" {
  @link_name("reml_verify_ffi_indirect_mix")
  fn native_calculate(first: Int8, second: UInt16, scale: Float32, flag: Bool) -> Int8;
  @link_name("reml_verify_ffi_indirect_void")
  fn native_notify();
  @link_name("reml_verify_ffi_indirect_void_calls")
  fn count_notifications() -> Int64;
}
type Calculation = std.interop.c.function.FnPtr<(Int8, UInt16, Float32, Bool), Int8>
fn relay(pointer: Calculation) -> Calculation { pointer }
unsafe fn compute(pointer: Calculation) -> Int8 {
  unsafe { pointer(-13 as Int8, 52 as UInt16, 2.0 as Float32, true) }
}
"""
    from_c = """
extern "C" {
  @link_name("reml_verify_ffi_select_target")
  fn select_target(primary: Bool) -> Calculation;
  @link_name("reml_verify_ffi_apply_target")
  fn apply_target(pointer: Calculation) -> Int8;
  @link_name("reml_verify_ffi_null_target")
  fn null_target() -> Calculation;
  @link_name("reml_verify_ffi_apply_float_target")
  fn apply_float_target(pointer: FnPtr<(Float64,), Float64>, value: Float64) -> Float64;
  @link_name("fabs")
  fn absolute_value(value: Float64) -> Float64;
}
"""
    good = source("ffi-c-indirect", named + from_c + """
unsafe fn main() -> Int64 {
  let chosen = relay(native_calculate)
  let notify: FnPtr<(), Unit> = native_notify
  unsafe {
    notify()
    let from_c = select_target(true)
    let other = select_target(false)
    if compute(chosen) == (42 as Int8) && compute(from_c) == (42 as Int8) &&
        compute(other) == (-62 as Int8) &&
        apply_target(chosen) == (42 as Int8) && count_notifications() == 1 {
      if apply_float_target(absolute_value, -42.0) == 42.0 { 42 } else { 1 }
    } else { 1 }
  }
}
""")
    def check_llvm(ir, payload):
        assert re.search(llvm_c_signature(r"call signext i8 %[^ (]+\(i8 signext .*i16 zeroext .*float .*i1 zeroext "), ir), ir
        compute = next(fn for fn in payload["functions"] if fn["name"] == "compute")
        relay = next(fn for fn in payload["functions"] if fn["name"] == "relay")
        assert {"unsafe", "ffi"}.issubset(compute["call_effects"]["effects"]), compute
        assert {"unsafe", "ffi"}.isdisjoint(relay["call_effects"]["effects"]), relay
        nodes = [expr["kind"] for fn in payload["functions"] for expr in fn["exprs"]]
        assert any(node["kind"] == "extern_address" and node["binding"] == "native_calculate"
                   for node in nodes), nodes

    verify_ffi_calls(good, env, ["_reml_verify_ffi_indirect_mix", "_reml_verify_ffi_select_target",
                                "_reml_verify_ffi_apply_target", "_fabs"], check_llvm)
    linkers = ("lld",) if WINDOWS else ("lld", "mold")
    object_name = "module.obj" if WINDOWS else "module.o"
    null_target = source("ffi-c-indirect-null", named + from_c + """
unsafe fn main() -> i64 {
  unsafe {
    defer { let _ = std.io.println("後始末") }
    let pointer = null_target()
    compute(pointer) as Int64
  }
}
""")
    for backend, stages in BACKENDS.items():
        for linker in linkers:
            label = f"{null_target.stem}-{backend}-{linker}"
            selection = ["--backend", backend, "--linker", linker, "--optimization", "2"]
            result, outcome = cli(label, "run", ["--engine", "aot", *selection], null_target, 1, env)
            require_stages(outcome, stages)
            assert result.stdout.splitlines() == ["後始末".encode()], result
            assert b"FFI function pointer is null" in result.stderr, result

    rejects = [
        ("unsafe", "pointer(-13 as Int8, 52 as UInt16, 2.0 as Float32, true) as Int64",
         "ffi.contract.unsafe_required"),
        ("arity", "unsafe { pointer(-13 as Int8) as Int64 }", "ffi.contract.arity_mismatch"),
        ("argument", "unsafe { pointer(true, 52 as UInt16, 2.0 as Float32, true) as Int64 }",
         "type.mismatch"),
        ("closure", "let _copy: (Int8, UInt16, Float32, Bool) -> Int8 = pointer; 42", "type.mismatch"),
    ]
    for name, body, diagnostic in rejects:
        path = source(f"ffi-c-indirect-{name}", named + f"""
unsafe fn main() -> Int64 {{
  let pointer = native_calculate
  {body}
}}
""")
        for backend in BACKENDS:
            label = f"{path.stem}-{backend}"
            artifacts = WORK / f"{label}-artifacts"
            result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                                   "--keep-artifacts", artifacts], path, 1, env)
            assert diagnostic.encode() in result.stderr, result
            assert not any(event["event"] == "execution.stage_completed" for event in outcome["audit"])
            assert not (artifacts / object_name).exists()
    for name, value in (("option", "Some(native_calculate)"), ("record", "Holder { callback: native_calculate }")):
        path = source(f"ffi-c-indirect-storage-{name}", named + f"""
type Holder = {{ callback: Calculation }}
fn main() -> Int64 {{
  let _value = {value}
  42
}}
""")
        for backend in BACKENDS:
            label = f"{path.stem}-{backend}"
            artifacts = WORK / f"{label}-artifacts"
            result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                                   "--keep-artifacts", artifacts], path, 1, env)
            assert b"backend.mir.extern.function_pointer_storage_unsupported" in result.stderr, result
            require_stages(outcome, ["frontend"])
            assert not (artifacts / object_name).exists()
    shadow = source("ffi-c-indirect-shadow", """
type alias FnPtr<A, B> = Int64
fn relay(value: FnPtr<Bool, Bool>) -> Int64 { value }
fn main() -> Int64 { relay(42) }
""")
    for backend, stages in BACKENDS.items():
        label = f"{shadow.stem}-{backend}"
        _, outcome = cli(label, "run", ["--engine", "aot", "--backend", backend, "--linker", "lld"],
                         shadow, 42)
        require_stages(outcome, stages)
    print("固定引数の C 間接呼び出しと NULL・署名・unsafe の拒否を確認", flush=True)


def verify_extern_c_callback():
    declarations = """
use std.interop.c.dsl as ffi
use std.interop.c.function as c_callback
extern "C" {
  @link_name("reml_verify_ffi_call_callback")
  fn apply_callback(callback: CallbackHandle<(Float64,), Float64>, value: Float64) -> Float64;
  @link_name("reml_verify_ffi_call_signed_callback")
  fn apply_signed_callback(callback: CallbackHandle<(Int32,), Int32>, value: Int32) -> Int32;
  @link_name("reml_verify_ffi_callbacks_completed")
  fn completed() -> Int64;
}
"""
    captured = source("ffi-c-callback-captured", declarations + """
unsafe fn main() -> Int64 {
  let captured: Float64 = 2.0
  let closure = |value: Float64| -> Float64 { captured * value }
  unsafe {
    let signature = ffi.fn_sig([ffi.double], ffi.double, false)
    match c_callback.bind_fn_ptr(closure, signature, 0.0) {
      | Ok(owner) -> {
          let answer = apply_callback(owner, 21.0)
          match c_callback.free_callback(owner) {
            | Ok(_) -> match answer {
                | Ok(value) -> if completed() == 1 { value as i64 } else { 3 }
                | Err(_) -> 4
              }
            | Err(_) -> 2
          }
      }
      | Err(_) -> 1
    }
  }
}
""")
    if WINDOWS:
        for backend in BACKENDS:
            label = f"{captured.stem}-{backend}"
            artifacts = WORK / f"{label}-artifacts"
            result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                                   "--keep-artifacts", artifacts], captured, 1)
            assert b"backend.mir.extern.callback_target_unsupported" in result.stderr, result
            assert [event["stage"] for event in outcome["audit"]
                    if event["event"] == "execution.stage_completed"] == ["frontend"], outcome
            assert not artifacts.exists(), artifacts
        print("Windows x64 の同期 C コールバックをオブジェクト生成前に診断", flush=True)
        return

    env = ffi_test_environment("check-extern-callback.c")
    signed = source("ffi-c-callback-signed", declarations + """
fn negate(value: Int32) -> Int32 { (0 as Int32) - value }
unsafe fn main() -> Int64 {
  unsafe {
    let signature = ffi.fn_sig([ffi.int], ffi.int, false)
    match c_callback.bind_fn_ptr(negate, signature, 0 as i32) {
      | Ok(owner) -> {
          let answer = apply_signed_callback(owner, -42 as Int32)
          match c_callback.free_callback(owner) {
            | Ok(_) -> match answer {
                | Ok(value) -> if completed() == 1 { value as i64 } else { 3 }
                | Err(_) -> 4
              }
            | Err(_) -> 2
          }
      }
      | Err(_) -> 1
    }
  }
}
""")
    panicking = source("ffi-c-callback-panic", declarations + """
fn fail(value: f64) -> f64 !{io, panic} {
  defer { std.io.println("コールバックの後始末") }
  panic("コールバック内で失敗")
}
unsafe fn main() -> Int64 {
  unsafe {
    let signature = ffi.fn_sig([ffi.double], ffi.double, false)
    match c_callback.bind_fn_ptr(fail, signature, 0.0) {
      | Ok(owner) -> {
          let answer = apply_callback(owner, 42.0)
          match c_callback.free_callback(owner) {
            | Ok(_) -> match answer {
                | Err(error) -> match error.kind {
                    | FfiErrorKind.CallFailed -> if completed() == 1 { 42 } else { 3 }
                    | _ -> 4
                  }
                | Ok(_) -> 5
              }
            | Err(_) -> 2
          }
      }
      | Err(_) -> 1
    }
  }
}
""")
    mismatched = source("ffi-c-callback-mismatch", declarations + """
fn twice(value: Float64) -> Float64 { value * 2.0 }
unsafe fn main() -> Int64 {
  unsafe {
    let signature = ffi.fn_sig([ffi.int], ffi.double, false)
    match c_callback.bind_fn_ptr(twice, signature, 0.0) {
      | Err(_) -> if completed() == 0 { 42 } else { 2 }
      | Ok(_) -> 1
    }
  }
}
""")
    released = source("ffi-c-callback-released", declarations + """
fn twice(value: Float64) -> Float64 { value * 2.0 }
unsafe fn main() -> i64 !{ffi, unsafe, io, panic} {
  unsafe {
    let signature = ffi.fn_sig([ffi.double], ffi.double, false)
    match c_callback.bind_fn_ptr(twice, signature, 0.0) {
      | Ok(owner) -> {
          let copy = owner
          let _ = c_callback.free_callback(copy)
          defer { if completed() == 0 { let _ = std.io.println("外側の後始末"); () } else { () } }
          match apply_callback(owner, 21.0) {
            | Ok(value) -> value as i64
            | Err(_) -> 3
          }
      }
      | Err(_) -> 2
    }
  }
}
""")
    for backend, stages in BACKENDS.items():
        for linker in ("lld", "mold"):
            selection = ["--backend", backend, "--linker", linker, "--optimization", "2"]
            label = f"{captured.stem}-{backend}-{linker}"
            artifacts = WORK / f"{label}-artifacts"
            _, built = cli(label + "-build", "build", [*selection, "--keep-artifacts", artifacts],
                           captured, 0, env)
            require_stages(built, stages)
            audit_selection(built, backend, linker)
            output = invoke(label + "-program", [artifacts / "program"], 42,
                            dict(os.environ, REML_C_BORROW_GRANT="ffi@stable"))
            assert not output.stdout and not output.stderr, output
            for path, status, stdout, audit_flag, diagnostic in (
                (captured, 42, b"", None, None),
                (signed, 42, b"", None, None),
                (panicking, 42, "コールバックの後始末\n".encode(), "ffi.callback.call_failed", None),
                (mismatched, 42, b"", None, None),
                (released, 1, "外側の後始末\n".encode(), "ffi.callback.borrow_rejected", "ffi.callback.unavailable_for_borrow"),
            ):
                label = f"{path.stem}-{backend}-{linker}"
                result, outcome = cli(label, "run", ["--engine", "aot", *selection, "--capability", "ffi"], path, status,
                                      env)
                require_stages(outcome, stages)
                assert result.stdout == stdout, result
                audit = f"[audit] {audit_flag}\n".encode() if audit_flag else b""
                if audit_flag:
                    assert audit in result.stderr, result
                if diagnostic:
                    assert diagnostic.encode() in result.stderr, result
                else:
                    assert result.stderr == audit and not outcome["diagnostics"], result
    for name, body, diagnostic in (
        ("unsafe", "let _result = c_callback.bind_fn_ptr(twice, signature, 0.0); 42",
         "ffi.contract.unsafe_required"),
        ("operation-value", "let _operation = c_callback.bind_fn_ptr; 42",
         "ffi.contract.callback_operation_value"),
        ("unsupported-signature", 'unsafe { let _result = c_callback.bind_fn_ptr(text, signature, ""); 42 }',
         "ffi.contract.callback_signature"),
    ):
        path = source(f"ffi-c-callback-{name}", declarations + f"""
fn twice(value: Float64) -> Float64 {{ value * 2.0 }}
fn text(value: Str) -> Str {{ value }}
unsafe fn main() -> Int64 {{
  let signature = ffi.fn_sig([ffi.double], ffi.double, false)
  {body}
}}
""")
        for backend in BACKENDS:
            label = f"{path.stem}-{backend}"
            artifacts = WORK / f"{label}-artifacts"
            result, outcome = cli(label, "build", ["--backend", backend, "--linker", "lld",
                                                   "--keep-artifacts", artifacts], path, 1, env)
            assert diagnostic.encode() in result.stderr, result
            assert not any(event["event"] == "execution.stage_completed" for event in outcome["audit"])
            assert not (artifacts / "module.o").exists()
    print("C からのクロージャ呼び出し・panic・解放後の借用拒否を6構成で確認", flush=True)


def verify_module_bindings():
    fixtures = ROOT / "tools/reml/tests/fixtures/reliability/modules"
    dependent = source("module-binding-dependent", """
let first = read_later()
let later = announce()

fn read_later() -> Int64 { later + 2 }

fn announce() -> Int64 {
  let _ = std.io.println("依存先を初期化")
  40
}

fn main() -> Int64 { first + later - 40 }
""")
    callable_value = source("module-binding-callable", """
let shift = build()
let scale: Float32 = 1.0 as Float32

fn build() -> fn(Int64) -> Int64 {
  let bonus: Int64 = 2
  |value: Int64| -> Int64 { value + bonus }
}

fn main() -> Int64 { shift((40.0 as Float32 * scale) as Int64) }
""")
    deferred = source("module-binding-deferred-call", """
let callback = make()

fn make() -> fn(Int64) -> Int64 {
  |count: Int64| -> Int64 {
    if count == 0 { 42 } else { callback(count - 1) }
  }
}

fn main() -> Int64 { callback(2) }
""")
    owned_branch = source("module-binding-owned-branch", """
let choose = make()

fn make() -> fn(Bool) -> Str {
  let first = "前" + "半"
  |flag: Bool| -> Str {
    if flag { first } else { "異" + "常" }
  }
}

fn main() -> Int64 {
  let first = choose(true)
  let second = choose(false)
  if first == "前半" && second == "異常" { 42 } else { 1 }
}
""")
    cases = (
        (fixtures / "global_values", "Helper の初期化\n"),
        (fixtures / "global_owners", "前半後半\n"),
        (dependent, "依存先を初期化\n"),
        (callable_value, ""),
        (deferred, ""),
        (owned_branch, ""),
    )
    for path, stdout in cases:
        reference, _ = cli(f"{path.stem}-mir", "run", ["--engine", "mir"], path, 42)
        assert reference.stdout == stdout.encode() and not reference.stderr
        for backend, stages in BACKENDS.items():
            for linker in ("lld", "mold"):
                label = f"{path.stem}-{backend}-{linker}"
                options = ["--backend", backend, "--linker", linker]
                if path.name == "global_owners" and linker == "lld":
                    artifact = WORK / f"artifact-{label}"
                    _, outcome = cli(label, "build", [*options, "--keep-artifacts", artifact], path, 0)
                    result = invoke(f"{label}-program", [artifact / "program"], 42)
                else:
                    result, outcome = cli(label, "run", ["--engine", "aot", *options], path, 42)
                require_stages(outcome, stages)
                audit_selection(outcome, backend, linker)
                assert result.stdout == reference.stdout and not result.stderr, label
        print(f"{path.stem} の6構成が MIR と一致", flush=True)
    verify_owners("global_owners", "前半後半\n", 4, "モジュール束縛")

    for name, code in (("private_global", "language.module.item_unresolved"),
                       ("initialization_cycle", "language.module.initialization_cycle")):
        for backend in BACKENDS:
            result, outcome = cli(f"{name}-{backend}", "run",
                                  ["--engine", "aot", "--backend", backend], fixtures / name, 1)
            assert outcome["termination"] == "rejected"
            assert code.encode() in result.stderr, result.stderr
            assert not any(e.get("stage") in ("backend", "qbe", "assemble", "llvm_object", "link")
                           for e in outcome["audit"]), outcome

    unsupported = source("module-binding-unsupported", """
let bytes_identity = |value: Bytes| -> Bytes { value }
fn main() -> Int64 { 42 }
""")
    for backend in ("qbe", "cranelift"):
        _, outcome = cli(f"module-binding-unsupported-{backend}", "build",
                         ["--backend", backend, "--linker", "lld"], unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert any(d["code"] == "execution.aot.backend_unsupported" and "Bytes" in d["message"]
                   for d in outcome["diagnostics"]), outcome
        assert not any(e.get("stage") in ("qbe", "assemble", "link") for e in outcome["audit"]), outcome
    print("非公開値、初期化循環、対応外の値で停止する段階を確認", flush=True)


def verify_initialization_cycles():
    fixtures = ROOT / "tools/reml/tests/fixtures/reliability/modules"
    code = "language.module.initialization_cycle"
    direct = source("initialization-direct", """
let value = read_value()
fn read_value() -> Int64 { value }
fn main() -> Int64 { 42 }
""")
    closure = source("initialization-dynamic-call", """
let value = dispatch(read_value)
fn dispatch(action: fn() -> Int64) -> Int64 { action() }
fn read_value() -> Int64 { value }
fn main() -> Int64 { 42 }
""")
    branch = """
let value = choose(FLAG)
fn choose(flag: Bool) -> Int64 = if flag { value } else { 42 }
fn main() -> Int64 { value }
"""
    taken = source("initialization-dynamic-branch", branch.replace("FLAG", "true"))
    skipped = source("initialization-skipped-branch", branch.replace("FLAG", "false"))
    ordinary_recursion = source("initialization-function-recursion", """
let value = first(2)
fn first(count: Int64) -> Int64 { if count == 0 { 42 } else { second(count - 1) } }
fn second(count: Int64) -> Int64 { first(count) }
fn main() -> Int64 { value }
""")
    deferred = source("initialization-deferred-closure", """
let callback = make()
fn make() -> fn(Int64) -> Int64 {
  |count: Int64| -> Int64 { if count == 0 { 42 } else { callback(count - 1) } }
}
fn main() -> Int64 { callback(2) }
""")
    shadowed = source("initialization-local-shadow", """
let value = read_value()
fn read_value() -> Int64 {
  let value = 42
  value
}
fn main() -> Int64 { value }
""")
    selections = [("mir", ["--engine", "mir"], None, None)]
    selections.extend((f"{backend}-{linker}", ["--engine", "aot", "--backend", backend,
                                                "--linker", linker], backend, linker)
                      for backend in BACKENDS for linker in ("lld", "mold"))

    def results(path, status):
        def run(selection):
            name, options, backend, linker = selection
            result, outcome = cli(f"{path.stem}-{name}", "run", options, path, status)
            return backend, linker, result, outcome

        with ThreadPoolExecutor(max_workers=3) as jobs:
            yield from jobs.map(run, selections)

    later_stages = {"backend", "qbe", "assemble", "llvm_object", "link", "mir_execute", "execute"}
    for path in (direct, fixtures / "initialization_cycle", fixtures / "initialization_through_calls"):
        for _, _, result, outcome in results(path, 1):
            assert outcome["termination"] == "rejected", outcome
            assert [d["code"] for d in outcome["diagnostics"]] == [code], outcome
            assert not any(event.get("stage") in later_stages for event in outcome["audit"]), outcome
            assert code.encode() in result.stderr, result.stderr
        print(f"{path.stem} は全経路で frontend 診断", flush=True)

    for path in (closure, taken):
        expected_line = f"{code}: 初期化中のモジュール束縛 value を参照しました"
        for backend, linker, result, outcome in results(path, 1):
            assert outcome["termination"] == "exited" and outcome["exit_status"] == 1, outcome
            assert outcome["signal"] is None and not result.stdout, outcome
            assert result.stderr.decode().splitlines() == [expected_line], result.stderr
            assert [(d["code"], d["stage"]) for d in outcome["diagnostics"]] == [
                (code, "execute" if backend else "mir_execute")], outcome
            if backend:
                require_stages(outcome, BACKENDS[backend])
                audit_selection(outcome, backend, linker)
        print(f"{path.stem} は全経路で診断と終了値1が一致", flush=True)

    for path in (skipped, ordinary_recursion, deferred, shadowed, fixtures / "initialization_module_dag"):
        for backend, linker, result, outcome in results(path, 42):
            assert outcome["termination"] == "exited" and not outcome["diagnostics"], outcome
            assert not result.stdout and not result.stderr, (result.stdout, result.stderr)
            if backend:
                require_stages(outcome, BACKENDS[backend])
                audit_selection(outcome, backend, linker)
        print(f"{path.stem} は全経路で終了値42", flush=True)


def verify_linux_elf():
    isa, machine, interpreter = (
        ("arm64", b"AArch64", b"ld-linux-aarch64.so.1") if HOST[1] == "aarch64"
        else ("x86-64", b"X86-64", b"ld-linux-x86-64.so.2")
    )
    fixture = source(f"elf-{isa}", """
fn append_suffix(value: Str) -> Str { value + " ABI" }
fn main() -> Int64 {
  let value = append_suffix("ELF")
  let _ = std.io.println(value)
  match value { | r"ELF ABI" -> 42 | _ -> 1 }
}
""")
    expected_stdout = b"ELF ABI\n"
    def check_backend(item):
        backend, stages = item
        rows = []
        keys = set()
        object_digest = None
        for linker in LINKERS:
            label = f"elf-{backend}-{linker}"
            selection = ["--target", "native", "--backend", backend, "--linker", linker]
            artifacts = WORK / label
            result, built = cli(label + "-build", "build",
                                [*selection, "--keep-artifacts", artifacts], fixture, 0)
            assert not result.stderr, result.stderr
            require_stages(built, stages)
            if (backend, linker) != ("llvm", "default"):
                audit_selection(built, backend, linker)
            obj = artifacts / "module.o"
            program = artifacts / "program"
            digest = hashlib.sha256(obj.read_bytes()).hexdigest()
            assert object_digest is None or digest == object_digest, label
            object_digest = digest
            for binary, elf_type in ((obj, b"REL"), (program, b"DYN")):
                header = invoke(label + "-header-" + binary.name, ["readelf", "-h", binary], 0)
                assert b"ELF64" in header.stdout and machine in header.stdout, header.stdout
                assert re.search(rb"^\s*Type:\s+" + elf_type + rb"\b", header.stdout, re.M)
            dynamic = invoke(label + "-dynamic", ["readelf", "-d", program], 0).stdout
            assert b"PIE" in dynamic and b"TEXTREL" not in dynamic, dynamic
            assert b"libpcre2-8.so.0" in dynamic and b"libc.so.6" in dynamic, dynamic
            assert b"RPATH" not in dynamic and b"RUNPATH" not in dynamic, dynamic
            segments = invoke(label + "-segments", ["readelf", "-l", program], 0).stdout
            assert interpreter in segments, segments
            invoke(label + "-version-needed", ["readelf", "--version-info", program], 0)
            if linker != "default":
                comment = invoke(label + "-linker", ["readelf", "-p", ".comment", program], 0).stdout
                assert (b"LLD" if linker == "lld" else b"mold") in comment, comment
            result = invoke(label + "-program", [program], 42)
            assert result.stdout == expected_stdout and not result.stderr, result
            options = ["--engine", "aot", *selection, "--cache-dir", WORK / (label + "-cache")]
            result, cold = cli(label + "-cold", "run", options, fixture, 42)
            assert result.stdout == expected_stdout and not result.stderr, result
            require_stages(cold, stages)
            assert cold["cache_status"] == "miss" and cold["cache_key"] not in keys, cold
            keys.add(cold["cache_key"])
            result, warm = cli(label + "-warm", "run", options, fixture, 42)
            assert result.stdout == expected_stdout and not result.stderr, result
            assert warm["cache_status"] == "hit" and warm["cache_key"] == cold["cache_key"], warm
            rows.append(f"{backend}\t{linker}\t{digest}\t{obj.stat().st_size}\t"
                        f"{program.stat().st_size}\t{cold['cache_key']}")
            print(f"{label} の ELF64、PIE、実行とキャッシュを確認", flush=True)
        return rows, keys

    keys = set()
    rows = ["backend\tlinker\tobject_sha256\tobject_bytes\tprogram_bytes\tcache_key"]
    with ThreadPoolExecutor(max_workers=LINUX_MATRIX_JOBS) as workers:
        for backend_rows, backend_keys in workers.map(check_backend, BACKENDS.items()):
            assert keys.isdisjoint(backend_keys), backend_rows
            keys.update(backend_keys)
            rows.extend(backend_rows)
    (WORK / "elf-matrix.tsv").write_text("\n".join(rows) + "\n")

    unsupported = source("elf-unsupported", """
fn main() -> Int64 {
  match std.text.utf8.encode("abc") { | r"abc" -> 42 | _ -> 1 }
}
""")
    for backend in ("qbe", "cranelift"):
        label = f"elf-unsupported-{backend}"
        artifacts = WORK / label
        _, outcome = cli(label, "build", ["--backend", backend, "--keep-artifacts", artifacts],
                         unsupported, 1)
        require_stages(outcome, ["frontend"])
        assert any(d["code"] == "execution.aot.backend_unsupported"
                   for d in outcome["diagnostics"]), outcome
        assert not (artifacts / "module.o").exists()

    missing_linker = dict(os.environ, REML_LD_LLD=str(WORK / "missing-ld.lld"))
    result, outcome = cli("elf-missing-lld", "build", ["--linker", "lld"], fixture, 1, missing_linker)
    assert b"REML_LD_LLD" in result.stderr and b"execution.aot.toolchain_unavailable" in result.stderr
    assert not any(event["event"] == "execution.stage_completed" for event in outcome["audit"])

    verify_extern_c_scalars()
    verify_extern_c_narrow()
    verify_extern_c_indirect()
    verify_extern_c_callback()


def verify_macos_x86_64():
    fixture = source("macho-x86-64", """
fn append_suffix(value: Str) -> Str { value + " ABI" }
fn main() -> Int64 {
  let value = append_suffix("Mach-O")
  let _ = std.io.println(value)
  match value { | r"Mach-O ABI" -> 42 | _ -> 1 }
}
""")
    expected_stdout = b"Mach-O ABI\n"
    keys = set()
    rows = ["backend\tlinker\tobject_sha256\tobject_bytes\tprogram_bytes\tsigned\tcache_key"]
    for backend, stages in BACKENDS.items():
        explicit_object_digest = None
        for linker in LINKERS:
            label = f"macho-{backend}-{linker}"
            selection = ["--target", "native", "--backend", backend, "--linker", linker]
            artifacts = WORK / label
            result, built = cli(label + "-build", "build",
                                [*selection, "--keep-artifacts", artifacts], fixture, 0)
            assert not result.stderr, result.stderr
            require_stages(built, stages)
            selected = (backend, linker) != ("llvm", "default")
            if selected:
                audit_selection(built, backend, linker)
            obj = artifacts / "module.o"
            program = artifacts / "program"
            digest = hashlib.sha256(obj.read_bytes()).hexdigest()
            if selected:
                assert explicit_object_digest is None or digest == explicit_object_digest, label
                explicit_object_digest = digest
            for binary, filetype in ((obj, b"OBJECT"), (program, b"EXECUTE")):
                header = invoke(label + "-header-" + binary.name, ["otool", "-hv", binary], 0).stdout
                assert b"MH_MAGIC_64" in header and b"X86_64" in header and filetype in header, header
                if filetype == b"EXECUTE":
                    assert b"PIE" in header, header
            loads = invoke(label + "-loads", ["otool", "-l", program], 0).stdout
            assert re.search(rb"^\s*minos\s+15\.0(?:\.0)?$", loads, re.M), loads
            assert b"LC_RPATH" not in loads, loads
            deps = invoke(label + "-dependencies", ["otool", "-L", program], 0).stdout
            assert b"/usr/lib/libSystem.B.dylib" in deps, deps
            signed = b"LC_CODE_SIGNATURE" in loads
            assert not selected or signed, label
            if signed:
                invoke(label + "-signature", ["codesign", "--verify", "--verbose=2", program], 0)
            result = invoke(label + "-program", [program], 42)
            assert result.stdout == expected_stdout and not result.stderr, result
            options = ["--engine", "aot", *selection, "--cache-dir", WORK / (label + "-cache")]
            result, cold = cli(label + "-cold", "run", options, fixture, 42)
            assert result.stdout == expected_stdout and not result.stderr, result
            require_stages(cold, stages)
            assert cold["cache_status"] == "miss" and cold["cache_key"] not in keys, cold
            keys.add(cold["cache_key"])
            result, warm = cli(label + "-warm", "run", options, fixture, 42)
            assert result.stdout == expected_stdout and not result.stderr, result
            assert warm["cache_status"] == "hit" and warm["cache_key"] == cold["cache_key"], warm
            rows.append(f"{backend}\t{linker}\t{digest}\t{obj.stat().st_size}\t"
                        f"{program.stat().st_size}\t{signed}\t{cold['cache_key']}")
            print(f"{label} の Mach-O、PIE、実行とキャッシュを確認", flush=True)
    (WORK / "macho-matrix.tsv").write_text("\n".join(rows) + "\n")
    verify_extern_c_scalars()
    verify_extern_c_narrow()
    verify_extern_c_indirect()
    verify_extern_c_callback()


def verify_windows_x86_64():
    fixture = source("pe-x86-64", """
fn append_suffix(value: Str) -> Str { value + " ABI" }
fn pack(value: Str) -> (Str, Int64) { (append_suffix(value), 42) }
fn main() -> Int64 {
  let (value, expected) = pack("PE")
  let _ = std.path.from_string(value)
  let _ = std.io.println(value)
  match value { | r"PE ABI" when value == "PE ABI" -> expected | _ -> 1 }
}
""")
    keys = set()
    rows = ["backend\tlinker\tobject_sha256\tobject_bytes\tprogram_bytes\tdll_bytes\tcache_key"]
    replay = {}
    for backend, stages in BACKENDS.items():
        object_digest = None
        for linker in ("default", "lld"):
            label = f"pe-{backend}-{linker}"
            selection = ["--engine", "aot", "--target", "native",
                         "--backend", backend, "--linker", linker]
            artifacts = WORK / label
            _, built = cli(label + "-build", "build",
                           [*selection, "--keep-artifacts", artifacts], fixture, 0)
            require_stages(built, stages)
            assert not built["diagnostics"], built
            if (backend, linker) != ("llvm", "default"):
                audit_selection(built, backend, linker)
            obj = artifacts / "module.obj"
            program = artifacts / "program.exe"
            dll = artifacts / "pcre2-8.dll"
            digest = hashlib.sha256(obj.read_bytes()).hexdigest()
            assert object_digest is None or digest == object_digest, label
            object_digest = digest
            obj_header = invoke(label + "-obj-headers", ["llvm-readobj", "--file-headers", obj], 0)
            assert b"Format: COFF-x86-64" in obj_header.stdout, obj_header
            pe = invoke(label + "-pe-headers", ["llvm-readobj", "--file-headers", "--coff-imports",
                                              "--coff-basereloc", program], 0).stdout
            for marker in (b"IMAGE_FILE_MACHINE_AMD64", b"IMAGE_DLL_CHARACTERISTICS_DYNAMIC_BASE",
                           b"IMAGE_DLL_CHARACTERISTICS_HIGH_ENTROPY_VA", b"IMAGE_DLL_CHARACTERISTICS_NX_COMPAT",
                           b"DIR64", b"pcre2-8.dll"):
                assert marker in pe, marker
            result = invoke(label + "-program", [program], 42)
            assert result.stdout.splitlines() == [b"PE ABI"] and not result.stderr, result
            options = [*selection, "--cache-dir", WORK / (label + "-cache")]
            cold_result, cold = cli(label + "-cold", "run", options, fixture, 42)
            require_stages(cold, stages)
            assert cold["cache_status"] == "miss" and not cold["diagnostics"], cold
            warm_result, warm = cli(label + "-warm", "run", options, fixture, 42)
            assert warm["cache_status"] == "hit" and not warm["diagnostics"], warm
            assert warm["cache_key"] == cold["cache_key"] and cold["cache_key"] not in keys, warm
            for executed in (cold_result, warm_result):
                assert executed.stdout == result.stdout and executed.stderr == result.stderr, executed
            keys.add(cold["cache_key"])
            rows.append(f"{backend}\t{linker}\t{digest}\t{obj.stat().st_size}\t"
                        f"{program.stat().st_size}\t{dll.stat().st_size}\t{cold['cache_key']}")
            if linker == "lld":
                replay[label] = {binary.name: hashlib.sha256(binary.read_bytes()).hexdigest()
                                 for binary in (program, dll)}
            print(f"{label} の AMD64 PE、再配置、実行とキャッシュを確認", flush=True)
    (WORK / "pe-matrix.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
    (WORK / "pe-replay.json").write_text(json.dumps(replay, indent=2), encoding="utf-8")

    _, rejected = cli("pe-mold-denied", "run", ["--engine", "aot", "--backend", "qbe",
                                               "--linker", "mold"], fixture, 1)
    assert any("Windows x64" in d["message"] and "mold" in d["message"]
               for d in rejected["diagnostics"]), rejected
    assert not any(e["event"] == "execution.stage_completed" for e in rejected["audit"]), rejected

    verify_extern_c_narrow()
    verify_extern_c_indirect()
    verify_extern_c_callback()


def smoke_windows_package(previous=None):
    example = REML.parent / "examples" / "add.reml"
    for engine, options in (
        ("mir", []),
        ("llvm_jit", ["--jit-driver", "orc", "--jit-isolation", "executor", "--capability", "jit"]),
    ):
        label = f"package-{engine}"
        result, outcome = cli(label, "run", ["--engine", engine, *options], example, 0)
        assert outcome["engine"] == engine and outcome["termination"] == "exited", outcome
        assert outcome["exit_status"] == 0 and not outcome["diagnostics"], outcome
        if previous is not None:
            assert result.stdout == (previous / f"{label}.stdout").read_bytes(), label
            assert result.stderr == (previous / f"{label}.stderr").read_bytes(), label
        print(f"パッケージの {engine} で同梱入力と終了0を照合", flush=True)


def replay_windows_x86_64(bundle):
    replay = json.loads((bundle / "pe-replay.json").read_text(encoding="utf-8"))
    assert set(replay) == {f"pe-{backend}-lld" for backend in BACKENDS}, replay
    for label, files in replay.items():
        assert set(files) == {"program.exe", "pcre2-8.dll"}, files
        for name, digest in files.items():
            assert hashlib.sha256((bundle / label / name).read_bytes()).hexdigest() == digest, name
        result = invoke(label + "-restored", [bundle / label / "program.exe"], 42)
        assert result.stdout == (bundle / f"{label}-program.stdout").read_bytes(), label
        assert result.stderr == (bundle / f"{label}-program.stderr").read_bytes(), label
        print(f"{label} の復元後の出力と終了42を照合", flush=True)


def main():
    if WINDOWS and HOST[1].lower() in ("amd64", "x86_64"):
        if sys.argv[1:] == ["--windows-x86-64-only"]:
            print(f"検証ログ {WORK}", flush=True)
            verify_windows_x86_64()
            return
        if len(sys.argv) == 3 and sys.argv[1] == "--windows-x86-64-replay":
            replay_windows_x86_64(Path(sys.argv[2]).resolve())
            return
        if sys.argv[1:2] == ["--windows-x86-64-package-smoke"] and len(sys.argv) <= 3:
            smoke_windows_package(Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else None)
            return
    linux_mode = {
        ("Linux", "x86_64"): "--linux-x86-64-only",
        ("Linux", "aarch64"): "--linux-arm64-only",
    }.get(HOST)
    if linux_mode and sys.argv[1:] == [linux_mode]:
        print(f"検証ログ {WORK}", flush=True)
        verify_linux_elf()
        return
    if HOST == ("Darwin", "x86_64") and sys.argv[1:] == ["--macos-x86-64-only"]:
        print(f"検証ログ {WORK}", flush=True)
        verify_macos_x86_64()
        return
    if HOST != ("Darwin", "arm64"):
        raise RuntimeError("macOS arm64 上で実行してください")
    print(f"検証ログ {WORK}", flush=True)
    if sys.argv[1:] == ["--float64-only"]:
        verify_float64()
        return
    if sys.argv[1:] == ["--float-only"]:
        verify_float64()
        verify_float32()
        return
    if sys.argv[1:] == ["--string-only"]:
        verify_strings()
        return
    if sys.argv[1:] == ["--fixed-int-only"]:
        verify_fixed_integers()
        return
    if sys.argv[1:] == ["--int-literal-only"]:
        verify_integer_literals()
        return
    if sys.argv[1:] == ["--tuple-only"]:
        verify_tuples()
        return
    if sys.argv[1:] == ["--record-only"]:
        verify_records()
        return
    if sys.argv[1:] == ["--tagged-only"]:
        verify_tagged_values()
        return
    if sys.argv[1:] == ["--option-result-only"]:
        verify_option_result()
        return
    if sys.argv[1:] == ["--patterns-only"]:
        verify_patterns()
        return
    if sys.argv[1:] == ["--range-or-only"]:
        verify_range_or()
        return
    if sys.argv[1:] == ["--regex-only"]:
        verify_regex()
        return
    if sys.argv[1:] == ["--slice-only"]:
        verify_slices()
        return
    if sys.argv[1:] == ["--active-only"]:
        verify_active_patterns()
        return
    if sys.argv[1:] == ["--closure-only"]:
        verify_closures()
        return
    if sys.argv[1:] == ["--modules-only"]:
        verify_modules()
        return
    if sys.argv[1:] == ["--generic-layout-only"]:
        verify_generic_layout()
        return
    if sys.argv[1:] == ["--module-bindings-only"]:
        verify_module_bindings()
        return
    if sys.argv[1:] == ["--initialization-cycle-only"]:
        verify_initialization_cycles()
        return
    if sys.argv[1:] == ["--early-return-only"]:
        verify_early_return()
        return
    if sys.argv[1:] == ["--effect-boundary-only"]:
        verify_effect_boundary()
        return
    if sys.argv[1:] == ["--extern-c-scalars-only"]:
        verify_extern_c_scalars()
        return
    if sys.argv[1:] == ["--extern-c-narrow-only"]:
        verify_extern_c_narrow()
        return
    if sys.argv[1:] == ["--extern-c-borrow-only"]:
        verify_extern_c_borrow()
        return
    if sys.argv[1:] == ["--extern-c-owned-only"]:
        verify_extern_c_owned()
        return
    if sys.argv[1:] == ["--extern-c-transfer-only"]:
        verify_extern_c_transfer()
        return
    if sys.argv[1:] == ["--extern-c-indirect-only"]:
        verify_extern_c_indirect()
        return
    if sys.argv[1:] == ["--extern-c-callback-only"]:
        verify_extern_c_callback()
        return
    if sys.argv[1:] == ["--propagation-only"]:
        verify_propagation()
        return
    if sys.argv[1:] == ["--panic-alternatives-only"]:
        verify_panic(("qbe", "cranelift"))
        return
    if sys.argv[1:] == ["--panic-only"]:
        verify_panic(BACKENDS)
        return
    if sys.argv[1:] == ["--cleanup-failure-only"]:
        verify_cleanup_failures()
        return
    if sys.argv[1:] == ["--defer-control-only"]:
        verify_early_return_rejections()
        verify_defer_propagation_rejection()
        verify_defer_local_control()
        return
    if sys.argv[1:] == ["--scoped-io-only"]:
        verify_scoped_io()
        return
    if sys.argv[1:] == ["--numeric-panic-only"]:
        verify_numeric_panic()
        return
    if sys.argv[1:] == ["--array-bounds-only"]:
        verify_array_bounds()
        return
    if sys.argv[1:] == ["--iter-callbacks-only"]:
        verify_iter_callbacks()
        return
    if sys.argv[1:] == ["--iter-map-only"]:
        verify_iter_map()
        return
    if sys.argv[1:] == ["--iter-filter-only"]:
        verify_iter_filter()
        return
    if sys.argv[1:] == ["--iter-try-fold-only"]:
        verify_iter_try_fold()
        return
    if sys.argv[1:] == ["--iter-collect-list-only"]:
        verify_iter_collect_list()
        return
    if sys.argv[1:] == ["--iter-collect-vec-only"]:
        verify_iter_collect_vec()
        return
    if sys.argv[1:] == ["--iter-collect-set-only"]:
        verify_iter_collect_set()
        return
    if sys.argv[1:] == ["--iter-collect-map-only"]:
        verify_iter_collect_map()
        return
    if sys.argv[1:] == ["--iter-collect-table-only"]:
        verify_iter_collect_table()
        return
    if sys.argv[1:] == ["--unsigned-collection-keys-only"]:
        verify_unsigned_collection_keys()
        return
    if sys.argv[1:] == ["--float-collection-keys-only"]:
        verify_float_collection_keys()
        return
    if sys.argv[1:] == ["--tuple-collection-keys-only"]:
        verify_tuple_collection_keys()
        return
    if sys.argv[1:] == ["--record-collection-keys-only"]:
        verify_record_collection_keys()
        return
    if sys.argv[1:] == ["--tagged-collection-keys-only"]:
        verify_tagged_collection_keys()
        return
    if sys.argv[1:] == ["--option-result-collection-keys-only"]:
        verify_option_result_collection_keys()
        return
    if sys.argv[1:] == ["--iter-try-collect-generic-only"]:
        verify_iter_try_collect_generic()
        return
    if sys.argv[1:] == ["--iter-try-collect-modules-only"]:
        verify_iter_try_collect_modules()
        return
    if sys.argv[1:] == ["--iter-collect-audit-only"]:
        verify_iter_collect_audit()
        return
    if sys.argv[1:] == ["--collect-error-diagnostic-only"]:
        verify_collect_error_diagnostic()
        return
    if sys.argv[1:] == ["--iter-try-collect-only"]:
        verify_iter_try_collect()
        return
    if len(sys.argv) > 1:
        raise RuntimeError(
            "利用できる引数は --float64-only、--float-only、--string-only、--fixed-int-only、--int-literal-only、--tuple-only、"
            "--record-only、--tagged-only、--option-result-only、--patterns-only、--range-or-only、--regex-only、"
            "--slice-only、--active-only、--closure-only、--modules-only、--generic-layout-only、--module-bindings-only、"
            "--initialization-cycle-only、--early-return-only、--effect-boundary-only、--extern-c-scalars-only、--extern-c-narrow-only、--extern-c-borrow-only、"
            "--extern-c-owned-only、--extern-c-transfer-only、--extern-c-indirect-only、--extern-c-callback-only、--propagation-only、--panic-alternatives-only、"
            "--panic-only、--cleanup-failure-only、--defer-control-only、--scoped-io-only、--numeric-panic-only、--array-bounds-only、"
            "--iter-callbacks-only、--iter-map-only、--iter-filter-only、--iter-try-fold-only、--iter-collect-list-only、--iter-collect-vec-only、"
            "--iter-collect-set-only、--iter-collect-map-only、--iter-collect-table-only、--unsigned-collection-keys-only、--float-collection-keys-only、--tuple-collection-keys-only、"
            "--record-collection-keys-only、--tagged-collection-keys-only、--option-result-collection-keys-only、--iter-try-collect-only、--iter-try-collect-generic-only、--iter-try-collect-modules-only、"
            "--iter-collect-audit-only、--collect-error-diagnostic-only です"
        )
    smoke = source("smoke", """
fn add(left: Int64, right: Int64) -> Int64 {
  left + right
}

fn main() -> Int64 {
  let _ = std.io.println("reml-aot 日本語")
  add(40, 2)
}
""")
    loop = source("loop", """
fn main() -> Int64 {
  var n: Int64 = 4
  var sum: Int64 = 0
  while n > 0 {
    sum := sum + (if n >= 3 { n } else { 1 })
    n := n - 1
  }
  sum
}
""")
    stdout = "reml-aot 日本語\n".encode()
    default, outcome = cli("default", "run", ["--engine", "aot"], smoke, 42)
    assert default.stdout == stdout and not default.stderr
    require_stages(outcome, BACKENDS["llvm"])
    assert not any(e.get("event") == "execution.native_aot_toolchain" for e in outcome["audit"])

    for backend, stages in BACKENDS.items():
        for linker in LINKERS:
            label = f"{backend}-{linker}"
            options = ["--backend", backend, "--linker", linker]
            result, outcome = cli(f"run-{label}", "run", ["--engine", "aot", *options], smoke, 42)
            assert result.stdout == stdout and not result.stderr, label
            require_stages(outcome, stages)
            if (backend, linker) != ("llvm", "default"):
                audit_selection(outcome, backend, linker)
            artifact = WORK / f"artifact-{label}"
            _, built = cli(f"build-{label}", "build", [*options, "--keep-artifacts", artifact], loop, 0)
            require_stages(built, stages)
            program = invoke(f"program-{label}", [artifact / "program"], 9)
            assert not program.stdout and not program.stderr, label
            files = {"module.mir.json", "module.o", "program"}
            files.update({"llvm": {"module.ll"}, "qbe": {"module.ssa", "module.s"}, "cranelift": set()}[backend])
            assert files <= {entry.name for entry in artifact.iterdir()}, label
            print(f"build/run {label} 成功", flush=True)

    for name, code, message in (
        ("overflow", "x + 1", "integer overflow"),
        ("division", "42 / x", "division by zero"),
    ):
        argument = "9223372036854775807" if name == "overflow" else "0"
        trap = source(name, f"fn compute(x: Int64) -> Int64 {{ {code} }}\nfn main() -> Int64 {{ compute({argument}) }}\n")
        for backend in BACKENDS:
            result, outcome = cli(f"{name}-{backend}", "run",
                                  ["--engine", "aot", "--backend", backend, "--linker", "lld"], trap, 1)
            assert not result.stdout and outcome["termination"] == "exited", outcome
            assert f"Message: {message}\n".encode() in result.stderr, result.stderr

    unsupported = source("bytes-value", "fn helper(x: Bytes) -> Bytes { x }\nfn main() -> Int64 { 0 }\n")
    for backend in ("qbe", "cranelift"):
        artifact = WORK / f"artifact-{backend}-lld"
        executable = artifact / "program"
        before = hashlib.sha256(executable.read_bytes()).digest()
        _, outcome = cli(f"unsupported-{backend}", "build", ["--backend", backend, "--linker", "lld",
                         "--keep-artifacts", artifact], unsupported, 1)
        assert outcome["termination"] == "rejected"
        assert any(d["code"] == "execution.aot.backend_unsupported" for d in outcome["diagnostics"]), outcome
        assert all(e.get("stage") not in ("qbe", "assemble", "link") for e in outcome["audit"]), outcome
        assert hashlib.sha256(executable.read_bytes()).digest() == before

    for option, key in ((["--backend", "qbe"], "REML_QBE"), (["--linker", "mold"], "REML_MOLD")):
        env = dict(os.environ, **{key: str(WORK / "missing")})
        _, outcome = cli(f"missing-{key}", "run", ["--engine", "aot", *option], smoke, 1, env)
        assert any(d["code"] == "execution.aot.toolchain_unavailable" and key in d["message"]
                   for d in outcome["diagnostics"]), outcome
        assert not outcome["timings"], outcome

    for label, options in (
        ("mir-with-backend", ["--engine", "mir", "--backend", "qbe"]),
        ("wasm-with-linker", ["--engine", "aot", "--target", "wasm32-unknown-unknown", "--linker", "mold"]),
    ):
        result = invoke(label, [REML, "run", *options, smoke], 2)
        assert "ネイティブ AOT" in result.stderr.decode(), result.stderr

    no_llvm = dict(os.environ, **{
        key: str(WORK / "missing")
        for key in ("REML_BACKEND", "REML_LLVM_OPT", "REML_LLC")
    })
    for backend in ("qbe", "cranelift"):
        result, outcome = cli(f"no-llvm-{backend}", "run",
                              ["--engine", "aot", "--backend", backend, "--linker", "lld"], smoke, 42, no_llvm)
        assert result.stdout == stdout
        require_stages(outcome, BACKENDS[backend])

    cache = WORK / "cache"
    keys = set()
    for backend, linker in (("llvm", "default"), ("qbe", "lld"), ("cranelift", "lld"), ("cranelift", "mold")):
        label = f"cache-{backend}-{linker}"
        options = ["--engine", "aot", "--backend", backend, "--linker", linker, "--cache-dir", cache]
        _, first = cli(label + "-miss", "run", options, smoke, 42)
        result, second = cli(label + "-hit", "run", options, smoke, 42)
        assert result.stdout == stdout
        assert first["cache_status"] == "miss" and second["cache_status"] == "hit", (first, second)
        assert first["cache_key"] == second["cache_key"] and first["cache_key"] not in keys
        keys.add(first["cache_key"])
        if (backend, linker) != ("llvm", "default"):
            audit_selection(second, backend, linker)
    print("既定経路、9構成、異常終了、拒否、成果物保全、キャッシュ分離を確認", flush=True)
    verify_float64()
    verify_float32()
    verify_strings()
    verify_fixed_integers()
    verify_integer_literals()
    verify_tuples()
    verify_range_or()
    verify_regex()
    verify_slices()
    verify_iter_callbacks()
    verify_iter_map()
    verify_iter_filter()
    verify_iter_try_fold()


if __name__ == "__main__":
    main()
