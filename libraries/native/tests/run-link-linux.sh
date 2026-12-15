#!/bin/sh
# 同じ Cargo 実行の Rust と C のアーカイブを指定し、別構成の残存物を避ける。
set -eu
mode=${1:-link}
case "$mode" in
    link) set -- cargo test --locked --manifest-path compiler/backend/llvm/Cargo.toml \
        --test gui_linux_link -- --ignored --nocapture ;;
    measure|measure-sha2)
        : "${REML_DESKTOP_EXAMPLES:?未使用の計測用ディレクトリ}"
        set -- measure ;;
    aot|examples|high)
        test "$(uname -m)" = aarch64 && getconf GNU_LIBC_VERSION >/dev/null || {
            echo "公開 AOT の検証には Linux GNU arm64 が必要です" >&2
            exit 2
        }
        : "${REML_FRONTEND:?構築済みの reml_frontend の絶対パス}"
        : "${REML_BACKEND:?構築済みの reml_backend の絶対パス}"
        test -x "$REML_FRONTEND" && test -x "$REML_BACKEND" || exit 2
        filter=system_gui_
        if [ "$mode" = examples ]; then
            : "${REML_DESKTOP_EXAMPLES:?未使用の絶対パスを指定してください}"
            filter=build_desktop_examples
        fi
        if [ "$mode" = high ]; then
            : "${REML:?構築済みの reml の絶対パス}"
            test -x "$REML"
            set -- "${REML_HIGH_FILTER:-}" --include-ignored --nocapture --test-threads=1
            if [ -z "${REML_GUI_EGL:-}" ]; then set -- "$@" --skip drawing_gpu; fi
        else
            set -- "$filter" --ignored --nocapture --test-threads=1
        fi ;;
    *) exit 2 ;;
esac
: "${REML_GUI_RESKIA_BUILD_DIR:?Reskia のビルド先}"
: "${REML_GUI_RESKIA_SOURCE_DIR:?Reskia の skia}"
test -f "$REML_GUI_RESKIA_BUILD_DIR/libreskia.so"
# 描画を組み込んだ開発用フロントエンドを指定した場合にも対応する。
export LD_LIBRARY_PATH="$REML_GUI_RESKIA_BUILD_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
meta=$(mktemp -d "${TMPDIR:-/tmp}/reml-gui-link.XXXXXXXX")
trap 'rm -f "$meta/runtime" "$meta/host"; rmdir "$meta"' EXIT
(
    # フロントエンドが別の機能構成の同名アーカイブを生成しても混同しない。
    if [ -n "${CARGO_TARGET_DIR:-}" ]; then
        export CARGO_TARGET_DIR="$CARGO_TARGET_DIR/gui-static"
    fi
    set -- cargo
    if [ "$mode" = measure-sha2 ]; then
        set -- "$@" --config 'profile.test.package.sha2.opt-level=3'
    fi
    "$@" test --locked --manifest-path runtime/Cargo.toml \
        --test gui_events --no-run --message-format=json-render-diagnostics > "$meta/runtime"
)
if [ "$mode" = aot ] || [ "$mode" = examples ] || [ "$mode" = high ]; then
    export REML_GUI_TEST_TARGET=profile_gpu_gui
    if [ "$mode" = high ]; then export REML_GUI_TEST_TARGET=gui_build; fi
    # CLI は ANGLE、Reskia のない構成に固定する。公開例をリンクするときだけ
    # 指定した描画ランタイムとビルド設定を渡す。
    (
        unset REML_GUI_RESKIA_BUILD_DIR REML_GUI_RESKIA_SOURCE_DIR REML_GUI_EGL REML_GUI_ANGLE_INCLUDE_DIR
        if [ "$mode" = high ]; then set -- --example gui_build; else set -- --test profile_gpu_gui; fi
        cargo test --locked --manifest-path tools/reml/Cargo.toml \
            --features orc-jit "$@" --no-run \
            --message-format=json-render-diagnostics > "$meta/host"
    )
fi
python3 - "$meta" "$@" <<'PY'
import json, os, pathlib, sys
meta = pathlib.Path(sys.argv[1])
with (meta / "runtime").open() as stream:
    messages = [json.loads(line) for line in stream]
if sys.argv[2] == "measure":
    import shutil
    programs = [item["executable"] for item in messages
                if item.get("target", {}).get("name") == "gui_events" and item.get("executable")]
    if len(programs) != 1:
        sys.exit("実窓の計測用実行物を特定できません")
    directory = pathlib.Path(os.environ["REML_DESKTOP_EXAMPLES"])
    directory.mkdir()
    shutil.copy(programs[0], directory / "measure")
    sys.exit(0)
rust = [(item["package_id"], path) for item in messages
        if item.get("target", {}).get("name") == "reml_runtime"
        for path in item.get("filenames", []) if path.endswith(".a")]
if len(rust) != 1:
    sys.exit("Rust ランタイムを特定できません")
package, archive = rust[0]
native = [pathlib.Path(item["out_dir"]) / "native-build/libreml_runtime.a"
          for item in messages if item["reason"] == "build-script-executed"
          and item["package_id"] == package]
if len(native) != 1 or not native[0].is_file() or not pathlib.Path(archive).is_file():
    sys.exit("同じ構成の静的ライブラリを確認できません")
os.environ.update(REML_RUNTIME_PATH=str(native[0]), REML_RUST_RUNTIME_PATH=archive)
args = sys.argv[2:]
if (meta / "host").is_file():
    with (meta / "host").open() as stream:
        tests = [item["executable"] for item in map(json.loads, stream)
                 if item.get("target", {}).get("name") == os.environ["REML_GUI_TEST_TARGET"]
                 and item.get("executable")]
    if len(tests) != 1:
        sys.exit("公開 AOT の試験プログラムを特定できません")
    args.insert(0, tests[0])
os.execvp(args[0], args)
PY
