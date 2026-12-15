#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
lock=${3:?公式package lockの絶対パスを指定してください}
artifact=${4:?公式package artifactの絶対パスを指定してください}
fixtures="$(cd "$(dirname "$0")" && pwd -P)"
mkdir -m 700 "$workspace"
workspace="$(cd "$workspace" && pwd -P)"

python3 "$fixtures/archive_atomic_inputs.py" "$workspace/normal-input"
python3 "$fixtures/archive_atomic_inputs.py" "$workspace/fault-input"
clang -Wall -Wextra -Werror -dynamiclib "$fixtures/archive_atomic_faults.c" \
  -o "$workspace/archive_atomic_faults.dylib"

run_case() (
  local label="$1" source="$2" status=0
  shift 2
  cd "$workspace/$label-input"
  "$reml" run --engine aot --profile debug --capability filesystem \
    --trait-lock "$lock" --trait-artifact "$artifact" \
    --keep-artifacts "$workspace/keep-$label" --outcome "$workspace/$label.json" \
    "$@" "$fixtures/$source" > "$workspace/$label.stdout" \
    2> "$workspace/$label.stderr" || status=$?
  printf '%s\n' "$status" > "$workspace/$label.status"
  if [[ "$status" != 42 ]]; then
    cat "$workspace/$label.stderr" >&2
    printf '%s の終了値は %s でした\n' "$label" "$status" >&2
    exit 1
  fi
)

run_case normal archive_atomic_extract.reml
run_case fault archive_atomic_failures.reml \
  --env "DYLD_INSERT_LIBRARIES=$workspace/archive_atomic_faults.dylib"

python3 - "$workspace" <<'PY'
import json
import sys
from pathlib import Path

workspace = Path(sys.argv[1])
normal = workspace / "normal-input"
fault = workspace / "fault-input"
for label in ("normal", "fault"):
    outcome = json.loads((workspace / f"{label}.json").read_text())
    assert outcome["termination"] == "exited", outcome
    assert outcome["exit_status"] == 42, outcome
for root, destination in [(normal, "published"), (fault, "recovered")]:
    assert (root / destination / "sub/a.txt").read_bytes() == b"first"
    assert (root / destination / "b.txt").read_bytes() == b"two"
    assert list((root / "occupied").iterdir()) == [root / "occupied/marker.txt"]
    assert (root / "occupied/marker.txt").read_bytes() == b"original"
    assert not (root / "retry").exists()
    assert not (root / "forbidden.txt").exists()
assert not (workspace / "escaped.txt").exists()
assert not (normal / "rejected").exists()
assert not list(normal.glob(".reml-unpack-*"))
assert not (fault / "unsupported").exists()
assert not (fault / "cleanup-target").exists()
assert list((fault / "race-target").iterdir()) == [fault / "race-target/marker.txt"]
assert (fault / "race-target/marker.txt").read_bytes() == b"competing"
stages = list(fault.glob(".reml-unpack-*"))
assert len(stages) == 1
assert list(stages[0].iterdir()) == [stages[0] / "keep-on-cleanup"]
assert (stages[0] / "keep-on-cleanup").read_bytes() == b"first"
print("正常な展開、拒否後の再試行、公開直前の競合、片付け失敗の残存を照合しました。")
PY
