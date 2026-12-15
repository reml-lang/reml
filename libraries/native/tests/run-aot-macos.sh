#!/bin/sh
# 公開経路で用いる Rust 静的ライブラリを同じ構成で作り、生成されたパスを検査する。
set -eu
out=${1:?書き込み可能な作業場所}
: "${REML_GUI_RESKIA_BUILD_DIR:?Reskia のビルド先}"
: "${REML_GUI_RESKIA_SOURCE_DIR:?Reskia の skia}"
if [ -n "${REML_GUI_ANGLE_INCLUDE_DIR:-}" ]; then
    : "${REML_GUI_EGL:?GPU 試験には固定版 EGL が必要です}"
    case "$REML_GUI_EGL" in
        bundle:*)
            case "${2:-test}" in examples|measure) ;; *) exit 2 ;; esac
            printf '%s\n' "$REML_GUI_EGL" | grep -Eq '^bundle:[0-9a-f]{64}:[0-9a-f]{64}$'
            ;;
        *) test -f "$REML_GUI_EGL" ;;
    esac
elif [ -n "${REML_GUI_EGL:-}" ]; then
    echo 'CPU 構成では REML_GUI_EGL の指定を外してください' >&2
    exit 2
fi
mkdir -p "$out"
metadata="$out/runtime-artifacts.jsonl"
cargo test --offline --locked --manifest-path runtime/Cargo.toml \
    --test gui_events --no-run --message-format=json > "$metadata" || {
    grep '"level":"error"' "$metadata" >&2 || :
    exit 1
}
REML_RUST_RUNTIME_PATH=$(python3 - "$metadata" <<'PY'
import json, sys
with open(sys.argv[1]) as metadata:
    libraries = [f for obj in map(json.loads, metadata)
                 if obj.get("target", {}).get("name") == "reml_runtime"
                 for f in obj.get("filenames", []) if f.endswith(".a")]
if len(libraries) != 1:
    sys.exit("ランタイム静的ライブラリを特定できません")
print(libraries[0])
PY
)
test -f "$REML_RUST_RUNTIME_PATH"
export REML_RUST_RUNTIME_PATH
case "${2:-test}" in
    measure)
        program=$(python3 - "$metadata" <<'PY'
import json, sys
with open(sys.argv[1]) as stream:
    paths = [item["executable"] for item in map(json.loads, stream)
             if item.get("target", {}).get("name") == "gui_events" and item.get("executable")]
if len(paths) != 1:
    sys.exit("実窓の計測用実行物を特定できません")
print(paths[0])
PY
        )
        case "${REML_GUI_EGL:-}" in
            "") mode=cpu ;;
            bundle:*)
                if [ -n "${REML_GUI_ANGLE_SDK:-}" ]; then mode=gpu-source; else mode=gpu-test; fi ;;
            *) echo 'GPU の移設には同梱用の固定値を指定してください' >&2; exit 2 ;;
        esac
        exec sh libraries/native/tests/stage-macos.sh "$mode" "$program" "$out/measurement"
        ;;
    test) filter=gui ;;
    examples) filter=build_desktop_examples
        : "${REML_DESKTOP_EXAMPLES:?未使用の出力先の絶対パスを指定してください}" ;;
    *) exit 2 ;;
esac
test -x "${REML_FRONTEND:-compiler/frontend/target/debug/reml_frontend}"
cargo test --offline --locked --manifest-path tools/reml/Cargo.toml --features orc-jit \
    --test profile_gpu_gui "$filter" -- --include-ignored --nocapture --test-threads=1
