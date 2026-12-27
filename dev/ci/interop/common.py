"""macOS arm64 で C 連携を検証するための共通設定と終了値の照合。"""

import json
import os
from pathlib import Path
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FIXTURES = ROOT / "spec/boundaries/cases/ffi"
REML = Path(os.environ.get("REML", ROOT / "tools/reml/target/debug/reml"))


def temporary_project(prefix):
    """指定された一時領域を優先し、不正な指定を黙って無視しない。"""
    # ツールは正規化したパスを記録するため、一時領域のリンクを先に解決する。
    directory = os.path.realpath(os.environ.get("TMPDIR") or tempfile.gettempdir())
    try:
        return tempfile.TemporaryDirectory(prefix=prefix, dir=directory)
    except OSError as error:
        raise SystemExit(f"一時領域を作成できません。TMPDIR と書き込み権限を確認してください ({error.strerror})") from error


def run(work, env, arguments, expected=0):
    result = subprocess.run(arguments, cwd=work, env=env, capture_output=True, text=True, timeout=120)
    if result.returncode != expected:
        details = result.stdout[-3500:]
        try:
            diagnostics = json.loads(result.stdout).get("diagnostics", [])
        except (ValueError, AttributeError):
            diagnostics = []
        if diagnostics:
            details = "\n".join(
                f"{item.get('code')} {item.get('location', '')} {item.get('message')}"
                for item in diagnostics
            )
        raise RuntimeError(
            f"{arguments[1:]} の終了値 {result.returncode}、期待値 {expected}\n"
            f"{details}\n{result.stderr[-3500:]}"
        )
    return result
