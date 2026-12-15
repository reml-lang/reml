"""Windows MSVC で同じ Cargo 実行から C と Rust の静的ライブラリを取得して試験する。"""
import argparse
import json
import os
import shutil
from pathlib import Path
import subprocess

from windows_stage import measurements


def archives(messages):
    rust = [(item["package_id"], Path(path)) for item in messages
            if item.get("target", {}).get("name") == "reml_runtime"
            for path in item.get("filenames", []) if path.lower().endswith(".lib")
            and not path.lower().endswith(".dll.lib")]
    if len(rust) != 1:
        raise ValueError("Rust ランタイムを特定できません")
    package, archive = rust[0]
    native = [Path(item["out_dir"]) / "native-build" / "reml_runtime.lib"
              for item in messages if item["reason"] == "build-script-executed"
              and item["package_id"] == package]
    if len(native) != 1 or not native[0].is_file() or not archive.is_file() or native[0].samefile(archive):
        raise ValueError("同じ構成の異なる静的ライブラリを確認できません")
    return str(native[0].resolve()), str(archive.resolve())


PROBE = "reml_contracts/windows-gui-probe"


def build_tests(manifest, target, env, features=()):
    args = ["cargo", "test", "--locked", "--manifest-path", manifest, "--test", target,
            "--no-run", "--message-format=json-render-diagnostics"]
    if features:
        args.extend(["--features", ",".join(features)])
    result = subprocess.run(args, env=env, check=True, stdout=subprocess.PIPE)
    return [json.loads(line) for line in result.stdout.splitlines()]


def run_aot(env, mode):
    # CLI の構築で GUI ランタイムを上書きしない。リンク時にだけ GUI 構成を渡す。
    host = {key: val for key, val in env.items()
            if not key.startswith("REML_GUI_") and key not in
            ("REML_RUNTIME_PATH", "REML_RUST_RUNTIME_PATH")}
    messages = build_tests("tools/reml/Cargo.toml", "profile_gpu_gui", host,
                           ("orc-jit", PROBE))
    tests = [item["executable"] for item in messages if item.get("executable")
             and item.get("target", {}).get("name") == "profile_gpu_gui"]
    if len(tests) != 1:
        raise ValueError("公開 AOT の試験プログラムを特定できません")
    names = ["build_desktop_examples"] if mode == "examples" else [
        f"system_gui_{name}_through_public_aot" for name in ("canvas", "tickets", "game")]
    listing = subprocess.check_output([tests[0], "--ignored", "--list"], env=env, text=True)
    for name in names:
        if f"{name}: test" not in listing.splitlines():
            raise ValueError(f"試験が見つかりません {name}")
        subprocess.run([tests[0], "--ignored", "--exact", name, "--nocapture"],
                       env=env, check=True)


def measurement_program(messages):
    programs = [item["executable"] for item in messages if item.get("executable")
                and item.get("target", {}).get("name") == "gui_events"]
    if len(programs) != 1:
        raise ValueError("計測実行物を特定できません")
    return Path(programs[0])


def run_measurements(env, messages):
    program = measurement_program(messages)
    renderer = "Gpu" if env.get("REML_GUI_ANGLE_INCLUDE_DIR") else "Cpu"
    measurements(program, renderer, env)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("link", "aot", "examples", "measure", "save-measure"), default="link", nargs="?")
    mode = parser.parse_args().mode
    if os.name != "nt":
        raise SystemExit("Windows x86_64 MSVC 用の試験です")
    build = Path(os.environ["REML_GUI_RESKIA_BUILD_DIR"])
    if not build.is_absolute() or not all((build / name).is_file() for name in
                                           ("libreskia.dll", "libreskia.lib")):
        raise SystemExit("Reskia の DLL とインポートライブラリが必要です")
    env = os.environ.copy()
    env["PATH"] = str(build) + os.pathsep + env["PATH"]
    for key in ("REML_RUST_RUNTIME_PATH", "REML_RUNTIME_PATH"):
        env.pop(key, None)
    if mode in ("aot", "examples"):
        for key in ("REML_FRONTEND", "REML_BACKEND"):
            path = Path(env[key])
            if not path.is_absolute() or not path.is_file():
                raise SystemExit(f"{key} に実行物の絶対パスが必要です")
        if mode == "examples":
            out = Path(env["REML_DESKTOP_EXAMPLES"])
            if not out.is_absolute() or out.exists():
                raise SystemExit("実行物の保存先には未使用の絶対パスが必要です")
    runtime = env.copy()
    if runtime.get("CARGO_TARGET_DIR"):
        runtime["CARGO_TARGET_DIR"] = str(Path(runtime["CARGO_TARGET_DIR"]) / "gui-static")
    if mode in ("measure", "save-measure"):
        messages = build_tests("runtime/Cargo.toml", "gui_events", runtime, (PROBE,))
        if mode == "save-measure":
            out = Path(env["REML_DESKTOP_EXAMPLES"])
            if not out.is_absolute():
                raise SystemExit("計測用の保存先には新規の絶対パスが必要です")
            out.mkdir()
            shutil.copyfile(measurement_program(messages), out / "measure.exe")
        else:
            run_measurements(env, messages)
        return
    messages = build_tests("runtime/Cargo.toml", "gui_frame_gpu", runtime,
                           (PROBE,) if mode != "link" else ())
    env["REML_RUNTIME_PATH"], env["REML_RUST_RUNTIME_PATH"] = archives(messages)
    if mode != "link":
        run_aot(env, mode)
        return
    subprocess.run([
        "cargo", "test", "--locked", "--manifest-path", "compiler/backend/llvm/Cargo.toml",
        "--test", "gui_windows_link", "--", "--ignored", "--nocapture",
    ], env=env, check=True)


if __name__ == "__main__":
    main()
