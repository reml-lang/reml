"""Ubuntu arm64 の Wayland 用に ANGLE、GLES と Vulkan ローダーを構築する。"""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess

import build

LIBS = ("libEGL.so", "libGLESv2.so", "libvulkan.so.1")
PROJECTS = {
    "SPIRV-Headers": ("1e770e7de8373a8dd49f23416cf7ca4001d01040",
                      "9d6c51923bce1f0fde35b7827b5335689197d604d62e06251860f80322f7ac76"),
    "SPIRV-Tools": ("39813baec458ada43263749757b15fbfbd6be107",
                    "e86fe4ef23e000bbcc6a949061c1f3746c00b45a24637fe79260ca15e2d5a672"),
    "Vulkan-Headers": ("015e25c3c91b70eb1a754d36fb14c4ba6ad9b0b9",
                       "666700236101d288dea8bb080c6f8039467cb1d29ea1e1aae6f93a819f4f9029"),
    "Vulkan-Loader": ("121cfd05234dbbf9bf712e5312bddcc293787da1",
                      "7e96ec91002dff6bbe9014000d0705cf4ade85cbaca9cbed2000e08da5444cb5"),
}
VMA = "7e55b011e16182fc349149abbd3aaf3b1db46421"
EXTRA = {f"{p}.tar.gz": (f"https://codeload.github.com/KhronosGroup/{p}/tar.gz/{rev}", sha)
         for p, (rev, sha) in PROJECTS.items()}
for name, sha in (
        ("include/vk_mem_alloc.h", "fed1e5069f5a014ea4c71391a43620d87f8b200d66ac7f0877abb404f1f59d12"),
        ("LICENSE.txt", "cdb520614db3ec62e667ece01e64e6afa21948fa51e85e748b1494597a7be907")):
    url = ("https://chromium.googlesource.com/external/github.com/"
           f"GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator/+/{VMA}/{name}?format=TEXT")
    EXTRA["vma/" + Path(name).name] = url, sha


def prepare(inputs, archive):
    build.prepare(inputs, archive)
    build.acquire(inputs, archive, EXTRA)
    deps = (inputs / "src/DEPS").read_text()
    if "VulkanMemoryAllocator@" + VMA not in deps:
        raise ValueError("VulkanMemoryAllocator の版が異なります")
    for name, (revision, _) in PROJECTS.items():
        if f"KhronosGroup/{name}@{revision}" not in deps:
            raise ValueError(f"ANGLE の参照する版が異なります {name}")
        dest = inputs / name
        dest.mkdir()
        subprocess.run(["tar", "-xzf", inputs / (name + ".tar.gz"), "--strip-components", "1",
                        "-C", dest], check=True)


def adapt_wayland(inputs):
    # Ubuntu 24.04 の Wayland 1.22 には wl_proxy_get_display がない。
    # Reml では描画対象と一緒に借用した接続を gp_open_wayland に渡す。
    if build.capture("pkg-config", "--modversion", "wayland-client").strip() != "1.22.0":
        return
    src = inputs / "src/src/libANGLE/renderer/vulkan/linux/wayland"
    dest = inputs / "wayland-1.22"
    dest.mkdir(exist_ok=True)
    for name, sha in (
        ("DisplayVkWayland.cpp", "087f42a8e4f611b50d0296ca4cd7dd24b0ea4ede60e37acd9e4a45694635285d"),
        ("WindowSurfaceVkWayland.cpp", "b2afb3077d51a218a314b95a50690c459592b4d499cab3225746f8eb453a0481"),
        ("WindowSurfaceVkWayland.h", "ee571c267c4a8bdae58b1b8c6db840f1b0a92d1cfff7528ddce67003ce0a0c56"),
    ):
        if build.digest(src / name) != sha:
            raise ValueError(f"接続を借用するための変更対象が異なります {name}")
        text = (src / name).read_text()
        text = text.replace('"libANGLE/renderer/vulkan/linux/wayland/WindowSurfaceVkWayland.h"',
                            '"WindowSurfaceVkWayland.h"')
        if name == "DisplayVkWayland.cpp":
            text = text.replace("return new WindowSurfaceVkWayland(state, window);",
                                "return new WindowSurfaceVkWayland(state, window, mWaylandDisplay);")
            text = text.replace("return error == 0;", "return !mOwnDisplay && error == 0;")
        else:
            text = text.replace("EGLNativeWindowType window)", "EGLNativeWindowType window, wl_display *display)")
            if name.endswith(".h"):
                start = text.index("    // The wl_display")
                text = text[:start] + text[text.index("    WindowSurfaceVkWayland(", start):]
                text = text.replace("struct wl_egl_window;", "struct wl_display;\nstruct wl_egl_window;")
                text = text.replace("gl::Extents mExtents;", "wl_display *mDisplay;\n    gl::Extents mExtents;")
            else:
                text = text.replace(": WindowSurfaceVk(surfaceState, window)",
                                    ": WindowSurfaceVk(surfaceState, window), mDisplay(display)")
                start = text.index("    // VkWaylandSurfaceCreateInfoKHR::display")
                end = text.index("    ANGLE_VK_CHECK", start)
                text = text[:start] + "    wl_display *surfaceDisplay = mDisplay;\n" + text[end:]
        (dest / name).write_text("// Reml 用に Wayland 1.22 の同一接続を借用する。\n" + text)


def compile_all(root):
    inputs = root / "inputs"

    def configure(src, target, *args):
        subprocess.run(["cmake", "-S", src, "-B", root / target, "-G", "Ninja",
                        "-DCMAKE_BUILD_TYPE=Release", *args], check=True)

    def compile_target(target, *args):
        env = os.environ.copy()
        if target == "spirv":
            # アーカイブの版情報には現在時刻や親の Git 履歴を混ぜない。
            env["FORCED_BUILD_VERSION_DESCRIPTION"] = PROJECTS["SPIRV-Tools"][0]
        subprocess.run(["cmake", "--build", root / target, "--parallel", "3", *args],
                       env=env, check=True)

    configure(inputs / "SPIRV-Tools", "spirv", "-DCMAKE_POSITION_INDEPENDENT_CODE=ON",
              f"-DSPIRV-Headers_SOURCE_DIR={inputs}/SPIRV-Headers", "-DSPIRV_SKIP_TESTS=ON",
              "-DSPIRV_SKIP_EXECUTABLES=ON", "-DSPIRV_WERROR=OFF")
    compile_target("spirv", "--target", "SPIRV-Tools-static")
    configure(inputs / "Vulkan-Headers", "vkheaders", f"-DCMAKE_INSTALL_PREFIX={root}/prefix",
              "-DVULKAN_HEADERS_ENABLE_TESTS=OFF")
    subprocess.run(["cmake", "--install", root / "vkheaders"], check=True)
    configure(inputs / "Vulkan-Loader", "loader", f"-DCMAKE_PREFIX_PATH={root}/prefix",
              "-DBUILD_WSI_XCB_SUPPORT=OFF", "-DBUILD_WSI_XLIB_SUPPORT=OFF",
              "-DBUILD_WSI_WAYLAND_SUPPORT=ON", "-DBUILD_TESTS=OFF", "-DUPDATE_DEPS=OFF")
    compile_target("loader")
    configure(build.HERE, "build", f"-Dinputs={inputs}", f"-Dspirv={root}/spirv")
    compile_target("build")
    shutil.copyfile(root / "loader/loader/libvulkan.so.1", root / "build/libvulkan.so.1")


def inspect(folder):
    links = {}
    for name in LIBS:
        path = folder / "lib" / name
        header = build.capture("readelf", "-h", path)
        if "AArch64" not in header or "ELF64" not in header:
            raise ValueError(f"arm64 の共有ライブラリが必要です {name}")
        dynamic = build.capture("readelf", "-d", path)
        deps = re.findall(r"\(NEEDED\).*?\[(.*?)\]", dynamic)
        if (not deps or any("/" in dep or dep.startswith(("libEGL", "libGLES", "libvulkan"))
                            for dep in deps) or "RUNPATH" in dynamic or "RPATH" in dynamic):
            raise ValueError(f"依存先を確認してください {name}")
        links[name] = sorted(deps)
    return json.dumps(links, indent=2) + "\n"


def package(root):
    inputs = root / "inputs"
    folder = root / "sdk"
    files = build.dependencies(inputs, root / "build", wayland=True)
    files["spirv/source/libSPIRV-Tools.a"] = build.digest(root / "spirv/source/libSPIRV-Tools.a")
    tools = (("uname", "-mr"), ("clang", "--version"), ("cmake", "--version"),
             ("ninja", "--version"), ("pkg-config", "--modversion", "wayland-client", "zlib"))
    build.copy_sdk(inputs, root / "build", folder, files, LIBS, tools=tools)
    notices = folder / "notices"
    for name in (*PROJECTS, "vma", "src/src/third_party/volk"):
        dest = notices / name
        dest.mkdir(parents=True)
        for file in (inputs / name).glob("LICENSE*"):
            if file.is_dir():
                shutil.copytree(file, dest / file.name)
            else:
                shutil.copyfile(file, dest / file.name)
        if not list(dest.iterdir()):
            raise ValueError(f"表示文書がありません {name}")
    (notices / "vulkan.json").write_text(json.dumps(EXTRA, indent=2) + "\n", encoding="utf-8")
    (notices / "links.json").write_text(inspect(folder), encoding="utf-8")
    (folder / "SHA256SUMS").write_text(build.inventory(folder), encoding="utf-8")


def verify(folder):
    build.verify_records(folder)
    if (folder / "notices/links.json").read_text() != inspect(folder):
        raise ValueError("Vulkan の依存記録が一致しません")
    fixed = build.fingerprint(folder, LIBS, ("notices/links.json",))
    if fixed != "18103ed0371ba8717095f26845ddb10f72881d1106327126f4ab16d0177339c7":
        raise ValueError(f"固定ヘッダーまたは表示文書が異なります {fixed}")
    return "bundle:" + ":".join(build.digest(folder / "lib" / name) for name in LIBS)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    if platform.system() != "Linux" or platform.machine() != "aarch64":
        parser.error("Linux arm64 が必要です")
    if not args.out.is_absolute():
        parser.error("絶対パスを指定してください")
    out = args.out.resolve()
    if args.verify:
        print(verify(out))
        return
    out.mkdir()
    prepare(out / "inputs", args.archive)
    os.environ.update(CC="clang", CXX="clang++")
    adapt_wayland(out / "inputs")
    compile_all(out)
    package(out)
    print(verify(out / "sdk"))


if __name__ == "__main__":
    main()
