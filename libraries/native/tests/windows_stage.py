"""Windows x86_64 MSVC 向けの移設試験。外部配布には使わない。"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess
import time
import sys

ANGLE = ("libEGL.dll", "libGLESv2.dll")
GUI = {"libreskia.dll", "accesskit.dll"}
EXAMPLES = ("canvas.exe", "tickets.exe", "game.exe")
TARGET = "x86_64-pc-windows-msvc"


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(block)
    return result.hexdigest()


def copy(source, dest):
    if not source.is_file() or source.is_symlink():
        raise ValueError(f"移設元のファイルを確認してください {source}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, dest)


def imports(path):
    info = subprocess.check_output(["llvm-readobj", "--coff-imports", str(path)],
                                   encoding="utf-8")
    if "Arch: x86_64" not in info.splitlines() or "Format: COFF-x86-64" not in info.splitlines():
        raise ValueError(f"x86_64 用の PE ファイルが必要です {path}")
    names = {s.lower() for s in re.findall(r"^  Name: (.+)$", info, re.MULTILINE)}
    if not names or any(not re.fullmatch(r"[\w.+-]+\.dll", n) for n in names):
        raise ValueError(f"DLL 参照を確認してください {path} {names}")
    return names


def check_links(folder, programs, expected):
    links = {}
    angle = {name.lower() for name in ANGLE}
    for path in sorted(folder.rglob("*")):
        if path.suffix.lower() not in (".dll", ".exe"):
            continue
        names = imports(path)
        rel = path.relative_to(folder).as_posix()
        if rel in programs and names & GUI != expected:
            raise ValueError(f"GUI の参照が異なります {rel} {names & GUI}")
        if path.parent == folder and names & angle:
            raise ValueError(f"ANGLE を直接リンクしています {rel}")
        links[rel] = sorted(names)
    bundled = {Path(key).name.lower() for key in links}
    external = set().union(*links.values()) - bundled
    if external & (GUI | angle):
        raise ValueError("同梱する DLL が不足しています")
    return {"imports": links, "external": sorted(external)}


def rust_notices(root, component, dest):
    index = root / "index.json"
    data = json.loads(index.read_text(encoding="utf-8"))
    lock = {"runtime": Path("runtime/Cargo.lock"),
            "execution": Path("tools/reml/Cargo.lock")}[component]
    if (data["target"] != TARGET or data["component"] != component or data["missing"]
            or not data["packages"] or digest(lock) != data["lock_sha256"]):
        raise ValueError("Rust の依存一覧が対象またはロックファイルと一致しません")
    for package in data["packages"].values():
        if not package["files"]:
            raise ValueError("Rust の表示文書がありません")
        for item in package["files"]:
            name = Path(item["path"])
            source = root / name
            if (name.anchor or ".." in name.parts or root.resolve() not in source.resolve().parents
                    or digest(source) != item["sha256"]):
                raise ValueError(f"表示文書が一致しません {name}")
            copy(source, dest / name)
    copy(index, dest / "index.json")


def check_exports(build, dll, gpu):
    definition = (build / "reskia.def").read_text(encoding="utf-8").split()
    if definition[:3] != ["LIBRARY", "libreskia.dll", "EXPORTS"]:
        raise ValueError("Reskia の公開関数一覧を確認してください")
    expected = set(definition[3:]) | {"reml_typeface_from_directwrite"}
    info = subprocess.check_output(["llvm-readobj", "--coff-exports", str(dll)], encoding="utf-8")
    actual = set(re.findall(r"^  Name: (.+)$", info, re.MULTILINE))
    if (actual != expected or "SkSurfaces_WrapPixels" not in actual
            or ("Reskia_GaneshContext_MakeGLES" in actual) != gpu):
        raise ValueError(f"Reskia の公開関数と構成が一致しません {actual ^ expected}")


def angle_files(out, mode, env):
    notices = out / "notices/angle"
    if mode == "gpu-source":
        sdk = Path(env["REML_GUI_ANGLE_SDK"])
        if not sdk.is_absolute() or not (sdk / "include").samefile(env["REML_GUI_ANGLE_INCLUDE_DIR"]):
            raise ValueError("固定ソースの SDK とヘッダーが一致しません")
        script = Path(__file__).resolve().parents[2] / "vendor/angle/source/windows.py"
        pin = subprocess.check_output([sys.executable, "-B", script, "--verify", sdk],
                                      encoding="utf-8").strip()
        for name in ANGLE:
            copy(sdk / "lib" / name, out / "lib" / name)
        if pin != "bundle:" + ":".join(digest(out / "lib" / name) for name in ANGLE):
            raise ValueError("コピー後の ANGLE が固定値と異なります")
        shutil.copytree(sdk / "notices", notices)
        copy(sdk / "SHA256SUMS", notices / "SDK-SHA256SUMS")
    else:
        angle = Path(env["REML_TEST_ANGLE_DIR"])
        for name in ANGLE:
            copy(angle / name, out / "lib" / name)
        for name in ("LICENSE", "LICENSES.chromium.html"):
            copy(angle / name, notices / name)


def gui_files(out, mode, env):
    gpu = mode != "cpu"
    build = Path(env["REML_GUI_RESKIA_BUILD_DIR"])
    cache = (build / "CMakeCache.txt").read_text(encoding="utf-8").splitlines()
    for feature in ("GANESH", "GLES"):
        if f"RESKIA_ENABLE_GPU_{feature}:BOOL={'ON' if gpu else 'OFF'}" not in cache:
            raise ValueError(f"Reskia の GPU 設定が異なります {feature}")
    copy(build / "libreskia.dll", out / "libreskia.dll")
    check_exports(build, out / "libreskia.dll", gpu)
    source = Path(env["REML_GUI_RESKIA_SOURCE_DIR"]).resolve().parent
    notices = out / "notices"
    for name in ("LICENSE", "LICENSE-MIT", "LICENSE-APACHE"):
        copy(Path("libraries/native/libraries/libimebridge") / name, notices / "native" / name)
    table = source / "THIRD_PARTY_NOTICES.md"
    entries = re.findall(r"`(third_party/src/[\w./-]+)`", table.read_text(encoding="utf-8"))
    if not entries or any(".." in Path(s).parts for s in entries):
        raise ValueError("Reskia の表示文書一覧を確認してください")
    for name in ["LICENSE", "skia/LICENSE", table.name, *entries]:
        copy(source / name, notices / "reskia" / name)
    expected = {"libreskia.dll"}
    if env.get("REML_GUI_ACCESSKIT_DIR"):
        sdk = Path(env["REML_GUI_ACCESSKIT_DIR"])
        shared = sdk / "lib/windows/x86_64/msvc/shared/accesskit.dll"
        if digest(shared) != "18f787364b5f27b893461c9a782b28fa85d4e325950435e84d9c9a2fffac9451":
            raise ValueError("AccessKit C 0.23.0 MSVC 共有版が一致しません")
        copy(shared, out / shared.name)
        for name in ("LICENSE-MIT", "LICENSE-APACHE", "LICENSE.chromium"):
            copy(sdk / name, notices / "accesskit" / name)
        expected.add("accesskit.dll")
    if gpu:
        angle_files(out, mode, env)
    return expected


def stage(mode, src, out, notices, env):
    if not out.is_absolute():
        raise ValueError("移設先には新規の絶対パスが必要です")
    out.mkdir()
    gpu = mode in ("gpu-test", "gpu-source")
    if mode == "cli":
        programs = ("reml.exe",)
        expected = set()
        copy(src, out / programs[0])
    else:
        programs = ("measure.exe",) if (src / "measure.exe").is_file() else EXAMPLES
        if programs != EXAMPLES and any((src / name).exists() for name in EXAMPLES):
            raise ValueError("計測用と公開例の保存先は分けてください")
        expected = gui_files(out, mode, env)
        pin = "bundle:" + ":".join(digest(out / "lib" / name) for name in ANGLE) if gpu else None
        for name in programs:
            copy(src / name, out / name)
            binary = (out / name).read_bytes()
            if pin and pin.encode() not in binary:
                raise ValueError(f"ANGLE の SHA-256 が実行物と一致しません {name}")
            if not gpu and re.search(rb"bundle:[0-9a-f]{64}:[0-9a-f]{64}", binary):
                raise ValueError(f"CPU 用の実行物に GPU の指定があります {name}")
    links = check_links(out, programs, expected)
    rust_notices(notices, "execution" if mode == "cli" else "runtime", out / "notices/rust")
    (out / "links.json").write_text(json.dumps(links, indent=2), encoding="utf-8")
    (out / "LOCAL-TEST-ONLY.txt").write_text("移設試験用。外部配布不可。\n", encoding="utf-8")
    files = {p.relative_to(out).as_posix(): digest(p) for p in sorted(out.rglob("*")) if p.is_file()}
    manifest = dict(mode=mode, programs=programs, files=files)
    index = out / "manifest.json"
    index.write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print("外部 DLL", *links["external"])
    print("manifest.json SHA-256", digest(index))


def verify(folder, expected):
    index = folder / "manifest.json"
    if index.is_symlink() or digest(index) != expected:
        raise ValueError("移設前の manifest.json と一致しません")
    data = json.loads(index.read_text(encoding="utf-8"))
    files = {}
    for path in folder.rglob("*"):
        if path.is_symlink() or getattr(path, "is_junction", lambda: False)():
            raise ValueError(f"リンクは使用できません {path.name}")
        if path.is_file() and path != index:
            files[path.relative_to(folder).as_posix()] = digest(path)
    if files != data["files"]:
        raise ValueError("ファイル一覧または SHA-256 が異なります")
    mode = data["mode"]
    programs = tuple(data["programs"])
    if mode == "cli" and programs == ("reml.exe",):
        required = set()
    elif mode in ("cpu", "gpu-test", "gpu-source") and programs in (EXAMPLES, ("measure.exe",)):
        required = {"libreskia.dll"}
        if "accesskit.dll" in files:
            required.add("accesskit.dll")
        if mode in ("gpu-test", "gpu-source"):
            required.update(f"lib/{name}" for name in ANGLE)
            if mode == "gpu-source" and "notices/angle/SDK-SHA256SUMS" not in files:
                raise ValueError("固定版 SDK の記録がありません")
    else:
        raise ValueError("対象が不明です")
    binaries = {name for name in files if name.lower().endswith((".exe", ".dll"))}
    if binaries != required.union(programs):
        raise ValueError("構成と実行物が異なります")
    return mode, programs


def measurements(program, renderer, env):
    for trial in range(1, 4):
        print(f"試行 {renderer} {trial}", flush=True)
        log = subprocess.check_output([program], cwd=program.parent,
                                      env=dict(env, REML_TEST_GUI_EVENTS="1"),
                                      encoding="utf-8", timeout=60)
        print(log, end="", flush=True)
        for field in (f"{renderer} 初回提示要求=", "初回内訳 ", "Win32 ", "待機2秒 ", "更新=",
                      "合成起床から提示要求 n=120 ", "ゲーム描画 n=120 "):
            if sum(line.startswith("計測 " + field) for line in log.splitlines()) != 1:
                raise ValueError(f"計測結果が異なります {field}")


def run(folder, mode, programs):
    if os.name != "nt":
        raise SystemExit("Windows の対話セッションで実行してください")
    for tool in ("cl", "link", "clang", "gcc", "rustc", "cargo", "cmake", "llvm-readobj"):
        if shutil.which(tool):
            raise SystemExit(f"検索先に開発ツールが残っています {tool}")
    print(platform.platform(), platform.machine(), mode, flush=True)
    env = {k: v for k, v in os.environ.items() if k.upper() in
           ("SYSTEMROOT", "WINDIR", "TEMP", "TMP", "USERPROFILE", "LOCALAPPDATA", "APPDATA")}
    env["PATH"] = str(Path(os.environ["SystemRoot"]) / "System32")
    if mode == "cli":
        times = []
        for _ in range(21):
            start = time.perf_counter_ns()
            result = subprocess.check_output([folder / "reml.exe", "--version"], env=env,
                                             cwd=folder, encoding="utf-8", timeout=20)
            times.append((time.perf_counter_ns() - start) / 1e6)
            if not result.startswith("reml "):
                raise ValueError(result)
        print(result.strip(), f"初回={times[0]:.3f}ms 中央値={statistics.median(times[1:]):.3f}ms "
                              f"p95={sorted(times[1:])[18]:.3f}ms")
    elif programs == ("measure.exe",):
        renderer = "Gpu" if mode in ("gpu-test", "gpu-source") else "Cpu"
        measurements(folder / "measure.exe", renderer, env)
    else:
        for name in programs:
            for grant, expected in (("", 43), ("gui@experimental", 0)):
                result = subprocess.run([folder / name], timeout=30, cwd=folder,
                                        env=dict(env, REML_LAUNCH_CAPABILITIES=grant))
                print(name, "終了値", result.returncode, "期待値", expected)
                if result.returncode != expected:
                    raise ValueError(f"起動試験に失敗しました {name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("cli", "cpu", "gpu-test", "gpu-source", "verify", "run"))
    parser.add_argument("src", type=Path)
    parser.add_argument("out_or_hash")
    parser.add_argument("notices", type=Path, nargs="?")
    args = parser.parse_args()
    if args.mode in ("verify", "run"):
        if args.notices:
            parser.error("移設先と manifest.json の SHA-256 だけを指定してください")
        folder = args.src.resolve(strict=True)
        mode, programs = verify(folder, args.out_or_hash)
        print("照合成功", mode, *programs, flush=True)
        if args.mode == "run":
            run(folder, mode, programs)
    else:
        if not args.notices:
            parser.error("Rust の表示文書の収集先が必要です")
        stage(args.mode, args.src, Path(args.out_or_hash), args.notices, os.environ)
