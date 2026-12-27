#!/usr/bin/env python3
"""AOT の最小の実行ファイルに、使わないランタイムの部品が残らないことを確かめる（macOS）。"""

import os
from pathlib import Path
import platform
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
# 残った部品はコードの量に現れる。文字列は使う部品のものと同じ塊に入ることがあり、目印にならない。
LIMIT = 1_550_000

if platform.system() != "Darwin":
    raise SystemExit("未使用の部品を外すリンクは macOS だけで使うため、ほかの環境では確かめない。")
runtime = Path(os.environ.get("REML_RUST_RUNTIME_PATH", ROOT / "runtime/target/release/libreml_runtime.a"))
if not runtime.is_file():
    raise SystemExit("先に cargo build --locked --release --manifest-path runtime/Cargo.toml --lib を実行する。")
reml = os.environ.get("REML", ROOT / "tools/reml/target/debug/reml")
with tempfile.TemporaryDirectory(prefix="reml-size-") as directory:
    work = Path(directory).resolve()
    (work / "hello.reml").write_text('fn main() -> int { println("hello"); 0 }\n', encoding="utf-8")
    subprocess.run([reml, "build", "--engine", "aot", "--profile", "release", "--optimization", "2", "hello.reml"],
                   cwd=work, env=dict(os.environ, REML_RUST_RUNTIME_PATH=str(runtime)),
                   check=True, stdout=subprocess.DEVNULL, timeout=120)
    program = work / "build/reml/hello/native/program"
    assert subprocess.run([program], capture_output=True, check=True).stdout == b"hello\n"
    size = program.stat().st_size
print(f"hello の実行ファイル: {size:,} バイト")
if size > LIMIT:
    raise SystemExit(f"上限の {LIMIT:,} バイトを超えている。増えた部品をリンカーの -why_live で調べる。")
