#!/usr/bin/env bash
set -euo pipefail

workspace=${1:?検証出力先を指定してください}
reml=${2:?reml実行ファイルの絶対パスを指定してください}
examples=${3:?macOS向けの構文例を置いたディレクトリを指定してください}
examples=$(cd "$examples" && pwd -P)
mkdir -m 700 "$workspace"
cd "$workspace"
workspace=$(pwd -P)

sw_vers > toolchain.log
uname -m >> toolchain.log
llvm-config --version >> toolchain.log
clang --version >> toolchain.log

for kind in inline_asm llvm_ir; do
  source="$examples/native_${kind}_macos.reml"
  for optimization in 0 2; do
    label="$kind-O$optimization"
    "$reml" build --engine aot --backend llvm --profile release --optimization "$optimization" \
      --capability "native.$kind" --keep-artifacts "$workspace/$label-artifacts" \
      --outcome "$workspace/$label.json" "$source" > "$label.build.stdout" 2> "$label.build.stderr"
    status=0
    "$label-artifacts/program" > "$label.stdout" 2> "$label.stderr" || status=$?
    printf '%s\n' "$status" > "$label.status"
    test "$status" = 42
    printf '%s は終了値42を返しました。\n' "$label"
  done
done

reject() {
  local label=$1 code=$2 location=$3 status=0
  shift 3
  "$reml" "$@" --outcome "$workspace/$label.json" > "$label.stdout" 2> "$label.stderr" || status=$?
  printf '%s\n' "$status" > "$label.status"
  if [[ "$status" != 1 ]] || ! rg -qF -- "$code" "$label.stderr" ||
    { [[ -n "$location" ]] && ! rg -qF -- "$location" "$label.stderr"; }; then
    cat "$label.stderr" >&2
    printf '%s の拒否コードまたはソース位置が一致しませんでした（終了値%s）。\n' "$label" "$status" >&2
    return 1
  fi
  printf '%s は %s で拒否されました。\n' "$label" "$code"
}

asm="$examples/native_inline_asm_macos.reml"
ir="$examples/native_llvm_ir_macos.reml"
sed 's/!{native, unsafe}/!{unsafe}/g' "$asm" > effect.reml
sed 's/^  unsafe {/  {/' "$asm" > unsafe.reml
sed 's/inputs("r": a/inputs("{sp}": a/' "$asm" > reserved.reml
sed 's/add nsw i32/add i64/' "$ir" > wrong-type.reml
sed 's/%0 = add nsw i32 \$0, \$1/%0 = freeze i32 \$0/' "$ir" > opcode.reml
sed '/^@cfg/d' "$ir" > missing-cfg.reml
sed 's/target_os = "macos"/target_family = "wasm"/; s/"aarch64"/"wasm32"/' "$asm" > wasm-asm.reml
sed 's/target_os = "macos"/target_family = "wasm"/; s/"aarch64"/"wasm32"/' "$ir" > wasm-ir.reml

reject asm-denied native.capability.denied native_inline_asm_macos.reml:6:5 \
  run --engine aot --backend llvm "$asm"
reject ir-denied native.capability.denied native_llvm_ir_macos.reml:5:5 \
  run --engine aot --backend llvm --capability native.inline_asm "$ir"
reject effect native.inline_asm.missing_effect effect.reml:6:5 \
  run --engine aot --backend llvm --capability native.inline_asm effect.reml
reject unsafe native.unsafe_required unsafe.reml:6:5 \
  run --engine aot --backend llvm --capability native.inline_asm unsafe.reml
reject reserved native.inline_asm.reserved_register reserved.reml:6:5 \
  run --engine aot --backend llvm --capability native.inline_asm reserved.reml
reject wrong-type native.llvm_ir.operand_type_mismatch wrong-type.reml:5:5 \
  run --engine aot --backend llvm --capability native.llvm_ir wrong-type.reml
reject opcode native.llvm_ir.opcode_unsupported opcode.reml:5:5 \
  run --engine aot --backend llvm --capability native.llvm_ir opcode.reml
reject missing-cfg native.llvm_ir.missing_cfg missing-cfg.reml:3:5 \
  run --engine aot --backend llvm --capability native.llvm_ir missing-cfg.reml
reject qbe execution.aot.backend_unsupported '' \
  run --engine aot --backend qbe --capability native.inline_asm "$asm"
reject cranelift execution.aot.backend_unsupported '' \
  run --engine aot --backend cranelift --capability native.llvm_ir "$ir"
reject mir execution.mir.native_unsupported '' \
  run --engine mir --capability native.inline_asm "$asm"
reject wasm-asm target.wasm.inline_asm_unsupported wasm-asm.reml:6:5 \
  build --engine aot --target wasm32-unknown-unknown --keep-artifacts "$workspace/wasm-asm-artifacts" \
  --capability native.inline_asm wasm-asm.reml
reject wasm-ir target.wasm.llvm_ir_unsupported wasm-ir.reml:5:5 \
  build --engine aot --target wasm32-unknown-unknown --keep-artifacts "$workspace/wasm-ir-artifacts" \
  --capability native.llvm_ir wasm-ir.reml
