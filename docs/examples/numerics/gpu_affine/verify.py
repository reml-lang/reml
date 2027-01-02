#!/usr/bin/env python3
"""LLVM AOTでCPUとの照合結果を検証する。"""

import os
from pathlib import Path
import subprocess
import tempfile


EXAMPLE = Path(__file__).resolve().parent
ROOT = EXAMPLE.parents[3]


def verify(work):
    env = os.environ.copy()
    for name, path in {
        "REML_FRONTEND": "compiler/frontend/target/debug/reml_frontend",
        "REML_BACKEND": "compiler/backend/llvm/target/debug/reml_backend",
        "REML_RUST_RUNTIME_PATH": "runtime/target/debug/libreml_runtime.a",
    }.items():
        env.setdefault(name, str(ROOT / path))
    cli = env.get("REML", str(ROOT / "tools/reml/target/debug/reml"))
    completed = subprocess.run(
        [cli, "run", "--engine", "aot", "--capability", "gpu",
         "--timeout-ms", "30000", "--stage-timeout-ms", "60000",
         str(EXAMPLE / "main.reml")],
        cwd=work, env=env, stdout=subprocess.PIPE, timeout=120,
    )
    actual = completed.stdout.decode("utf-8")
    if completed.returncode:
        raise SystemExit(f"実行結果 {completed.returncode}\n{actual}")
    expected = (EXAMPLE / "expected.stdout").read_text(encoding="utf-8")
    if actual != expected:
        raise SystemExit(f"出力が一致しません。\n期待値 {expected!r}\n実測値 {actual!r}")
    print(actual, end="")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="reml-gpu-affine-") as directory:
        verify(Path(directory))
