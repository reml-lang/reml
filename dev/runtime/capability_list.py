#!/usr/bin/env python3
"""Capability Registry 一覧を JSON/Markdown へ変換しドキュメントへ反映するスクリプト。"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import subprocess
import sys
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_CLI = REPO_ROOT / "runtime/target/debug/reml_capability"
GENERATOR = Path(__file__).resolve().parent / "capabilities/generate_md.py"
DEFAULT_JSON_DIR = REPO_ROOT / "reports/build-artifacts/runtime-capabilities"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Capability 一覧を JSON に保存し、更新する文書が未指定なら Markdown 表を標準出力に表示します。",
    )
    parser.add_argument(
        "--cli",
        default=str(DEFAULT_CLI),
        help="`reml_capability` バイナリのパス",
    )
    parser.add_argument(
        "--spec",
        type=Path,
        help="capability-table マーカーを持つ仕様書を更新します。",
    )
    parser.add_argument(
        "--readme",
        type=Path,
        help="capability-table マーカーを持つ README を更新します。",
    )
    parser.add_argument(
        "--log",
        type=Path,
        help="指定したファイルに更新履歴を追記します。",
    )
    parser.add_argument(
        "--json-output",
        help="CLI の出力先。既定は reports/build-artifacts/runtime-capabilities/capability_list-<日付>.json です。",
    )
    return parser.parse_args()


def run_cli(cli_path: Path) -> dict:
    result = subprocess.run(
        [str(cli_path), "list", "--format", "json"],
        check=True,
        capture_output=True,
        text=True,
    )
    return json.loads(result.stdout)


def ensure_generator() -> None:
    if not GENERATOR.exists():
        raise SystemExit(f"Markdown 生成スクリプトが見つかりません: {GENERATOR}")


def write_json(data: dict, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")


def emit_table(json_path: Path, targets: list[Path]) -> None:
    command = [sys.executable, str(GENERATOR), "--json", str(json_path)]
    if not targets:
        subprocess.run(command, check=True)
    for target in targets:
        subprocess.run([*command, "--output", str(target)], check=True)


def display_path(path: Path) -> str:
    absolute = path.absolute()
    return str(absolute.relative_to(REPO_ROOT) if absolute.is_relative_to(REPO_ROOT) else absolute)


def append_log(log_path: Path, cli: Path, json_path: Path, targets: list[Path]) -> None:
    timestamp = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")
    outputs = "、".join(f"`{display_path(path)}`" for path in [json_path, *targets])
    entry = f"- {timestamp} に `{display_path(cli)}` から {outputs} を更新\n"
    log_path.parent.mkdir(parents=True, exist_ok=True)
    if log_path.exists():
        text = log_path.read_text()
    else:
        text = "# Runtime Capability Stage ログ\n"
    marker = "## Capability List Update"
    if marker not in text:
        text = text.rstrip() + f"\n\n{marker}\n\n"
    text = text.rstrip() + "\n" + entry
    log_path.write_text(text)


def main() -> None:
    args = parse_args()
    cli_path = Path(args.cli)
    ensure_generator()
    data = run_cli(cli_path)
    json_path = (
        Path(args.json_output)
        if args.json_output
        else DEFAULT_JSON_DIR
        / f"capability_list-{dt.datetime.now(dt.timezone.utc).strftime('%Y%m%d')}.json"
    )
    write_json(data, json_path)
    targets = [path for path in (args.spec, args.readme) if path is not None]
    emit_table(json_path, targets)
    if args.log:
        append_log(args.log, cli_path, json_path, targets)


if __name__ == "__main__":
    main()
