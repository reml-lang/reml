"""macOS arm64 用の ANGLE Metal を固定ソースから構築する。"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
ANGLE = "c5bf49e78850a5335a8fa2a7bfb53b559fbfc927"
ZLIB = "3246f1b60849cc505e231c5d19d0cbf358093555"
CHROMIUM = "150.0.7871.250"
INPUTS = {
    "angle.tar.gz": (f"https://codeload.github.com/google/angle/tar.gz/{ANGLE}",
                     "5037dc53af3efde1dc9a7043be8b2d242d914afa39c95d270b9d58cb3c1d8dc6"),
    "chromium-LICENSE": (f"https://raw.githubusercontent.com/chromium/chromium/{CHROMIUM}/LICENSE",
                         "368cca1106be99d39ecd32a38d8305585d802a475effb66380b91ffc9bcf709b"),
    "apache-2.0.txt": ("https://www.apache.org/licenses/LICENSE-2.0.txt",
                       "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30"),
}
for file, checksum in (
    ("LICENSE", "e32ff4e00d9d94930537635291da39e7e612703334bf6fde8c7f1686fe8a45a2"),
    ("google/compression_utils_portable.cc", "5213dd083af3d7099251413e0fe8988ffe998b0dbee68722899910c480aea933"),
    ("google/compression_utils_portable.h", "ad6e83438a781734e0b8873b846b3cafae5ca31e1bf2c56a3d8c7ea2d9dc0c19"),
):
    url = f"https://chromium.googlesource.com/chromium/src/third_party/zlib/+/{ZLIB}/{file}?format=TEXT"
    INPUTS["zlib/" + file] = url, checksum

LIBS = ("libEGL.dylib", "libGLESv2.dylib")


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def capture(*args):
    return subprocess.check_output(args, text=True, encoding="utf-8", env=dict(os.environ, LC_ALL="C"))


def acquire(inputs, archive, sources):
    for name, (url, expected) in sources.items():
        dest = inputs / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        if archive:
            shutil.copyfile(archive / name, dest)
        else:
            data = subprocess.check_output(["curl", "-fsSL", "--max-time", "180", url])
            dest.write_bytes(base64.b64decode(data) if url.endswith("?format=TEXT") else data)
        if digest(dest) != expected:
            raise ValueError(f"取得物の SHA-256 が異なります {name}")


def prepare(inputs, archive):
    acquire(inputs, archive, INPUTS)
    src = inputs / "src"
    src.mkdir()
    subprocess.run(["tar", "-xzf", inputs / "angle.tar.gz", "--strip-components", "1",
                    "-C", src], check=True)
    if f"/chromium/src/third_party/zlib@{ZLIB}" not in (src / "DEPS").read_text():
        raise ValueError("ANGLE の圧縮処理の参照版が異なります")


def dependencies(inputs, build, *, zig=None, prefix=None, wayland=False):
    # Ninja が記録した実際のソースとインクルードの範囲を検査する。
    report = capture("ninja", "-C", build, "-t", "deps")
    paths = {Path(line.strip()) for line in report.splitlines() if line.startswith("    ")}
    sdk = None if zig or wayland else Path(capture("xcode-select", "-p").strip()).resolve()
    files = {}
    for path in sorted(paths):
        path = path.resolve(strict=True)
        if sdk and path.is_relative_to(sdk):
            continue
        if wayland and path.is_relative_to("/usr"):
            name = "system/" + path.relative_to("/usr").as_posix()
        elif path.is_relative_to(inputs):
            name = path.relative_to(inputs).as_posix()
        elif zig and path.is_relative_to(zig):
            name = "zig/" + path.relative_to(zig).as_posix()
        elif prefix and path.is_relative_to(prefix):
            name = "static/" + path.relative_to(prefix).as_posix()
        elif path.parent == build and path.name in ("angle_commit.h", "ANGLEShaderProgramVersion.h"):
            name = "generated/" + path.name
        else:
            raise ValueError(f"想定外の依存先です {path}")
        files[name] = digest(path)
    required = {"src/src/common/third_party/xxhash/xxhash.c",
                "src/src/libEGL/libEGL_autogen.cpp", "src/src/libGLESv2/libGLESv2_autogen.cpp",
                "zlib/google/compression_utils_portable.cc"}
    if wayland:
        wl = ("wayland-1.22" if (inputs / "wayland-1.22").is_dir()
              else "src/src/libANGLE/renderer/vulkan/linux/wayland")
        required.update({wl + "/DisplayVkWayland.cpp",
                         "src/src/third_party/volk/volk.c", "vma/vk_mem_alloc.h"})
    elif zig:
        required.update({"src/src/libANGLE/renderer/d3d/d3d11/Renderer11.cpp",
                         "src/src/libANGLE/renderer/dxgi_support_table_autogen.cpp",
                         "static/include/zlib.h", "static/include/zconf.h"})
    else:
        required.add("src/src/libANGLE/renderer/metal/shaders/mtl_internal_shaders_src_autogen.h")
    if not required.issubset(files):
        raise ValueError(f"構築入力の不足 {required - files.keys()}")
    return files


def notices(inputs, files, dest, *, tools=None):
    for name in ("chromium-LICENSE", "apache-2.0.txt", "zlib/LICENSE", "src/LICENSE",
                 "src/AUTHORS", "src/README.chromium", "src/src/common/base/README.chromium",
                 "src/src/common/third_party/xxhash/LICENSE",
                 "src/src/common/third_party/xxhash/README.chromium"):
        (dest / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(inputs / name, dest / name)
    # Khronos のヘッダーは原文ごと保存。Bison の生成物では例外を含む冒頭を残す。
    for name in files:
        if name.startswith("src/include/"):
            header = dest / name
            header.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(inputs / name, header)
        elif name.endswith(("_tab_autogen.cpp", "_tab_autogen.h")):
            text = (inputs / name).read_text(encoding="utf-8")
            marker = "version 2.2 of Bison.  */"
            if marker not in text or "special exception" not in text:
                raise ValueError(f"Bison の表示を確認してください {name}")
            (dest / (Path(name).name + ".txt")).write_text(
                text[:text.index(marker) + len(marker)] + "\n", encoding="utf-8")
    (dest / "inputs.json").write_text(json.dumps(INPUTS, indent=2) + "\n", encoding="utf-8")
    (dest / "compiled.json").write_text(json.dumps(files, indent=2, sort_keys=True) + "\n",
                                       encoding="utf-8")
    toolchain = [capture(*cmd) for cmd in tools or (("sw_vers",), ("xcrun", "--show-sdk-version"),
                 ("/usr/bin/clang", "--version"), ("cmake", "--version"), ("ninja", "--version"))]
    (dest / "toolchain.txt").write_text("\n".join(toolchain), encoding="utf-8")
    shutil.copyfile(HERE / "CMakeLists.txt", dest / "CMakeLists.txt")


def inventory(folder, *, exclude=()):
    found = {}
    for file in sorted(folder.rglob("*")):
        if file.is_symlink() or getattr(file, "is_junction", lambda: False)():
            raise ValueError(f"リンクを含む SDK です {file.name}")
        if file.is_dir() or file == folder / "SHA256SUMS":
            continue
        name = file.relative_to(folder).as_posix()
        if not file.is_file() or "\n" in name:
            raise ValueError(f"通常のファイルが必要です {name}")
        if name in exclude:
            continue
        found[name] = digest(file)
    return "".join(f"{sha}  {name}\n" for name, sha in found.items())


def fingerprint(folder, libs, extra=()):
    exclude = {"notices/toolchain.txt", "notices/compiled.json", "notices/CMakeLists.txt"}
    exclude.update("lib/" + name for name in libs)
    exclude.update(extra)
    return hashlib.sha256(inventory(folder, exclude=exclude).encode()).hexdigest()


def verify_records(folder):
    if (folder / "SHA256SUMS").read_text() != inventory(folder):
        raise ValueError("ANGLE の同梱一覧または SHA-256 が異なります")
    records = folder / "notices"
    if not (records / "toolchain.txt").stat().st_size or not (records / "compiled.json").stat().st_size:
        raise ValueError("ANGLE の構築記録が空です")
    if ((records / "inputs.json").read_text() != json.dumps(INPUTS, indent=2) + "\n"
            or (records / "CMakeLists.txt").read_text(encoding="utf-8")
            != (HERE / "CMakeLists.txt").read_text(encoding="utf-8")):
        raise ValueError("ANGLE の取得元または構築定義が異なります")


def verify(folder):
    verify_records(folder)
    # 取得物とヘッダー・表示文書の集合は SDK 自身の一覧を更新しても変えられない。
    if fingerprint(folder, LIBS) != "aea208fdf71d1a8a32e7d195967900070f213660e6852ac09f85f487f83bb61f":
        raise ValueError("ANGLE の固定ヘッダーまたは表示文書が異なります")
    for name in LIBS:
        file = folder / "lib" / name
        subprocess.run(["codesign", "--verify", "--strict", file], check=True)
        if capture("lipo", "-archs", file).strip() != "arm64":
            raise ValueError(f"arm64 の単一構成が必要です {name}")
        links = capture("otool", "-L", file).splitlines()
        if (not links[1].strip().startswith("@loader_path/" + name + " ")
                or any(not row.strip().startswith(("/usr/lib/", "/System/Library/"))
                       for row in links[2:]) or "LC_RPATH" in capture("otool", "-l", file)):
            raise ValueError(f"依存先を確認してください {name}")
    return "bundle:" + ":".join(digest(folder / "lib" / name) for name in LIBS)


def copy_sdk(inputs, build, folder, files, libraries, *, tools=None):
    folder.mkdir()
    notices(inputs, files, folder / "notices", tools=tools)
    for name in ("EGL", "GLES3", "KHR"):
        shutil.copytree(inputs / "src/include" / name, folder / "include" / name)
    (folder / "lib").mkdir()
    for name in libraries:
        shutil.copyfile(build / name, folder / "lib" / name)


def build_sdk(inputs, build, folder):
    files = dependencies(inputs, build)
    copy_sdk(inputs, build, folder, files, LIBS)
    (folder / "SHA256SUMS").write_text(inventory(folder), encoding="utf-8")
    return verify(folder)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        parser.error("macOS arm64 が必要です")
    if not args.out.is_absolute():
        parser.error("絶対パスを指定してください")
    out = args.out.resolve()
    if args.verify:
        print(verify(out))
        return
    out.mkdir()
    inputs = out / "inputs"
    build = out / "build"
    prepare(inputs, args.archive)
    env = dict(os.environ, CC="/usr/bin/clang", CXX="/usr/bin/clang++", OBJCXX="/usr/bin/clang++")
    subprocess.run(["cmake", "-S", HERE, "-B", build, "-G", "Ninja", f"-Dinputs={inputs}",
                    "-DCMAKE_OSX_ARCHITECTURES=arm64", "-DCMAKE_OSX_DEPLOYMENT_TARGET=15.0",
                    "-DCMAKE_BUILD_TYPE=Release"], env=env, check=True)
    subprocess.run(["cmake", "--build", build, "--parallel", "4"], env=env, check=True)
    print(build_sdk(inputs, build, out / "sdk"))


if __name__ == "__main__":
    main()
