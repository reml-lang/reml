"""生成した C ヘッダーと静的ライブラリで C の main を実行する。"""

import os
from pathlib import Path
import runpy
import shutil


HERE = Path(__file__).resolve().parent
SHARED = runpy.run_path(str(HERE / "common.py"))
FIXTURES = SHARED["FIXTURES"]
REML = SHARED["REML"]
run = SHARED["run"]


def verify(work):
    src = work / "src"
    src.mkdir()
    shutil.copyfile(FIXTURES / "c-export.reml", src / "library.reml")
    (work / "reml.toml").write_text(
        '[project]\nname = "test-c-export"\nversion = "0.1.0"\n\n'
        '[build]\nentry = "src/library.reml"\n\n'
        '[ffi.exports]\nreml_sum16 = "add_small"\n'
        'reml_calculate = "checked_divide"\nreml_noop = "do_nothing"\n',
        encoding="utf-8",
    )
    output = work / "output"
    env = dict(os.environ)
    run(work, env, [REML, "export-c", work, "--output-dir", output])
    executable = work / "c-export-example"
    prefix = Path(os.environ.get("PCRE2_PREFIX", "/opt/homebrew/opt/pcre2"))
    args = ["xcrun", "--sdk", "macosx", "clang", "-std=c11", "-Wall", "-Wextra", "-Werror",
            "-I", output, FIXTURES / "c-export-main.c", output / "libreml_exports.a",
            "-L", prefix / "lib", "-lpcre2-8"]
    for framework in ("CoreFoundation", "CoreServices", "Foundation", "Metal", "ImageIO",
                      "CoreGraphics", "AppKit", "UserNotifications"):
        args.extend(["-framework", framework])
    run(work, env, [*args, "-lobjc", "-o", executable])
    run(work, env, [executable], 42)
    print("生成ヘッダーと静的ライブラリから C の main をビルド。panic 後の再呼び出しも成功 → 42", flush=True)


if __name__ == "__main__":
    with SHARED["temporary_project"](prefix="reml-export-c-") as directory:
        verify(Path(directory))
