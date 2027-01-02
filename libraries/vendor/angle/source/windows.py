"""macOS から Windows x86_64 用の ANGLE D3D11 を Zig 0.14.1 で作成する。"""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess

import build

DLLS = ("libEGL.dll", "libGLESv2.dll")
ZLIB = {
    "include/zconf.h": "3f886bebe61d9b89917ee41ac41f04cd100096e5f86bd0d57f129529ffe89495",
    "include/zlib.h": "a85a81075cb506637dc16f761f3e259d7ab1567c8ef74881dd1bd3810b30af7e",
    "lib/libzs.a": "0633600144036bc0b58377ae708d8ff6bccff13170c4c94830fa429f500b0230",
}
NOTICES = ("LICENSE", "lib/libc/mingw/COPYING", "lib/libcxx/LICENSE.TXT",
           "lib/libcxxabi/LICENSE.TXT", "lib/libunwind/LICENSE.TXT")


def check_inputs(zig, reskia):
    if build.capture(zig / "zig", "version").strip() != "0.14.1":
        raise ValueError("Zig 0.14.1 が必要です")
    prefix = reskia / "static/prefix"
    for name, sha in ZLIB.items():
        if build.digest(prefix / name) != sha:
            raise ValueError(f"Windows 用の静的 zlib が一致しません {name}")
    return prefix


def inspect(folder):
    links = {}
    for name in DLLS:
        file = folder / "lib" / name
        info = build.capture("llvm-readobj", "--coff-imports", file)
        if "Format: COFF-x86-64" not in info.splitlines():
            raise ValueError(f"x86_64 DLL が必要です {name}")
        dlls = re.findall(r"^  Name: (.+)$", info, re.MULTILINE)
        if not dlls or any(not re.fullmatch(
                r"(kernel32|user32|dxgi|api-ms-win-crt-[a-z0-9-]+)\.dll", s, re.I) for s in dlls):
            raise ValueError(f"未確認の DLL 参照があります {dlls}")
        exports = build.capture("llvm-readobj", "--coff-exports", file)
        symbols = set(re.findall(r"^  Name: (.+)$", exports, re.MULTILINE))
        definition = folder / "notices" / (file.stem + "_autogen.def")
        expected = set(re.findall(r"^    (\w+)$", definition.read_text(), re.MULTILINE))
        if not expected or not expected.issubset(symbols):
            raise ValueError(f"ANGLE の公開関数が不足しています {expected - symbols}")
        links[name] = dict(imports=sorted(dlls), required=len(expected), exports=sorted(symbols))
    return json.dumps(links, indent=2) + "\n"


def verify(folder):
    build.verify_records(folder)
    if (folder / "notices/links.json").read_text() != inspect(folder):
        raise ValueError("Windows 用 ANGLE の構築記録が異なります")
    fixed = build.fingerprint(folder, DLLS, ("notices/links.json",))
    if fixed != "7eb8096797a4b23c4c159a7e9844d5b9cfc032036b3e246293ed24ef0ac3a353":
        raise ValueError("Windows 用 ANGLE のヘッダーまたは表示文書が異なります")
    return "bundle:" + ":".join(build.digest(folder / "lib" / name) for name in DLLS)


def package(inputs, binary, folder, zig, reskia):
    prefix = check_inputs(zig, reskia)
    files = build.dependencies(inputs, binary, zig=zig, prefix=prefix)
    files["static/lib/libzs.a"] = build.digest(prefix / "lib/libzs.a")
    files["zig/zig"] = build.digest(zig / "zig")
    tools = ((zig / "zig", "version"), ("cmake", "--version"),
             ("ninja", "--version"), ("llvm-readobj", "--version"))
    build.copy_sdk(inputs, binary, folder, files, DLLS, tools=tools)
    records = folder / "notices"
    for name in NOTICES:
        dest = records / "zig" / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(zig / name, dest)
    shutil.copyfile(reskia / "source/third_party/src/zlib/LICENSE", records / "static-zlib.txt")
    for library in ("libEGL", "libGLESv2"):
        name = library + "_autogen.def"
        shutil.copyfile(inputs / "src/src" / library / name, records / name)
    (records / "links.json").write_text(inspect(folder), encoding="utf-8")
    (folder / "SHA256SUMS").write_text(build.inventory(folder), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--verify", action="store_true")
    parser.add_argument("--zig", type=Path)
    parser.add_argument("--reskia", type=Path)
    args = parser.parse_args()
    if not args.out.is_absolute():
        parser.error("絶対パスを指定してください")
    out = args.out.resolve()
    if args.verify:
        print(verify(out))
        return
    if not args.zig or not args.reskia:
        parser.error("--zig と --reskia が必要です")
    zig = args.zig.resolve(strict=True)
    reskia = args.reskia.resolve(strict=True)
    prefix = check_inputs(zig, reskia)
    out.mkdir()
    inputs, binary = out / "inputs", out / "build"
    build.prepare(inputs, args.archive)
    subprocess.run(["cmake", "-S", build.HERE, "-B", binary, "-G", "Ninja",
                    "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_CXX_FLAGS_RELEASE=-O1 -DNDEBUG",
                    "-DCMAKE_SHARED_LINKER_FLAGS=-s",
                    "-DCMAKE_TOOLCHAIN_FILE=" + str(reskia / "toolchain.cmake"),
                    f"-Dinputs={inputs}", f"-Dprefix={prefix}"], check=True)
    subprocess.run(["cmake", "--build", binary, "--parallel", "4"], check=True)
    package(inputs, binary, out / "sdk", zig, reskia)
    print(verify(out / "sdk"))


if __name__ == "__main__":
    main()
