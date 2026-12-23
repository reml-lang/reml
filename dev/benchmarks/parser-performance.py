#!/usr/bin/env python3
"""Remlソース、設定DSL、公開reml checkの性能を比較できる形で計測する。"""

import argparse
import ctypes
import fcntl
import hashlib
import json
import math
import mmap
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import tempfile
import time

SCHEMA = "reml.parser-performance/1"


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            sha.update(chunk)
    return sha.hexdigest()


def generate(mode, count):
    if mode == "dsl":
        return "".join(f"setting_{i:08d} = enabled;\n" for i in range(count)).encode()
    return ("module Benchmark.ParserPerformance\n\n" + "".join(
        f"fn sample_{i:08d}(input: int) -> int {{\n"
        "  let adjusted = input + 17\n"
        "  if adjusted > 20 then adjusted else 20\n"
        "}\n\n"
        for i in range(count)
    )).encode()


def parser_sample(parser, mode, path, cwd):
    output = subprocess.check_output([parser, mode, path], cwd=cwd, env=ENV, timeout=240)
    return json.loads(output)


def prepare_cold(path, content):
    with path.open("xb") as target:
        if sys.platform == "darwin":
            fcntl.fcntl(target, fcntl.F_NOCACHE, 1)
        target.write(content)
        target.flush()
        os.fsync(target.fileno())
        if sys.platform.startswith("linux"):
            os.posix_fadvise(target.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)


def page_residency(path):
    libc = ctypes.CDLL(None, use_errno=True)
    libc.mincore.argtypes = (ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p)
    with path.open("rb") as source, mmap.mmap(
        source.fileno(), 0, access=mmap.ACCESS_COPY
    ) as mapping:
        page_count = (len(mapping) + mmap.PAGESIZE - 1) // mmap.PAGESIZE
        flags = (ctypes.c_ubyte * page_count)()
        address = ctypes.addressof(ctypes.c_char.from_buffer(mapping))
        if libc.mincore(address, len(mapping), flags) != 0:
            raise OSError(ctypes.get_errno(), f"mincore: {path}")
    return {"resident_pages": sum(bool(flag & 1) for flag in flags), "pages": page_count}


def cli_sample(binary, frontend, path, expected_pages, cwd):
    residency = page_residency(path)
    target = residency["pages"] if expected_pages == "warm" else 0
    if residency["resident_pages"] != target:
        raise ValueError(f"{path.name} {expected_pages} の入力ページを確認できません: {residency}")
    env = dict(ENV, REML_CLI_FRONTEND=str(frontend))
    with tempfile.TemporaryFile(dir=cwd) as error:
        started = time.perf_counter_ns()
        with subprocess.Popen(
            [binary, "check", path.name],
            cwd=path.parent,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=error,
        ) as child:
            _, status, usage = os.wait4(child.pid, 0)
            elapsed_ns = time.perf_counter_ns() - started
            child.returncode = os.waitstatus_to_exitcode(status)
        if child.returncode != 0:
            error.seek(0)
            raise RuntimeError(
                f"reml check が終了値 {child.returncode} を返しました\n"
                + error.read(8192).decode(errors="replace")
            )
    peak = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    if peak <= 0:
        raise ValueError("公開CLIのピークRSSを取得できません")
    return dict(residency, elapsed_ns=elapsed_ns, peak_rss_bytes=peak)


def percentiles(values):
    ordered = sorted(values)
    return {
        "median": statistics.median(ordered),
        "p95": ordered[math.ceil(0.95 * len(ordered)) - 1],
    }


def summary(samples, input_bytes, mode):
    timings = percentiles([sample["elapsed_ns"] for sample in samples])
    per_byte = {rank: ns / input_bytes for rank, ns in timings.items()}
    if mode == "cli":
        return {"elapsed_ns": timings, "elapsed_ns_per_input_byte": per_byte,
                "peak_rss_bytes": percentiles([
            sample["peak_rss_bytes"] for sample in samples
        ])}
    lower = percentiles([sample["additional_peak_rss_lower_bytes"] for sample in samples])
    upper = percentiles([sample["additional_peak_rss_upper_bytes"] for sample in samples])
    target = 2 * input_bytes
    within = sum(sample["additional_peak_rss_upper_bytes"] <= target for sample in samples)
    above = sum(sample["additional_peak_rss_lower_bytes"] > target for sample in samples)
    return {
        "elapsed_ns": timings,
        "elapsed_ns_per_input_byte": per_byte,
        "additional_peak_rss_lower_bytes": lower,
        "additional_peak_rss_upper_bytes": upper,
        "within_twice_input_samples": within,
        "above_twice_input_samples": above,
        "undetermined_twice_input_samples": len(samples) - within - above,
        "exact_interval_peak_samples": sum(
            sample["additional_peak_rss_lower_bytes"] == sample["additional_peak_rss_upper_bytes"]
            for sample in samples
        ),
        "sample_count": len(samples),
    }


def execute_suite(options, root, runner):
    sources = root / "inputs"
    sources.mkdir()
    rows = []
    for mode in ("reml", "dsl"):
        failure = generate(mode, min(options.scales))
        failure += b"fn broken( {\n" if mode == "reml" else b"@\n"
        invalid = sources / f"{mode}-invalid.input"
        invalid.write_bytes(failure)
        result = parser_sample(options.parser, mode, invalid, root)
        if result["diagnostics"] == 0:
            raise ValueError(f"{mode} の不正入力に診断がありません")
        (root / f"{mode}-diagnostic.json").write_text(json.dumps(result, indent=2) + "\n")

        for count in options.scales:
            content = generate(mode, count)
            path = sources / f"reml-{count}.reml" if mode == "reml" else sources / f"dsl-{count}.cfg"
            path.write_bytes(content)
            base = {
                "input": path.name,
                "input_bytes": len(content),
                "sha256": hashlib.sha256(content).hexdigest(),
                "items": count,
            }
            parsed = [parser_sample(options.parser, mode, path, root) for _ in range(options.repeats)]
            if any(sample["parsed_items"] != count or sample["diagnostics"] != 0 for sample in parsed):
                raise ValueError(f"{path.name} を最後まで解析できません: {parsed[0]}")
            rows.append(dict(base, mode=mode, cache="parser-reads-outside-window",
                             samples=parsed, summary=summary(parsed, len(content), mode)))
            print(f"{mode} {len(content)} B {len(parsed)} 回", flush=True)
            if mode != "reml" or runner is None:
                continue

            cli = {"cold": [], "warm": []}
            for _ in range(options.repeats):
                with tempfile.TemporaryDirectory(prefix="cli-", dir=root) as temporary:
                    fixture = Path(temporary) / path.name
                    prepare_cold(fixture, content)
                    cli["cold"].append(cli_sample(*runner, fixture, "cold", root))
                    with fixture.open("rb") as source:
                        while source.read(1024 * 1024):
                            pass
                    cli["warm"].append(cli_sample(*runner, fixture, "warm", root))
            for state, samples in cli.items():
                rows.append(dict(base, mode="cli", cache=state,
                                 samples=samples, summary=summary(samples, len(content), "cli")))
                print(f"cli {state} {len(content)} B {len(samples)} 回", flush=True)
    return rows


def validate_conditions(baseline, report):
    fields = ("schema", "host", "measurement")
    if any(baseline.get(key) != report[key] for key in fields):
        raise ValueError("基準版と現在版でホスト、ビルド設定、または測定条件が異なります")


def compare(baseline, report):
    def key(row):
        return row["mode"], row["cache"], row["sha256"]

    previous = {key(row): row for row in baseline["rows"]}
    if previous.keys() != {key(row) for row in report["rows"]}:
        raise ValueError("基準版と現在版の入力または測定経路が異なります")
    comparison = []
    for row in report["rows"]:
        earlier = previous[key(row)]["summary"]
        deltas = {
            metric: {rank: current[rank] - earlier[metric][rank] for rank in current}
            for metric, current in row["summary"].items() if isinstance(current, dict)
        }
        comparison.append(dict(mode=row["mode"], cache=row["cache"], input=row["input"],
                               current_minus_baseline=deltas))
    return comparison


def host_identity():
    host = dict(system=platform.system(), kernel=platform.release(), machine=platform.machine(),
                os=platform.mac_ver()[0] if sys.platform == "darwin" else platform.version(),
                page_size=mmap.PAGESIZE)
    if sys.platform == "darwin":
        for key in ("hw.model", "hw.memsize", "hw.ncpu"):
            host[key] = subprocess.check_output(["sysctl", "-n", key], text=True).strip()
    else:
        host["cpu"] = next(
            (line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
             if line.startswith(("model name", "Hardware")) and ":" in line),
            platform.processor(),
        )
        host["cpus"] = os.cpu_count()
        host["ram_bytes"] = os.sysconf("SC_PHYS_PAGES") * mmap.PAGESIZE
    return host


ENV = {key: value for key, value in os.environ.items() if not key.startswith("REML_")}
ENV.update(LC_ALL="C", LANG="C", TZ="UTC")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--parser", type=Path, required=True, help="parser_measure の実行ファイル")
    cli.add_argument("--reml", type=Path, help="公開 reml の実行ファイル")
    cli.add_argument("--frontend", type=Path, help="公開 reml check が起動する frontend")
    cli.add_argument("--output-dir", type=Path, required=True)
    cli.add_argument("--build", required=True, help="計測するビルドの識別名")
    cli.add_argument("--profile", default="release", help="ビルド時の Cargo profile")
    cli.add_argument("--scales", type=int, nargs="+", default=[16, 64, 256, 1024])
    cli.add_argument("--repeats", type=int, default=9)
    cli.add_argument("--baseline", type=Path, help="同じ条件の report.json と比較する")
    options = cli.parse_args()
    if sys.platform != "darwin" and not sys.platform.startswith("linux"):
        cli.error("macOS または Linux で実行してください")
    if bool(options.reml) != bool(options.frontend):
        cli.error("--reml と --frontend は一緒に指定してください")
    if options.repeats < 1 or any(count < 1 for count in options.scales):
        cli.error("入力の規模と反復回数には正の整数を指定してください")
    options.scales = sorted(set(options.scales))
    options.parser = options.parser.resolve(strict=True)
    runner = (options.reml.resolve(strict=True), options.frontend.resolve(strict=True)) if options.reml else None
    root = options.output_dir.resolve()
    binaries = {"parser": options.parser}
    if runner:
        binaries.update(zip(("reml", "frontend"), runner))
    started = time.time_ns()
    report = {
        "schema": SCHEMA,
        "started_unix_ns": started,
        "build": options.build,
        "binaries": {name: {"path": str(path), "sha256": digest(path)} for name, path in binaries.items()},
        "host": host_identity(),
        "measurement": {
            "profile": options.profile,
            "repeats": options.repeats,
            "scales": options.scales,
            "runner_sha256": digest(Path(__file__)),
            "locale": ENV["LC_ALL"],
            "timezone": ENV["TZ"],
            "parser_clock": "input-ready-to-parse-result",
            "parser_memory": "resident-and-high-water-before-and-after-parse",
            "cli_clock": "process-launch-to-exit",
            "cli_memory": "wait4-maximum-rss",
            "cli_cache": "input-pages-verified-with-mincore" if runner else None,
        },
    }
    baseline = json.loads(options.baseline.read_text()) if options.baseline else None
    if baseline is not None:
        validate_conditions(baseline, report)
    root.mkdir(parents=True, exist_ok=False)
    report["rows"] = execute_suite(options, root, runner)
    report["finished_unix_ns"] = time.time_ns()
    (root / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    if baseline is not None:
        comparison = dict(baseline_build=baseline.get("build"), current_build=report["build"],
                          rows=compare(baseline, report))
        (root / "comparison.json").write_text(json.dumps(comparison, indent=2) + "\n")


if __name__ == "__main__":
    main()
