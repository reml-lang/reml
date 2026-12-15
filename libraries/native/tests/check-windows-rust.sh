#!/bin/sh
# macOS / Linux 用。Windows SDK を持たない環境で Rust の型だけを検査する。
# 専用の作業領域を指定する。リポジトリの Cargo.toml と build.rs は変更しない。
set -eu
out=${1:?空の専用作業ディレクトリの絶対パス}
case "$out" in /*) ;; *) exit 2 ;; esac
mkdir "$out"
root=$(pwd -P)
mkdir -p "$out/runtime" "$out/tests/capabilities"
cp tests/capabilities/std_io_registry.json "$out/tests/capabilities/"
ln -s "$root/tests/data" "$out/tests/data"
# Cargo は相対依存をシンボリックリンクの位置を基準に解決する。
# 依存先の推移的な相対参照も維持するため実パスを記録する。
manifest="$out/runtime/Cargo.toml"
python3 - "$manifest" <<'PY'
import json, pathlib, sys
source = pathlib.Path("runtime/Cargo.toml").resolve()
text = source.read_text(encoding="utf-8")
for relative in ["../compiler/contracts", "../libraries/std/parse/plan", "core", "../compiler/text-core"]:
    dependency = (source.parent / relative).resolve(strict=True)
    text = text.replace(f'path = "{relative}"', 'path = ' + json.dumps(str(dependency), ensure_ascii=False))
pathlib.Path(sys.argv[1]).write_text(text, encoding="utf-8")
PY
cp runtime/Cargo.lock "$out/runtime/"
for dir in src tests examples benches profiles; do
    ln -s "$root/runtime/$dir" "$out/runtime/$dir"
done
flags="${CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS:-} --cfg reml_gui_canvas --cfg reml_gui_desktop --cfg reml_native_plugin_host -Aunexpected_cfgs"
for extra in '' '--cfg reml_gui_ax' '--cfg reml_gui_gpu' '--cfg reml_gui_gpu --cfg reml_gui_ax'; do
    CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="$flags $extra" \
        cargo check --locked --target x86_64-pc-windows-msvc --manifest-path "$manifest" --tests
done
# 試験用の GUI AOT でも、通常ビルドと同じ権限検査を通す。
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="$flags --cfg reml_gui_gpu --cfg reml_gui_ax" \
    cargo check --locked --target x86_64-pc-windows-msvc --manifest-path "$manifest" \
        --features reml_contracts/windows-gui-probe --tests
