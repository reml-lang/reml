#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?未作成の出力先を指定してください}
reml=${2:?remlの実行ファイルを指定してください}
lock=${3:?ネットワークプロファイルの依存ロックを指定してください}
artifact=${4:?ネットワークプロファイルの解決済み成果物を指定してください}
fixtures=$(cd "$(dirname "$0")" && pwd -P)
mkdir -m 700 "$workspace"
workspace=$(cd "$workspace" && pwd -P)

run() {
  local label=$1 source=$2 actual=0
  shift 2
  local out="$workspace/$label"
  mkdir "$out"
  (
    cd "$out"
    "$reml" run --timeout-ms 12000 --profile debug --outcome "$out/outcome.json" \
      --env "REML_EFFECT_LOG_PATH=$out/audit.jsonl" "$@" "$fixtures/$source.reml" >stdout 2>stderr
  ) || actual=$?
  printf '%s\n' "$actual" > "$out/status"
  if [[ $actual != 42 ]]; then
    cat "$out/stderr" "$out/stdout" >&2
    printf '%s の終了値は %s でした。\n' "$label" "$actual" >&2
    return 1
  fi
  test ! -s "$out/stderr"
}

run url-mir url_ports --engine mir
run url-aot url_ports --engine aot --backend llvm --keep-artifacts "$workspace/url-llvm"
run socket-aot socket_auto_port --engine aot --backend llvm --keep-artifacts "$workspace/socket-llvm" \
  --capability net --capability net.tcp.connect --trait-lock "$lock" --trait-artifact "$artifact"

sed -n 's/^\[audit\] net\.tcp\.connect //p' "$workspace/socket-aot/audit.jsonl" | jq -es '
  map(.envelope.metadata) |
  length == 4 and
  (map(select(.["net.outcome"] == "error" and .["error.code"] == "profile.net.tcp.invalid_destination_port") | .["net.peer"]) | sort) == ["127.0.0.1:0", "[::1]:0"] and
  (map(select(.["net.outcome"] == "success" and (.["net.peer"] | endswith(":0") | not))) | length) == 2
' > "$workspace/audit-check.json"
printf '%s\n' 'URLのポート境界、IPv4・IPv6・ワイルドカードの自動割り当て、ポート0の宛先拒否を照合しました。'
