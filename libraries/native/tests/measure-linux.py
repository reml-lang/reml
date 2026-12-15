"""開発用ツールのない Ubuntu arm64 上で移設した3構成の起動と計測を行う。"""
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time


def launch(args, **options):
    result = subprocess.run(args, check=True, text=True, stdout=subprocess.PIPE,
                            timeout=120, **options)
    print(result.stdout, end="", flush=True)
    return result.stdout


def check_environment():
    if os.geteuid() == 0 or platform.machine() != "aarch64" or sys.platform != "linux":
        raise SystemExit("Linux arm64 の一般ユーザーで実行してください")
    for tool in ("cc", "c++", "gcc", "clang", "ld", "lld", "rustc", "cargo", "cmake", "llvm-config"):
        if shutil.which(tool):
            raise SystemExit(f"開発ツールを検出しました {tool}")
    print(platform.uname(), flush=True)
    launch(["weston", "--version"])
    launch(["getconf", "GNU_LIBC_VERSION"])
    launch(["dpkg-query", "-W", "libllvm19", "mesa-vulkan-drivers", "libwayland-client0",
            "libpangoft2-1.0-0", "fonts-noto-cjk", "xvfb"])


def check_bundle(folder, gpu):
    launch(["sha256sum", "--quiet", "-c", "SHA256SUMS"], cwd=folder)
    for library in ("libEGL.so", "libGLESv2.so", "libvulkan.so.1"):
        if (folder / "lib" / library).is_file() != gpu:
            raise ValueError(f"描画方式と同梱物が不一致 {folder} {library}")
    return hashlib.sha256((folder / "SHA256SUMS").read_bytes()).hexdigest()


def measure_cli(folder):
    samples = []
    for _ in range(21):
        start = time.monotonic_ns()
        version = subprocess.check_output([folder / "reml", "--version"], timeout=20, text=True)
        samples.append((time.monotonic_ns() - start) / 1e6)
        if not version.startswith("reml "):
            raise ValueError(version)
    return dict(version=version.strip(), first_ms=samples[0],
                median_ms=statistics.median(samples[1:]), p95_ms=sorted(samples[1:])[18])


def gui(folder, name):
    root = Path(__file__).resolve().parent
    return launch(["sh", root / "run-wayland.sh", "--client", name, "--seat",
                   "sh", root / "check-linux.sh", folder])


def timings(log, method):
    def extract(pattern):
        matches = re.findall("^計測 " + pattern + "$", log, re.MULTILINE)
        if len(matches) != 1:
            raise ValueError(f"計測値を特定できません {pattern}")
        return matches[0]

    first = extract(method + r" 初回提示要求=([\d.]+)ms")
    fields = ("app", "egl", "window", "renderer", "text", "paint")
    parts = extract(r"初回内訳 アプリ=([\d.]+)ms EGL設定=([\d.]+)ms 窓=([\d.]+)ms "
                    r"描画方式=([\d.]+)ms 文字=([\d.]+)ms 描画=([\d.]+)ms")
    breakdown = dict(zip(fields, map(float, parts)))
    # 6区間と合計をそれぞれ小数点以下3桁に丸めた分を許容する。
    if abs(float(first) - sum(breakdown.values())) > 0.004:
        raise ValueError("初回提示要求の時間と内訳が一致しません")
    idle = extract(r"待機2秒 イベント=(\d+) 再描画=(\d+) 起床通知=(\d+) 自発的切替=(\d+) 非自発的切替=(\d+)")
    updates, skipped, peak = extract(r"更新=(\d+) 省略=(\d+) 最大常駐量=(\d+)KiB")
    row = dict(first_ms=float(first), startup_ms=breakdown, events=int(idle[0]), redraws=int(idle[1]),
               wakes=int(idle[2]), voluntary=int(idle[3]), involuntary=int(idle[4]),
               updates=int(updates), skipped=int(skipped), peak_kib=int(peak))
    for name, label in [("wake", "合成起床から提示要求"), ("game", "ゲーム描画")]:
        median, p95 = extract(label + r" n=120 中央値=([\d.]+)ms p95=([\d.]+)ms")
        row[name + "_median_ms"] = float(median)
        row[name + "_p95_ms"] = float(p95)
    return row


def compare(args):
    if len(args) not in (2, 3):
        raise SystemExit("自前 GPU、従来の試験用 GPU の計測用移設先を指定し、CPU も比較する場合は先頭に追加してください")
    check_environment()
    order = ["cpu", "gpu-source", "gpu-test"][-len(args):]
    folders = {name: Path(arg).resolve(strict=True) for name, arg in zip(order, args)}
    report = {}
    for name, folder in folders.items():
        report[name] = {"sha256": check_bundle(folder, name != "cpu"), "trials": []}
    if report["gpu-source"]["sha256"] == report["gpu-test"]["sha256"]:
        raise ValueError("同じ GPU 構成を比較しています")
    for i in range(3):
        for name in order[i:] + order[:i]:
            log = gui(folders[name], f"{name}-{i}")
            report[name]["trials"].append(timings(log, "Cpu" if name == "cpu" else "Gpu"))
    print(json.dumps(report, indent=2, ensure_ascii=False), flush=True)


def main():
    if sys.argv[1:2] == ["--compare"]:
        return compare(sys.argv[2:])
    if len(sys.argv) != 6:
        raise SystemExit("CLI、CPU、試験用 GPU、CPU 計測、GPU 計測の移設先を順に指定してください")
    check_environment()
    folders = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
    report = {"sha256": [check_bundle(folder, index in (2, 4))
                         for index, folder in enumerate(folders)]}
    report["cli"] = measure_cli(folders[0])
    for i, method in enumerate(("Cpu", "Gpu"), 1):
        gui(folders[i], method)
        report[method] = [timings(gui(folders[i + 2], f"{method}-{trial}"), method)
                          for trial in range(1, 4)]
    print(json.dumps(report, indent=2, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
